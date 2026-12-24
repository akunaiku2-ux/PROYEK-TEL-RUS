//! Error typed `drive-transfer`.

use thiserror::Error;

/// Kegagalan operasi transfer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TransferError {
    /// Transisi state tidak valid (melanggar aturan §13.1 — mis. Completed
    /// tanpa verifikasi + commit metadata).
    #[error("transisi tidak valid: {from} -> {to}")]
    InvalidTransition {
        /// State asal.
        from: String,
        /// State tujuan.
        to: String,
    },

    /// State sekarang tidak mengizinkan operasi ini.
    #[error("operasi tidak diizinkan pada state {0}")]
    WrongState(String),

    /// File melebihi batas ukuran (bot/premium/regular).
    #[error("ukuran {size_bytes} melebihi batas {limit_bytes}")]
    FileTooLarge {
        /// Ukuran file.
        size_bytes: u64,
        /// Batas yang dilanggar.
        limit_bytes: u64,
    },

    /// Jumlah part melebihi kuota akun.
    #[error("jumlah part {parts} melebihi kuota {max_parts}")]
    TooManyParts {
        /// Jumlah part dihitung.
        parts: u64,
        /// Kuota akun.
        max_parts: u64,
    },

    /// Verifikasi gagal (ukuran/part/hash/metadata) — TIDAK pernah Completed.
    #[error("verifikasi gagal: {0}")]
    VerificationFailed(String),

    /// Verifikasi gagal tapi data utuh → perbaikan manual diperlukan.
    #[error("repair-required: {0}")]
    RepairRequired(String),

    /// Rollover dalam keadaan tidak konsisten (perlu pemulihan §13.5).
    #[error("rollover tidak konsisten: {0}")]
    RolloverInconsistent(String),

    /// Progress reset karena `file_id`/session berubah (§13.2).
    #[error("progress direset: {0}")]
    ProgressReset(String),

    /// Sumber FD tidak sah (ownership tak pindah / fd < 0).
    #[error("fd tidak sah: {0}")]
    InvalidFd(String),

    /// Sumber I/O.
    #[error("I/O: {0}")]
    Io(String),

    /// Kripto TDE1.
    #[error("TDE1: {0}")]
    Crypto(String),

    /// Operasi database (drive-db).
    #[error("DB: {0}")]
    Db(String),
}

impl From<drive_db::DbError> for TransferError {
    fn from(e: drive_db::DbError) -> Self {
        Self::Db(e.to_string())
    }
}

impl From<std::io::Error> for TransferError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}
