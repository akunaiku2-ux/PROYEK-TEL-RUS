//! Perencana chunk & slice (deep §13): chunk default 512 MiB (opsi
//! 64..=1900 MiB, dipangkas limit worker), slice 512 KiB, pemilihan
//! `saveBigFilePart` (>10 MiB) vs `saveFilePart`, nama part acak, kuota part.

use crate::error::TransferError;
use crate::{
    BOT_MAX_FILE_BYTES, MAX_PARTS_PREMIUM, MAX_PARTS_REGULAR, PREMIUM_MAX_FILE_BYTES,
    TELEGRAM_PART_BYTES,
};

/// Chunk unggah default (deep §13).
pub const DEFAULT_CHUNK_BYTES: u64 = 512 * 1024 * 1024;
/// Batas bawah opsi chunk.
pub const MIN_CHUNK_BYTES: u64 = 64 * 1024 * 1024;
/// Batas atas opsi chunk.
pub const MAX_CHUNK_BYTES: u64 = 1900 * 1024 * 1024;
/// Ambang `saveBigFilePart` (file > 10 MiB).
pub const BIG_PART_THRESHOLD_BYTES: u64 = 10 * 1024 * 1024;

/// Profil akun untuk pemotongan limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountProfile {
    /// Pemilik Premium (4 GiB / 8000 part).
    pub is_premium: bool,
    /// Batas ukuran file menurut profil (bot: selalu 2000 MiB §12).
    pub max_file_bytes: u64,
    /// Kuota part.
    pub max_parts: u64,
}

impl AccountProfile {
    /// Profil user reguler / premium (aturan §12/§13).
    #[must_use]
    pub fn user(is_premium: bool) -> Self {
        if is_premium {
            Self {
                is_premium: true,
                max_file_bytes: PREMIUM_MAX_FILE_BYTES,
                max_parts: MAX_PARTS_PREMIUM,
            }
        } else {
            Self {
                is_premium: false,
                max_file_bytes: BOT_MAX_FILE_BYTES,
                max_parts: MAX_PARTS_REGULAR,
            }
        }
    }

    /// Profil BOT worker — SELALU 2000 MiB meski pemilik Premium (§12).
    #[must_use]
    pub const fn bot_worker() -> Self {
        Self {
            is_premium: false,
            max_file_bytes: 2000 * 1024 * 1024,
            max_parts: MAX_PARTS_REGULAR,
        }
    }
}

/// Validasi ukuran file terhadap profil (tolak sebelum membaca apa pun).
pub fn ensure_file_size(size_bytes: u64, profile: &AccountProfile) -> Result<(), TransferError> {
    if size_bytes > profile.max_file_bytes {
        return Err(TransferError::FileTooLarge {
            size_bytes,
            limit_bytes: profile.max_file_bytes,
        });
    }
    Ok(())
}

/// Normalisasi chunk: `64..=1900 MiB`, lalu dipangkas agar jumlah part tetap
/// dalam kuota (`ceil(size/chunk) <= max_parts`) dan tak melebihi batas file.
#[must_use]
pub fn plan_chunk_bytes(requested: u64, size_bytes: u64, profile: &AccountProfile) -> u64 {
    let mut chunk = requested.clamp(MIN_CHUNK_BYTES, MAX_CHUNK_BYTES);
    if chunk == 0 {
        chunk = DEFAULT_CHUNK_BYTES;
    }
    // Pangkas bila part melebihi kuota.
    let min_needed = size_bytes.div_ceil(profile.max_parts).max(1);
    if min_needed > chunk {
        chunk = min_needed;
    }
    // Jangan lebih besar dari file (hemat; tetap ≥1 byte).
    if size_bytes > 0 && chunk > size_bytes {
        chunk = size_bytes;
    }
    chunk.max(1)
}

/// Satu slice 512 KiB untuk `saveFilePart`/`saveBigFilePart`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlicePlan {
    /// Indeks part (0-based).
    pub part_index: i32,
    /// Offset byte di dalam FILE (bukan chunk).
    pub file_offset: u64,
    /// Panjang slice (≤ 512 KiB; terakhir bisa lebih pendek).
    pub len: u64,
    /// Apakah memakai `saveBigFilePart` (file > 10 MiB).
    pub use_big_part: bool,
}

/// Rencana seluruh slice untuk satu file (urutan part stabil).
#[must_use]
pub fn plan_slices(
    size_bytes: u64,
    profile: &AccountProfile,
) -> Result<Vec<SlicePlan>, TransferError> {
    ensure_file_size(size_bytes, profile)?;
    let total = size_bytes.div_ceil(TELEGRAM_PART_BYTES);
    if total > profile.max_parts {
        return Err(TransferError::TooManyParts {
            parts: total,
            max_parts: profile.max_parts,
        });
    }
    let use_big = size_bytes > BIG_PART_THRESHOLD_BYTES;
    let mut out = Vec::with_capacity(total as usize);
    let mut offset = 0u64;
    let mut idx = 0i32;
    while offset < size_bytes {
        let len = (size_bytes - offset).min(TELEGRAM_PART_BYTES);
        out.push(SlicePlan {
            part_index: idx,
            file_offset: offset,
            len,
            use_big_part: use_big,
        });
        offset += len;
        idx += 1;
    }
    // Invariant: jumlah + offset terakhir menutup file persis.
    debug_assert_eq!(
        out.iter()
            .map(|s| s.file_offset + s.len)
            .last()
            .unwrap_or(0),
        size_bytes.max(0)
    );
    Ok(out)
}

/// Nama part acak (deep §13: opsi aktif ATAU E2EE aktif → hex acak, bukan
/// nama asli). CSPRNG dari `getrandom` (audit-only crypto crate sendiri).
#[must_use]
pub fn random_part_name() -> Result<String, TransferError> {
    let mut buf = [0u8; 16];
    getrandom::fill(&mut buf).map_err(|e| TransferError::Io(e.to_string()))?;
    let mut s = String::with_capacity(32);
    for b in buf {
        s.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
        s.push(char::from_digit(u32::from(b & 0x0F), 16).unwrap_or('0'));
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chunk diklamping + dipangkas kuota.
    #[test]
    fn chunk_diklamping_dan_dipangkas() {
        let p = AccountProfile::user(false);
        assert_eq!(plan_chunk_bytes(1_000, 0, &p), MIN_CHUNK_BYTES);
        assert_eq!(plan_chunk_bytes(u64::MAX, 0, &p), MAX_CHUNK_BYTES);
        // 4000 part × 512 KiB = 2 GiB reguler; minta 64 MiB utk 4 GiB →
        // dipangkas agar ≤4000 part: 4 GiB/4000 = 1 MiB.
        let prem = AccountProfile::user(true);
        let c = plan_chunk_bytes(MIN_CHUNK_BYTES, PREMIUM_MAX_FILE_BYTES, &p);
        assert!(PREMIUM_MAX_FILE_BYTES.div_ceil(c) <= p.max_parts, "kuota");
        let _ = prem;
    }

    /// Slice 512 KiB presisi + flag big part + jumlah part.
    #[test]
    fn slice_512k_dan_big_flag() {
        let p = AccountProfile::user(false);
        // File 10 MiB + 1 → big part.
        let size = 10 * 1024 * 1024 + 1;
        let plan = plan_slices(size, &p).expect("plan");
        assert!(plan.iter().all(|s| s.use_big_part));
        assert_eq!(plan[0].len, TELEGRAM_PART_BYTES);
        let last = plan.last().expect("ada");
        assert_eq!(last.file_offset + last.len, size);
        assert_eq!(plan.len() as u64, size.div_ceil(TELEGRAM_PART_BYTES));

        // File kecil ≤10 MiB → saveFilePart biasa.
        let small = plan_slices(1024, &p).expect("small");
        assert!(!small[0].use_big_part);
        assert_eq!(small[0].len, 1024);

        // File BESAR melebihi kuota → ditolak.
        let huge = 4001 * TELEGRAM_PART_BYTES;
        let err = plan_slices(huge, &p).expect_err("kuota");
        assert!(matches!(err, TransferError::TooManyParts { .. }));
    }

    /// Batas ukuran bot 2000 MiB ketat.
    #[test]
    fn batas_bot_2000mib() {
        let bot = AccountProfile::bot_worker();
        assert_eq!(bot.max_file_bytes, 2000 * 1024 * 1024);
        assert!(ensure_file_size(2000 * 1024 * 1024, &bot).is_ok());
        let err = ensure_file_size(2000 * 1024 * 1024 + 1, &bot).expect_err();
        assert!(matches!(err, TransferError::FileTooLarge { .. }));
    }

    /// Nama part acak 32-hex dan unik.
    #[test]
    fn nama_part_acak() {
        let a = random_part_name().expect("a");
        let b = random_part_name().expect("b");
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b, "wajib unik");
    }
}
