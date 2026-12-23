//! TDKB — pembungkusan kunci konten dengan passphrase (Master Prompt §10.4).
//!
//! ```text
//! header = b"TDKB"(4) || version 0x01(1) || iterations u32 BE(4) ||
//!          salt(16) || hint_len u16 BE(2) || hint(hint_len)
//! blob   = header || nonce(12) || AES-256-GCM(PBKDF2-HMAC-SHA256(pass, salt, iters),
//!         aad = header, content_key 32B + tag 16B)
//! ```
//!
//! - Iterasi divalidasi **sebelum** PBKDF2: rentang `10_000..=10_000_000`
//!   (mencegah konfigurasi lemah maupun DoS).
//! - Header = AAD **byte-exact** — perubahan 1 pun byte gagal tag.
//! - Hint hanya penanda non-rahasia; passphrase salah → error generik
//!   [`TdkbError::PassphraseMismatch`] tanpa detail kunci.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::aes::cipher::consts::U12;
use aes_gcm::{Aes256Gcm, Nonce};
use zeroize::Zeroize;

use crate::TDKB_SALT_BYTES;
use crate::error::{TdkbError, TdkbResult};

/// Magic pembuka blob.
pub const TDKB_MAGIC: &[u8; 4] = b"TDKB";
/// Versi blob yang didukung.
pub const TDKB_VERSION: u8 = 0x01;
/// Iterasi minimum aman (ditolak di bawah ini).
pub const TDKB_ITER_MIN: u64 = 10_000;
/// Iterasi maximum aman (anti-DoS; ditolak di atas ini).
pub const TDKB_ITER_MAX: u64 = 10_000_000;
/// Panjang maksimum hint (byte) — hint TIDAK boleh memuat secret.
pub const TDKB_HINT_MAX_BYTES: usize = 256;
/// Panjang kunci konten yang dibungkus (byte).
pub const TDKB_CONTENT_KEY_BYTES: usize = 32;
/// Panjang nonce AES-GCM (byte).
const NONCE_BYTES: usize = 12;
/// Panjang tag AEAD (byte).
const TAG_BYTES: usize = 16;
/// Panjang nonce + tag + key = ukuran konten ter-encrypt.
const SEALED_BYTES: usize = TDKB_CONTENT_KEY_BYTES + TAG_BYTES;
/// Offset versi di dalam header.
const OFF_VERSION: usize = 4;
/// Offset iterasi di dalam header.
const OFF_ITER: usize = 5;
/// Offset salt di dalam header.
const OFF_SALT: usize = 9;
/// Offset hint_len di dalam header.
const OFF_HINT_LEN: usize = OFF_SALT + TDKB_SALT_BYTES;

/// Blob TDKB utuh (bukan secret: hanya ciphertext + hint non-rahasia).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TdkbBlob(Vec<u8>);

impl TdkbBlob {
    /// Referensi byte mentah (untuk penyimpanan).
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Ambil alih byte mentah.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    /// Bungkus byte mentah dari penyimpanan — struktur divalidasi saat
    /// [`unwrap_tdkb`], bukan di sini (parse sekali, pesan error tetap ketat).
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Validasi struktur dasar + baca field tanpa derivasi kunci.
    fn parse(&self) -> Result<Parsed<'_>, TdkbError> {
        if self.0.len() < OFF_HINT_LEN + 2 + NONCE_BYTES + SEALED_BYTES {
            return Err(TdkbError::MalformedBlob);
        }
        if &self.0[..4] != TDKB_MAGIC {
            return Err(TdkbError::BadMagic);
        }
        if self.0[OFF_VERSION] != TDKB_VERSION {
            return Err(TdkbError::UnsupportedVersion {
                got: self.0[OFF_VERSION],
            });
        }
        let iter_raw = u32::from_be_bytes([
            self.0[OFF_ITER],
            self.0[OFF_ITER + 1],
            self.0[OFF_ITER + 2],
            self.0[OFF_ITER + 3],
        ]);
        let iterations = u64::from(iter_raw);
        if !(TDKB_ITER_MIN..=TDKB_ITER_MAX).contains(&iterations) {
            return Err(TdkbError::IterationsOutOfRange {
                got: iterations,
                min: TDKB_ITER_MIN,
                max: TDKB_ITER_MAX,
            });
        }
        let hint_len =
            u16::from_be_bytes([self.0[OFF_HINT_LEN], self.0[OFF_HINT_LEN + 1]]) as usize;
        if hint_len > TDKB_HINT_MAX_BYTES {
            return Err(TdkbError::HintTooLong {
                max: TDKB_HINT_MAX_BYTES,
            });
        }
        let header_len = OFF_HINT_LEN + 2 + hint_len;
        if self.0.len() != header_len + NONCE_BYTES + SEALED_BYTES {
            return Err(TdkbError::MalformedBlob);
        }
        Ok(Parsed {
            iterations,
            salt: &self.0[OFF_SALT..OFF_SALT + TDKB_SALT_BYTES],
            header: &self.0[..header_len],
            nonce: &self.0[header_len..header_len + NONCE_BYTES],
            sealed: &self.0[header_len + NONCE_BYTES..],
        })
    }
}

/// Hasil parse struktural (referensi ke dalam blob).
struct Parsed<'a> {
    iterations: u64,
    salt: &'a [u8],
    header: &'a [u8],
    nonce: &'a [u8],
    sealed: &'a [u8],
}

/// Turunkan kunci tersembunyi — hanya setelah iterasi tervalidasi.
fn derive_key(passphrase: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut key = [0u8; TDKB_CONTENT_KEY_BYTES];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(passphrase, salt, iterations, &mut key);
    key
}

/// Bungkus kunci konten 32 byte dengan passphrase (salt deterministik dari
/// pemanggil — tes; produksi pakai [`wrap_tdkb_random_salt`]).
pub fn wrap_tdkb(
    passphrase: &[u8],
    content_key: &[u8; TDKB_CONTENT_KEY_BYTES],
    iterations: u32,
    hint: &str,
    salt: [u8; TDKB_SALT_BYTES],
) -> TdkbResult<TdkbBlob> {
    let iter_u64 = u64::from(iterations);
    if !(TDKB_ITER_MIN..=TDKB_ITER_MAX).contains(&iter_u64) {
        return Err(TdkbError::IterationsOutOfRange {
            got: iter_u64,
            min: TDKB_ITER_MIN,
            max: TDKB_ITER_MAX,
        });
    }
    let hint_bytes = hint.as_bytes();
    if hint_bytes.len() > TDKB_HINT_MAX_BYTES {
        return Err(TdkbError::HintTooLong {
            max: TDKB_HINT_MAX_BYTES,
        });
    }
    let mut header = Vec::with_capacity(OFF_HINT_LEN + 2 + hint_bytes.len());
    header.extend_from_slice(TDKB_MAGIC);
    header.push(TDKB_VERSION);
    header.extend_from_slice(&iterations.to_be_bytes());
    header.extend_from_slice(&salt);
    header.extend_from_slice(&(hint_bytes.len() as u16).to_be_bytes());
    header.extend_from_slice(hint_bytes);

    let derived = derive_key(passphrase, &salt, iterations);
    let cipher = Aes256Gcm::new_from_slice(&derived).map_err(|_| TdkbError::AuthTagMismatch)?;
    let mut nonce_bytes = [0u8; NONCE_BYTES];
    getrandom::fill(&mut nonce_bytes).map_err(|e| TdkbError::Entropy(e.to_string()))?;
    let nonce =
        <&Nonce<U12>>::try_from(&nonce_bytes[..]).map_err(|_| TdkbError::AuthTagMismatch)?;
    let sealed = cipher
        .encrypt(
            nonce,
            Payload {
                msg: content_key,
                aad: &header,
            },
        )
        .map_err(|_| TdkbError::AuthTagMismatch)?;
    derived_zeroize(derived);
    let mut blob = header;
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&sealed);
    Ok(TdkbBlob(blob))
}

/// Zeroize kunci turunan setelah pakai.
fn derived_zeroize(mut key: [u8; 32]) {
    key.zeroize();
}

/// Salt acak 16 byte dari CSPRNG OS.
pub fn random_tdkb_salt() -> Result<[u8; TDKB_SALT_BYTES], TdkbError> {
    let mut salt = [0u8; TDKB_SALT_BYTES];
    getrandom::fill(&mut salt).map_err(|e| TdkbError::Entropy(e.to_string()))?;
    Ok(salt)
}

/// Bungkus dengan salt acak (jalur produksi).
pub fn wrap_tdkb_random_salt(
    passphrase: &[u8],
    content_key: &[u8; TDKB_CONTENT_KEY_BYTES],
    iterations: u32,
    hint: &str,
) -> TdkbResult<TdkbBlob> {
    let salt = random_tdkb_salt()?;
    wrap_tdkb(passphrase, content_key, iterations, hint, salt)
}

/// Buka blob: validasi struktur & iterasi dulu, lalu PBKDF2 + GCM.
///
/// Passphrase salah ATAU konten dimodifikasi → [`TdkbError::PassphraseMismatch`]
/// (generik — tidak membocorkan status kunci).
pub fn unwrap_tdkb(passphrase: &[u8], blob: &TdkbBlob) -> TdkbResult<[u8; 32]> {
    let parsed = blob.parse()?;
    let iterations =
        u32::try_from(parsed.iterations).map_err(|_| TdkbError::IterationsOutOfRange {
            got: parsed.iterations,
            min: TDKB_ITER_MIN,
            max: TDKB_ITER_MAX,
        })?;
    let derived = derive_key(passphrase, parsed.salt, iterations);
    let cipher = Aes256Gcm::new_from_slice(&derived).map_err(|_| TdkbError::AuthTagMismatch)?;
    let nonce = <&Nonce<U12>>::try_from(parsed.nonce).map_err(|_| TdkbError::MalformedBlob)?;
    let plain = cipher
        .decrypt(
            nonce,
            Payload {
                msg: parsed.sealed,
                aad: parsed.header,
            },
        )
        .map_err(|_| TdkbError::PassphraseMismatch)?;
    derived_zeroize(derived);
    let mut key = [0u8; TDKB_CONTENT_KEY_BYTES];
    if plain.len() != TDKB_CONTENT_KEY_BYTES {
        return Err(TdkbError::MalformedBlob);
    }
    key.copy_from_slice(&plain);
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Header ter-encode persis sesuai spesifikasi byte layout.
    #[test]
    fn header_layout_byte_exact() {
        let key = [7u8; 32];
        let salt = [9u8; 16];
        let blob = wrap_tdkb(b"pass", &key, 10_000, "hint", salt).unwrap();
        let bytes = blob.as_bytes();
        assert_eq!(&bytes[..4], b"TDKB");
        assert_eq!(bytes[4], 1);
        assert_eq!(
            u32::from_be_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]),
            10_000
        );
        assert_eq!(&bytes[9..25], &[9u8; 16]);
        assert_eq!(u16::from_be_bytes([bytes[25], bytes[26]]), 4);
        assert_eq!(&bytes[27..31], b"hint");
    }

    /// Rentang iterasi ketat di sisi wrap.
    #[test]
    fn iter_bounds_wrap() {
        let key = [1u8; 32];
        let salt = [2u8; 16];
        assert!(matches!(
            wrap_tdkb(b"p", &key, 9_999, "", salt),
            Err(TdkbError::IterationsOutOfRange { .. })
        ));
        assert!(matches!(
            wrap_tdkb(b"p", &key, 10_000_001, "", salt),
            Err(TdkbError::IterationsOutOfRange { .. })
        ));
    }

    /// Rentang iterasi ketat di sisi unwrap (header yang dimanipulasi).
    #[test]
    fn iter_bounds_unwrap_header_tamper() {
        let key = [3u8; 32];
        let salt = [4u8; 16];
        let blob = wrap_tdkb(b"p", &key, 10_000, "", salt).unwrap();
        let mut bytes = blob.into_bytes();
        // Ubah iterasi jadi 1 (di bawah minimum) — ditolak SEBELUM PBKDF2.
        bytes[5..9].copy_from_slice(&1u32.to_be_bytes());
        let tampered = TdkbBlob(bytes);
        assert!(matches!(
            unwrap_tdkb(b"p", &tampered),
            Err(TdkbError::IterationsOutOfRange { got: 1, .. })
        ));
    }

    /// Hint melebihi batas ditolak.
    #[test]
    fn hint_cap() {
        let key = [5u8; 32];
        let salt = [6u8; 16];
        let long_hint = "x".repeat(TDKB_HINT_MAX_BYTES + 1);
        assert!(matches!(
            wrap_tdkb(b"p", &key, 10_000, &long_hint, salt),
            Err(TdkbError::HintTooLong { .. })
        ));
    }

    /// Magic/versi salah ditolak.
    #[test]
    fn bad_magic_version() {
        let mut no_magic = TdkbBlob(vec![0u8; 200]);
        no_magic.0[..4].copy_from_slice(b"XXXX");
        assert_eq!(unwrap_tdkb(b"p", &no_magic), Err(TdkbError::BadMagic));
        let mut bad_ver = TdkbBlob(vec![0u8; 200]);
        bad_ver.0[..4].copy_from_slice(b"TDKB");
        bad_ver.0[4] = 9;
        assert!(matches!(
            unwrap_tdkb(b"p", &bad_ver),
            Err(TdkbError::UnsupportedVersion { got: 9 })
        ));
    }
}
