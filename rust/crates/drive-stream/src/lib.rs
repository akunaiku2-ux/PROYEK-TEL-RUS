//! `drive-stream` — server HTTP/1.1 Range loopback untuk streaming lokal.
//!
//! Tanggung jawab (Master Prompt §15): bind hanya `127.0.0.1:0`, token 32-hex CSPRNG
//! dengan TTL, Range `200`/`206`/`416`, seek lintas part/frame TDE1, pembatasan
//! resource (koneksi, memori), dan pembatalan `BrokenPipe` yang bersih.

/// Host bind — hanya loopback (keamanan §15.5).
pub const BIND_HOST: &str = "127.0.0.1";

/// Panjang token stream (32 hex = 16 byte entropi CSPRNG).
pub const TOKEN_HEX_LEN: usize = 32;

/// TTL minimum stream URL (detik, kontrak `create_stream_url`).
pub const MIN_TTL_SECS: u32 = 10;

/// TTL maksimum stream URL (detik, kontrak `create_stream_url`).
pub const MAX_TTL_SECS: u32 = 86400;

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(BIND_HOST == "127.0.0.1");
    assert!(TOKEN_HEX_LEN == 32);
    assert!(MIN_TTL_SECS < MAX_TTL_SECS);
    assert!(MAX_TTL_SECS == 86400);
};
