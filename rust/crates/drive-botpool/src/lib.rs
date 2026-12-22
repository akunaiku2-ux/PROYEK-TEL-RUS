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

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(MAX_CHANNEL_ADMINS == 50);
    assert!(ADMIN_QUOTA_WARN_AT < MAX_CHANNEL_ADMINS);
    assert!(MAX_BOT_FILE_BYTES == 2000 * 1024 * 1024);
};
