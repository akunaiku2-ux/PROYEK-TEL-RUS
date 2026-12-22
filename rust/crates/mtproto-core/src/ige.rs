//! AES-256-IGE — mode enkripsi resmi untuk payload MTProto (blok 16 byte,
//! IV 32 byte = `iv1 || iv2`, lihat dokumentasi resmi §"MTProto 2.0").
//!
//! Implementasi in-place di atas primitive `aes` (RustCrypto); digunakan untuk
//! both arah: enkripsi payload keluar, dekripsi payload masuk.

use aes::cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use aes::{Aes256, Block};

use crate::{AES_BLOCK_BYTES, AES_KEY_BYTES, CoreError};

/// Panjang IV AES-256-IGE = iv1 || iv2 (byte).
pub const IGE_IV_BYTES: usize = 2 * AES_BLOCK_BYTES;

fn check_args(key: &[u8], iv: &[u8], data: &[u8]) -> Result<(), CoreError> {
    if key.len() != AES_KEY_BYTES {
        return Err(CoreError::InvalidLength(key.len()));
    }
    if iv.len() != IGE_IV_BYTES {
        return Err(CoreError::InvalidLength(iv.len()));
    }
    if !data.len().is_multiple_of(AES_BLOCK_BYTES) {
        return Err(CoreError::IgeNotBlockAligned(data.len()));
    }
    Ok(())
}

fn xor16(a: &[u8; AES_BLOCK_BYTES], b: &[u8; AES_BLOCK_BYTES]) -> [u8; AES_BLOCK_BYTES] {
    std::array::from_fn(|i| a[i] ^ b[i])
}

/// Enkripsi in-place AES-256-IGE: `C_i = E(P_i XOR C_{i-1}) XOR P_{i-1}`
/// dengan `C_0 = iv1`, `P_0 = iv2`.
///
/// `data` harus kelipatan 16 byte; key 32 byte; iv 32 byte.
pub fn encrypt(key: &[u8], iv: &[u8], data: &mut [u8]) -> Result<(), CoreError> {
    check_args(key, iv, data)?;
    let mut key_bytes = [0u8; AES_KEY_BYTES];
    key_bytes.copy_from_slice(key);
    let cipher = Aes256::new(&Array::from(key_bytes));
    let mut prev_c = [0u8; AES_BLOCK_BYTES];
    let mut prev_p = [0u8; AES_BLOCK_BYTES];
    prev_c.copy_from_slice(&iv[0..AES_BLOCK_BYTES]);
    prev_p.copy_from_slice(&iv[AES_BLOCK_BYTES..IGE_IV_BYTES]);
    for chunk in data.as_chunks_mut::<AES_BLOCK_BYTES>().0 {
        let mut plain = [0u8; AES_BLOCK_BYTES];
        plain.copy_from_slice(chunk);
        let mixed = xor16(&plain, &prev_c);
        let mut block = Block::from(mixed);
        cipher.encrypt_block(&mut block);
        let mut enc = [0u8; AES_BLOCK_BYTES];
        enc.copy_from_slice(&block);
        let out = xor16(&enc, &prev_p);
        chunk.copy_from_slice(&out);
        prev_c = out;
        prev_p = plain;
    }
    Ok(())
}

/// Dekripsi in-place AES-256-IGE: `P_i = D(C_i XOR P_{i-1}) XOR C_{i-1}`
/// dengan `P_0 = iv2`, `C_0 = iv1` (kebalikan dari [`encrypt`]).
pub fn decrypt(key: &[u8], iv: &[u8], data: &mut [u8]) -> Result<(), CoreError> {
    check_args(key, iv, data)?;
    let mut key_bytes = [0u8; AES_KEY_BYTES];
    key_bytes.copy_from_slice(key);
    let cipher = Aes256::new(&Array::from(key_bytes));
    let mut prev_c = [0u8; AES_BLOCK_BYTES];
    let mut prev_p = [0u8; AES_BLOCK_BYTES];
    prev_c.copy_from_slice(&iv[0..AES_BLOCK_BYTES]);
    prev_p.copy_from_slice(&iv[AES_BLOCK_BYTES..IGE_IV_BYTES]);
    for chunk in data.as_chunks_mut::<AES_BLOCK_BYTES>().0 {
        let mut enc_block = [0u8; AES_BLOCK_BYTES];
        enc_block.copy_from_slice(chunk);
        let mixed = xor16(&enc_block, &prev_p);
        let mut block = Block::from(mixed);
        cipher.decrypt_block(&mut block);
        let mut dec = [0u8; AES_BLOCK_BYTES];
        dec.copy_from_slice(&block);
        let out = xor16(&dec, &prev_c);
        chunk.copy_from_slice(&out);
        prev_c = enc_block;
        prev_p = out;
    }
    Ok(())
}
