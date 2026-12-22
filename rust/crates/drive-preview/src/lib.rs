//! `drive-preview` — ekstraksi preview terbatas dan utilitas nama file.
//!
//! Tanggung jawab (Master Prompt §17.1): thumbnail/dokumen Office & EPUB (parser
//! ZIP+XML dengan anti zip-bomb), catatan `.md`, serta normalisasi nama file dan
//! globset pengecualian — semuanya bounded dan tanpa eksekusi konten.

/// Batas ukuran sumber preview yang dibuka (byte).
pub const MAX_PREVIEW_SOURCE_BYTES: u64 = 16 * 1024 * 1024;

/// Batas total hasil dekompresi saat membaca arsip preview (byte) — anti zip-bomb.
pub const MAX_PREVIEW_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;

/// Panjang maksimum teks hasil `read_file_text_preview` (byte, kontrak §8).
pub const MAX_TEXT_PREVIEW_BYTES: u32 = 1024 * 1024;

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(MAX_PREVIEW_UNCOMPRESSED_BYTES >= MAX_PREVIEW_SOURCE_BYTES);
    assert!(MAX_TEXT_PREVIEW_BYTES == 1024 * 1024);
};
