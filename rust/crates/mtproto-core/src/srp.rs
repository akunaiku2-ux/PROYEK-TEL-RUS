//! SRP-6a untuk verifikasi password 2FA — core.telegram.org/api/srp.
//!
//! Seluruh angka yang digabung ke fungsi hash ditulis big-endian dan
//! dipadatkan ke 2048 bit sesuai ketentuan halaman resmi.

use num_bigint::BigUint;
use num_traits::Zero;
use pbkdf2::pbkdf2_hmac;
use sha2::{Digest, Sha256, Sha512};

use crate::CoreError;
use crate::dh;

/// Iterasi PBKDF2-HMAC-SHA512 pada `passwordKdfAlgoSHA256SHA256PBKDF2...`.
const PBKDF2_ITERATIONS: u32 = 100_000;
/// Lebar bilangan besar-endian saat masuk fungsi hash (2048 bit).
const NUMBER_BYTES: usize = 256;

/// Turunan lengkap sisi klien SRP-6a (semua nilai cocok vektor resmi).
pub struct SrpDerivatives {
    /// `PH1(password, salt1, salt2)`.
    pub ph1: [u8; 32],
    /// `x = PH2(password, salt1, salt2)`.
    pub x: [u8; 32],
    /// `v = g^x mod p` (verifier — milik server, diverifikasi di tes).
    pub verifier: Vec<u8>,
    /// `k = H(p | g)` dengan angka BE 2048-bit.
    pub k: [u8; 32],
    /// `g_a = g^a mod p`.
    pub g_a: Vec<u8>,
    /// `u = H(g_a | g_b)`.
    pub u: [u8; 32],
    /// `S` — kunci bersama SRP.
    pub s: Vec<u8>,
    /// `K = H(S)`.
    pub session_key: [u8; 32],
    /// `M1` — bukti password untuk `inputCheckPasswordSRP`.
    pub m1: [u8; 32],
}

impl std::fmt::Debug for SrpDerivatives {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SrpDerivatives")
            .field("ph1", &"[redacted]")
            .field("x", &"[redacted]")
            .field("verifier", &"[redacted]")
            .field("k", &self.k)
            .field("g_a", &self.g_a)
            .field("u", &self.u)
            .field("s", &"[redacted]")
            .field("session_key", &"[redacted]")
            .field("m1", &self.m1)
            .finish()
    }
}

impl Drop for SrpDerivatives {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.ph1.zeroize();
        self.x.zeroize();
        self.verifier.zeroize();
        self.session_key.zeroize();
        self.s.zeroize();
    }
}

/// Hitung seluruh turunan sisi klien SRP-6a sesuai `api/srp`.
///
/// `p` wajib prima aman 2048-bit dan `g ∈ {2..7}` (divalidasi ulang lewat
/// [`dh::validate_dh`]); `a` adalah entropi klien (≤ 2048-bit) yang
/// disuntikkan pemanggil; `g_b` adalah `srp_B` dari `account.password`.
pub fn client_derivatives(
    password: &[u8],
    salt1: &[u8],
    salt2: &[u8],
    g: u32,
    p_bytes: &[u8],
    g_b: &[u8],
    a: &[u8],
) -> Result<SrpDerivatives, CoreError> {
    if p_bytes.len() != NUMBER_BYTES {
        return Err(CoreError::Srp("p harus 2048 bit"));
    }
    if a.is_empty() || a.len() > NUMBER_BYTES {
        return Err(CoreError::Srp("a di luar rentang"));
    }
    let p = BigUint::from_bytes_be(p_bytes);
    dh::validate_dh(&p, g)?;
    let g_b_int = BigUint::from_bytes_be(g_b);
    if g_b_int.is_zero() || g_b_int >= p {
        return Err(CoreError::Srp("g_b di luar rentang"));
    }
    let g_int = BigUint::from(g);
    let a_int = BigUint::from_bytes_be(a);
    // PH1 = SH(SH(password, salt1), salt2)
    let inner = sh(password, salt1);
    let ph1 = sh(&inner, salt2);
    // x = SH(PBKDF2-HMAC-SHA512(PH1, salt1, 100000), salt2)
    let mut rehashed = [0u8; 64];
    pbkdf2_hmac::<Sha512>(&ph1, salt1, PBKDF2_ITERATIONS, &mut rehashed);
    let x = sh(&rehashed, salt2);
    let x_int = BigUint::from_bytes_be(&x);
    // v = g^x mod p
    let verifier = g_int.modpow(&x_int, &p);
    // k = H(p | g)
    let k = sha256_two(&number_bytes(&p), &number_bytes(&g_int));
    let k_int = BigUint::from_bytes_be(&k);
    // g_a = g^a mod p; u = H(g_a | g_b)
    let g_a_int = g_int.modpow(&a_int, &p);
    let u = sha256_two(&number_bytes(&g_a_int), &number_bytes(&g_b_int));
    let u_int = BigUint::from_bytes_be(&u);
    let g_b_bytes = number_bytes(&g_b_int);
    // t = (g_b - k*v) mod p; S = t^(a + u*x) mod p
    let k_v = (&k_int * &verifier) % &p;
    let t = if g_b_int >= k_v {
        g_b_int - k_v
    } else {
        g_b_int + p.clone() - k_v
    };
    let exponent = a_int + &u_int * &x_int;
    let s = t.modpow(&exponent, &p);
    let session_key = sha256(&number_bytes(&s));
    // M1 = H(H(p) xor H(g) | H(salt1) | H(salt2) | g_a | g_b | K)
    let mut head = sha256(&number_bytes(&p));
    let g_hash = sha256(&number_bytes(&g_int));
    for (byte, g_byte) in head.iter_mut().zip(g_hash.iter()) {
        *byte ^= g_byte;
    }
    let mut hasher = Sha256::new();
    hasher.update(head);
    hasher.update(sha256(salt1));
    hasher.update(sha256(salt2));
    hasher.update(number_bytes(&g_a_int));
    hasher.update(g_b_bytes);
    hasher.update(session_key);
    let m1 = finalize32(hasher);
    Ok(SrpDerivatives {
        ph1,
        x,
        verifier: number_bytes(&verifier),
        k,
        g_a: number_bytes(&g_a_int),
        u,
        s: number_bytes(&s),
        session_key,
        m1,
    })
}

/// `SH(data, salt) = H(salt | data | salt)` dengan H = SHA-256.
fn sh(data: &[u8], salt: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(data);
    hasher.update(salt);
    finalize32(hasher)
}

fn sha256(data: &[u8]) -> [u8; 32] {
    finalize32(Sha256::new().chain_update(data))
}

fn sha256_two(a: &[u8], b: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(a);
    hasher.update(b);
    finalize32(hasher)
}

fn finalize32(hasher: Sha256) -> [u8; 32] {
    let out = hasher.finalize();
    let mut result = [0u8; 32];
    result.copy_from_slice(&out);
    result
}

/// Angka big-endian dipadatkan ke 2048 bit untuk digabung ke hash.
fn number_bytes(value: &BigUint) -> Vec<u8> {
    let raw = value.to_bytes_be();
    if raw.len() >= NUMBER_BYTES {
        return raw;
    }
    let mut out = vec![0u8; NUMBER_BYTES - raw.len()];
    out.extend_from_slice(&raw);
    out
}
