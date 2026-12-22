//! `drive-downloader` — pengunduh HTTP segmented dan BitTorrent/magnet native.
//!
//! Tanggung jawab (Master Prompt §16): downloader HTTP murni Rust (multi-segment,
//! dynamic split, ETag/If-Range, resume, verifikasi SHA-256) setara aria2 tanpa bin
//! eksternal, dan BitTorrent/magnet via `librqbit` dengan anti path-traversal `../`
//! pada penamaan file.

/// Jumlah koneksi segmen default per tugas HTTP.
pub const DEFAULT_MAX_CONNECTIONS: usize = 8;

/// Batas ukuran metainfo `.torrent` yang diterima (byte) — anti memori berlebih.
pub const MAX_METAINFO_BYTES: u64 = 16 * 1024 * 1024;

/// Batas koneksi global downloader (bounded resources §19.2).
pub const MAX_GLOBAL_CONNECTIONS: usize = 64;

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(DEFAULT_MAX_CONNECTIONS > 0);
    assert!(DEFAULT_MAX_CONNECTIONS <= MAX_GLOBAL_CONNECTIONS);
    assert!(MAX_METAINFO_BYTES == 16 * 1024 * 1024);
};
