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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_defaults_are_bounded() {
        assert!(DEFAULT_MAX_CONNECTIONS > 0);
        assert!(DEFAULT_MAX_CONNECTIONS <= MAX_GLOBAL_CONNECTIONS);
    }

    #[test]
    fn metainfo_cap_is_16_mib() {
        assert_eq!(MAX_METAINFO_BYTES, 16 * 1024 * 1024);
    }
}
