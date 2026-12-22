//! Kunci RSA resmi Telegram (dari `schemas/telegram_rsa_keys.json`) dan
//! `RSA_PAD` — varian OAEP+ dari dokumen resmi §4.1.
//!
//! Sisi klien hanya melakukan enkripsi publik; operasi privat
//! ([`rsa_decrypt_private`]) disediakan untuk mock server pada test dan
//! implementasi server.

use std::sync::OnceLock;

use num_bigint::BigUint;
use serde::Deserialize;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::ige;
use crate::{CoreError, AES_KEY_BYTES};

/// Berkas kunci resmi (disematkan saat kompilasi).
const KEYS_JSON: &str = include_str!("../../../../schemas/telegram_rsa_keys.json");
/// Panjang maksimum `data` untuk RSA_PAD (byte).
const PAD_DATA_MAX: usize = 144;
/// Panjang `data_with_padding` (byte).
const PAD_BLOCK: usize = 192;
/// Panjang RSA modulus (byte).
const MODULUS_BYTES: usize = 256;

#[derive(Deserialize)]
struct KeysFile {
    keys: Vec<KeyEntry>,
}

#[derive(Deserialize)]
struct KeyEntry {
    n_hex: String,
    e_hex: String,
    fingerprint_hex: String,
}

/// Pasangan kunci publik RSA Telegram.
#[derive(Debug, Clone)]
pub struct RsaKey {
    /// Modulus 2048-bit.
    pub modulus: BigUint,
    /// Eksponen publik (biasanya 65537).
    pub exponent: BigUint,
    /// Fingerprint = int64 little-endian dari SHA1(bare `n‖e`)[12..20].
    pub fingerprint: i64,
}

/// Kumpulan kunci RSA yang dikenal klien.
#[derive(Debug, Clone, Default)]
pub struct Keyring {
    keys: Vec<RsaKey>,
}

static PRODUCTION: OnceLock<Keyring> = OnceLock::new();

impl Keyring {
    /// Parse berkas kunci JSON; setiap kunci diverifikasi ulang fingerprint-nya.
    pub fn from_json(json: &str) -> Result<Self, CoreError> {
        let parsed = serde_json::from_str::<KeysFile>(json);
        let file = match parsed {
            Ok(file) => file,
            Err(_) => return Err(CoreError::InvalidRsaKey("json")),
        };
        if file.keys.is_empty() {
            return Err(CoreError::InvalidRsaKey("daftar kosong"));
        }
        let mut keys = Vec::with_capacity(file.keys.len());
        for entry in &file.keys {
            let n_bytes = hex_bytes(&entry.n_hex)?;
            let e_bytes = hex_bytes(&entry.e_hex)?;
            let expected = hex_bytes(&entry.fingerprint_hex)?;
            if n_bytes.len() != MODULUS_BYTES || expected.len() != 8 {
                return Err(CoreError::InvalidRsaKey("panjang n/fingerprint"));
            }
            let modulus = BigUint::from_bytes_be(&n_bytes);
            let exponent = BigUint::from_bytes_be(&e_bytes);
            if exponent == BigUint::from(0u32) || modulus == BigUint::from(0u32) {
                return Err(CoreError::InvalidRsaKey("n/e nol"));
            }
            let fingerprint = fingerprint(&modulus, &exponent);
            let mut expected_id = [0u8; 8];
            expected_id.copy_from_slice(&expected);
            if fingerprint != i64::from_le_bytes(expected_id) {
                return Err(CoreError::InvalidRsaKey("fingerprint"));
            }
            keys.push(RsaKey {
                modulus,
                exponent,
                fingerprint,
            });
        }
        Ok(Self { keys })
    }

    /// Kunci resmi produksi + test DC (disematkan dari skema).
    pub fn production() -> &'static Keyring {
        PRODUCTION.get_or_init(|| match Keyring::from_json(KEYS_JSON) {
            Ok(keyring) => keyring,
            Err(_) => Keyring { keys: Vec::new() },
        })
    }

    /// Pilih kunci pertama yang fingerprint-nya ditawarkan server.
    pub fn select(&self, offered: &[i64]) -> Option<&RsaKey> {
        self.keys
            .iter()
            .find(|key| offered.contains(&key.fingerprint))
    }

    /// Jumlah kunci dalam keyring.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Benarkah keyring kosong.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

/// `fingerprint = SHA1( bytes(n) ‖ bytes(e) )[12..20]` sebagai int64 LE —
/// aturan bare type `rsa_public_key` (terverifikasi terhadap sampel resmi).
pub fn fingerprint(modulus: &BigUint, exponent: &BigUint) -> i64 {
    let mut data = tl_number(modulus);
    data.extend_from_slice(&tl_number(exponent));
    let hash = Sha1::digest(&data);
    let mut id = [0u8; 8];
    id.copy_from_slice(&hash[12..20]);
    i64::from_le_bytes(id)
}

/// Enkripsi `data` (≤144 byte) dengan RSA_PAD §4.1 memakai `random`
/// (sediakan ≥512 byte; setiap percobaan ulang memakai 32 byte).
pub fn rsa_pad(key: &RsaKey, data: &[u8], random: &[u8]) -> Result<Vec<u8>, CoreError> {
    if data.len() > PAD_DATA_MAX {
        return Err(CoreError::SizeLimit {
            got: data.len(),
            max: PAD_DATA_MAX,
        });
    }
    let pad_len = PAD_BLOCK - data.len();
    if random.len() < pad_len + AES_KEY_BYTES {
        return Err(CoreError::Truncated {
            needed: pad_len + AES_KEY_BYTES,
            available: random.len(),
        });
    }
    let mut data_with_padding = Vec::with_capacity(PAD_BLOCK);
    data_with_padding.extend_from_slice(data);
    data_with_padding.extend_from_slice(&random[..pad_len]);
    let reversed: Vec<u8> = data_with_padding.iter().rev().copied().collect();
    let mut cursor = pad_len;
    loop {
        if random.len() < cursor + AES_KEY_BYTES {
            return Err(CoreError::Truncated {
                needed: cursor + AES_KEY_BYTES,
                available: random.len(),
            });
        }
        let temp_key = &random[cursor..cursor + AES_KEY_BYTES];
        cursor += AES_KEY_BYTES;
        let mut hasher = Sha256::new();
        hasher.update(temp_key);
        hasher.update(&data_with_padding);
        let hash = hasher.finalize();
        let mut data_with_hash = reversed.clone();
        data_with_hash.extend_from_slice(&hash);
        let mut aes_encrypted = data_with_hash;
        ige::encrypt(temp_key, &[0u8; AES_KEY_BYTES], &mut aes_encrypted)?;
        let mut hasher = Sha256::new();
        hasher.update(&aes_encrypted);
        let sha_encrypted = hasher.finalize();
        let mut key_aes = Vec::with_capacity(MODULUS_BYTES);
        for i in 0..AES_KEY_BYTES {
            key_aes.push(temp_key[i] ^ sha_encrypted[i]);
        }
        key_aes.extend_from_slice(&aes_encrypted);
        let value = BigUint::from_bytes_be(&key_aes);
        if value >= key.modulus {
            continue;
        }
        let cipher = value.modpow(&key.exponent, &key.modulus);
        return pad_left(&cipher.to_bytes_be());
    }
}

/// Balikan operasi RSA_PAD tanpa kunci privat (input `key_aes_encrypted`
/// 256 byte hasil dekripsi RSA) → `data_with_padding` 192 byte setelah
/// verifikasi hash.
pub fn rsa_unpad(key_aes: &[u8]) -> Result<Vec<u8>, CoreError> {
    if key_aes.len() != MODULUS_BYTES {
        return Err(CoreError::InvalidLength(key_aes.len()));
    }
    let mut aes_encrypted = key_aes[AES_KEY_BYTES..].to_vec();
    let mut hasher = Sha256::new();
    hasher.update(&aes_encrypted);
    let sha_encrypted = hasher.finalize();
    let mut temp_key = [0u8; AES_KEY_BYTES];
    for i in 0..AES_KEY_BYTES {
        temp_key[i] = key_aes[i] ^ sha_encrypted[i];
    }
    ige::decrypt(&temp_key, &[0u8; AES_KEY_BYTES], &mut aes_encrypted)?;
    if aes_encrypted.len() != PAD_BLOCK + AES_KEY_BYTES {
        return Err(CoreError::InvalidLength(aes_encrypted.len()));
    }
    let (reversed, hash) = aes_encrypted.split_at(PAD_BLOCK);
    let mut data_with_padding = reversed.iter().rev().copied().collect::<Vec<u8>>();
    let mut hasher = Sha256::new();
    hasher.update(&temp_key);
    hasher.update(&data_with_padding);
    let expected = hasher.finalize();
    if expected.as_slice().ct_eq(hash).unwrap_u8() != 1 {
        return Err(CoreError::RsaPad("hash"));
    }
    data_with_padding.shrink_to_fit();
    Ok(data_with_padding)
}

/// Operasi RSA privat `m^d mod n` (256 byte big-endian) — untuk mock server
/// pada test dan implementasi server.
pub fn rsa_decrypt_private(
    modulus: &BigUint,
    private_exponent: &BigUint,
    data: &[u8],
) -> Result<Vec<u8>, CoreError> {
    if data.is_empty() || data.len() > MODULUS_BYTES {
        return Err(CoreError::InvalidLength(data.len()));
    }
    let value = BigUint::from_bytes_be(data);
    if value >= *modulus {
        return Err(CoreError::RsaCiphertextTooLarge);
    }
    let plain = value.modpow(private_exponent, modulus);
    pad_left(&plain.to_bytes_be())
}

fn pad_left(bytes: &[u8]) -> Result<Vec<u8>, CoreError> {
    if bytes.len() > MODULUS_BYTES {
        return Err(CoreError::SizeLimit {
            got: bytes.len(),
            max: MODULUS_BYTES,
        });
    }
    let mut out = vec![0u8; MODULUS_BYTES - bytes.len()];
    out.extend_from_slice(bytes);
    Ok(out)
}

fn tl_number(value: &BigUint) -> Vec<u8> {
    let be = value.to_bytes_be();
    let mut out = if be.len() < 254 {
        vec![be.len() as u8]
    } else {
        let len = be.len() as u32;
        vec![
            254,
            (len & 0xFF) as u8,
            ((len >> 8) & 0xFF) as u8,
            ((len >> 16) & 0xFF) as u8,
        ]
    };
    out.extend_from_slice(&be);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    out
}

fn hex_bytes(text: &str) -> Result<Vec<u8>, CoreError> {
    if !text.len().is_multiple_of(2) {
        return Err(CoreError::InvalidRsaKey("hex genap"));
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_value(bytes[i])?;
        let lo = hex_value(bytes[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
}

fn hex_value(byte: u8) -> Result<u8, CoreError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(CoreError::InvalidRsaKey("hex digit")),
    }
}
