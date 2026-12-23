//! Error typed `drive-downloader`.

use thiserror::Error;

/// Kegagalan operasi unduh.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DownloadError {
    /// URL tidak valid / skema tak dikenal — permanen (tanpa retry §16.3).
    #[error("URL tidak valid: {0}")]
    InvalidUrl(String),

    /// Akses ditolak / tidak ada — permanen.
    #[error("sumber tidak tersedia (status {0})")]
    NotFound(u16),

    /// Gagal sementara setelah semua percobaan (backoff + jitter).
    #[error("gagal setelah {attempts} percobaan: {reason}")]
    RetriesExhausted {
        /// Jumlah percobaan.
        attempts: u32,
        /// Alasan terakhir.
        reason: String,
    },

    /// Validator berubah (ETag/Last-Modified) → data lama Dibuang (§16.2).
    #[error("validator berubah: data parsial direset")]
    ValidatorChanged,

    /// Segmen tumpang-tindih / lubang — planner salah (mustahil terjadi).
    #[error("segmen tidak valid: {0}")]
    InvalidSegments(String),

    /// Verifikasi checksum gagal.
    #[error("checksum {expected} != {actual}")]
    ChecksumMismatch {
        /// Checksum diharapkan.
        expected: String,
        /// Checksum aktual.
        actual: String,
    },

    /// Path berbahaya (traversal/reserved) — ditolak §16.4.
    #[error("nama file tidak aman: {0}")]
    UnsafePath(String),

    /// Enkripsi E2EE gagal — JANGAN unggah plaintext diam-diam (§16.7).
    #[error("enkripsi gagal — unggahan plaintext DIBATALKAN")]
    EncryptionFailed,

    /// Gagal menambah torrent (librqbit).
    #[error("torrent: {0}")]
    Torrent(String),

    /// I/O.
    #[error("I/O: {0}")]
    Io(String),
}

impl From<std::io::Error> for DownloadError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}
