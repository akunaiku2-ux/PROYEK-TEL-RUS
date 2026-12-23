//! Error typed `drive-sync`.

use thiserror::Error;

/// Kegagalan operasi sinkronisasi.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SyncError {
    /// Caption manifest melebihi batas 1024 karakter (§14.2).
    #[error("manifest melebihi batas 1024 karakter: {actual} > 1024")]
    ManifestTooLarge {
        /// Panjang aktual caption.
        actual: usize,
    },

    /// Field wajib hilang/tak valid.
    #[error("manifest tidak valid pada field `{field}`: {reason}")]
    ManifestInvalid {
        /// Nama field bermasalah.
        field: String,
        /// Alasan penolakan.
        reason: String,
    },

    /// Checksum snapshot tidak cocok (§14.5) — lama DIPERTAHAN sampai
    /// pengganti tervalidasi.
    #[error("checksum snapshot tidak cocok (versi {version})")]
    SnapshotChecksum {
        /// Versi snapshot rusak.
        version: u32,
    },

    /// Versi snapshot lebih baru dari build ini — jangan timpa state.
    #[error("snapshot versi {found} lebih baru dari build (maks {max})")]
    SnapshotVersionTooNew {
        /// Versi pada snapshot.
        found: u32,
        /// Versi maksimum yang dikenal build.
        max: u32,
    },

    /// Scanner dibatasi rate — coba lagi nanti (§14.6).
    #[error("rate limit scanner: coba lagi dalam {retry_after_ms} ms")]
    ScannerRateLimited {
        /// Waktu tunggu (ms).
        retry_after_ms: u64,
    },

    /// Checkpoint scanner tidak konsisten dengan halaman terakhir.
    #[error("checkpoint scanner tidak valid: {0}")]
    ScannerCheckpointInvalid(String),

    /// Konflik LWW tidak dapat diputuskan otomatis — WAJIB dilaporkan
    /// (§14.3: jangan diselesaikan dengan penghapusan diam-diam).
    #[error("konflik tidak terputuskan: {object_id}")]
    UnresolvedConflict {
        /// Id objek bermasalah.
        object_id: String,
    },
}
