//! `mtproto-core` — implementasi MTProto 2.0 100% sans-IO.
//!
//! Seluruh state machine berupa fungsi murni input byte + waktu logis (Master Prompt §8):
//! framing/obfuscation transport, handshake `auth_key` 2048-bit (proof-of-work `pq`,
//! RSA_PAD, validasi `dh_prime`/`g`, AES-256-IGE), record layer MTProto 2.0
//! (`msg_key`, anti-replay, urutan msg_id/seqno), kompresi `gzip_packed`, dan SRP-6a 2FA.
//!
//! Tidak ada I/O jaringan di crate ini — I/O hidup di `mtproto-client` (ADR 0002).

/// Batas ukuran hasil dekompresi `gzip_packed` (anti gzip-bomb, Master Prompt §19).
pub const GZIP_MAX_DECOMPRESSED_BYTES: usize = 32 * 1024 * 1024;

/// Ukuran blok AES (byte) — AES-IGE memproses kelipatan 16 byte.
pub const AES_BLOCK_BYTES: usize = 16;

/// Panjang auth key MTProto (2048 bit).
pub const AUTH_KEY_BYTES: usize = 256;

/// Panjang `msg_key` record layer MTProto 2.0.
pub const MSG_KEY_BYTES: usize = 16;

/// Panjang salt sesi (`server_salt`).
pub const SERVER_SALT_BYTES: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_layer_sizes_are_protocol_correct() {
        assert_eq!(AES_BLOCK_BYTES, 16);
        assert_eq!(AUTH_KEY_BYTES, 256);
        assert_eq!(MSG_KEY_BYTES, 16);
        assert_eq!(SERVER_SALT_BYTES, 8);
    }

    #[test]
    fn gzip_bomb_guard_is_32_mib() {
        assert_eq!(GZIP_MAX_DECOMPRESSED_BYTES, 32 * 1024 * 1024);
    }
}
