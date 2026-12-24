//! `drive-preview` — ekstrak preview ZIP/XML Office/ODF/EPUB dengan guard
//! §17.1 (jumlah entry, total expanded, ukuran entry, rasio kompresi,
//! kedalaman, waktu, ukuran gambar, entity expansion, path traversal,
//! kecocokan tipe) + matcher pengecualian globset.
//!
//! Preview HANYA kenyamanan: tidak ada makro, skrip, embedded object, atau
//! konten aktif yang dieksekusi/dirender.

pub mod error;
pub mod extract;
pub mod glob_ex;
pub mod guards;

pub use error::PreviewError;
pub use extract::{DocKind, PreviewText, extract_preview};
pub use glob_ex::ExclusionSet;
pub use guards::{
    Budget, ExpectedType, ExtractLimits, validate_entry_path, validate_type_magic, validate_xml,
};

/// Batas karakter teks preview (re-export).
pub use extract::MAX_PREVIEW_CHARS;
