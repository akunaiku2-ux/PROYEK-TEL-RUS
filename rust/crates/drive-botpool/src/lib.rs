//! `drive-botpool` — pool bot Telegram, rate limit, dan lifecycle admin channel.
//!
//! Tanggung jawab (Master Prompt §12): identitas worker (token terenkripsi, tanpa
//! token mentah keluar), lifecycle promote/demote dengan admin counter 49/50 & 50/50
//! (menutup audit G2 / discussion #566), token bucket rate limit, failover
//! `FLOOD_WAIT_X` yang eksplisit, dan konsistensi penulisan part per worker.

/// Batas admin per channel Telegram (Master Prompt §12.3, ADR 0004).
pub const MAX_CHANNEL_ADMINS: u32 = 50;

/// Ambang peringatan sebelum mencapai batas admin (49 dari 50).
pub const ADMIN_QUOTA_WARN_AT: u32 = 49;

/// Batas ukuran file maksimum yang diizinkan per bot (2000 MiB, §19 Master Prompt).
pub const MAX_BOT_FILE_BYTES: u64 = 2000 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_cap_matches_telegram_limit() {
        assert_eq!(MAX_CHANNEL_ADMINS, 50);
        assert!(ADMIN_QUOTA_WARN_AT < MAX_CHANNEL_ADMINS);
    }

    #[test]
    fn bot_file_cap_is_2000_mib() {
        assert_eq!(MAX_BOT_FILE_BYTES, 2000 * 1024 * 1024);
    }
}
