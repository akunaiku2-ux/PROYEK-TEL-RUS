//! `drive-ffi` — pembungkus UniFFI khusus Android (`app-android/`).
//!
//! Kontrak: `docs/contracts/uniffi-contract.md`. Crate ini HANYA lapisan
//! interop: menerjemahkan tipe, memetakan error (`DriveFfiException`),
//! menangkap panic di batas FFI (`ffi_guard`), dan mengelola lifecycle
//! listener (`ListenerRegistry`, `Weak` — kontrak §6). Logika bisnis tetap
//! di `drive-core`.
//!
//! Permukaan v1.0.0: `EngineHandle` (initialize/shutdown/self_check),
//! seluruh method sinkron core-api-spec §2–§12 yang terwiring, method async
//! auth (suspend function Kotlin), keystore Mode A/B, subscribe/unsubscribe
//! event + throttling progress175 ms.

pub mod engine;
pub mod error;
pub mod events;
pub mod listener;
pub mod records;

pub use engine::EngineHandle;
pub use error::{DriveFfiException, FfiErrorCode};
pub use events::{
    FfiAuthState, FfiCacheCategory, FfiEngineEvent, FfiSecurityWarningKind, FfiTransferKind,
};
pub use listener::EngineEventListener;
pub use records::{
    FfiAccountInfo, FfiBackupRule, FfiBotInfo, FfiChannelInfo, FfiComponentStatus,
    FfiDownloadTaskInfo, FfiDriveConfig, FfiEncryptionStatus, FfiEngineSettings, FfiFileInfo,
    FfiFolderEntry, FfiLogLine, FfiMasterKeyProvider, FfiPartInfo, FfiSelfCheckReport,
    FfiStorageBreakdown, FfiStreamUrl, FfiSyncStatus, FfiTransferInfo,
};

/// Versi crate FFI — mengikuti versi kontrak (`core-ready-v1.0.0`).
pub fn core_version() -> String {
    drive_core::CORE_VERSION.to_string()
}

uniffi::setup_scaffolding!();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_version_matches_contract_version() {
        assert_eq!(core_version(), drive_core::CORE_VERSION);
    }
}
