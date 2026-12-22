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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_loopback_only() {
        assert_eq!(BIND_HOST, "127.0.0.1");
    }

    #[test]
    fn token_and_ttl_match_contract() {
        assert_eq!(TOKEN_HEX_LEN, 32);
        assert!(MIN_TTL_SECS < MAX_TTL_SECS);
        assert_eq!(MAX_TTL_SECS, 86400);
    }
}
