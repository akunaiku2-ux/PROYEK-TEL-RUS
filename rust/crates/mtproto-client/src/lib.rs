//! `mtproto-client` — transport, sesi, dan RPC di atas `mtproto-core`.
//!
//! Tanggung jawab (Master Prompt §9): koneksi TCP loopback/DC, NTP sinkronisasi jam,
//! proxy (SOCKS5/HTTP/MTProxy), routing multi-DC (`FILE_MIGRATE`), RPC multiplexer,
//! cancellation safety, FloodWait + rate limit, persistensi session atomik
//! (temp → fsync → rename, menutup audit G3), dan sinkronisasi `updates`.

/// Timeout koneksi default ke DC (detik) sebelum memicu backoff/reconnect.
pub const DEFAULT_CONNECT_TIMEOUT_SECS: u64 = 20;

/// Backoff dasar reconnect (ms); diekspensial dengan jitter saat M1.
pub const RECONNECT_BASE_BACKOFF_MS: u64 = 500;

/// Selisih jam maksimum yang dianggap wajar terhadap server NTP (detik).
pub const NTP_MAX_OFFSET_SECS: i64 = 30;

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(DEFAULT_CONNECT_TIMEOUT_SECS > 0 && DEFAULT_CONNECT_TIMEOUT_SECS <= 120);
    assert!(RECONNECT_BASE_BACKOFF_MS >= 100);
    assert!(NTP_MAX_OFFSET_SECS > 0);
};
