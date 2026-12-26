//! Operasi facade (kontrak `core-api-spec.md` §2–§13) — setiap method
//! melewati `ensure_running` + validasi + error mapping typed; TANPA stub
//! `NotImplementedYet` (transport DC nyata sejak M7).

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::dto::{
    AccountInfo, AdminQuota, BackupRule, BotHealth, BotInfo, ChannelInfo, ChannelSyncReport,
    DownloadTaskInfo, EncryptionStatus, EngineSettings, FileInfo, FolderEntry, LogLine, PartInfo,
    QrLoginHandle, QrPollResult, ScanReport, StorageBreakdown, StreamUrl, SyncStatus, TransferInfo,
};
use crate::engine::DriveEngine;
use crate::error::DriveError;
use crate::events::{AuthState, EngineEvent};
use crate::logger::LogLevel;

/// Batas token stream (TTL §15.5).
const STREAM_TOKEN_TTL: Duration = Duration::from_secs(15 * 60);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Base64URL tanpa padding (encoding token URL QR resmi Telegram).
/// Format token Bot API: `<id digit>:<secret >=30 [A-Za-z0-9_-]>`.
fn bot_token_format_ok(token: &str) -> bool {
    let Some((id, rest)) = token.split_once(':') else {
        return false;
    };
    !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit())
        && rest.len() >= 30
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn base64url_nopad(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for chunk in data.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[n as usize & 63] as char);
        }
    }
    out
}

fn db_msg(e: impl std::fmt::Display) -> DriveError {
    DriveError::Database {
        message: e.to_string(),
    }
}

/// Pemetaan error DB → kontrak: `NotFound`/`Conflict` dipertahankan sebagai
/// kode kontrak; sisanya `Database` (pesan teknis).
fn db_err(e: drive_db::DbError) -> DriveError {
    match e {
        drive_db::DbError::NotFound(what) => DriveError::NotFound {
            kind: "db".to_string(),
            id: what.to_string(),
        },
        drive_db::DbError::Conflict(reason) => DriveError::Conflict { reason },
        other => db_msg(other),
    }
}

/// Petakan baris DB channel → DTO kontrak (§3 + referensi TG M7c).
fn channel_info_from_row(r: drive_db::ChannelRow) -> ChannelInfo {
    ChannelInfo {
        channel_id: r.id,
        title: r.title,
        is_primary: r.is_primary,
        capacity_bytes: r.capacity_bytes,
        used_bytes: r.used_bytes,
        part_limit: r.part_limit,
        rollover_enabled: r.rollover_enabled,
        rollover_threshold_pct: r.rollover_threshold_pct,
        tg_channel_id: r.tg_channel_id,
        tg_access_hash: r.tg_access_hash,
    }
}

impl DriveEngine {
    // ---------- Logs (§17.4, kontrak §12) ----------

    /// Ambil log tersensor (ring).
    pub fn get_redacted_logs(&self) -> Result<Vec<LogLine>, DriveError> {
        self.ensure_running()?;
        let guard = self.logger.lock().unwrap_or_else(|p| p.into_inner());
        Ok(guard
            .entries()
            .into_iter()
            .map(|e| LogLine {
                at_ms: e.at_ms as i64,
                level: format!("{:?}", e.level).to_lowercase(),
                message: e.message,
            })
            .collect())
    }

    /// Catat baris log INTERNAL engine (langsung disensor).
    pub fn log_internal(&self, level: &str, message: &str) {
        let lvl = match level {
            "debug" => LogLevel::Debug,
            "warn" => LogLevel::Warn,
            "error" => LogLevel::Error,
            _ => LogLevel::Info,
        };
        let guard = self.logger.lock().unwrap_or_else(|p| p.into_inner());
        guard.log(lvl, message, now_ms() as u64);
    }

    // ---------- Settings (kontrak §11) ----------

    /// Baca pengaturan (defaults bila belum ada).
    pub fn get_settings(&self) -> Result<EngineSettings, DriveError> {
        let (rate, quota, auto, locale, level) = self.with_db(|db| {
            let rate = db
                .get_setting("rate_preset")
                .map_err(db_msg)?
                .unwrap_or_else(|| "balanced".to_string());
            let quota = db
                .get_setting("cache_quota_bytes")
                .map_err(db_msg)?
                .and_then(|v| v.parse().ok())
                .unwrap_or(256 * 1024 * 1024);
            let auto = db
                .get_setting("auto_sync")
                .map_err(db_msg)?
                .map(|v| v == "1")
                .unwrap_or(true);
            let locale = db
                .get_setting("locale")
                .map_err(db_msg)?
                .unwrap_or_else(|| "id".to_string());
            let level = db
                .get_setting("log_level")
                .map_err(db_msg)?
                .unwrap_or_else(|| "info".to_string());
            Ok((rate, quota, auto, locale, level))
        })?;
        Ok(EngineSettings {
            rate_preset: rate,
            cache_quota_bytes: quota,
            auto_sync: auto,
            locale,
            log_level: level,
        })
    }

    /// Tulis satu setelan (validasi kunci dikenal).
    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), DriveError> {
        const KNOWN: &[&str] = &[
            "rate_preset",
            "cache_quota_bytes",
            "auto_sync",
            "locale",
            "log_level",
            // Override endpoint DC (Test DC/mock loopback) — bukan rahasia.
            "dc_addr",
            // Keyring RSA publik kustom (Test DC/mock) — bukan rahasia.
            "mtproto_keyring_json",
            // Base URL Bot API (server bot lokal/mock) — bukan rahasia.
            "bot_api_base_url",
        ];
        if !KNOWN.contains(&key) {
            return Err(DriveError::InvalidArgument {
                field: "key".to_string(),
                reason: format!("setelan tak dikenal: {key}"),
            });
        }
        if key == "mtproto_keyring_json" && mtproto_core::rsa::Keyring::from_json(value).is_err() {
            return Err(DriveError::InvalidArgument {
                field: "value".to_string(),
                reason: "mtproto_keyring_json bukan Keyring JSON valid".to_string(),
            });
        }
        if key == "bot_api_base_url"
            && !(value.starts_with("http://") || value.starts_with("https://"))
        {
            return Err(DriveError::InvalidArgument {
                field: "value".to_string(),
                reason: "bot_api_base_url harus http:// atau https://".to_string(),
            });
        }
        if key == "dc_addr" && value.parse::<std::net::SocketAddr>().is_err() {
            return Err(DriveError::InvalidArgument {
                field: "value".to_string(),
                reason: "dc_addr harus host:port valid".to_string(),
            });
        }
        if key == "rate_preset" && !["gentle", "balanced", "fast"].contains(&value) {
            return Err(DriveError::InvalidArgument {
                field: "value".to_string(),
                reason: "rate_preset harus gentle|balanced|fast".to_string(),
            });
        }
        self.with_db(|db| db.set_setting(key, value).map_err(db_msg))?;
        self.log_internal("info", &format!("setting {key} diubah"));
        Ok(())
    }

    // ---------- Akun (kontrak §2) ----------

    /// Daftar akun dari folder `data_dir/accounts/*`.
    pub fn list_accounts(&self) -> Result<Vec<AccountInfo>, DriveError> {
        self.ensure_running()?;
        let base = self.config.data_dir.join("accounts");
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&base) {
            for e in rd.flatten() {
                if !e.path().is_dir() {
                    continue;
                }
                let account_id = e.file_name().to_string_lossy().to_string();
                let active = self
                    .account_id
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .as_deref()
                    == Some(account_id.as_str());
                out.push(AccountInfo {
                    phone_masked: "****".to_string(),
                    user_id: 0,
                    is_primary: active,
                    dc_id: 2,
                    account_id,
                });
            }
        }
        out.sort_by(|a, b| a.account_id.cmp(&b.account_id));
        Ok(out)
    }

    /// Ganti akun aktif (tutup DB lama, buka baru — kunci diambil ulang dari
    /// file master Internal).
    pub fn switch_account(&self, account_id: String) -> Result<AccountInfo, DriveError> {
        self.ensure_running()?;
        drive_db::db::validate_account_id(&account_id).map_err(|e| {
            DriveError::InvalidArgument {
                field: "account_id".to_string(),
                reason: e.to_string(),
            }
        })?;
        let key = crate::engine::load_or_create_master_key(&self.config.data_dir)?;
        let new_db =
            drive_db::Db::open_account(&self.config.data_dir, &account_id, &key).map_err(db_msg)?;
        let old = self
            .db
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .replace(new_db);
        drop(old); // checkpoint lama saat drop
        *self.account_id.lock().unwrap_or_else(|p| p.into_inner()) = Some(account_id.clone());
        Ok(AccountInfo {
            account_id,
            phone_masked: "****".to_string(),
            user_id: 0,
            is_primary: true,
            dc_id: 2,
        })
    }

    // ---------- Vault / enkripsi (kontrak §3) ----------

    /// Status enkripsi vault.
    pub fn get_encryption_status(&self) -> Result<EncryptionStatus, DriveError> {
        self.ensure_running()?;
        let locked = self
            .keyring
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_none();
        let backup_exists = self.config.data_dir.join("backup.tdkb").exists();
        Ok(EncryptionStatus {
            enabled: true,
            locked,
            backup_exists,
            kdf: "TdkbPbkdf2Sha256600k".to_string(),
        })
    }

    /// Buka vault dengan passphrase (PBKDF2-SHA256600k via drive-crypto);
    /// pertama kali → buat keyring + simpan blob TDKB (`vault.tdkb`).
    pub fn unlock_vault(&self, passphrase: &str) -> Result<(), DriveError> {
        self.ensure_running()?;
        if passphrase.len() < 8 {
            return Err(DriveError::InvalidArgument {
                field: "passphrase".to_string(),
                reason: "minimal 8 karakter".to_string(),
            });
        }
        let path = self.config.data_dir.join("vault.tdkb");
        let mut keyring = drive_crypto::DriveKeyring::new_locked();
        if path.exists() {
            let bytes = std::fs::read(&path).map_err(|e| DriveError::Io {
                operation: "baca vault".to_string(),
                message: e.to_string(),
            })?;
            let blob = drive_crypto::TdkbBlob::from_bytes(bytes);
            keyring.unlock(&blob, passphrase.as_bytes()).map_err(|_| {
                DriveError::KeyUnavailable {
                    alias: "vault".to_string(),
                }
            })?;
        } else {
            keyring.create().map_err(|e| DriveError::KeyUnavailable {
                alias: format!("buat vault: {e}"),
            })?;
            let mut salt = [0u8; 16];
            getrandom::fill(&mut salt).map_err(|e| DriveError::Io {
                operation: "salt vault".to_string(),
                message: e.to_string(),
            })?;
            let blob = keyring
                .backup(passphrase.as_bytes(), 600_000, "telrus-vault", salt)
                .map_err(|e| DriveError::KeyUnavailable {
                    alias: format!("backup vault: {e}"),
                })?;
            std::fs::write(&path, blob.as_bytes()).map_err(|e| DriveError::Io {
                operation: "tulis vault".to_string(),
                message: e.to_string(),
            })?;
        }
        *self.keyring.lock().unwrap_or_else(|p| p.into_inner()) = Some(keyring);
        self.log_internal("info", "vault terbuka");
        Ok(())
    }

    /// Kunci vault (memori dibersihkan keyring).
    pub fn lock_vault(&self) -> Result<(), DriveError> {
        self.ensure_running()?;
        *self.keyring.lock().unwrap_or_else(|p| p.into_inner()) = None;
        Ok(())
    }

    /// Ekspor config terenkripsi: kunci config acak → dibungkus TDKB
    /// (passphrase, PBKDF2600k) → payload dienkripsi TDE1.
    /// Format: `u32le panjang_blob ‖ blob_tdkb ‖ tde1(json)`.
    pub fn export_config_encrypted(
        &self,
        json: &str,
        passphrase: &str,
    ) -> Result<Vec<u8>, DriveError> {
        self.ensure_running()?;
        if passphrase.len() < 8 {
            return Err(DriveError::InvalidArgument {
                field: "passphrase".to_string(),
                reason: "minimal 8 karakter".to_string(),
            });
        }
        let mut cfg_key = [0u8; 32];
        let mut salt16 = [0u8; 16];
        let mut salt8 = [0u8; 8];
        getrandom::fill(&mut cfg_key).map_err(|e| DriveError::Io {
            operation: "entropy config".to_string(),
            message: e.to_string(),
        })?;
        getrandom::fill(&mut salt16).map_err(|e| DriveError::Io {
            operation: "salt config".to_string(),
            message: e.to_string(),
        })?;
        salt8.copy_from_slice(&salt16[..8]);
        let blob = drive_crypto::wrap_tdkb(
            passphrase.as_bytes(),
            &cfg_key,
            600_000,
            "telrus-config-v1",
            salt16,
        )
        .map_err(|e| DriveError::InvalidArgument {
            field: "passphrase".to_string(),
            reason: e.to_string(),
        })?;
        let tde1_key = drive_crypto::tde1::Tde1Key::from_bytes(cfg_key);
        let mut enc = Vec::new();
        {
            let mut w =
                drive_crypto::tde1::Tde1Writer::begin(&mut enc, tde1_key, salt8).map_err(|e| {
                    DriveError::Io {
                        operation: "enkripsi config".to_string(),
                        message: e.to_string(),
                    }
                })?;
            w.write_plain(json.as_bytes()).map_err(|e| DriveError::Io {
                operation: "enkripsi config".to_string(),
                message: e.to_string(),
            })?;
            w.finish().map_err(|e| DriveError::Io {
                operation: "enkripsi config".to_string(),
                message: e.to_string(),
            })?;
        }
        let mut out = Vec::with_capacity(4 + blob.as_bytes().len() + enc.len());
        out.extend_from_slice(
            &u32::try_from(blob.as_bytes().len())
                .unwrap_or(0)
                .to_le_bytes(),
        );
        out.extend_from_slice(blob.as_bytes());
        out.extend_from_slice(&enc);
        Ok(out)
    }

    /// Impor config terenkripsi — passphrase salah → `IntegrityCheckFailed`.
    pub fn import_config_encrypted(
        &self,
        data: &[u8],
        passphrase: &str,
    ) -> Result<String, DriveError> {
        self.ensure_running()?;
        if data.len() < 4 {
            return Err(DriveError::UnsupportedFormat {
                format: "config blob terlalu pendek".to_string(),
            });
        }
        let len = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
        if data.len() < 4 + len + 13 {
            return Err(DriveError::UnsupportedFormat {
                format: "config blob tidak utuh".to_string(),
            });
        }
        let blob = drive_crypto::TdkbBlob::from_bytes(data[4..4 + len].to_vec());
        let cfg_key = drive_crypto::unwrap_tdkb(passphrase.as_bytes(), &blob).map_err(|_| {
            DriveError::IntegrityCheckFailed {
                context: "passphrase salah / blob rusak".to_string(),
            }
        })?;
        let tde1_key = drive_crypto::tde1::Tde1Key::from_bytes(cfg_key);
        let mut reader = drive_crypto::tde1::Tde1Reader::open(
            std::io::Cursor::new(data[4 + len..].to_vec()),
            tde1_key,
        )
        .map_err(|_| DriveError::IntegrityCheckFailed {
            context: "payload config rusak".to_string(),
        })?;
        let mut plain = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut plain).map_err(|e| DriveError::Io {
            operation: "dekripsi config".to_string(),
            message: e.to_string(),
        })?;
        String::from_utf8(plain).map_err(|_| DriveError::UnsupportedFormat {
            format: "config bukan UTF-8".to_string(),
        })
    }

    // ---------- Cache / storage (kontrak §11) ----------

    /// Ringkasan penyimpanan.
    pub fn get_storage_breakdown(&self) -> Result<StorageBreakdown, DriveError> {
        let cache_bytes =
            self.with_db(|db| drive_db::cache::cache_total_bytes(db).map_err(db_msg))?;
        let db_bytes = std::fs::metadata(self.config.data_dir.join("accounts"))
            .map(|m| m.len())
            .unwrap_or(0);
        Ok(StorageBreakdown {
            db_bytes,
            cache_bytes: cache_bytes.max(0) as u64,
            pinned_bytes: 0,
        })
    }

    /// Bersihkan satu kategori cache (pinned selamat).
    pub fn clear_cache_category(&self, category: &str) -> Result<u64, DriveError> {
        self.with_db(|db| drive_db::cache_clear_category(db, category).map_err(db_msg))
    }

    /// Evict LRU sampai kuota (pinned selamat; `CacheQuotaUnreachable` jujur).
    pub fn evict_cache_to_quota(&self, quota_bytes: u64) -> Result<Vec<String>, DriveError> {
        self.with_db(|db| drive_db::cache_evict(db, quota_bytes as i64).map_err(db_msg))
    }

    // ---------- Folder & file (kontrak §4) ----------

    /// Daftar folder (kelompok `channel_group_id` atau `default`).
    pub fn list_folders(&self) -> Result<Vec<FolderEntry>, DriveError> {
        self.with_db(|db| {
            let group = db
                .get_setting("channel_group_id")
                .map_err(db_msg)?
                .unwrap_or_else(|| "default".to_string());
            let rows = db.list_folders_in_group(&group).map_err(db_msg)?;
            Ok(rows
                .into_iter()
                .map(|r| FolderEntry {
                    id: r.id,
                    parent_id: r.parent_id,
                    name: r.name,
                    mtime_ms: r.mtime_ms,
                })
                .collect())
        })
    }

    /// Buat folder baru (group `default` bila belum diatur).
    pub fn create_folder(
        &self,
        parent_id: Option<String>,
        name: String,
    ) -> Result<String, DriveError> {
        if name.is_empty() || name.len() > 255 || name.contains('/') || name.contains("..") {
            return Err(DriveError::InvalidArgument {
                field: "name".to_string(),
                reason: "1..255 char tanpa / atau ..".to_string(),
            });
        }
        self.with_db(|db| {
            let group = db
                .get_setting("channel_group_id")
                .map_err(db_msg)?
                .unwrap_or_else(|| "default".to_string());
            db.upsert_folder(&group, parent_id.as_deref(), &name)
                .map_err(db_msg)
        })
    }

    /// Hapus folder (tombstone — file tidak hilang, §14.3).
    pub fn delete_folder(&self, folder_id: String) -> Result<(), DriveError> {
        self.with_db(|db| db.delete_folder(&folder_id, None).map_err(db_msg))
    }

    /// Daftar file (root bila `folder_id=None`).
    pub fn list_files(&self, folder_id: Option<String>) -> Result<Vec<FileInfo>, DriveError> {
        self.with_db(|db| {
            let rows = db.list_folder(folder_id.as_deref()).map_err(db_msg)?;
            Ok(rows
                .into_iter()
                .map(|r| FileInfo {
                    id: r.id,
                    folder_id: None,
                    name: r.name,
                    size_bytes: r.size_bytes,
                    part_count: r.part_count,
                    is_trashed: r.is_trashed,
                    mtime_ms: r.mtime_ms,
                    blake3_hash: None,
                    sha256_hash: None,
                    is_encrypted: false,
                    source_origin: None,
                    parts: Vec::new(),
                })
                .collect())
        })
    }

    /// Impor entri file manual (scanner §14.6) — metadata yang tak diketahui
    /// diisi jujur (ukuran nyata bila diketahui, hash `None`).
    pub fn import_local_file(
        &self,
        folder_id: Option<String>,
        name: String,
        size_bytes: i64,
    ) -> Result<String, DriveError> {
        if name.is_empty() || name.len() > 4096 {
            return Err(DriveError::InvalidArgument {
                field: "name".to_string(),
                reason: "1..4096 karakter".to_string(),
            });
        }
        if size_bytes < 0 {
            return Err(DriveError::InvalidArgument {
                field: "size_bytes".to_string(),
                reason: "negatif".to_string(),
            });
        }
        self.with_db(|db| {
            let id = db
                .insert_file(&drive_db::NewFile {
                    name: &name,
                    folder_id: folder_id.as_deref(),
                    size_bytes,
                    original_mime: None,
                    is_encrypted: false,
                    enc_salt_hex: None,
                    blake3_hash: None,
                    sha256_hash: None,
                    source_origin: Some("imported_channel"),
                    manifest_msg_id: None,
                    mtime_ms: now_ms(),
                })
                .map_err(db_msg)?;
            Ok(id)
        })
    }

    /// Cari file via FTS5.
    pub fn search_files(&self, query: String) -> Result<Vec<FileInfo>, DriveError> {
        if query.chars().count() > 512 {
            return Err(DriveError::InvalidArgument {
                field: "query".to_string(),
                reason: "maks512 karakter".to_string(),
            });
        }
        self.with_db(|db| {
            let hits = db.search_fts(&query).map_err(db_msg)?;
            Ok(hits
                .into_iter()
                .map(|(id, name)| FileInfo {
                    id,
                    folder_id: None,
                    name,
                    size_bytes: 0,
                    part_count: 0,
                    is_trashed: false,
                    mtime_ms: 0,
                    blake3_hash: None,
                    sha256_hash: None,
                    is_encrypted: false,
                    source_origin: None,
                    parts: Vec::new(),
                })
                .collect())
        })
    }

    /// Detail file LENGKAP: metadata + daftar part + ukuran aktual (kontrak §5
    /// `get_file_detail` — issue #12).
    pub fn get_file_detail(&self, file_id: String) -> Result<FileInfo, DriveError> {
        if file_id.is_empty() {
            return Err(DriveError::InvalidArgument {
                field: "file_id".to_string(),
                reason: "wajib tidak kosong".to_string(),
            });
        }
        self.with_db(|db| {
            let row = db
                .get_file_full(&file_id)
                .map_err(db_err)?
                .ok_or(DriveError::NotFound {
                    kind: "file".to_string(),
                    id: file_id.clone(),
                })?;
            let parts = db.list_parts(&file_id).map_err(db_err)?;
            Ok(FileInfo {
                id: row.id,
                folder_id: row.folder_id,
                name: row.name,
                size_bytes: row.size_bytes,
                part_count: row.part_count,
                is_trashed: row.is_trashed,
                mtime_ms: row.mtime_ms,
                blake3_hash: row.blake3_hash,
                sha256_hash: row.sha256_hash,
                is_encrypted: row.is_encrypted,
                source_origin: row.source_origin,
                parts: parts
                    .into_iter()
                    .map(|p| PartInfo {
                        part_index: p.part_index,
                        channel_id: p.channel_id,
                        plain_offset: p.plain_offset,
                        plain_size_bytes: p.plain_size_bytes,
                    })
                    .collect(),
            })
        })
    }

    /// Pindahkan file ke folder lain (kontrak §5 `move_file` — issue #12).
    pub fn move_file(
        &self,
        file_id: String,
        new_parent: Option<String>,
    ) -> Result<FileInfo, DriveError> {
        self.with_db(|db| {
            db.move_file(&file_id, new_parent.as_deref())
                .map_err(db_err)?;
            Ok(())
        })?;
        self.get_file_detail(file_id)
    }

    /// Pindahkan folder: deteksi siklus, seluruh isi ikut (part tetap pada
    /// file yang menempel pada folder) — kontrak §5 `move_folder` (issue #12).
    pub fn move_folder(
        &self,
        folder_id: String,
        new_parent: Option<String>,
    ) -> Result<FolderEntry, DriveError> {
        if new_parent.as_deref().is_some_and(str::is_empty) {
            return Err(DriveError::InvalidArgument {
                field: "new_parent".to_string(),
                reason: "gunakan None untuk root".to_string(),
            });
        }
        self.with_db(|db| {
            db.move_folder(&folder_id, new_parent.as_deref())
                .map_err(db_err)?;
            let f = db
                .get_folder(&folder_id)
                .map_err(db_err)?
                .ok_or(DriveError::NotFound {
                    kind: "folder".to_string(),
                    id: folder_id.clone(),
                })?;
            Ok(FolderEntry {
                id: f.id,
                parent_id: f.parent_id,
                name: f.name,
                mtime_ms: f.mtime_ms,
            })
        })
    }

    // ---------- Bot (kontrak §5) ----------

    /// Daftar worker bot dari pool.
    pub fn list_bots(&self) -> Result<Vec<BotInfo>, DriveError> {
        self.ensure_running()?;
        let counts: std::collections::HashMap<String, u32> = self
            .with_db(|db| {
                let rows = db.bot_binding_counts().map_err(db_err)?;
                Ok(rows
                    .into_iter()
                    .map(|(id, n)| (id, n.max(0) as u32))
                    .collect())
            })
            .unwrap_or_default();
        let pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
        Ok(pool
            .workers()
            .iter()
            .map(|w| BotInfo {
                bot_id: w.id.clone(),
                username: w.username.clone(),
                state: w.state.as_str().to_string(),
                admin_count: counts.get(&w.id).copied().unwrap_or(0),
                rate_preset: format!("{:?}", w.preset).to_lowercase(),
                rate_interval_ms: w.bucket.rate_interval_ms,
                rate_burst: w.bucket.burst,
                cooldown_until_ms: w.cooldown_until_ms,
            })
            .collect())
    }

    /// Tambah worker bot (state Pending) + evaluasi admin cap (§12).
    pub fn bot_add(&self, bot_id: String, rate_preset: String) -> Result<(), DriveError> {
        self.ensure_running()?;
        if bot_id.is_empty() || bot_id.len() > 64 {
            return Err(DriveError::InvalidArgument {
                field: "bot_id".to_string(),
                reason: "1..64 karakter".to_string(),
            });
        }
        let preset = match rate_preset.as_str() {
            "gentle" => drive_botpool::RatePreset::Gentle,
            "balanced" => drive_botpool::RatePreset::Balanced,
            "fast" => drive_botpool::RatePreset::Fast,
            other => {
                return Err(DriveError::InvalidArgument {
                    field: "rate_preset".to_string(),
                    reason: format!("tak dikenal: {other}"),
                });
            }
        };
        let row = {
            let mut pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
            pool.add_worker(&bot_id, preset, now_ms() as u64)
                .map_err(|e| DriveError::InvalidState {
                    reason: e.to_string(),
                })?;
            let w = pool
                .worker(&bot_id)
                .expect("worker baru saja ditambahkan")
                .clone();
            drive_db::BotWorkerRow {
                id: w.id,
                status: w.state.as_str().to_string(),
                cooldown_until_ms: w.cooldown_until_ms as i64,
                rate_interval_ms: w.bucket.rate_interval_ms as i64,
                rate_burst: w.bucket.burst as i64,
                max_parallel: w.max_parallel as i64,
                total_uploads: 0,
                total_flood_waits: 0,
                token_sealed: Vec::new(),
                username: None,
            }
        };
        // Persistensi (kontrak §4): gagal DB → rollback pool, error jujur.
        if let Err(e) = self.with_db(|db| db.upsert_bot_worker(&row).map_err(db_msg)) {
            let mut pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
            let _ = pool.remove_worker(&bot_id);
            return Err(e);
        }
        Ok(())
    }

    /// Hapus worker bot dari pool + persistensi (demote DB diselaraskan M4).
    pub fn bot_remove(&self, bot_id: String) -> Result<(), DriveError> {
        self.ensure_running()?;
        {
            let mut pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
            pool.remove_worker(&bot_id)
                .map_err(|_| DriveError::NotFound {
                    kind: "bot".to_string(),
                    id: bot_id.clone(),
                })?;
        }
        // Baris hilang di DB (sudah bersih) bukan error; error DB lain
        // diteruskan jujur (baris akan termuat lagi saat restart).
        match self.with_db(|db| db.delete_bot_worker(&bot_id).map_err(db_err)) {
            Ok(()) => Ok(()),
            Err(DriveError::NotFound { .. }) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Klien Bot API dari setting `bot_api_base_url`
    /// (default `https://api.telegram.org`).
    fn bot_api_client(&self) -> Result<crate::bot_api::BotApiClient, DriveError> {
        let base = self
            .with_db(|db| db.get_setting("bot_api_base_url").map_err(db_msg))?
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "https://api.telegram.org".to_string());
        crate::bot_api::BotApiClient::new(&base).map_err(|e| DriveError::Network {
            message: e.to_string(),
        })
    }

    fn bot_token_seal_key(&self) -> Result<[u8; 32], DriveError> {
        self.token_seal_key
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .ok_or(DriveError::KeyUnavailable {
                alias: "bot_token_seal".to_string(),
            })
    }

    /// Petakan error Bot API → error kontrak.
    fn map_bot_api_error(e: crate::bot_api::BotApiError) -> DriveError {
        use crate::bot_api::BotApiError as BE;
        match e {
            BE::Api { code, description } => DriveError::Rpc {
                code,
                message: description,
            },
            BE::Network(m) | BE::Decode(m) => DriveError::Network { message: m },
            BE::InvalidBaseUrl(m) => DriveError::InvalidArgument {
                field: "bot_api_base_url".to_string(),
                reason: m,
            },
        }
    }

    /// Pancarkan `BotPoolChanged` dengan hitungan pool saat ini.
    fn emit_bot_pool_changed(&self, channel_id: &str) {
        let (healthy, total) = {
            let pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
            let healthy = pool
                .workers()
                .iter()
                .filter(|w| w.state.as_str() == "active")
                .count() as u32;
            (healthy, pool.workers().len() as u32)
        };
        self.emit(EngineEvent::BotPoolChanged {
            channel_id: channel_id.to_string(),
            healthy,
            total,
        });
    }

    /// Snapshot `BotInfo` satu worker dari pool (+ hitungan ikatannya).
    fn bot_info_for(&self, bot_id: &str) -> Option<BotInfo> {
        let w = {
            let pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
            pool.worker(bot_id)?.clone()
        };
        let admin_count = self
            .with_db(|db| db.count_bot_channel_bindings(bot_id).map_err(db_err))
            .unwrap_or(0)
            .max(0) as u32;
        Some(BotInfo {
            bot_id: w.id.clone(),
            username: w.username.clone(),
            state: w.state.as_str().to_string(),
            admin_count,
            rate_preset: format!("{:?}", w.preset).to_lowercase(),
            rate_interval_ms: w.bucket.rate_interval_ms,
            rate_burst: w.bucket.burst,
            cooldown_until_ms: w.cooldown_until_ms,
        })
    }

    /// Baris DB satu worker dari snapshot pool (token kosong — seal lama
    /// dipertahankan oleh `upsert`).
    fn bot_worker_row(&self, bot_id: &str) -> Option<drive_db::BotWorkerRow> {
        let pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
        let w = pool.worker(bot_id)?;
        Some(drive_db::BotWorkerRow {
            id: w.id.clone(),
            status: w.state.as_str().to_string(),
            cooldown_until_ms: w.cooldown_until_ms as i64,
            rate_interval_ms: w.bucket.rate_interval_ms as i64,
            rate_burst: w.bucket.burst as i64,
            max_parallel: w.max_parallel as i64,
            total_uploads: 0,
            total_flood_waits: 0,
            token_sealed: Vec::new(),
            username: w.username.clone(),
        })
    }

    fn set_bot_state_best_effort(&self, bot_id: &str, state: drive_botpool::WorkerState) {
        let mut pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
        let _ = pool.set_state(bot_id, state, now_ms() as u64);
    }

    /// Tambah bot ke channel (kontrak §4, M7e): token divalidasi `getMe`,
    /// keanggotaan admin diverifikasi `getChatMember`, token disimpan
    /// terseal (tidak pernah dikembalikan), ikatan dicatat. Bot harus
    /// sudah menjadi admin channel di Telegram (ditambahkan manual).
    pub async fn add_bot_to_channel(
        &self,
        channel_id: String,
        bot_token: String,
    ) -> Result<BotInfo, DriveError> {
        self.ensure_running()?;
        let bot_token = bot_token.trim().to_string();
        if !bot_token_format_ok(&bot_token) {
            return Err(DriveError::InvalidArgument {
                field: "bot_token".to_string(),
                reason: "format token bot tak valid (<id>:<secret>)".to_string(),
            });
        }
        let row = self.with_db(|db| db.channel_by_id(&channel_id).map_err(db_err))?;
        let tg_channel_id = row
            .tg_channel_id
            .ok_or_else(|| DriveError::InvalidArgument {
                field: "channel_id".to_string(),
                reason: "channel belum terhubung ke Telegram".to_string(),
            })?;
        let client = self.bot_api_client()?;
        let me = client
            .get_me(&bot_token)
            .await
            .map_err(Self::map_bot_api_error)?;
        let bot_id = me.id.to_string();
        let already_bound = self.with_db(|db| {
            db.channel_bot_binding_exists(&channel_id, &bot_id)
                .map_err(db_err)
        })?;
        if !already_bound {
            let used =
                self.with_db(|db| db.count_channel_bot_bindings(&channel_id).map_err(db_err))?;
            if used >= i64::from(drive_botpool::MAX_CHANNEL_ADMINS) {
                return Err(DriveError::Conflict {
                    reason: format!("kuota admin channel penuh ({used}/50)"),
                });
            }
            let chat_api_id = format!("-100{tg_channel_id}");
            let status = client
                .get_chat_member_status(&bot_token, &chat_api_id, me.id)
                .await
                .map_err(Self::map_bot_api_error)?;
            if status != "creator" && status != "administrator" {
                return Err(DriveError::Rpc {
                    code: 403,
                    message: format!(
                        "bot bukan admin channel (status: {status}) — tambahkan sebagai admin dulu"
                    ),
                });
            }
        }
        // Persist worker (token terseal + username), lalu ikatan.
        let seal_key = self.bot_token_seal_key()?;
        let sealed = crate::engine::seal_bot_token(&seal_key, &bot_token)?;
        {
            let mut pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
            if pool.worker(&bot_id).is_none() {
                let _ = pool.add_worker(
                    &bot_id,
                    drive_botpool::RatePreset::Balanced,
                    now_ms() as u64,
                );
            }
            pool.set_worker_identity(&bot_id, me.username.clone(), Some(bot_token.clone()));
            let _ = pool.set_state(&bot_id, drive_botpool::WorkerState::Active, now_ms() as u64);
        }
        let mut worker_row = self
            .bot_worker_row(&bot_id)
            .expect("worker baru saja dibuat");
        worker_row.token_sealed = sealed;
        self.with_db(|db| {
            db.upsert_bot_worker(&worker_row).map_err(db_err)?;
            db.insert_channel_bot_binding(&channel_id, &bot_id, true)
                .map_err(db_err)?;
            Ok(())
        })?;
        self.emit_bot_pool_changed(&channel_id);
        self.bot_info_for(&bot_id)
            .ok_or_else(|| DriveError::NotFound {
                kind: "bot".to_string(),
                id: bot_id,
            })
    }

    /// Verifikasi kesehatan bot via `getMe` (kontrak §4, M7e): per bot
    /// dilaporkan `BotHealth` (token hilang/API error tidak menggagalkan
    /// keseluruhan); username & state pool diperbarui.
    pub async fn check_bots_health(
        &self,
        channel_id: Option<String>,
    ) -> Result<Vec<BotHealth>, DriveError> {
        self.ensure_running()?;
        let target_ids: Vec<String> = match &channel_id {
            Some(cid) => self.with_db(|db| {
                db.channel_by_id(cid).map_err(db_err)?;
                db.list_channel_bot_bindings(cid).map_err(db_err)
            })?,
            None => {
                let pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
                pool.workers().iter().map(|w| w.id.clone()).collect()
            }
        };
        let client = self.bot_api_client()?;
        let mut out = Vec::new();
        for bot_id in target_ids {
            let (username, token) = {
                let pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
                match pool.worker(&bot_id) {
                    Some(w) => (w.username.clone(), w.token.clone()),
                    None => (None, None),
                }
            };
            let Some(token) = token else {
                out.push(BotHealth {
                    bot_id,
                    username,
                    ok: false,
                    state: "no_token".to_string(),
                    detail: "token tidak tersimpan".to_string(),
                });
                continue;
            };
            match client.get_me(&token).await {
                Ok(me) => {
                    {
                        let mut pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
                        pool.set_worker_identity(&bot_id, me.username.clone(), None);
                        let _ = pool.set_state(
                            &bot_id,
                            drive_botpool::WorkerState::Active,
                            now_ms() as u64,
                        );
                    }
                    if me.username != username {
                        if let Some(row) = self.bot_worker_row(&bot_id) {
                            let _ = self.with_db(|db| {
                                db.upsert_bot_worker(&row).map_err(db_err)?;
                                Ok(())
                            });
                        }
                    }
                    out.push(BotHealth {
                        bot_id,
                        username: me.username,
                        ok: true,
                        state: "active".to_string(),
                        detail: String::new(),
                    });
                }
                Err(crate::bot_api::BotApiError::Api {
                    code: 401,
                    description,
                }) => {
                    self.set_bot_state_best_effort(&bot_id, drive_botpool::WorkerState::Revoked);
                    out.push(BotHealth {
                        bot_id,
                        username,
                        ok: false,
                        state: "revoked".to_string(),
                        detail: description,
                    });
                }
                Err(crate::bot_api::BotApiError::Api {
                    code: 403,
                    description,
                }) => {
                    self.set_bot_state_best_effort(&bot_id, drive_botpool::WorkerState::Banned);
                    out.push(BotHealth {
                        bot_id,
                        username,
                        ok: false,
                        state: "banned".to_string(),
                        detail: description,
                    });
                }
                Err(e) => {
                    out.push(BotHealth {
                        bot_id,
                        username,
                        ok: false,
                        state: "unreachable".to_string(),
                        detail: e.to_string(),
                    });
                }
            }
        }
        self.emit_bot_pool_changed(channel_id.as_deref().unwrap_or_default());
        Ok(out)
    }

    /// Cabut bot dari channel (kontrak §4, M7e): demote via Bot API
    /// (best-effort) lalu hapus ikatan; worker tetap di pool.
    pub async fn remove_bot_from_channel(
        &self,
        channel_id: String,
        bot_id: i64,
    ) -> Result<(), DriveError> {
        self.ensure_running()?;
        let bot_id_s = bot_id.to_string();
        let row = self.with_db(|db| db.channel_by_id(&channel_id).map_err(db_err))?;
        let bound = self.with_db(|db| {
            db.channel_bot_binding_exists(&channel_id, &bot_id_s)
                .map_err(db_err)
        })?;
        if !bound {
            return Err(DriveError::NotFound {
                kind: "bot".to_string(),
                id: bot_id_s,
            });
        }
        let token = {
            let pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
            pool.worker(&bot_id_s).and_then(|w| w.token.clone())
        };
        if let (Some(token), Some(tg_id)) = (token, row.tg_channel_id)
            && let Ok(client) = self.bot_api_client()
        {
            let _ = client
                .demote_chat_admin(&token, &format!("-100{tg_id}"), bot_id)
                .await;
        }
        self.with_db(|db| {
            db.delete_channel_bot_binding(&channel_id, &bot_id_s)
                .map_err(db_err)
        })?;
        self.emit_bot_pool_changed(&channel_id);
        Ok(())
    }

    /// Ubah rate-limit worker (kontrak §4, issue #9) — nilai terbaca
    /// kembali lewat `list_bots`. Rentang: interval 10..=10_000 ms,
    /// burst 1..=1000.
    pub fn update_bot_rate_limit(
        &self,
        bot_id: String,
        interval_ms: u64,
        burst: u32,
    ) -> Result<(), DriveError> {
        self.ensure_running()?;
        if !(10..=10_000).contains(&interval_ms) {
            return Err(DriveError::InvalidArgument {
                field: "interval_ms".to_string(),
                reason: "10..=10000 ms".to_string(),
            });
        }
        if !(1..=1000).contains(&burst) {
            return Err(DriveError::InvalidArgument {
                field: "burst".to_string(),
                reason: "1..=1000".to_string(),
            });
        }
        {
            let pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
            if pool.worker(&bot_id).is_none() {
                return Err(DriveError::NotFound {
                    kind: "bot".to_string(),
                    id: bot_id,
                });
            }
        }
        self.with_db(|db| {
            db.update_bot_worker_rate_limit(&bot_id, interval_ms as i64, burst as i64)
                .map_err(db_err)
        })?;
        let mut pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
        pool.update_rate_limit(&bot_id, interval_ms, burst)
            .map_err(|_| DriveError::NotFound {
                kind: "bot".to_string(),
                id: bot_id,
            })
    }

    /// Kuota admin channel dari ikatan bot tersimpan (kontrak §4).
    /// Channel tak dikenal → `NotFound`. Peringatan menyala pada 49/50
    /// dan penuh 50/50.
    pub fn get_channel_admin_quota(&self, channel_id: String) -> Result<AdminQuota, DriveError> {
        self.ensure_running()?;
        const LIMIT: u32 = drive_botpool::MAX_CHANNEL_ADMINS;
        let used_raw = self.with_db(|db| {
            db.channel_by_id(&channel_id).map_err(db_err)?;
            db.count_channel_bot_bindings(&channel_id).map_err(db_msg)
        })?;
        let used = used_raw.clamp(0, i64::from(u32::MAX)) as u32;
        let warnings = if used >= LIMIT {
            vec![format!("batas {LIMIT} admin tercapai untuk channel ini")]
        } else if used + 1 >= LIMIT {
            vec![format!("satu slot admin tersisa ({used}/{LIMIT})")]
        } else {
            Vec::new()
        };
        Ok(AdminQuota {
            used,
            limit: LIMIT,
            warnings,
        })
    }

    // ---------- Channel (kontrak §3) ----------

    /// Daftar channel penyimpan — baca-kembali penuh (issue #9).
    pub fn list_channels(&self) -> Result<Vec<ChannelInfo>, DriveError> {
        self.with_db(|db| {
            let rows = db.list_channels().map_err(db_err)?;
            Ok(rows.into_iter().map(channel_info_from_row).collect())
        })
    }

    /// Buat channel penyimpan lokal (kontrak §3). Untuk pembuatan nyata
    /// di server Telegram, pakai `create_channel_on_telegram` (M7c).
    /// Judul 1..=128 karakter setelah trim.
    pub fn create_storage_channel(
        &self,
        title: String,
        about: String,
    ) -> Result<ChannelInfo, DriveError> {
        self.ensure_running()?;
        let title = title.trim().to_string();
        if !(1..=128).contains(&title.chars().count()) {
            return Err(DriveError::InvalidArgument {
                field: "title".to_string(),
                reason: "1..=128 karakter".to_string(),
            });
        }
        if about.chars().count() > 512 {
            return Err(DriveError::InvalidArgument {
                field: "about".to_string(),
                reason: "maks 512 karakter".to_string(),
            });
        }
        self.with_db(|db| {
            let r = db.insert_channel(&title, &about).map_err(db_err)?;
            Ok(channel_info_from_row(r))
        })
    }

    /// Tetapkan channel primer — tepat satu primer aktif (kontrak §3).
    pub fn set_primary_channel(&self, channel_id: String) -> Result<(), DriveError> {
        self.with_db(|db| db.set_primary_channel(&channel_id).map_err(db_err))
    }

    /// Ubah rollover channel (kontrak §3, issue #9) — ambang 50..=95 persen.
    pub fn update_channel_rollover(
        &self,
        channel_id: String,
        enabled: bool,
        threshold_pct: u32,
    ) -> Result<(), DriveError> {
        self.ensure_running()?;
        if !(50..=95).contains(&threshold_pct) {
            return Err(DriveError::InvalidArgument {
                field: "threshold_pct".to_string(),
                reason: "50..=95 persen".to_string(),
            });
        }
        self.with_db(|db| {
            db.update_channel_rollover(&channel_id, enabled, threshold_pct)
                .map_err(db_err)
        })
    }

    /// Buat channel Telegram nyata via `channels.createChannel` (M7c):
    /// baris lokal dibuat setelah respons ter-parse, referensi TG
    /// disimpan, dan channel menjadi aktif. Respons tak dikenali →
    /// error `Network` tanpa membuat baris (aman diulang).
    pub async fn create_channel_on_telegram(
        &self,
        title: String,
        about: String,
    ) -> Result<ChannelInfo, DriveError> {
        self.ensure_running()?;
        let title = title.trim().to_string();
        if !(1..=128).contains(&title.chars().count()) {
            return Err(DriveError::InvalidArgument {
                field: "title".to_string(),
                reason: "1..=128 karakter".to_string(),
            });
        }
        if about.chars().count() > 512 {
            return Err(DriveError::InvalidArgument {
                field: "about".to_string(),
                reason: "maks 512 karakter".to_string(),
            });
        }
        let driver = self.ensure_transport().await?;
        let body = mtproto_client::rpc::channels_create_channel_body(&title, &about)
            .map_err(Self::map_client_error)?;
        let resp = driver.call(body).await.map_err(Self::map_client_error)?;
        let (tg_id, access) =
            mtproto_client::rpc::parse_updates_channel_ref(&resp).ok_or(DriveError::Network {
                message: "respons createChannel tak dikenali".to_string(),
            })?;
        let info = self.with_db(|db| {
            let row = db.insert_channel(&title, &about).map_err(db_err)?;
            db.update_channel_tg_ref(&row.id, tg_id, access)
                .map_err(db_err)?;
            db.channel_by_id(&row.id)
                .map_err(db_err)
                .map(channel_info_from_row)
        })?;
        {
            let mut msg = self.messaging.lock().unwrap_or_else(|p| p.into_inner());
            msg.channel_id = Some(info.channel_id.clone());
            msg.next_msg_id = 1;
        }
        self.emit(EngineEvent::ChannelChanged {
            channel_id: info.channel_id.clone(),
        });
        Ok(info)
    }

    /// Tetapkan channel Telegram aktif untuk kirim teks & sinkronisasi.
    /// Counter pesan di-prime dari riwayat (best-effort: gagal → mulai 1).
    pub async fn set_active_channel(&self, channel_id: String) -> Result<ChannelInfo, DriveError> {
        self.ensure_running()?;
        let row = self.with_db(|db| db.channel_by_id(&channel_id).map_err(db_err))?;
        let info = channel_info_from_row(row.clone());
        let mut next = 1;
        if let (Some(tg_id), Some(access)) = (row.tg_channel_id, row.tg_access_hash)
            && let Ok(driver) = self.ensure_transport().await
            && let Ok(peer) = mtproto_client::rpc::input_peer_channel_body(tg_id, access)
            && let Ok(body) = mtproto_client::rpc::messages_get_history_body(&peer, 1)
            && let Ok(resp) = driver.call(body).await.map_err(Self::map_client_error)
            && let Ok(parsed) = mtproto_client::rpc::parse_history_messages(&resp)
            && let Some(m) = parsed.messages.iter().max_by_key(|m| m.id)
        {
            next = i64::from(m.id) + 1;
        }
        {
            let mut msg = self.messaging.lock().unwrap_or_else(|p| p.into_inner());
            msg.channel_id = Some(channel_id);
            msg.next_msg_id = next;
        }
        Ok(info)
    }

    /// Referensi Telegram channel aktif: (id lokal, tg id, access hash).
    fn active_channel_ref(&self) -> Result<(String, i64, i64), DriveError> {
        let local_id = {
            let msg = self.messaging.lock().unwrap_or_else(|p| p.into_inner());
            msg.channel_id.clone()
        };
        let Some(local_id) = local_id else {
            return Err(DriveError::InvalidArgument {
                field: "channel".to_string(),
                reason: "belum ada channel aktif — panggil create/set_active_channel".to_string(),
            });
        };
        let row = self.with_db(|db| db.channel_by_id(&local_id).map_err(db_err))?;
        match (row.tg_channel_id, row.tg_access_hash) {
            (Some(tg), Some(access)) => Ok((local_id, tg, access)),
            _ => Err(DriveError::InvalidArgument {
                field: "channel".to_string(),
                reason: "channel aktif belum terhubung ke Telegram (access hash kosong)"
                    .to_string(),
            }),
        }
    }

    /// Kirim satu pesan teks ke channel aktif; mengembalikan id pesan
    /// server. Dipakai sinkronisasi manifest & pengujian round-trip.
    pub async fn send_channel_text(&self, text: String) -> Result<i64, DriveError> {
        self.ensure_running()?;
        let (_local_id, tg_id, access) = self.active_channel_ref()?;
        let driver = self.ensure_transport().await?;
        let peer = mtproto_client::rpc::input_peer_channel_body(tg_id, access)
            .map_err(Self::map_client_error)?;
        let mut rnd = [0u8; 8];
        rnd.copy_from_slice(
            &mtproto_client::transport::csprng_bytes(8).map_err(Self::map_client_error)?,
        );
        let random_id = i64::from_le_bytes(rnd);
        let body = mtproto_client::rpc::messages_send_message_body(&peer, &text, random_id)
            .map_err(Self::map_client_error)?;
        let resp = driver.call(body).await.map_err(Self::map_client_error)?;
        let id = mtproto_client::rpc::parse_updates_sent_message_id(&resp).ok_or_else(|| {
            DriveError::Network {
                message: "respons sendMessage tak dikenali (pesan mungkin sudah terkirim — jalankan sinkronisasi untuk rekonsiliasi)".to_string(),
            }
        })?;
        {
            let mut msg = self.messaging.lock().unwrap_or_else(|p| p.into_inner());
            msg.next_msg_id = msg.next_msg_id.max(i64::from(id) + 1);
        }
        Ok(i64::from(id))
    }

    /// Sinkronkan channel aktif (M7c): scan riwayat terbaru, impor caption
    /// manifest yang belum dikenal (idempoten via `manifest_msg_id`),
    /// dedupe LWW per `fid`. Part fisik tidak ikut terimpor — hanya
    /// metadata manifest; unggahan part adalah jalur transfer terpisah.
    pub async fn sync_channel_now(&self) -> Result<ChannelSyncReport, DriveError> {
        self.ensure_running()?;
        let (local_id, tg_id, access) = self.active_channel_ref()?;
        self.emit(EngineEvent::SyncStarted {
            channel_id: local_id.clone(),
        });
        let result = self.sync_channel_inner(&local_id, tg_id, access).await;
        match &result {
            Ok(report) => {
                self.emit(EngineEvent::SyncProgress {
                    channel_id: local_id.clone(),
                    scanned: u64::from(report.messages_seen),
                    imported: u64::from(report.imported),
                });
                self.emit(EngineEvent::SyncCompleted {
                    channel_id: local_id.clone(),
                    imported: u64::from(report.imported),
                    removed: 0,
                });
            }
            Err(e) => {
                self.emit(EngineEvent::SyncFailed {
                    channel_id: local_id.clone(),
                    code: e.code(),
                    message: format!("{e}"),
                });
            }
        }
        result
    }

    async fn sync_channel_inner(
        &self,
        local_id: &str,
        tg_id: i64,
        access: i64,
    ) -> Result<ChannelSyncReport, DriveError> {
        let driver = self.ensure_transport().await?;
        let peer = mtproto_client::rpc::input_peer_channel_body(tg_id, access)
            .map_err(Self::map_client_error)?;
        let body = mtproto_client::rpc::messages_get_history_body(&peer, 100)
            .map_err(Self::map_client_error)?;
        let resp = driver.call(body).await.map_err(Self::map_client_error)?;
        let parsed =
            mtproto_client::rpc::parse_history_messages(&resp).map_err(Self::map_client_error)?;
        let messages_seen = parsed.messages.len() as u32;
        if let Some(pts) = parsed.pts {
            self.with_db(|db| {
                db.update_channel_last_pts(local_id, i64::from(pts))
                    .map_err(db_err)?;
                Ok(())
            })?;
        }
        let (_found, imported, skipped) = self.import_manifests_from_history(&parsed, false)?;
        Ok(ChannelSyncReport {
            imported,
            skipped,
            messages_seen,
        })
    }

    /// Impor caption manifest valid dari riwayat ter-parse (dedupe LWW per
    /// `fid`, idempoten via `manifest_msg_id`). Mengembalikan
    /// `(found, imported, skipped)`; `dry_run` tidak menulis apa pun
    /// (kandidat impor dihitung sebagai `skipped`).
    fn import_manifests_from_history(
        &self,
        parsed: &mtproto_client::rpc::ParsedHistory,
        dry_run: bool,
    ) -> Result<(u32, u32, u32), DriveError> {
        // Dedupe LWW: per `fid` hanya entri dengan `ts` terbesar berlaku.
        let mut by_fid: std::collections::HashMap<String, (i32, drive_sync::ManifestEntry)> =
            std::collections::HashMap::new();
        let mut skipped = 0u32;
        for m in &parsed.messages {
            match drive_sync::ManifestEntry::from_caption(&m.text) {
                Ok(entry) => {
                    let replace = match by_fid.get(&entry.fid) {
                        Some((_, cur)) => entry.ts > cur.ts,
                        None => true,
                    };
                    if replace {
                        by_fid.insert(entry.fid.clone(), (m.id, entry));
                    } else {
                        skipped += 1;
                    }
                }
                Err(_) => skipped += 1,
            }
        }
        let found = by_fid.len() as u32;
        let entries: Vec<(i32, drive_sync::ManifestEntry)> = by_fid.into_values().collect();
        let (imported, present) = self.with_db(|db| {
            let mut n = 0u32;
            let mut present = 0u32;
            for (msg_id, e) in &entries {
                if db
                    .file_id_by_manifest_msg(i64::from(*msg_id))
                    .map_err(db_err)?
                    .is_some()
                {
                    present += 1;
                } else if !dry_run {
                    db.insert_file(&drive_db::NewFile {
                        name: &e.n,
                        folder_id: if e.p.is_empty() { None } else { Some(&e.p) },
                        size_bytes: e.s,
                        original_mime: None,
                        is_encrypted: false,
                        enc_salt_hex: None,
                        blake3_hash: if e.b3.is_empty() { None } else { Some(&e.b3) },
                        sha256_hash: None,
                        source_origin: Some("telegram_sync"),
                        manifest_msg_id: Some(i64::from(*msg_id)),
                        mtime_ms: e.m,
                    })
                    .map_err(db_err)?;
                    n += 1;
                }
            }
            Ok((n, present))
        })?;
        skipped += present;
        if dry_run {
            skipped += found - present;
        }
        Ok((found, imported, skipped))
    }

    /// Scan & impor satu channel tertentu (kontrak §3): seperti
    /// `sync_channel_now` tetapi eksplisit per channel; `dry_run` tanpa
    /// tulis DB. Event `SyncProgress`/`SyncCompleted`.
    pub async fn scan_and_import_channel(
        &self,
        channel_id: String,
        dry_run: bool,
    ) -> Result<ScanReport, DriveError> {
        self.ensure_running()?;
        let row = self.with_db(|db| db.channel_by_id(&channel_id).map_err(db_err))?;
        let (tg_id, access) = match (row.tg_channel_id, row.tg_access_hash) {
            (Some(t), Some(a)) => (t, a),
            _ => {
                return Err(DriveError::InvalidArgument {
                    field: "channel_id".to_string(),
                    reason: "channel belum terhubung ke Telegram (access hash kosong)".to_string(),
                });
            }
        };
        let driver = self.ensure_transport().await?;
        let peer = mtproto_client::rpc::input_peer_channel_body(tg_id, access)
            .map_err(Self::map_client_error)?;
        let body = mtproto_client::rpc::messages_get_history_body(&peer, 100)
            .map_err(Self::map_client_error)?;
        let resp = driver.call(body).await.map_err(Self::map_client_error)?;
        let parsed =
            mtproto_client::rpc::parse_history_messages(&resp).map_err(Self::map_client_error)?;
        if !dry_run && let Some(pts) = parsed.pts {
            self.with_db(|db| {
                db.update_channel_last_pts(&channel_id, i64::from(pts))
                    .map_err(db_err)?;
                Ok(())
            })?;
        }
        let (found, imported, skipped) = self.import_manifests_from_history(&parsed, dry_run)?;
        let report = ScanReport {
            channel_id: channel_id.clone(),
            messages_scanned: parsed.messages.len() as u32,
            manifests_found: found,
            imported,
            skipped,
        };
        self.emit(EngineEvent::SyncProgress {
            channel_id: channel_id.clone(),
            scanned: u64::from(report.messages_scanned),
            imported: u64::from(report.imported),
        });
        self.emit(EngineEvent::SyncCompleted {
            channel_id,
            imported: u64::from(report.imported),
            removed: 0,
        });
        Ok(report)
    }

    // ---------- Transfer / unduh / sync / backup (query §6–§8, §10) ----------

    /// Daftar transfer.
    pub fn list_transfers(&self) -> Result<Vec<TransferInfo>, DriveError> {
        self.with_db(|db| {
            let rows = db.list_transfer_jobs().map_err(db_msg)?;
            Ok(rows
                .into_iter()
                .map(|r| TransferInfo {
                    transfer_id: r.id,
                    kind: r.kind,
                    state: r.state,
                    transferred_bytes: r.done_bytes.max(0) as u64,
                    total_bytes: r.total_bytes.max(0) as u64,
                    file_id: r.file_id,
                    last_error: r.last_error,
                })
                .collect())
        })
    }

    /// Daftar tugas unduh.
    pub fn list_download_tasks(&self) -> Result<Vec<DownloadTaskInfo>, DriveError> {
        self.with_db(|db| {
            let rows = db.list_download_tasks().map_err(db_msg)?;
            Ok(rows
                .into_iter()
                .map(|r| DownloadTaskInfo {
                    task_id: r.id,
                    source: r.source_kind,
                    url: r.url,
                    state: r.state,
                    total_bytes: r.total_bytes,
                    sha256: r.checksum_sha256,
                })
                .collect())
        })
    }

    /// Status sinkron satu checkpoint.
    pub fn get_sync_status(&self, key: String) -> Result<SyncStatus, DriveError> {
        let value =
            self.with_db(|db| Ok(db.get_sync_state(&key).map_err(db_msg)?.unwrap_or_default()))?;
        Ok(SyncStatus {
            key,
            value,
            updated_ms: now_ms(),
        })
    }

    /// Daftar aturan backup.
    pub fn list_backup_rules(&self) -> Result<Vec<BackupRule>, DriveError> {
        self.with_db(|db| {
            let rows = db.list_backup_rules().map_err(db_msg)?;
            Ok(rows
                .into_iter()
                .map(|r| BackupRule {
                    id: r.id,
                    name: r.name,
                    source_path: r.source_path,
                    schedule: r.schedule,
                    is_enabled: r.is_enabled,
                })
                .collect())
        })
    }

    // ---------- Preview (kontrak §9) ----------

    /// Ekstrak teks preview dengan guard §17.1 (tanpa eksekusi konten).
    pub fn preview_document(&self, kind: &str, bytes: Vec<u8>) -> Result<String, DriveError> {
        use drive_preview::{DocKind, ExtractLimits, extract_preview};
        let k = match kind {
            "docx" => DocKind::Docx,
            "xlsx" => DocKind::Xlsx,
            "pptx" => DocKind::Pptx,
            "odf" => DocKind::Odf,
            "epub" => DocKind::Epub,
            "md" => DocKind::Markdown,
            other => {
                return Err(DriveError::InvalidArgument {
                    field: "kind".to_string(),
                    reason: format!("tak dikenal: {other}"),
                });
            }
        };
        let out = extract_preview(&bytes, k, ExtractLimits::default()).map_err(|e| {
            DriveError::IntegrityCheckFailed {
                context: e.to_string(),
            }
        })?;
        Ok(out.text)
    }

    // ---------- Stream (kontrak §9) ----------

    /// Terbitkan URL stream loopback untuk object (token TTL15 mnt; token
    /// TIDAK PERNAH masuk log — hanya suffix4 di output).
    pub fn open_stream_url(&self, object_id: String) -> Result<StreamUrl, DriveError> {
        self.ensure_running()?;
        if object_id.is_empty() || object_id.len() > 128 {
            return Err(DriveError::InvalidArgument {
                field: "object_id".to_string(),
                reason: "1..128 karakter".to_string(),
            });
        }
        let mut guard = self.stream.lock().unwrap_or_else(|p| p.into_inner());
        let server = match guard.as_ref() {
            Some(s) => s,
            None => {
                let s = drive_stream::StreamServer::bind().map_err(|e| DriveError::Io {
                    operation: "bind stream".to_string(),
                    message: e.to_string(),
                })?;
                guard.insert(s)
            }
        };
        let token = server
            .issue_token_with_ttl(&object_id, STREAM_TOKEN_TTL)
            .map_err(|e| DriveError::Io {
                operation: "terbit token".to_string(),
                message: e.to_string(),
            })?;
        let suffix4 = token[token.len() - 4..].to_string();
        let addr = server.local_addr();
        Ok(StreamUrl {
            url: format!("http://{addr}/{token}/{object_id}"),
            expires_at: now_ms() + STREAM_TOKEN_TTL.as_millis() as i64,
            token_suffix4: suffix4,
        })
    }

    // ---------- Auth (kontrak §2) — transport MTProto nyata (M7) ----------

    /// Pemetaan error transport/RPC client → kode kontrak.
    /// String RPC server diteruskan hanya sebagai pesan diagnostik
    /// (tidak berisi rahasia milik aplikasi).
    fn map_client_error(e: mtproto_client::ClientError) -> DriveError {
        use mtproto_client::ClientError as CE;
        match e {
            CE::Rpc { code, message } => match message.as_str() {
                "PHONE_CODE_INVALID" => DriveError::AuthCodeInvalid,
                "PHONE_CODE_EXPIRED" => DriveError::AuthCodeExpired,
                "PASSWORD_HASH_INVALID" => DriveError::AuthPasswordInvalid,
                "SESSION_PASSWORD_NEEDED" => DriveError::AuthPasswordRequired,
                "LOGIN_TOKEN_EXPIRED" => DriveError::AuthQrExpired,
                "PHONE_NUMBER_INVALID" => DriveError::InvalidArgument {
                    field: "phone".to_string(),
                    reason: "nomor ditolak server".to_string(),
                },
                _ if message.starts_with("FLOOD_WAIT") || message == "PHONE_NUMBER_FLOOD" => {
                    DriveError::Network {
                        message: format!("flood-wait server (rpc {code}: {message})"),
                    }
                }
                _ => DriveError::Network {
                    message: format!("rpc error {code}: {message}"),
                },
            },
            CE::FloodWait { seconds, premium } => DriveError::Network {
                message: format!(
                    "FLOOD_WAIT: tunggu {seconds} dtk{}",
                    if premium { " (premium)" } else { "" }
                ),
            },
            CE::Timeout(_) => DriveError::Timeout,
            CE::Transport(m) => DriveError::Network { message: m },
            CE::Migrate { dc, .. } => DriveError::Network {
                message: format!("migrasi ke DC{dc} belum ditangani"),
            },
            other => DriveError::Network {
                message: other.to_string(),
            },
        }
    }

    fn account_id_snapshot(&self) -> String {
        self.account_id
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            .unwrap_or_else(|| "default".to_string())
    }

    /// Tetapkan state auth + pancarkan `AuthStateChanged`.
    fn set_auth_state(&self, state: AuthState) {
        {
            let mut auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
            auth.state = state.clone();
        }
        let sender = self
            .events
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(tx) = sender {
            let _ = tx.send(EngineEvent::AuthStateChanged {
                account_id: self.account_id_snapshot(),
                state,
            });
        }
    }

    /// Pancarkan event bila bus aktif (best-effort, tak pernah gagal).
    fn emit(&self, event: EngineEvent) {
        let sender = self
            .events
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(tx) = sender {
            let _ = tx.send(event);
        }
    }

    /// Kredensial API dari DB (SQLCipher). Tidak pernah keluar proses.
    fn api_credentials(&self) -> Result<(i32, String), DriveError> {
        let (api_id, api_hash) = self.with_db(|db| {
            Ok((
                db.get_setting("api_id")
                    .map_err(db_msg)?
                    .and_then(|v| v.parse::<i32>().ok()),
                db.get_setting("api_hash").map_err(db_msg)?,
            ))
        })?;
        match (api_id, api_hash) {
            (Some(id), Some(hash)) => Ok((id, hash)),
            _ => Err(DriveError::InvalidArgument {
                field: "api_credentials".to_string(),
                reason: "belum diatur — panggil set_api_credentials".to_string(),
            }),
        }
    }

    /// Endpoints DC: override setting `dc_addr` ("host:port", untuk
    /// Test DC / mock loopback) bila ada, selain itu alamat bawaan DC2.
    fn dc_endpoint(&self, dc_id: i32) -> Result<std::net::SocketAddr, DriveError> {
        let override_addr = self.with_db(|db| db.get_setting("dc_addr").map_err(db_msg))?;
        match override_addr {
            Some(s) => s
                .parse::<std::net::SocketAddr>()
                .map_err(|_| DriveError::InvalidArgument {
                    field: "dc_addr".to_string(),
                    reason: "setting dc_addr bukan host:port valid".to_string(),
                }),
            None => mtproto_client::transport::default_dc_addr(dc_id).ok_or_else(|| {
                DriveError::Network {
                    message: format!("DC{dc_id} tidak dikenal"),
                }
            }),
        }
    }

    /// Ambil driver yang hidup, atau buat baru: restore sesi tersimpan
    /// (bila ada & diterima) selain itu handshake penuh ke DC2.
    async fn ensure_transport(&self) -> Result<Arc<mtproto_client::DcDriver>, DriveError> {
        self.ensure_running()?;
        {
            let guard = self.transport.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(driver) = guard.as_ref() {
                return Ok(Arc::clone(driver));
            }
        }
        let (api_id, _) = self.api_credentials()?;
        let dc_id: i32 = 2;
        let addr = self.dc_endpoint(dc_id)?;
        let init = mtproto_client::InitParams {
            api_id,
            device_model: self.config.device_name.clone(),
            system_version: std::env::consts::OS.to_string(),
            app_version: self.config.app_version.clone(),
        };
        let keyring_json =
            self.with_db(|db| db.get_setting("mtproto_keyring_json").map_err(db_msg))?;
        let keyring = match keyring_json {
            Some(json) => mtproto_core::rsa::Keyring::from_json(&json).map_err(|_| {
                DriveError::InvalidArgument {
                    field: "mtproto_keyring_json".to_string(),
                    reason: "setting keyring tidak valid".to_string(),
                }
            })?,
            None => mtproto_core::rsa::Keyring::production().clone(),
        };
        let stored = self.with_db(|db| db.load_session(dc_id).map_err(db_msg))?;
        let driver = match stored {
            Some(row) => {
                let mut auth_key = [0u8; 256];
                auth_key.copy_from_slice(&row.auth_key);
                let sid_bytes =
                    mtproto_client::transport::csprng_bytes(8).map_err(Self::map_client_error)?;
                let mut sid = [0u8; 8];
                sid.copy_from_slice(&sid_bytes);
                let session = mtproto_client::StoredSession {
                    dc: dc_id,
                    auth_key,
                    auth_key_id: 0,
                    server_salt: row.server_salt,
                    session_id: u64::from_le_bytes(sid),
                    time_offset: row.time_offset_secs,
                };
                match mtproto_client::DcDriver::restore(
                    addr,
                    dc_id,
                    &session,
                    keyring.clone(),
                    init.clone(),
                )
                .await
                {
                    Ok(d) => d,
                    Err(_) => {
                        // Sesi basi/ditolak: handshake penuh.
                        let entropy = mtproto_client::transport::entropy_from_csprng()
                            .map_err(Self::map_client_error)?;
                        mtproto_client::DcDriver::connect(addr, dc_id, keyring, entropy, init)
                            .await
                            .map_err(Self::map_client_error)?
                    }
                }
            }
            None => {
                let entropy = mtproto_client::transport::entropy_from_csprng()
                    .map_err(Self::map_client_error)?;
                mtproto_client::DcDriver::connect(addr, dc_id, keyring, entropy, init)
                    .await
                    .map_err(Self::map_client_error)?
            }
        };
        let driver = Arc::new(driver);
        *self.transport.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::clone(&driver));
        Ok(driver)
    }

    /// Persistensikan sesi hidup driver ke DB (bila handshake selesai).
    async fn persist_session(&self, driver: &mtproto_client::DcDriver) -> Result<(), DriveError> {
        let Some(session) = driver.session().await.map_err(Self::map_client_error)? else {
            return Ok(());
        };
        self.with_db(|db| {
            db.save_session(
                session.dc,
                &session.auth_key,
                session.server_salt,
                session.time_offset,
            )
            .map_err(db_msg)
        })
    }

    /// Login telepon: kirim kode (`auth.sendCode`) via driver live.
    pub async fn start_phone_login(&self, phone: String) -> Result<(), DriveError> {
        self.ensure_running()?;
        if !phone.starts_with('+') || phone.len() < 9 {
            return Err(DriveError::InvalidArgument {
                field: "phone".to_string(),
                reason: "format E.164 (+...)".to_string(),
            });
        }
        let (api_id, api_hash) = self.api_credentials()?;
        let driver = self.ensure_transport().await?;
        let body = mtproto_client::rpc::auth_send_code_body(&phone, api_id, &api_hash)
            .map_err(Self::map_client_error)?;
        let resp = driver.call(body).await.map_err(Self::map_client_error)?;
        match mtproto_client::rpc::parse_sent_code(&resp).map_err(Self::map_client_error)? {
            mtproto_client::rpc::SentCodeParsed::Code(data) => {
                {
                    let mut auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
                    auth.phone = Some(phone);
                    auth.phone_code_hash = Some(data.phone_code_hash);
                }
                self.set_auth_state(AuthState::AwaitingCode);
            }
            mtproto_client::rpc::SentCodeParsed::Success { .. } => {
                self.persist_session(&driver).await?;
                self.set_auth_state(AuthState::Authorized);
            }
        }
        Ok(())
    }

    /// Submit kode login (`auth.signIn`) — sesi disimpan ke DB saat sukses.
    pub async fn submit_login_code(&self, code: String) -> Result<(), DriveError> {
        self.ensure_running()?;
        if code.is_empty() || code.len() > 32 {
            return Err(DriveError::InvalidArgument {
                field: "code".to_string(),
                reason: "1..32 karakter".to_string(),
            });
        }
        let (phone, phone_code_hash) = {
            let auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
            match (&auth.phone, &auth.phone_code_hash) {
                (Some(p), Some(h)) => (p.clone(), h.clone()),
                _ => return Err(DriveError::AuthRequired),
            }
        };
        let driver = self.ensure_transport().await?;
        let body = mtproto_client::rpc::auth_sign_in_body(&phone, &phone_code_hash, &code)
            .map_err(Self::map_client_error)?;
        let resp = match driver.call(body).await {
            Ok(r) => r,
            Err(mtproto_client::ClientError::Rpc { message, .. })
                if message == "SESSION_PASSWORD_NEEDED" =>
            {
                self.set_auth_state(AuthState::AwaitingPassword);
                return Err(DriveError::AuthPasswordRequired);
            }
            Err(e) => return Err(Self::map_client_error(e)),
        };
        mtproto_client::rpc::parse_authorization_body(&resp).map_err(Self::map_client_error)?;
        self.persist_session(&driver).await?;
        self.set_auth_state(AuthState::Authorized);
        Ok(())
    }

    /// Password2FA via SRP (`account.getPassword` + `auth.checkPassword`).
    /// Password TIDAK pernah di-log atau disimpan.
    pub async fn submit_2fa_password(&self, password: String) -> Result<(), DriveError> {
        self.ensure_running()?;
        if password.is_empty() {
            return Err(DriveError::InvalidArgument {
                field: "password".to_string(),
                reason: "wajib".to_string(),
            });
        }
        let driver = self.ensure_transport().await?;
        let body =
            mtproto_client::rpc::account_get_password_body().map_err(Self::map_client_error)?;
        let resp = driver.call(body).await.map_err(Self::map_client_error)?;
        let info = mtproto_client::rpc::parse_password(&resp).map_err(Self::map_client_error)?;
        if !info.has_password {
            self.persist_session(&driver).await?;
            self.set_auth_state(AuthState::Authorized);
            return Ok(());
        }
        let (Some(srp_id), Some(current_b), Some(algo)) = (info.srp_id, info.current_b, info.algo)
        else {
            return Err(DriveError::Network {
                message: "respons account.Password tidak lengkap".to_string(),
            });
        };
        let mtproto_client::rpc::PasswordAlgo::Sha256Pbkdf2ModPow { salt1, salt2, g, p } = algo
        else {
            return Err(DriveError::Network {
                message: "algoritma SRP server tidak dikenal".to_string(),
            });
        };
        let a_bytes =
            mtproto_client::transport::csprng_bytes(32).map_err(Self::map_client_error)?;
        let derivs = mtproto_core::srp::client_derivatives(
            password.as_bytes(),
            &salt1,
            &salt2,
            g,
            &p,
            &current_b,
            &a_bytes,
        )
        .map_err(|e| DriveError::Network {
            message: format!("derivasi SRP gagal: {e}"),
        })?;
        let body = mtproto_client::rpc::auth_check_password_body(srp_id, &derivs.g_a, &derivs.m1)
            .map_err(Self::map_client_error)?;
        let resp = driver.call(body).await.map_err(Self::map_client_error)?;
        mtproto_client::rpc::parse_authorization_body(&resp).map_err(Self::map_client_error)?;
        self.persist_session(&driver).await?;
        self.set_auth_state(AuthState::Authorized);
        Ok(())
    }

    /// Kirim ulang kode login (`auth.resendCode`) — hash di runtime
    /// diperbarui ke hash baru dari server.
    pub async fn resend_login_code(&self) -> Result<(), DriveError> {
        self.ensure_running()?;
        let (phone, phone_code_hash) = {
            let auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
            match (&auth.phone, &auth.phone_code_hash) {
                (Some(p), Some(h)) => (p.clone(), h.clone()),
                _ => return Err(DriveError::AuthRequired),
            }
        };
        let driver = self.ensure_transport().await?;
        let body = mtproto_client::rpc::auth_resend_code_body(&phone, &phone_code_hash)
            .map_err(Self::map_client_error)?;
        let resp = driver.call(body).await.map_err(Self::map_client_error)?;
        match mtproto_client::rpc::parse_sent_code(&resp).map_err(Self::map_client_error)? {
            mtproto_client::rpc::SentCodeParsed::Code(data) => {
                let mut auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
                auth.phone_code_hash = Some(data.phone_code_hash);
            }
            mtproto_client::rpc::SentCodeParsed::Success { .. } => {
                self.persist_session(&driver).await?;
                self.set_auth_state(AuthState::Authorized);
            }
        }
        Ok(())
    }

    /// Batalkan alur login berjalan: state sementara dibersihkan;
    /// `auth.cancelCode` dikirim best-effort bila transport sudah hidup.
    pub async fn cancel_auth(&self) -> Result<(), DriveError> {
        self.ensure_running()?;
        let (phone, phone_code_hash, driver) = {
            let auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
            let driver = self
                .transport
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone();
            (auth.phone.clone(), auth.phone_code_hash.clone(), driver)
        };
        if let (Some(phone), Some(hash), Some(driver)) = (phone, phone_code_hash, driver)
            && let Ok(body) = mtproto_client::rpc::auth_cancel_code_body(&phone, &hash)
        {
            let _ = driver.call(body).await;
        }
        {
            let mut auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
            auth.phone = None;
            auth.phone_code_hash = None;
            auth.qr_handle_id = None;
            auth.qr_token = None;
            auth.qr_expires_at = None;
        }
        self.set_auth_state(AuthState::LoggedOut);
        Ok(())
    }

    /// Logout akun: `auth.logOut` best-effort (bila transport hidup),
    /// transport dilepas, semua sesi tersimpan dihapus. Wajib confirm.
    pub async fn logout_account(&self, confirm: bool) -> Result<(), DriveError> {
        self.ensure_running()?;
        if !confirm {
            return Err(DriveError::InvalidArgument {
                field: "confirm".to_string(),
                reason: "logout wajib confirm=true".to_string(),
            });
        }
        let driver = self
            .transport
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(driver) = driver
            && let Ok(body) = mtproto_client::rpc::auth_log_out_body()
        {
            let _ = driver.call(body).await;
        }
        *self.transport.lock().unwrap_or_else(|p| p.into_inner()) = None;
        self.with_db(|db| db.delete_all_user_sessions().map_err(db_msg))?;
        {
            let mut auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
            auth.phone = None;
            auth.phone_code_hash = None;
            auth.qr_handle_id = None;
            auth.qr_token = None;
            auth.qr_expires_at = None;
        }
        self.set_auth_state(AuthState::LoggedOut);
        Ok(())
    }

    /// Mulai login QR: `auth.exportLoginToken` → handle berisi URL
    /// (`tg://login?token=...`) untuk dirender UI sebagai QR.
    pub async fn start_qr_login(&self) -> Result<QrLoginHandle, DriveError> {
        self.ensure_running()?;
        let (api_id, api_hash) = self.api_credentials()?;
        let driver = self.ensure_transport().await?;
        let body = mtproto_client::rpc::auth_export_login_token_body(api_id, &api_hash)
            .map_err(Self::map_client_error)?;
        let resp = driver.call(body).await.map_err(Self::map_client_error)?;
        let data = mtproto_client::rpc::parse_login_token(&resp).map_err(Self::map_client_error)?;
        let handle_id = {
            let bytes =
                mtproto_client::transport::csprng_bytes(8).map_err(Self::map_client_error)?;
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        let url = format!("tg://login?token={}", base64url_nopad(&data.token));
        {
            let mut auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
            auth.qr_handle_id = Some(handle_id.clone());
            auth.qr_token = Some(data.token);
            auth.qr_expires_at = Some(data.expires as i64);
        }
        self.set_auth_state(AuthState::AwaitingQr);
        Ok(QrLoginHandle {
            handle_id,
            url,
            expires_at: data.expires as i64,
        })
    }

    /// Poll satu kali status QR (`auth.importLoginToken`). Token baru
    /// pada respons Pending menggantikan token tersimpan (perpanjang).
    pub async fn poll_qr_login(&self, handle_id: String) -> Result<QrPollResult, DriveError> {
        self.ensure_running()?;
        let (token, expires_at) = {
            let auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
            match (&auth.qr_handle_id, &auth.qr_token, auth.qr_expires_at) {
                (Some(id), Some(tok), Some(exp)) if *id == handle_id => (tok.clone(), exp),
                _ => {
                    return Err(DriveError::NotFound {
                        kind: "qr_login".to_string(),
                        id: handle_id,
                    });
                }
            }
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if now > expires_at {
            self.clear_qr_runtime();
            self.set_auth_state(AuthState::LoggedOut);
            return Ok(QrPollResult::Expired);
        }
        let driver = self.ensure_transport().await?;
        let body = mtproto_client::rpc::auth_import_login_token_body(&token)
            .map_err(Self::map_client_error)?;
        let resp = match driver.call(body).await {
            Ok(r) => r,
            Err(mtproto_client::ClientError::Rpc { message, .. })
                if message == "LOGIN_TOKEN_EXPIRED" =>
            {
                self.clear_qr_runtime();
                self.set_auth_state(AuthState::LoggedOut);
                return Ok(QrPollResult::Expired);
            }
            Err(e) => return Err(Self::map_client_error(e)),
        };
        match mtproto_client::rpc::parse_import_login_token(&resp)
            .map_err(Self::map_client_error)?
        {
            mtproto_client::rpc::ImportLoginTokenParsed::Pending(data) => {
                let mut auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
                auth.qr_token = Some(data.token);
                auth.qr_expires_at = Some(data.expires as i64);
                Ok(QrPollResult::Pending)
            }
            mtproto_client::rpc::ImportLoginTokenParsed::Authorized(_) => {
                self.persist_session(&driver).await?;
                self.clear_qr_runtime();
                self.set_auth_state(AuthState::Authorized);
                Ok(QrPollResult::Authorized)
            }
        }
    }

    /// Bersihkan konteks QR berjalan (token dimusnahkan bersama Vec).
    fn clear_qr_runtime(&self) {
        let mut auth = self.auth.lock().unwrap_or_else(|p| p.into_inner());
        auth.qr_handle_id = None;
        auth.qr_token = None;
        auth.qr_expires_at = None;
    }

    /// Simpan API credentials — hanya dari konfigurasi/env (kontrak §2);
    /// `api_hash` TIDAK PERNAH dibaca keluar.
    pub fn set_api_credentials(&self, api_id: i32, api_hash: String) -> Result<(), DriveError> {
        self.ensure_running()?;
        if api_id <= 0 || api_hash.len() < 16 {
            return Err(DriveError::InvalidArgument {
                field: "api_hash".to_string(),
                reason: "api_id >0 dan api_hash >=16 char".to_string(),
            });
        }
        self.with_db(|db| {
            db.set_setting("api_id", &api_id.to_string())
                .map_err(db_msg)?;
            // Disimpan terenkripsi SQLCipher; tidak pernah diekspor keluar.
            db.set_setting("api_hash", &api_hash).map_err(db_msg)
        })?;
        self.log_internal("info", "api credentials disimpan (terenkripsi DB)");
        Ok(())
    }
}

#[cfg(test)]
mod auth_error_mapping_tests {
    use super::DriveEngine;
    use crate::error::DriveError;
    use mtproto_client::ClientError;

    fn rpc(message: &str) -> ClientError {
        ClientError::Rpc {
            code: 400,
            message: message.to_string(),
        }
    }

    #[test]
    fn kode_auth_terpetakan_ke_kontrak() {
        assert!(matches!(
            DriveEngine::map_client_error(rpc("PHONE_CODE_INVALID")),
            DriveError::AuthCodeInvalid
        ));
        assert!(matches!(
            DriveEngine::map_client_error(rpc("PHONE_CODE_EXPIRED")),
            DriveError::AuthCodeExpired
        ));
        assert!(matches!(
            DriveEngine::map_client_error(rpc("PASSWORD_HASH_INVALID")),
            DriveError::AuthPasswordInvalid
        ));
        assert!(matches!(
            DriveEngine::map_client_error(rpc("SESSION_PASSWORD_NEEDED")),
            DriveError::AuthPasswordRequired
        ));
        assert!(matches!(
            DriveEngine::map_client_error(rpc("PHONE_NUMBER_INVALID")),
            DriveError::InvalidArgument { .. }
        ));
    }

    #[test]
    fn flood_wait_terstruktur_terpetakan_ke_network() {
        let e = DriveEngine::map_client_error(ClientError::FloodWait {
            seconds: 42,
            premium: false,
        });
        assert!(matches!(e, DriveError::Network { .. }));
        assert!(matches!(
            DriveEngine::map_client_error(ClientError::Timeout(7)),
            DriveError::Timeout
        ));
    }
}
