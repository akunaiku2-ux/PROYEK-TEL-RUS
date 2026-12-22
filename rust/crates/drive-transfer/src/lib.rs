//! `drive-transfer` — mesin transfer upload/download dengan resume.
//!
//! Tanggung jawab (Master Prompt §13): state machine transfer, resume **bitmask 512 KiB**
//! per file (ADR 0004), streaming zero-scratch lewat FD (`#[cfg(unix)]`), chunk planner
//! 2 GiB bot / 4 GiB premium, rollover channel otomatis, dan verifikasi
//! (hash/ukuran) sebelum menganggap blok selesai.

/// Granularitas blok resume (bitmask per 512 KiB, ADR 0004).
pub const RESUME_BLOCK_BYTES: u64 = 512 * 1024;

/// Batas ukuran file unggahan via bot (2 GiB, chunk planner §5 Master Prompt).
pub const BOT_MAX_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Batas ukuran file unggahan akun premium (4 GiB).
pub const PREMIUM_MAX_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Ukuran part upload Telegram (512 KiB).
pub const TELEGRAM_PART_BYTES: u64 = 512 * 1024;

/// Jumlah part maksimum akun reguler.
pub const MAX_PARTS_REGULAR: u64 = 4000;

/// Jumlah part maksimum akun premium.
pub const MAX_PARTS_PREMIUM: u64 = 8000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_block_is_512_kib() {
        assert_eq!(RESUME_BLOCK_BYTES, 512 * 1024);
    }

    #[test]
    fn planner_limits_are_consistent() {
        assert!(BOT_MAX_FILE_BYTES < PREMIUM_MAX_FILE_BYTES);
        assert_eq!(TELEGRAM_PART_BYTES, RESUME_BLOCK_BYTES);
        assert!(MAX_PARTS_REGULAR < MAX_PARTS_PREMIUM);
        assert!(MAX_PARTS_REGULAR * TELEGRAM_PART_BYTES <= BOT_MAX_FILE_BYTES * 2);
    }
}
