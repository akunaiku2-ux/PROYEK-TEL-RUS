//! `drive-crypto` — kripto file dan kunci drive.
//!
//! Tanggung jawab (Master Prompt §10): TDE1 (streaming AEAD per-chunk dengan seek O(1)),
//! TDKB (wrap key passphrase PBKDF2-HMAC-SHA256 600.000 iterasi), siklus kunci
//! (create/unlock/lock/backup/restore/change-passphrase), hashing deduplikasi
//! (SHA-256/BLAKE3), dan zeroize pada seluruh secret.
//!
//! Hanya primitif dari crate teraudit (CORE-HC-03): `aes-gcm`, `blake3`, `sha2`,
//! `pbkdf2`, `subtle`, `zeroize`.
//!
//! Empat tujuan enkripsi WAJIB terpisah (§10.1) — jangan pernah memakai satu kunci
//! untuk semuanya: transport MTProto, konten file TDE1, database SQLCipher, backup
//! kunci TDKB.

pub mod error;
pub mod hash;
pub mod lifecycle;
pub mod tde1;
pub mod tdkb;

pub use error::{Tde1Error, TdkbError};
pub use hash::{blake3_hex, blake3_of, sha256_hex, sha256_of};
pub use lifecycle::{ContentKey, DriveKeyring, LockState};
pub use tde1::{
    FRAME_PLAIN_BYTES, MAX_FILE_BYTES, MAX_FRAME_INDEX, TDE1_HEADER_BYTES, Tde1Key, Tde1Reader,
    Tde1Writer, frame_layout,
};
pub use tdkb::{
    TDKB_HINT_MAX_BYTES, TDKB_ITER_MAX, TDKB_ITER_MIN, TdkbBlob, TdkbKey, unwrap_tdkb,
    wrap_tdkb,
};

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
