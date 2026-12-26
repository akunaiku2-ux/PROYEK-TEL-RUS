//! Persistensi sesi MTProto per akun (tabel `sessions`, dibuat migrasi v1).
//! Auth key disimpan apa adanya DI DALAM database SQLCipher — kerahasiaan
//! dijamin enkripsi basis data (ADR 0003), bukan enkripsi kolom terpisah.
//! `session_id` MTProto tidak disimpan: sesi baru boleh memakai id baru
//! pada auth key yang sama (server menerimanya; salt diselaraskan engine).

use rusqlite::{OptionalExtension, params};

use crate::db::Db;
use crate::error::DbError;

/// Baris sesi tersimpan untuk satu DC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSessionRow {
    /// DC pemilik sesi.
    pub dc_id: i32,
    /// Auth key 256 byte.
    pub auth_key: Vec<u8>,
    /// Salt server terakhir diketahui (8 byte).
    pub server_salt: [u8; 8],
    /// Offset jam terpelajar (detik, server - lokal).
    pub time_offset_secs: i64,
}

fn bad_blob(what: &str, len: usize) -> DbError {
    DbError::Conflict(format!("{what} sesi korup: {len} byte"))
}

impl Db {
    /// Simpan (atau timpa) sesi user untuk satu DC.
    pub fn save_session(
        &mut self,
        dc_id: i32,
        auth_key: &[u8; 256],
        server_salt: [u8; 8],
        time_offset_secs: i64,
    ) -> Result<(), DbError> {
        let id = format!("user:dc{dc_id}");
        self.conn().execute(
            "INSERT INTO sessions
                 (id, owner_id, owner_kind, dc_id, auth_key_blob, server_salt, time_offset_ms)
             VALUES (?1, 'self', 'user', ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                 auth_key_blob = excluded.auth_key_blob,
                 server_salt = excluded.server_salt,
                 time_offset_ms = excluded.time_offset_ms",
            params![
                id,
                dc_id,
                auth_key.as_slice(),
                server_salt.as_slice(),
                time_offset_secs * 1000
            ],
        )?;
        Ok(())
    }

    /// Muat sesi user untuk satu DC (`None` bila belum ada).
    pub fn load_session(&mut self, dc_id: i32) -> Result<Option<StoredSessionRow>, DbError> {
        let row = self
            .conn()
            .query_row(
                "SELECT auth_key_blob, server_salt, time_offset_ms
                 FROM sessions
                 WHERE owner_kind = 'user' AND dc_id = ?1
                 ORDER BY id LIMIT 1",
                params![dc_id],
                |r| {
                    Ok((
                        r.get::<_, Vec<u8>>(0)?,
                        r.get::<_, Vec<u8>>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()?;
        let Some((key, salt, off_ms)) = row else {
            return Ok(None);
        };
        if key.len() != 256 {
            return Err(bad_blob("auth_key", key.len()));
        }
        if salt.len() != 8 {
            return Err(bad_blob("server_salt", salt.len()));
        }
        let mut server_salt = [0u8; 8];
        server_salt.copy_from_slice(&salt);
        Ok(Some(StoredSessionRow {
            dc_id,
            auth_key: key,
            server_salt,
            time_offset_secs: off_ms / 1000,
        }))
    }

    /// Hapus semua sesi user (logout akun — semua DC sekaligus).
    pub fn delete_all_user_sessions(&mut self) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM sessions WHERE owner_kind = 'user'", [])?;
        Ok(())
    }

    /// Hapus sesi user untuk satu DC (mis. setelah `logOut`/sesi ditolak).
    pub fn delete_session(&mut self, dc_id: i32) -> Result<(), DbError> {
        self.conn().execute(
            "DELETE FROM sessions WHERE owner_kind = 'user' AND dc_id = ?1",
            params![dc_id],
        )?;
        Ok(())
    }
}
