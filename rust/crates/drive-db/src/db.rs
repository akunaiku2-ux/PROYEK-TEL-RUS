//! Pembukaan database terenkripsi + isolasi per-akun (§11.1, ADR 0003).

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::error::DbError;
use crate::migrate;

/// Koneksi database terenkripsi milik satu akun.
#[derive(Debug)]
pub struct Db {
    conn: Connection,
    path: PathBuf,
}

impl Db {
    /// Buka (atau buat) database di `path` dengan kunci 32 byte dari platform.
    ///
    /// Langkah: buat direktori induk → `PRAGMA key` → WAL + `foreign_keys=ON`
    /// → probe `sqlite_master` (kunci salah → [`DbError::WrongKey`]) → migrasi.
    pub fn open(path: &Path, key: &[u8; crate::DB_MASTER_KEY_BYTES]) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
            restrict_dir(parent)?;
        }
        let mut conn = Connection::open(path)?;
        set_key(&conn, key)?;
        // Probe baca PERTAMA sebelum pragma apa pun: kunci salah → HMAC page1
        // gagal di sini dan dipetakan generik `WrongKey` (tanpa bocor detail).
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
            .map_err(|e| match &e {
                rusqlite::Error::SqliteFailure(f, _)
                    if matches!(
                        f.code,
                        rusqlite::ErrorCode::NotADatabase
                            | rusqlite::ErrorCode::DatabaseCorrupt
                    ) =>
                {
                    DbError::WrongKey
                }
                _ => DbError::Sqlite(e),
            })?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000_i32)?;
        migrate::apply_latest(&mut conn)?;
        Ok(Self {
            conn,
            path: path.to_path_buf(),
        })
    }

    /// Jalur database (diagnostik/audit).
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Akses koneksi (modul files/cache/migrate).
    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Akses koneksi mutabel.
    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Checkpoint WAL lalu tutup — setelah ini tidak ada WAL berisi data
    /// (uji "tanpa plaintext di file sampingan").
    pub fn close(self) -> Result<(), DbError> {
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        Ok(())
    }

    /// Buka database per-akun: `<root>/accounts/<account_id>/index.db`.
    ///
    /// `account_id` divalidasi ketat `[A-Za-z0-9_-]{1,64}` — menutup path
    /// traversal (§11.1: UUID folder saja tidak cukup).
    pub fn open_account(
        root: &Path,
        account_id: &str,
        key: &[u8; crate::DB_MASTER_KEY_BYTES],
    ) -> Result<Self, DbError> {
        validate_account_id(account_id)?;
        let dir = root.join("accounts").join(account_id);
        Self::open(&dir.join("index.db"), key)
    }
}

/// Validasi id akun — tanpa regex (dependensi minim).
pub fn validate_account_id(id: &str) -> Result<(), DbError> {
    let len_ok = (1..=64).contains(&id.len());
    let chars_ok = id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if len_ok && chars_ok {
        Ok(())
    } else {
        Err(DbError::AccountIdInvalid)
    }
}

/// Set kunci SQLCipher (`PRAGMA key = "x'<hex>'"` — hex aman dari injeksi).
fn set_key(conn: &Connection, key: &[u8; crate::DB_MASTER_KEY_BYTES]) -> Result<(), DbError> {
    let mut hex = String::with_capacity(64);
    for b in key {
        hex.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
        hex.push(char::from_digit(u32::from(b & 0x0F), 16).unwrap_or('0'));
    }
    let sql = format!("PRAGMA key = \"x'{hex}'\";");
    conn.execute_batch(&sql)?;
    Ok(())
}

/// Direktori data 0700 (Unix) — pertahanan lapis kedua isolasi akun.
#[cfg(unix)]
fn restrict_dir(dir: &Path) -> Result<(), DbError> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(dir)?;
    let mode = meta.permissions().mode();
    if mode & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// No-op non-Unix (Windows ACL ditangani OS/DPAPI — ADR 0003).
#[cfg(not(unix))]
fn restrict_dir(_dir: &Path) -> Result<(), DbError> {
    Ok(())
}
