//! Error typed `drive-preview`.

use thiserror::Error;

/// Kegagalan ekstraksi/preview.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PreviewError {
    /// Batas jumlah entry dilanggar (zip-bomb §17.1).
    #[error("jumlah entry melebihi batas ({0})")]
    TooManyEntries(usize),

    /// Total byte ter-expand melebihi batas.
    #[error("total expanded melebihi batas ({0} byte)")]
    TotalExpandedTooLarge(u64),

    /// Satu entry terlalu besar.
    #[error("entry `{name}` terlalu besar ({size} byte)")]
    EntryTooLarge {
        /// Nama entry.
        name: String,
        /// Ukuran.
        size: u64,
    },

    /// Rasio kompresi melebihi batas (indikasi bomb).
    #[error("rasio kompresi `{name}` terlalu tinggi ({ratio}:1)")]
    CompressionRatio {
        /// Nama entry.
        name: String,
        /// Rasio.
        ratio: u64,
    },

    /// Waktu CPU/wall-clock ekstraksi melebihi batas.
    #[error("batas waktu ekstraksi terlampaui ({0} ms)")]
    TimeBudgetExceeded(u64),

    /// Path entry traversal / tak aman.
    #[error("path entry tidak aman: {0}")]
    UnsafeEntryPath(String),

    /// XML berbahaya (DOCTYPE/ENTITY — billion laughs §17.1).
    #[error("XML berbahaya: {0}")]
    UnsafeXml(String),

    /// Tipe file tidak cocok (magic vs ekstensi/label §17.1).
    #[error("tipe tidak cocok: {0}")]
    TypeMismatch(String),

    /// Arsip ZIP tidak sah.
    #[error("ZIP tidak sah: {0}")]
    InvalidZip(String),

    /// Entry yang dibutuhkan tidak ada.
    #[error("entry `{0}` tidak ada")]
    MissingEntry(String),
}
