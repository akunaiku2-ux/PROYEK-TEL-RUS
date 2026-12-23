//! Error typed `drive-botpool` (Master Prompt §11 HC: tanpa string telanjang).

use thiserror::Error;

/// Kegagalan operasi pool bot.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BotPoolError {
    /// Worker tidak dikenal pool.
    #[error("worker tidak dikenal: {0}")]
    UnknownWorker(String),

    /// Channel sudah menyentuh batas 50 admin Telegram — promote DITOLAK.
    #[error("batas admin channel tercapai (50) — promote ditolak")]
    AdminCapReached,

    /// Transisi state tidak valid (mis. keluar dari state terminal).
    #[error("transisi state tidak valid: {from} -> {to}")]
    InvalidTransition {
        /// State asal.
        from: String,
        /// State tujuan.
        to: String,
    },

    /// Worker tidak sehat untuk menerima pekerjaan (dingin/diban).
    #[error("worker tidak sehat: {0}")]
    NotHealthy(String),
}
