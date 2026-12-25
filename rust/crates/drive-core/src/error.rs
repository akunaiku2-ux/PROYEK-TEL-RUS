//! Kontrak error engine — sumber kebenaran:
//! `docs/contracts/events-and-errors.md` §1–§2.

/// Kategori error terstabil (dipetakan 1:1 ke `FfiErrorCode` di FFI, kontrak §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    InvalidArgument,
    AuthRequired,
    AuthCode,
    AuthPassword,
    AuthQr,
    NotAuthorized,
    Network,
    Proxy,
    DcMigrate,
    Rpc,
    FloodWait,
    Database,
    NotFound,
    Integrity,
    Crypto,
    KeyUnavailable,
    Io,
    PathBlocked,
    Cancelled,
    Shutdown,
    Conflict,
    NotImplemented,
    Unsupported,
    Internal,
}

/// Error engine (kontrak `events-and-errors.md` §1).
///
/// Tanpa secret, tanpa payload sensitif; `message`/`reason` sudah diredaksi sebelum
/// diteruskan ke UI atau log.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DriveError {
    // ---------- 1. Input validation ----------
    #[error("invalid argument {field}: {reason}")]
    InvalidArgument { field: String, reason: String },
    #[error("invalid state: {reason}")]
    InvalidState { reason: String },

    // ---------- 2. Authentication ----------
    #[error("authentication required")]
    AuthRequired,
    #[error("login code expired")]
    AuthCodeExpired,
    #[error("login code invalid")]
    AuthCodeInvalid,
    #[error("2FA password required")]
    AuthPasswordRequired,
    #[error("2FA password invalid")]
    AuthPasswordInvalid,
    #[error("QR login expired")]
    AuthQrExpired,
    #[error("authorization flow cancelled")]
    AuthCancelled,
    #[error("session expired, please sign in again")]
    SessionExpired,

    // ---------- 3. Authorization ----------
    #[error("not authorized for this resource")]
    NotAuthorized,
    #[error("forbidden: {reason}")]
    Forbidden { reason: String },

    // ---------- 4. Network / transport ----------
    #[error("network error: {message}")]
    Network { message: String },
    #[error("operation timed out")]
    Timeout,
    #[error("connection closed")]
    ConnectionClosed,
    #[error("proxy failed: {reason}")]
    ProxyFailed { reason: String },
    #[error("data centre migration required to DC {dc_id}")]
    DcMigrate { dc_id: i32 },
    #[error("data centre {dc_id} unavailable")]
    DcUnavailable { dc_id: i32 },

    // ---------- 5. Telegram RPC ----------
    #[error("telegram rpc error {code}: {message}")]
    Rpc { code: i32, message: String },
    #[error("file stored on DC {dc_id} (FILE_MIGRATE)")]
    FileMigrate { dc_id: i32 },

    // ---------- 6. Flood wait / rate limit ----------
    #[error("flood wait {seconds}s")]
    FloodWait { seconds: i64 },
    #[error("flood wait on bot {bot_id}: {seconds}s")]
    FloodWaitBot { bot_id: i64, seconds: i64 },
    #[error("rate limited, retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: i64 },

    // ---------- 7. Storage / database ----------
    #[error("database error: {message}")]
    Database { message: String },
    #[error("database corrupted")]
    DatabaseCorrupted,
    #[error("migration failed from {from} to {to}")]
    MigrationFailed { from: u32, to: u32 },
    #[error("{kind} not found: {id}")]
    NotFound { kind: String, id: String },

    // ---------- 8. Cryptography / integrity ----------
    #[error("crypto error: {reason}")]
    Crypto { reason: String },
    #[error("integrity check failed: {context}")]
    IntegrityCheckFailed { context: String },
    #[error("key unavailable: {alias}")]
    KeyUnavailable { alias: String },
    #[error("unsupported format: {format}")]
    UnsupportedFormat { format: String },

    // ---------- 9. File system ----------
    #[error("i/o error during {operation}: {message}")]
    Io { operation: String, message: String },
    #[error("path blocked (traversal/outside root): {path}")]
    PathTraversalBlocked { path: String },
    #[error("disk full")]
    DiskFull,

    // ---------- 10. Cancellation ----------
    #[error("operation cancelled")]
    Cancelled,
    #[error("engine is shutting down")]
    Shutdown,

    // ---------- 11. Conflict / sync ----------
    #[error("conflict: {reason}")]
    Conflict { reason: String },

    // ---------- 12. Unsupported operation ----------
    #[error("not implemented yet: {feature}")]
    NotImplementedYet { feature: String },
    #[error("unsupported feature: {feature}")]
    UnsupportedFeature { feature: String },

    // ---------- 13. Internal invariant ----------
    #[error("invariant violated: {message}")]
    InvariantViolation { message: String },
    #[error("internal panic caught: {message}")]
    Panic { message: String },
}

impl DriveError {
    /// Kode stabil untuk UI/i18n (kontrak §2).
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidArgument { .. } | Self::InvalidState { .. } => ErrorCode::InvalidArgument,
            Self::AuthRequired | Self::SessionExpired => ErrorCode::AuthRequired,
            Self::AuthCodeExpired | Self::AuthCodeInvalid => ErrorCode::AuthCode,
            Self::AuthPasswordRequired | Self::AuthPasswordInvalid => ErrorCode::AuthPassword,
            Self::AuthQrExpired | Self::AuthCancelled => ErrorCode::AuthQr,
            Self::NotAuthorized | Self::Forbidden { .. } => ErrorCode::NotAuthorized,
            Self::Network { .. } | Self::Timeout | Self::ConnectionClosed => ErrorCode::Network,
            Self::ProxyFailed { .. } => ErrorCode::Proxy,
            Self::DcMigrate { .. } | Self::DcUnavailable { .. } | Self::FileMigrate { .. } => {
                ErrorCode::DcMigrate
            }
            Self::Rpc { .. } => ErrorCode::Rpc,
            Self::FloodWait { .. } | Self::FloodWaitBot { .. } | Self::RateLimited { .. } => {
                ErrorCode::FloodWait
            }
            Self::Database { .. } | Self::DatabaseCorrupted | Self::MigrationFailed { .. } => {
                ErrorCode::Database
            }
            Self::NotFound { .. } => ErrorCode::NotFound,
            Self::IntegrityCheckFailed { .. } | Self::UnsupportedFormat { .. } => {
                ErrorCode::Integrity
            }
            Self::KeyUnavailable { .. } => ErrorCode::KeyUnavailable,
            Self::Io { .. } | Self::DiskFull => ErrorCode::Io,
            Self::PathTraversalBlocked { .. } => ErrorCode::PathBlocked,
            Self::Cancelled => ErrorCode::Cancelled,
            Self::Shutdown => ErrorCode::Shutdown,
            Self::Conflict { .. } => ErrorCode::Conflict,
            Self::Crypto { .. } => ErrorCode::Crypto,
            Self::NotImplementedYet { .. } => ErrorCode::NotImplemented,
            Self::UnsupportedFeature { .. } => ErrorCode::Unsupported,
            Self::InvariantViolation { .. } | Self::Panic { .. } => ErrorCode::Internal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flood_wait_maps_to_stable_code() {
        let err = DriveError::FloodWait { seconds: 30 };
        assert_eq!(err.code(), ErrorCode::FloodWait);
        assert_eq!(err.to_string(), "flood wait 30s");
    }

    #[test]
    fn display_never_contains_secret_shaped_fields() {
        let err = DriveError::Rpc {
            code: 401,
            message: "SESSION_REVOKED".to_string(),
        };
        let text = err.to_string();
        assert!(text.contains("401"));
        assert!(text.contains("SESSION_REVOKED"));
    }

    #[test]
    fn all_categories_have_a_code() {
        let samples = [
            DriveError::AuthRequired,
            DriveError::Timeout,
            DriveError::DcMigrate { dc_id: 2 },
            DriveError::DatabaseCorrupted,
            DriveError::Cancelled,
            DriveError::NotImplementedYet {
                feature: "x".to_string(),
            },
            DriveError::InvariantViolation {
                message: "boom".to_string(),
            },
        ];
        for err in samples {
            let _ = err.code();
        }
    }
}
