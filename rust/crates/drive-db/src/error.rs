//! Tipe error terstruktur `drive-db` (CORE-HC-05).

/// Error operasi basis data.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// Error SQLite/SQLCipher di bawahnya.
    #[error("sql: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Error I/O filesystem.
    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    /// Kunci salah ATAU file bukan database SQLCipher valid — sengaja satu
    /// varian generik (tidak membocorkan status kunci).
    #[error("kunci database salah atau file bukan SQLCipher valid")]
    WrongKey,

    /// Checksum migrasi berubah setelah diterapkan (migrasi teredit — §11.3
    /// "jangan edit migration yang telah dirilis").
    #[error("checksum migrasi v{version} berubah setelah diterapkan")]
    MigrationChecksum {
        /// Versi migrasi yang drift.
        version: u32,
    },

    /// Migrasi gagal (skrip atau postcondition) — sudah di-rollback.
    #[error("migrasi v{version} gagal: {reason}")]
    MigrationFailed {
        /// Versi migrasi yang gagal.
        version: u32,
        /// Alasan teknis.
        reason: String,
    },

    /// `account_id` mengandung karakter di luar `[A-Za-z0-9_-]` (penjaga
    /// path traversal §11.1).
    #[error("id akun tidak sah (hanya [A-Za-z0-9_-], panjang 1..=64)")]
    AccountIdInvalid,

    /// Restore folder dihalangi tombstone — harus purged eksplisit dulu.
    #[error("tombstone aktif menghalangi restore: {0}")]
    TombstoneConflict(String),

    /// Objek yang diminta tidak ada.
    #[error("tidak ditemukan: {0}")]
    NotFound(&'static str),

    /// Konflik invariant (mis. deteksi siklus folder pada `move_folder`).
    #[error("konflik: {0}")]
    Conflict(String),

    /// Evict cache tidak mencapai quota (semua tersisa pinned).
    #[error("quota cache tidak tercapai bahkan setelah evict non-pinned")]
    CacheQuotaUnreachable,
}
