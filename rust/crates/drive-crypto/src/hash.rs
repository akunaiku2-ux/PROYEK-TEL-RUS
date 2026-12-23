//! Hashing terpisah per makna (§10.6): **BLAKE3** untuk identifikasi/dedup,
//! **SHA-256** untuk integritas. Hash BUKAN autentikasi — jangan tertukar.

use sha2::{Digest, Sha256};

/// BLAKE3 32 byte — identifikasi & deduplikasi (bukan integritas kriptografis
/// terhadap serangan pemilihan key; lihat dokumentasi BLAKE3).
pub fn blake3_of(data: &[u8]) -> [u8; 32] {
    *blake3::hash(data).as_bytes()
}

/// SHA-256 32 byte — integritas konten (plain maupun cipher; sebutkan jenis
/// data yang di-hash di setiap field database).
pub fn sha256_of(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// Hex lowercase untuk BLAKE3 (identitas dedup pada DB).
pub fn blake3_hex(data: &[u8]) -> String {
    hex_encode(&blake3_of(data))
}

/// Hex lowercase untuk SHA-256 (kolom integritas pada DB).
pub fn sha256_hex(data: &[u8]) -> String {
    hex_encode(&sha256_of(data))
}

/// Hex lowercase 64 karakter.
fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
        s.push(char::from_digit(u32::from(b & 0x0F), 16).unwrap_or('0'));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vektor SHA-256 standar: `abc`.
    #[test]
    fn sha256_vec_abc() {
        let got = sha256_hex(b"abc");
        assert_eq!(
            got,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    /// BLAKE3 hashing terkunci (anti-regresi format identitas dedup).
    #[test]
    fn blake3_vec_abc() {
        let got = blake3_hex(b"abc");
        assert_eq!(
            got,
            "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
        );
    }

    /// Hash panjang data = deterministik dan berbeda antar isi.
    #[test]
    fn hash_beda_isi_beda_hasil() {
        let a = sha256_of(b"konten-a");
        let b = sha256_of(b"konten-b");
        assert_ne!(a, b);
        assert_eq!(sha256_of(b"konten-a"), a);
    }
}
