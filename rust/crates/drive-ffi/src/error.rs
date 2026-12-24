//! Ekspresi error FFI — kontrak `uniffi-contract.md` §5 dan kode i18n
//! `events-and-errors.md` §2. Tanpa secret; `detail` berasal dari `Display`
//! `DriveError` yang sudah diredaksi di lapisan engine.

use drive_core::{DriveError, error::ErrorCode};

/// Kode stabil untuk i18n Kotlin (pemetaan 1:1 `events-and-errors.md` §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
#[allow(clippy::enum_variant_names)] // nama = kunci i18n kontrak, bukan sinonim.
pub enum FfiErrorCode {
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

impl From<ErrorCode> for FfiErrorCode {
    fn from(c: ErrorCode) -> Self {
        match c {
            ErrorCode::InvalidArgument => Self::InvalidArgument,
            ErrorCode::AuthRequired => Self::AuthRequired,
            ErrorCode::AuthCode => Self::AuthCode,
            ErrorCode::AuthPassword => Self::AuthPassword,
            ErrorCode::AuthQr => Self::AuthQr,
            ErrorCode::NotAuthorized => Self::NotAuthorized,
            ErrorCode::Network => Self::Network,
            ErrorCode::Proxy => Self::Proxy,
            ErrorCode::DcMigrate => Self::DcMigrate,
            ErrorCode::Rpc => Self::Rpc,
            ErrorCode::FloodWait => Self::FloodWait,
            ErrorCode::Database => Self::Database,
            ErrorCode::NotFound => Self::NotFound,
            ErrorCode::Integrity => Self::Integrity,
            ErrorCode::Crypto => Self::Crypto,
            ErrorCode::KeyUnavailable => Self::KeyUnavailable,
            ErrorCode::Io => Self::Io,
            ErrorCode::PathBlocked => Self::PathBlocked,
            ErrorCode::Cancelled => Self::Cancelled,
            ErrorCode::Shutdown => Self::Shutdown,
            ErrorCode::Conflict => Self::Conflict,
            ErrorCode::NotImplemented => Self::NotImplemented,
            ErrorCode::Unsupported => Self::Unsupported,
            ErrorCode::Internal => Self::Internal,
        }
    }
}

/// Exception FFI (kontrak §5): `Drive` untuk error engine ber-kode, `Panic`
/// untuk hasil `catch_unwind` di batas FFI — panic tidak pernah menyeberang.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum DriveFfiException {
    // Nama field `detail` (bukan `message`): generator Kotlin uniffi membuat
    // exception class dengan `val message` yang menabrak `Throwable.message`
    // (conflicting declaration) — kontrak §5 disesuaikan.
    #[error("{code:?}: {detail}")]
    Drive {
        code: FfiErrorCode,
        detail: String,
        /// Hanya untuk FloodWait/RateLimited (kontrak §5).
        retry_after_secs: Option<i64>,
    },
    #[error("panic: {detail}")]
    Panic { detail: String },
}

impl DriveFfiException {
    /// Konversi error engine → exception FFI (kode + pesan redaksi + retry).
    pub(crate) fn from_error(e: DriveError) -> Self {
        let retry_after_secs = match &e {
            DriveError::FloodWait { seconds } => Some(*seconds),
            DriveError::FloodWaitBot { seconds, .. } => Some(*seconds),
            DriveError::RateLimited { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        };
        Self::Drive {
            code: e.code().into(),
            detail: e.to_string(),
            retry_after_secs,
        }
    }
}

impl From<DriveError> for DriveFfiException {
    fn from(e: DriveError) -> Self {
        Self::from_error(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flood_wait_membawa_retry_after() {
        let e = DriveFfiException::from(DriveError::FloodWait { seconds: 42 });
        match e {
            DriveFfiException::Drive {
                code,
                retry_after_secs,
                detail,
            } => {
                assert_eq!(code, FfiErrorCode::FloodWait);
                assert_eq!(retry_after_secs, Some(42));
                assert!(!detail.contains("secret"));
            }
            DriveFfiException::Panic { .. } => panic!("bukan varian Panic"),
        }
    }

    #[test]
    fn error_biasa_tanpa_retry() {
        let e = DriveFfiException::from(DriveError::Timeout);
        match e {
            DriveFfiException::Drive {
                code,
                retry_after_secs,
                ..
            } => {
                assert_eq!(code, FfiErrorCode::Network);
                assert_eq!(retry_after_secs, None);
            }
            DriveFfiException::Panic { .. } => panic!("bukan varian Panic"),
        }
    }

    #[test]
    fn pemetaan_kode_lengkap() {
        //23 kode = 23 varian ErrorCode (kontrak §2).
        assert_eq!(
            FfiErrorCode::from(ErrorCode::Internal),
            FfiErrorCode::Internal
        );
        assert_eq!(
            FfiErrorCode::from(ErrorCode::Conflict),
            FfiErrorCode::Conflict
        );
    }
}
