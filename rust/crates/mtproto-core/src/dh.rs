//! Validasi parameter Diffie-Hellman sesuai dokumen resmi: `dh_prime` aman
//! 2048-bit (p dan (p−1)/2 prima via Miller–Rabin), `g ∈ {2..7}` dengan
//! syarat residu kuadrat, dan batas aman `2^1984 ≤ g_a ≤ p − 2^1984`.

use num_bigint::BigUint;
use num_traits::One;

use crate::CoreError;

/// Jumlah iterasi Miller–Rabin (≥15 minimum dokumen; 40 basis prima awal).
const MR_ROUNDS: usize = 40;
/// Batas aman eksponen publik: 2^(2048−64).
const SAFE_EXPONENT_BITS: u32 = 1984;

/// Basis Miller–Rabin: 40 prima pertama.
const MR_BASES: [u32; MR_ROUNDS] = [
    2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71, 73, 79, 83, 89, 97,
    101, 103, 107, 109, 113, 127, 131, 137, 139, 149, 151, 157, 163, 167, 173,
];

/// Validasi `dh_prime` + `g`: 2048 bit, p dan (p−1)/2 prima, `g ∈ {2..7}`
/// memenuhi syarat residu kuadrat sesuai tabel dokumen resmi.
pub fn validate_dh(prime: &BigUint, g: u32) -> Result<(), CoreError> {
    if prime.bits() != 2048 {
        return Err(CoreError::DhInsecurePrime("bukan 2048 bit"));
    }
    if !is_probable_prime(prime) {
        return Err(CoreError::DhInsecurePrime("p bukan prima"));
    }
    let half = (prime - BigUint::one()) >> 1usize;
    if !is_probable_prime(&half) {
        return Err(CoreError::DhInsecurePrime("(p-1)/2 bukan prima"));
    }
    if !(2..=7).contains(&g) {
        return Err(CoreError::DhInvalidResidue("g di luar 2..=7"));
    }
    let residue_ok = match g {
        2 => prime.clone() % 8u32 == BigUint::from(7u32),
        3 => prime.clone() % 3u32 == BigUint::from(2u32),
        4 => true,
        5 => {
            let r = prime.clone() % 5u32;
            r == BigUint::from(1u32) || r == BigUint::from(4u32)
        }
        6 => {
            let r = prime.clone() % 24u32;
            r == BigUint::from(19u32) || r == BigUint::from(23u32)
        }
        7 => {
            let r = prime.clone() % 7u32;
            r == BigUint::from(3u32) || r == BigUint::from(5u32) || r == BigUint::from(6u32)
        }
        _ => false,
    };
    if !residue_ok {
        return Err(CoreError::DhInvalidResidue(
            "syarat residu kuadrat terpatahkan",
        ));
    }
    Ok(())
}

/// Batas aman eksponen publik: `2^1984 ≤ value ≤ prime − 2^1984`
/// (meng subsumsi cek `1 < value < prime − 1`).
pub fn check_public_bounds(value: &BigUint, prime: &BigUint) -> Result<(), CoreError> {
    let limit = BigUint::one() << SAFE_EXPONENT_BITS;
    let upper = prime.clone() - &limit;
    if *value < limit || *value > upper {
        return Err(CoreError::DhGOutOfRange);
    }
    Ok(())
}

fn is_probable_prime(n: &BigUint) -> bool {
    if *n < BigUint::from(2u32) {
        return false;
    }
    if *n == BigUint::from(2u32) || *n == BigUint::from(3u32) {
        return true;
    }
    if !n.bit(0) {
        return false;
    }
    let n_minus_1 = n - BigUint::one();
    let mut d = n_minus_1.clone();
    let mut s = 0u32;
    while !d.bit(0) {
        d >>= 1usize;
        s += 1;
    }
    for &base in &MR_BASES {
        let base = BigUint::from(base);
        if base >= *n {
            continue;
        }
        let mut x = base.modpow(&d, n);
        if x == BigUint::one() || x == n_minus_1 {
            continue;
        }
        let mut composite = true;
        for _ in 0..s.saturating_sub(1) {
            x = (&x * &x) % n;
            if x == n_minus_1 {
                composite = false;
                break;
            }
        }
        if composite {
            return false;
        }
    }
    true
}
