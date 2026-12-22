//! KDF MTProto 2.0 (SHA-256) — derivasi `msg_key`, `aes_key`, `aes_iv`
//! sesuai rumus resmi: `msg_key_large = SHA256(auth_key[88+x .. 120+x] ||
//! plaintext + random_padding)`, `msg_key = msg_key_large[8 .. 24]`,
//! lalu `sha256_a`/`sha256_b` mengunci aes_key/aes_iv (x=0 klien→server,
//! x=8 server→klien).

use sha1::Sha1;
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::{AUTH_KEY_BYTES, CoreError, MSG_KEY_BYTES};

/// Arah pesan — menentukan geseran `x` pada derivasi kunci.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Klien ke server (`x = 0`).
    ClientToServer,
    /// Server ke klien (`x = 8`).
    ServerToClient,
}

impl Direction {
    /// Geseran `x` sesuai arah pesan.
    fn shift(self) -> usize {
        match self {
            Direction::ClientToServer => 0,
            Direction::ServerToClient => 8,
        }
    }
}

/// Pasangan kunci AES hasil derivasi (di-zeroize saat di-drop).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AesKeys {
    /// Kunci AES-256 (32 byte).
    pub aes_key: [u8; crate::AES_KEY_BYTES],
    /// IV AES-256-IGE: `iv1 || iv2` (32 byte).
    pub aes_iv: [u8; crate::AES_KEY_BYTES],
}

impl Drop for AesKeys {
    fn drop(&mut self) {
        self.aes_key.zeroize();
        self.aes_iv.zeroize();
    }
}

/// Hasil derivasi lengkap: `msg_key` + kunci AES (di-zeroize saat di-drop).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageKeys {
    /// `msg_key` 128 bit.
    pub msg_key: [u8; MSG_KEY_BYTES],
    /// Kunci AES-256 (32 byte).
    pub aes_key: [u8; crate::AES_KEY_BYTES],
    /// IV AES-256-IGE (32 byte).
    pub aes_iv: [u8; crate::AES_KEY_BYTES],
}

impl Drop for MessageKeys {
    fn drop(&mut self) {
        self.msg_key.zeroize();
        self.aes_key.zeroize();
        self.aes_iv.zeroize();
    }
}

/// `auth_key_id` = `substr(SHA1(auth_key), 8, 64)` sebagai int64 little-endian.
pub fn auth_key_id(auth_key: &[u8]) -> Result<i64, CoreError> {
    if auth_key.len() != AUTH_KEY_BYTES {
        return Err(CoreError::InvalidLength(auth_key.len()));
    }
    let hash = Sha1::digest(auth_key);
    let mut id = [0u8; 8];
    id.copy_from_slice(&hash[8..16]);
    Ok(i64::from_le_bytes(id))
}

/// Hitung `msg_key` dari auth_key + plaintext inner (salt .. padding).
pub fn compute_msg_key(
    auth_key: &[u8],
    direction: Direction,
    inner: &[u8],
) -> Result<[u8; MSG_KEY_BYTES], CoreError> {
    if auth_key.len() != AUTH_KEY_BYTES {
        return Err(CoreError::InvalidLength(auth_key.len()));
    }
    let x = direction.shift();
    let mut hasher = Sha256::new();
    hasher.update(&auth_key[88 + x..120 + x]);
    hasher.update(inner);
    let large = hasher.finalize();
    let mut msg_key = [0u8; MSG_KEY_BYTES];
    msg_key.copy_from_slice(&large[8..24]);
    Ok(msg_key)
}

/// Derivasi `aes_key`/`aes_iv` dari auth_key + `msg_key` (arah menentukan `x`).
pub fn derive_aes(
    auth_key: &[u8],
    direction: Direction,
    msg_key: &[u8; MSG_KEY_BYTES],
) -> Result<AesKeys, CoreError> {
    let (aes_key, aes_iv) = derive_aes_parts(auth_key, direction, msg_key)?;
    Ok(AesKeys { aes_key, aes_iv })
}

fn derive_aes_parts(
    auth_key: &[u8],
    direction: Direction,
    msg_key: &[u8; MSG_KEY_BYTES],
) -> Result<([u8; crate::AES_KEY_BYTES], [u8; crate::AES_KEY_BYTES]), CoreError> {
    if auth_key.len() != AUTH_KEY_BYTES {
        return Err(CoreError::InvalidLength(auth_key.len()));
    }
    let x = direction.shift();
    let mut hasher = Sha256::new();
    hasher.update(msg_key);
    hasher.update(&auth_key[x..x + 36]);
    let sha_a = hasher.finalize();
    let mut hasher = Sha256::new();
    hasher.update(&auth_key[40 + x..76 + x]);
    hasher.update(msg_key);
    let sha_b = hasher.finalize();
    let mut aes_key = [0u8; crate::AES_KEY_BYTES];
    aes_key[..8].copy_from_slice(&sha_a[0..8]);
    aes_key[8..24].copy_from_slice(&sha_b[8..24]);
    aes_key[24..32].copy_from_slice(&sha_a[24..32]);
    let mut aes_iv = [0u8; crate::AES_KEY_BYTES];
    aes_iv[..8].copy_from_slice(&sha_b[0..8]);
    aes_iv[8..24].copy_from_slice(&sha_a[8..24]);
    aes_iv[24..32].copy_from_slice(&sha_b[24..32]);
    Ok((aes_key, aes_iv))
}

/// Derivasi lengkap (`msg_key` + `aes_key` + `aes_iv`) untuk satu inner plaintext.
pub fn derive(
    auth_key: &[u8],
    direction: Direction,
    inner: &[u8],
) -> Result<MessageKeys, CoreError> {
    let msg_key = compute_msg_key(auth_key, direction, inner)?;
    let (aes_key, aes_iv) = derive_aes_parts(auth_key, direction, &msg_key)?;
    Ok(MessageKeys {
        msg_key,
        aes_key,
        aes_iv,
    })
}
