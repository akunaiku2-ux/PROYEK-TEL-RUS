//! Faktorisasi `pq` proof-of-work — algoritma Brent rho.
//!
//! Deterministik tanpa RNG: `F(x) = x² + c mod pq` dengan `c = 1, 2, 3, …`
//! dan anggaran langkah dibatasi agar input jahat tidak menggantung.

use crate::CoreError;

/// Anggaran langkah maksimum per nilai `c` (melindungi dari `pq` prima/jahat).
const STEP_BUDGET: u128 = 1 << 20;
/// Percobaan nilai `c` sebelum menyerah.
const MAX_ATTEMPTS: u128 = 100;

/// Faktorisasi `pq = p × q` (dua prima ganjil berbeda, `pq ≤ u64::MAX`)
/// memakai Brent rho. Mengembalikan `(p, q)` dengan `p < q`.
pub fn factor_pq(pq: u128) -> Result<(u64, u64), CoreError> {
    if !(15..=u64::MAX as u128).contains(&pq) {
        return Err(CoreError::PqFactorizationFailed);
    }
    let mut c = 1u128;
    while c <= MAX_ATTEMPTS {
        if let Some(factor) = brent(pq, c) {
            if factor > 1 && factor < pq {
                let other = pq / factor;
                if factor != other
                    && !factor.is_multiple_of(2)
                    && !other.is_multiple_of(2)
                    && factor * other == pq
                {
                    let lo = factor.min(other);
                    let hi = factor.max(other);
                    return Ok((lo as u64, hi as u64));
                }
            }
        }
        c += 1;
    }
    Err(CoreError::PqFactorizationFailed)
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// Brent rho satu kali dengan konstanta `c`; `None` bila gagal/anggaran habis.
fn brent(n: u128, c: u128) -> Option<u128> {
    let mut y = 2u128;
    let mut r = 1u128;
    let mut q = 1u128;
    let mut g = 1u128;
    let mut x = y;
    let mut ys = y;
    let mut steps = 0u128;
    while g == 1 {
        x = y;
        for _ in 0..r {
            y = (y * y + c) % n;
            steps += 1;
            if steps > STEP_BUDGET {
                return None;
            }
        }
        let mut k = 0u128;
        while k < r && g == 1 {
            ys = y;
            let m = (r - k).min(128);
            for _ in 0..m {
                y = (y * y + c) % n;
                steps += 1;
                if steps > STEP_BUDGET {
                    return None;
                }
            }
            let diff = if x >= y { x - y } else { y - x };
            q = (q * diff) % n;
            g = gcd(q, n);
            k += m;
        }
        r *= 2;
    }
    if g == n {
        loop {
            ys = (ys * ys + c) % n;
            let diff = if x >= ys { x - ys } else { ys - x };
            g = gcd(diff, n);
            if g > 1 || steps > STEP_BUDGET {
                break;
            }
            steps += 1;
        }
    }
    if g > 1 && g < n {
        Some(g)
    } else {
        None
    }
}
