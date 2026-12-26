//! Operasi file/folder/parts (Master Prompt §11.2, §11.5, §11.6) — setiap
//! operasi lintas tabel memakai transaksi dengan invariant tegas.

use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{OptionalExtension, params};

use crate::db::Db;
use crate::error::DbError;

/// Baris `logical_files` untuk daftar/tes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRow {
    /// Id file logis.
    pub id: String,
    /// Nama tampilan.
    pub name: String,
    /// Ukuran plain total (byte).
    pub size_bytes: i64,
    /// Status sampah.
    pub is_trashed: bool,
    /// Jumlah part tercatat.
    pub part_count: i64,
    /// Waktu ubah terakhir (ms).
    pub mtime_ms: i64,
}

/// Baris `logical_files` LENGKAP untuk `get_file_detail` (kontrak §5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRowFull {
    /// Id file logis.
    pub id: String,
    /// Folder induk (NULL = root).
    pub folder_id: Option<String>,
    /// Nama tampilan.
    pub name: String,
    /// Ukuran plain total (byte).
    pub size_bytes: i64,
    /// Terenkripsi?
    pub is_encrypted: bool,
    /// Hash BLAKE3 hex (bila ada).
    pub blake3_hash: Option<String>,
    /// Hash SHA-256 hex (bila ada).
    pub sha256_hash: Option<String>,
    /// Jumlah part tercatat.
    pub part_count: i64,
    /// Asal sumber (`imported_channel`, dst).
    pub source_origin: Option<String>,
    /// Status sampah.
    pub is_trashed: bool,
    /// Waktu ubah terakhir (ms).
    pub mtime_ms: i64,
}

/// Baris `file_parts` untuk daftar part pada detail file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartRow {
    /// Urutan part (0-based).
    pub part_index: i64,
    /// Channel penyimpan (rollover dapat berbeda antar part).
    pub channel_id: Option<String>,
    /// Offset plain awal (byte).
    pub plain_offset: i64,
    /// Ukuran plain part (byte).
    pub plain_size_bytes: i64,
}

/// Baris `folder_tombstones`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TombstoneRow {
    /// Id tombstone.
    pub id: String,
    /// Kelompok channel.
    pub channel_group_id: String,
    /// Induk folder (NULL = root).
    pub parent_id: Option<String>,
    /// Nama folder yang dihapus.
    pub name: String,
    /// Waktu hapus (ms).
    pub deleted_at_ms: i64,
}

/// Input file logis baru.
#[derive(Debug, Clone, Copy)]
pub struct NewFile<'a> {
    /// Nama file.
    pub name: &'a str,
    /// Folder induk (NULL = root akun).
    pub folder_id: Option<&'a str>,
    /// Ukuran plain.
    pub size_bytes: i64,
    /// MIME asli.
    pub original_mime: Option<&'a str>,
    /// Status TDE1.
    pub is_encrypted: bool,
    /// Salt TDE1 hex (bila terenkripsi).
    pub enc_salt_hex: Option<&'a str>,
    /// BLAKE3 plain (dedup).
    pub blake3_hash: Option<&'a str>,
    /// SHA-256 plain (integritas).
    pub sha256_hash: Option<&'a str>,
    /// Asal sumber (mis. `imported_channel`).
    pub source_origin: Option<&'a str>,
    /// msg_id manifest terakhir.
    pub manifest_msg_id: Option<i64>,
    /// Waktu ubah (ms).
    pub mtime_ms: i64,
}

/// Input part fisik baru.
#[derive(Debug, Clone, Copy)]
pub struct NewPart<'a> {
    /// File logis pemilik.
    pub logical_file_id: &'a str,
    /// Urutan part (0-based).
    pub part_index: i64,
    /// Channel penyimpan (bisa berbeda antar part — rollover).
    pub channel_id: Option<&'a str>,
    /// msg_id Telegram part.
    pub tg_message_id: Option<i64>,
    /// document id Telegram.
    pub tg_document_id: Option<i64>,
    /// access hash document.
    pub tg_access_hash: Option<i64>,
    /// Ukuran byte tersimpan.
    pub part_size_bytes: i64,
    /// Offset plain awal.
    pub plain_offset: i64,
    /// Panjang plain part.
    pub plain_size_bytes: i64,
    /// Nama tersimpan di channel.
    pub stored_name: Option<&'a str>,
    /// Worker yang menulis part (konsistensi §12.6).
    pub uploaded_by_worker_id: Option<&'a str>,
}

/// Id acak non-kriptografis untuk baris DB (bukan secret): nanos + counter +
/// pid — praktis bebas tabrakan untuk skala aplikasi satu perangkat.
pub fn new_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{:016x}{:016x}", std::process::id(), nanos, seq)
}

/// Baris `transfer_jobs` untuk daftar UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferJobRow {
    /// Id job.
    pub id: String,
    /// Jenis (`upload`/`download`).
    pub kind: String,
    /// State mesin.
    pub state: String,
    /// File logis terkait.
    pub file_id: Option<String>,
    /// Total byte.
    pub total_bytes: i64,
    /// Selesai byte.
    pub done_bytes: i64,
    /// Error terakhir.
    pub last_error: Option<String>,
}

/// Baris `download_tasks` untuk daftar UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadTaskRow {
    /// Id tugas.
    pub id: String,
    /// Sumber (`http`/`torrent`/`magnet`).
    pub source_kind: String,
    /// URL/sumber asli.
    pub url: String,
    /// State pipeline.
    pub state: String,
    /// Total byte.
    pub total_bytes: i64,
    /// Checksum diharapkan.
    pub checksum_sha256: Option<String>,
}

/// Daftar aturan backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRuleRow {
    /// Id aturan.
    pub id: String,
    /// Nama.
    pub name: String,
    /// Sumber path.
    pub source_path: String,
    /// Jadwal.
    pub schedule: Option<String>,
    /// Aktif?
    pub is_enabled: bool,
}
/// Baris folder untuk daftar UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRow {
    /// Id folder.
    pub id: String,
    /// Induk.
    pub parent_id: Option<String>,
    /// Nama.
    pub name: String,
    /// Waktu ubah.
    pub mtime_ms: i64,
}

impl Db {
    /// Sisipkan file logis (part_count = 0).
    /// Id file logis pemilik `manifest_msg_id` tertentu (impor sinkronisasi
    /// M7c — dipakai untuk idempotensi: caption yang sama tak diimpor ulang).
    pub fn file_id_by_manifest_msg(
        &mut self,
        manifest_msg_id: i64,
    ) -> Result<Option<String>, DbError> {
        let v: Option<String> = self
            .conn()
            .query_row(
                "SELECT id FROM logical_files WHERE manifest_msg_id = ?1 \
             ORDER BY id LIMIT 1",
                [manifest_msg_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(v)
    }

    pub fn insert_file(&mut self, f: &NewFile<'_>) -> Result<String, DbError> {
        let id = new_id();
        self.conn().execute(
            "INSERT INTO logical_files
             (id, folder_id, name, original_mime, size_bytes, is_encrypted, enc_salt_hex,
              blake3_hash, sha256_hash, part_count, source_origin, manifest_msg_id, mtime_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11, ?12)",
            params![
                id,
                f.folder_id,
                f.name,
                f.original_mime,
                f.size_bytes,
                i32::from(f.is_encrypted),
                f.enc_salt_hex,
                f.blake3_hash,
                f.sha256_hash,
                f.source_origin,
                f.manifest_msg_id,
                f.mtime_ms,
            ],
        )?;
        Ok(id)
    }

    /// Tambah part + sinkronkan `part_count` dalam SATU transaksi.
    pub fn add_part(&mut self, p: NewPart<'_>) -> Result<(), DbError> {
        let tx = self.conn_mut().transaction()?;
        tx.execute(
            "INSERT INTO file_parts
             (id, logical_file_id, part_index, channel_id, tg_message_id, tg_document_id,
              tg_access_hash, part_size_bytes, plain_offset, plain_size_bytes, stored_name,
              uploaded_by_worker_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                new_id(),
                p.logical_file_id,
                p.part_index,
                p.channel_id,
                p.tg_message_id,
                p.tg_document_id,
                p.tg_access_hash,
                p.part_size_bytes,
                p.plain_offset,
                p.plain_size_bytes,
                p.stored_name,
                p.uploaded_by_worker_id,
            ],
        )?;
        tx.execute(
            "UPDATE logical_files
             SET part_count = (SELECT COUNT(*) FROM file_parts WHERE logical_file_id = ?1)
             WHERE id = ?1",
            [p.logical_file_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Pindahkan file ke folder lain — transaksi: folder berubah, part tetap
    /// utuh (invariant regresi issue #81).
    pub fn move_file(&mut self, file_id: &str, new_folder_id: Option<&str>) -> Result<(), DbError> {
        if let Some(fid) = new_folder_id {
            let exists: Option<i64> = self
                .conn()
                .query_row("SELECT 1 FROM folders WHERE id = ?1", [fid], |_| Ok(1))
                .optional()?;
            if exists.is_none() {
                return Err(DbError::NotFound("folder tujuan"));
            }
        }
        let tx = self.conn_mut().transaction()?;
        let n = tx.execute(
            "UPDATE logical_files SET folder_id = ?2, mtime_ms = ?3 WHERE id = ?1",
            params![file_id, new_folder_id, now_ms()],
        )?;
        if n != 1 {
            return Err(DbError::NotFound("file"));
        }
        tx.commit()?;
        Ok(())
    }

    /// Ambil metadata LENGKAP satu file (kontrak `get_file_detail`).
    pub fn get_file_full(&mut self, file_id: &str) -> Result<Option<FileRowFull>, DbError> {
        let row = self
            .conn()
            .query_row(
                "SELECT id, folder_id, name, size_bytes, is_encrypted, blake3_hash,
                        sha256_hash, part_count, source_origin, is_trashed, mtime_ms
                 FROM logical_files WHERE id = ?1",
                [file_id],
                |r| {
                    Ok(FileRowFull {
                        id: r.get(0)?,
                        folder_id: r.get(1)?,
                        name: r.get(2)?,
                        size_bytes: r.get(3)?,
                        is_encrypted: r.get::<_, i64>(4)? != 0,
                        blake3_hash: r.get(5)?,
                        sha256_hash: r.get(6)?,
                        part_count: r.get(7)?,
                        source_origin: r.get(8)?,
                        is_trashed: r.get::<_, i64>(9)? != 0,
                        mtime_ms: r.get(10)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// Daftar part sebuah file terurut `part_index`.
    pub fn list_parts(&mut self, file_id: &str) -> Result<Vec<PartRow>, DbError> {
        let mut stmt = self.conn().prepare(
            "SELECT part_index, channel_id, plain_offset, plain_size_bytes
             FROM file_parts WHERE logical_file_id = ?1 ORDER BY part_index",
        )?;
        let rows = stmt
            .query_map([file_id], |r| {
                Ok(PartRow {
                    part_index: r.get(0)?,
                    channel_id: r.get(1)?,
                    plain_offset: r.get(2)?,
                    plain_size_bytes: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Ambil satu folder (validasi + hasil `move_folder`).
    pub fn get_folder(&mut self, folder_id: &str) -> Result<Option<FolderRow>, DbError> {
        let row = self
            .conn()
            .query_row(
                "SELECT id, parent_id, name, mtime_ms FROM folders WHERE id = ?1",
                [folder_id],
                |r| {
                    Ok(FolderRow {
                        id: r.get(0)?,
                        parent_id: r.get(1)?,
                        name: r.get(2)?,
                        mtime_ms: r.get(3)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// Pindahkan folder — Cek induk ada + DETEKSI SIKLUS (new_parent tak
    /// boleh folder itu sendiri maupun keturunannya). File anak tetap
    /// menempel pada folder (part & seluruh isi ikut secara struktural).
    pub fn move_folder(
        &mut self,
        folder_id: &str,
        new_parent_id: Option<&str>,
    ) -> Result<(), DbError> {
        if let Some(pid) = new_parent_id {
            if pid == folder_id {
                return Err(DbError::Conflict(
                    "siklus: folder jadi induk dirinya".to_string(),
                ));
            }
            let exists: Option<i64> = self
                .conn()
                .query_row("SELECT 1 FROM folders WHERE id = ?1", [pid], |_| Ok(1))
                .optional()?;
            if exists.is_none() {
                return Err(DbError::NotFound("folder induk"));
            }
            // Naik dari new_parent ke atas; bila menemui folder_id → siklus.
            let mut cursor: Option<String> = Some(pid.to_string());
            let mut guard = 0u32;
            while let Some(cur) = cursor {
                if cur == folder_id {
                    return Err(DbError::Conflict(
                        "siklus: induk keturunan folder".to_string(),
                    ));
                }
                guard += 1;
                if guard > 10_000 {
                    return Err(DbError::Conflict(
                        "profunditas folder tak masuk akal".to_string(),
                    ));
                }
                let parent: Option<String> = self
                    .conn()
                    .query_row(
                        "SELECT parent_id FROM folders WHERE id = ?1",
                        [cur.as_str()],
                        |r| r.get(0),
                    )
                    .optional()?
                    .flatten();
                cursor = parent;
            }
        }
        let tx = self.conn_mut().transaction()?;
        let n = tx.execute(
            "UPDATE folders SET parent_id = ?2, mtime_ms = ?3 WHERE id = ?1",
            params![folder_id, new_parent_id, now_ms()],
        )?;
        if n != 1 {
            return Err(DbError::NotFound("folder"));
        }
        tx.commit()?;
        Ok(())
    }

    /// Rename file — trigger FTS `files_fts_au_name` menyinkronkan indeks.
    pub fn rename_file(&mut self, file_id: &str, new_name: &str) -> Result<(), DbError> {
        let n = self.conn().execute(
            "UPDATE logical_files SET name = ?2, mtime_ms = ?3 WHERE id = ?1",
            params![file_id, new_name, now_ms()],
        )?;
        if n != 1 {
            return Err(DbError::NotFound("file"));
        }
        Ok(())
    }

    /// Sampahkan / pulihkan dari sampah (flag `is_trashed` + sinkron FTS).
    pub fn set_file_trashed(&mut self, file_id: &str, trashed: bool) -> Result<(), DbError> {
        let n = self.conn().execute(
            "UPDATE logical_files SET is_trashed = ?2, mtime_ms = ?3 WHERE id = ?1",
            params![file_id, i32::from(trashed), now_ms()],
        )?;
        if n != 1 {
            return Err(DbError::NotFound("file"));
        }
        Ok(())
    }

    /// Hapus permanen: baris file + (via FK CASCADE) seluruh part + trigger FTS.
    /// Operasi eksplisit = persetujuan penghapus (§11.3).
    pub fn delete_file_permanently(&mut self, file_id: &str) -> Result<(), DbError> {
        let n = self
            .conn()
            .execute("DELETE FROM logical_files WHERE id = ?1", [file_id])?;
        if n != 1 {
            return Err(DbError::NotFound("file"));
        }
        Ok(())
    }

    /// Sisipkan folder (unik `(channel_group_id, IFNULL(parent_id,''), name)`).
    pub fn upsert_folder(
        &mut self,
        channel_group_id: &str,
        parent_id: Option<&str>,
        name: &str,
    ) -> Result<String, DbError> {
        if let Some(pid) = parent_id {
            let exists: Option<i64> = self
                .conn()
                .query_row("SELECT 1 FROM folders WHERE id = ?1", [pid], |_| Ok(1))
                .optional()?;
            if exists.is_none() {
                return Err(DbError::NotFound("folder induk"));
            }
        }
        let id = new_id();
        let now = now_ms();
        self.conn().execute(
            "INSERT INTO folders (id, channel_group_id, parent_id, name, created_at_ms, mtime_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![id, channel_group_id, parent_id, name, now],
        )?;
        Ok(id)
    }

    /// Hapus folder: tulis tombstone + dorong file ke root (BUAN dihapus) +
    /// hapus baris folder — SEMUA dalam satu transaksi (§14.3 anti-resurrect).
    pub fn delete_folder(
        &mut self,
        folder_id: &str,
        deleted_by_device: Option<&str>,
    ) -> Result<(), DbError> {
        let tx = self.conn_mut().transaction()?;
        let row: Option<(String, Option<String>, String)> = tx
            .query_row(
                "SELECT channel_group_id, parent_id, name FROM folders WHERE id = ?1",
                [folder_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let (group, parent, name) = row.ok_or(DbError::NotFound("folder"))?;
        let now = now_ms();
        // Tombstone terbaru menang: hapus duplikat dulu (res-delete/rename).
        tx.execute(
            "DELETE FROM folder_tombstones
             WHERE channel_group_id = ?1 AND IFNULL(parent_id, '') = IFNULL(?2, '') AND name = ?3",
            params![group, parent, name],
        )?;
        tx.execute(
            "INSERT INTO folder_tombstones
             (id, channel_group_id, parent_id, name, deleted_at_ms, deleted_by_device)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![new_id(), group, parent, name, now, deleted_by_device],
        )?;
        // File ikut tercatat (ke root) — tidak ada data pengguna yang hilang.
        tx.execute(
            "UPDATE logical_files SET folder_id = NULL, mtime_ms = ?2 WHERE folder_id = ?1",
            params![folder_id, now],
        )?;
        let n = tx.execute("DELETE FROM folders WHERE id = ?1", [folder_id])?;
        if n != 1 {
            return Err(DbError::NotFound("folder"));
        }
        tx.commit()?;
        Ok(())
    }

    /// List file di folder (tidak trashed; `None` = root akun).
    pub fn list_folder(&mut self, folder_id: Option<&str>) -> Result<Vec<FileRow>, DbError> {
        let mut stmt = self.conn().prepare(
            "SELECT id, name, size_bytes, is_trashed, part_count, mtime_ms
             FROM logical_files
             WHERE IFNULL(folder_id, '') = IFNULL(?1, '') AND is_trashed = 0
             ORDER BY name, id",
        )?;
        let rows = stmt.query_map(params![folder_id], |r| {
            Ok(FileRow {
                id: r.get(0)?,
                name: r.get(1)?,
                size_bytes: r.get(2)?,
                is_trashed: r.get(3)?,
                part_count: r.get(4)?,
                mtime_ms: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Daftar folder dalam satu kelompok channel (urut nama).
    pub fn list_folders_in_group(&mut self, group: &str) -> Result<Vec<FolderRow>, DbError> {
        let mut stmt = self.conn().prepare(
            "SELECT id, parent_id, name, mtime_ms FROM folders
             WHERE channel_group_id = ?1 ORDER BY name, id",
        )?;
        let rows = stmt.query_map([group], |r| {
            Ok(FolderRow {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                name: r.get(2)?,
                mtime_ms: r.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Cari FTS5 — token dibungkus aman (anti syntax error dari input bebas).
    pub fn search_fts(&mut self, query: &str) -> Result<Vec<(String, String)>, DbError> {
        let expr = fts_query(query);
        if expr.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn().prepare(
            "SELECT file_id, name FROM files_fts WHERE files_fts MATCH ?1 ORDER BY rank",
        )?;
        let rows = stmt.query_map(params![expr], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Apakah (group, parent, name) punya tombstone aktif? — dipakai merge sync.
    pub fn has_folder_tombstone(
        &mut self,
        channel_group_id: &str,
        parent_id: Option<&str>,
        name: &str,
    ) -> Result<bool, DbError> {
        let found: Option<i64> = self
            .conn()
            .query_row(
                "SELECT 1 FROM folder_tombstones
                 WHERE channel_group_id = ?1 AND IFNULL(parent_id, '') = IFNULL(?2, '')
                   AND name = ?3",
                params![channel_group_id, parent_id, name],
                |_| Ok(1),
            )
            .optional()?;
        Ok(found.is_some())
    }

    /// Daftar tombstone (urut terbaru).
    pub fn list_folder_tombstones(&mut self) -> Result<Vec<TombstoneRow>, DbError> {
        let mut stmt = self.conn().prepare(
            "SELECT id, channel_group_id, parent_id, name, deleted_at_ms
             FROM folder_tombstones ORDER BY deleted_at_ms DESC, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(TombstoneRow {
                id: r.get(0)?,
                channel_group_id: r.get(1)?,
                parent_id: r.get(2)?,
                name: r.get(3)?,
                deleted_at_ms: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Restore folder dari tombstone (transaksi: folder kembali + tombstone
    /// hilang). Bila nama sudah dipakai folder baru → [`DbError::TombstoneConflict`].
    pub fn restore_folder(&mut self, tombstone_id: &str) -> Result<String, DbError> {
        let tx = self.conn_mut().transaction()?;
        let row: Option<(String, Option<String>, String, String)> = tx
            .query_row(
                "SELECT channel_group_id, parent_id, name, id FROM folder_tombstones
                 WHERE id = ?1",
                [tombstone_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let (group, parent, name, ts_id) = row.ok_or(DbError::NotFound("tombstone"))?;
        let new_folder = new_id();
        let now = now_ms();
        tx.execute(
            "INSERT INTO folders (id, channel_group_id, parent_id, name, created_at_ms, mtime_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![new_folder, group, parent, name, now],
        )
        .map_err(|e| match &e {
            rusqlite::Error::SqliteFailure(f, _)
                if f.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                DbError::TombstoneConflict(name.clone())
            }
            _ => DbError::Sqlite(e),
        })?;
        tx.execute("DELETE FROM folder_tombstones WHERE id = ?1", [ts_id])?;
        tx.commit()?;
        Ok(new_folder)
    }

    /// Jumlah part aktual sebuah file (invariant tes §11.6).
    pub fn count_parts(&mut self, file_id: &str) -> Result<i64, DbError> {
        let n: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM file_parts WHERE logical_file_id = ?1",
            [file_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    /// Sisipkan job transfer (FK induk untuk progress part — dipakai M3).
    pub fn insert_transfer_job(
        &mut self,
        id: &str,
        kind: &str,
        state: &str,
    ) -> Result<(), DbError> {
        let now = now_ms();
        self.conn().execute(
            "INSERT INTO transfer_jobs (id, kind, state, total_bytes, done_bytes,
                                       created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, 0, 0, ?4, ?4)",
            params![id, kind, state, now],
        )?;
        Ok(())
    }

    // ---- KV aplikasi (settings/sync_state) — dipakai facade drive-core ----

    /// Baca `app_settings`.
    pub fn get_setting(&mut self, key: &str) -> Result<Option<String>, DbError> {
        use rusqlite::OptionalExtension;
        let v = self
            .conn()
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                [key],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(v)
    }

    /// Tulis `app_settings` (upsert).
    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<(), DbError> {
        let now = now_ms();
        self.conn().execute(
            "INSERT INTO app_settings (key, value, updated_ms) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_ms = excluded.updated_ms",
            params![key, value, now],
        )?;
        Ok(())
    }

    /// Baca `sync_state` (checkpoint sinkron).
    pub fn get_sync_state(&mut self, key: &str) -> Result<Option<String>, DbError> {
        use rusqlite::OptionalExtension;
        let v = self
            .conn()
            .query_row("SELECT value FROM sync_state WHERE key = ?1", [key], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        Ok(v)
    }

    /// Tulis `sync_state`.
    pub fn set_sync_state(&mut self, key: &str, value: &str) -> Result<(), DbError> {
        let now = now_ms();
        self.conn().execute(
            "INSERT INTO sync_state (key, value, updated_ms) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_ms = excluded.updated_ms",
            params![key, value, now],
        )?;
        Ok(())
    }

    /// Daftar job transfer (terbaru dulu).
    pub fn list_transfer_jobs(&mut self) -> Result<Vec<TransferJobRow>, DbError> {
        let mut stmt = self.conn().prepare(
            "SELECT id, kind, state, file_id, total_bytes, done_bytes, last_error
             FROM transfer_jobs ORDER BY created_at_ms DESC, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(TransferJobRow {
                id: r.get(0)?,
                kind: r.get(1)?,
                state: r.get(2)?,
                file_id: r.get(3)?,
                total_bytes: r.get(4)?,
                done_bytes: r.get(5)?,
                last_error: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Daftar tugas unduh (terbaru dulu).
    pub fn list_download_tasks(&mut self) -> Result<Vec<DownloadTaskRow>, DbError> {
        let mut stmt = self.conn().prepare(
            "SELECT id, source_kind, url, state, total_bytes, checksum_sha256
             FROM download_tasks ORDER BY created_at_ms DESC, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(DownloadTaskRow {
                id: r.get(0)?,
                source_kind: r.get(1)?,
                url: r.get(2)?,
                state: r.get(3)?,
                total_bytes: r.get(4)?,
                checksum_sha256: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Daftar aturan backup (terbaru dulu).
    pub fn list_backup_rules(&mut self) -> Result<Vec<BackupRuleRow>, DbError> {
        let mut stmt = self.conn().prepare(
            "SELECT id, name, source_path, schedule, is_enabled
             FROM backup_rules ORDER BY rowid DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(BackupRuleRow {
                id: r.get(0)?,
                name: r.get(1)?,
                source_path: r.get(2)?,
                schedule: r.get(3)?,
                is_enabled: r.get::<_, i32>(4)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // ---- Bitmask resume 512 KiB (transfer_part_progress; ADR 0004 §4.2) ----

    /// Tandai blok `block_idx` selesai untuk (job, part) — bitmap digrow sesuai
    /// kebutuhan, disimpan dalam transaksi (crash-safe §18.1).
    pub fn mark_block_done(
        &mut self,
        job_id: &str,
        part_index: i64,
        block_idx: u32,
    ) -> Result<(), DbError> {
        let tx = self.conn_mut().transaction()?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT bitmask FROM transfer_part_progress WHERE job_id = ?1 AND part_index = ?2",
                params![job_id, part_index],
                |r| r.get(0),
            )
            .optional()?;
        let mut bits = existing.unwrap_or_default();
        let need = (block_idx as usize) / 8 + 1;
        if bits.len() < need {
            bits.resize(need, 0);
        }
        bits[block_idx as usize / 8] |= 1 << (block_idx % 8);
        tx.execute(
            "INSERT INTO transfer_part_progress (job_id, part_index, bitmask, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (job_id, part_index)
             DO UPDATE SET bitmask = excluded.bitmask, updated_at_ms = excluded.updated_at_ms",
            params![job_id, part_index, bits, now_ms()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Blok sudah selesai?
    pub fn is_block_done(
        &mut self,
        job_id: &str,
        part_index: i64,
        block_idx: u32,
    ) -> Result<bool, DbError> {
        let bits: Option<Vec<u8>> = self
            .conn()
            .query_row(
                "SELECT bitmask FROM transfer_part_progress
                 WHERE job_id = ?1 AND part_index = ?2",
                params![job_id, part_index],
                |r| r.get(0),
            )
            .optional()?;
        let Some(bits) = bits else {
            return Ok(false);
        };
        let byte = bits.get(block_idx as usize / 8).copied().unwrap_or(0);
        Ok(byte & (1 << (block_idx % 8)) != 0)
    }

    /// Reset progres part (mis. `file_id` kedaluwarsa — §13).
    pub fn clear_part_progress(&mut self, job_id: &str, part_index: i64) -> Result<(), DbError> {
        self.conn().execute(
            "DELETE FROM transfer_part_progress WHERE job_id = ?1 AND part_index = ?2",
            params![job_id, part_index],
        )?;
        Ok(())
    }
}

/// Susun ekspresi FTS5 aman dari input bebas: token alfanumerik → `"tok"*`,
/// digabung AND; kosong → pencarian kosong (tanpa error sintaks).
fn fts_query(query: &str) -> String {
    let mut parts = Vec::new();
    let mut cur = String::new();
    for ch in query.chars() {
        if ch.is_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            parts.push(cur.clone());
            cur.clear();
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
        .iter()
        .map(|t| format!("\"{t}\"*"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Waktu epoch milidetik.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FTS query sanitasi: token kotor tetap menghasilkan MATCH sah.
    #[test]
    fn fts_query_amen() {
        assert_eq!(fts_query("rapat Q3 2026"), "\"rapat\"* \"Q3\"* \"2026\"*");
        assert_eq!(fts_query("   "), "");
        assert_eq!(fts_query("!!!"), "");
        assert_eq!(fts_query("a\"b"), "\"a\"* \"b\"*");
    }
}
