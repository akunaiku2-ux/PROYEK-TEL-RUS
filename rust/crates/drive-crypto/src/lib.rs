//! `drive-crypto` — kripto file dan kunci drive.
//!
//! Tanggung jawab (Master Prompt §10): TDE1 (streaming AEAD per-chunk dengan seek O(1)),
//! TDKB (wrap key passphrase PBKDF2-HMAC-SHA256 600.000 iterasi), siklus kunci
//! (create/unlock/lock/backup/restore/change-passphrase), hashing deduplikasi
//! (SHA-256/BLAKE3), dan zeroize pada seluruh secret.
//!
//! Hanya primitif dari crate teraudit (CORE-HC-03): `aes`, `aes-gcm`, `sha1`, `sha2`,
//! `hmac`, `pbkdf2`, `blake3`, `subtle`, `zeroize`.

/// Panjang kunci konten TDE1 (256 bit).
pub const TDE1_KEY_BYTES: usize = 32;

/// Iterasi PBKDF2-HMAC-SHA256 untuk TDKB (spesifikasi Master Prompt §10.4).
pub const TDKB_PBKDF2_ITERATIONS: u32 = 600_000;

/// Panjang salt TDKB (byte).
pub const TDKB_SALT_BYTES: usize = 16;

/// Panjang kunci turunan TDKB (bit).
pub const TDKB_KEY_BITS: u32 = 256;

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(TDKB_PBKDF2_ITERATIONS == 600_000);
    assert!(TDKB_SALT_BYTES == 16);
    assert!(TDKB_KEY_BITS == 256);
    assert!(TDE1_KEY_BYTES == 32);
};
