//! Mirror FFI `EngineEvent` (kontrak `uniffi-contract.md` §7): varian identik
//! `events-and-errors.md` §3 dengan field FFI-safe, plus throttling progress
//! 175 ms (rentang kontrak 150–200 ms) SEBELUM dikirim ke listener.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use drive_core::events::{
    AuthState, CacheCategory, EngineEvent, SecurityWarningKind, TransferKind,
};

use crate::error::FfiErrorCode;

/// Window throttling progress (kontrak §7:150–200 ms).
pub(crate) const PROGRESS_THROTTLE: Duration = Duration::from_millis(175);

/// Status autentikasi (mirror `AuthState`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FfiAuthState {
    LoggedOut,
    AwaitingCode,
    AwaitingPassword,
    AwaitingQr,
    Authorized,
}

/// Jenis transfer (mirror `TransferKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiTransferKind {
    UploadPath,
    UploadFd,
    UploadFolder,
    DownloadFile,
}

/// Jenis peringatan keamanan (mirror `SecurityWarningKind`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FfiSecurityWarningKind {
    IntegrityMismatch,
    UnexpectedAdminChange,
    KeyBackupMissing,
    SuspiciousConfig,
}

/// Kategori cache (mirror `CacheCategory`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiCacheCategory {
    Thumbnails,
    Previews,
    Downloads,
    Logs,
}

impl From<AuthState> for FfiAuthState {
    fn from(a: AuthState) -> Self {
        match a {
            AuthState::LoggedOut => Self::LoggedOut,
            AuthState::AwaitingCode => Self::AwaitingCode,
            AuthState::AwaitingPassword => Self::AwaitingPassword,
            AuthState::AwaitingQr => Self::AwaitingQr,
            AuthState::Authorized => Self::Authorized,
        }
    }
}

impl From<TransferKind> for FfiTransferKind {
    fn from(t: TransferKind) -> Self {
        match t {
            TransferKind::UploadPath => Self::UploadPath,
            TransferKind::UploadFd => Self::UploadFd,
            TransferKind::UploadFolder => Self::UploadFolder,
            TransferKind::DownloadFile => Self::DownloadFile,
        }
    }
}

impl From<SecurityWarningKind> for FfiSecurityWarningKind {
    fn from(k: SecurityWarningKind) -> Self {
        match k {
            SecurityWarningKind::IntegrityMismatch => Self::IntegrityMismatch,
            SecurityWarningKind::UnexpectedAdminChange => Self::UnexpectedAdminChange,
            SecurityWarningKind::KeyBackupMissing => Self::KeyBackupMissing,
            SecurityWarningKind::SuspiciousConfig => Self::SuspiciousConfig,
        }
    }
}

impl From<CacheCategory> for FfiCacheCategory {
    fn from(c: CacheCategory) -> Self {
        match c {
            CacheCategory::Thumbnails => Self::Thumbnails,
            CacheCategory::Previews => Self::Previews,
            CacheCategory::Downloads => Self::Downloads,
            CacheCategory::Logs => Self::Logs,
        }
    }
}

/// Event engine untuk listener Kotlin — varian identik `EngineEvent`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FfiEngineEvent {
    // ---- Lifecycle ----
    EngineStarted {
        account_id: String,
    },
    EngineShutdown,
    AuthStateChanged {
        account_id: String,
        state: FfiAuthState,
    },
    AccountChanged {
        account_id: String,
    },
    SettingsChanged,
    // ---- Transfer ----
    TransferStarted {
        transfer_id: String,
        kind: FfiTransferKind,
        name: String,
        total_bytes: u64,
        file_id: Option<String>,
    },
    TransferProgress {
        transfer_id: String,
        transferred_bytes: u64,
        total_bytes: u64,
        bytes_per_sec: u64,
    },
    TransferPaused {
        transfer_id: String,
    },
    TransferResumed {
        transfer_id: String,
    },
    TransferCompleted {
        transfer_id: String,
        file_id: String,
    },
    TransferFailed {
        transfer_id: String,
        code: FfiErrorCode,
        message: String,
    },
    TransferCancelled {
        transfer_id: String,
    },
    // ---- Downloader ----
    DownloadTaskStarted {
        task_id: String,
        name: String,
        total_bytes: Option<u64>,
    },
    DownloadTaskProgress {
        task_id: String,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        bytes_per_sec: u64,
    },
    DownloadTaskCompleted {
        task_id: String,
        dest_path: String,
    },
    DownloadTaskFailed {
        task_id: String,
        code: FfiErrorCode,
        message: String,
    },
    DownloadTaskCancelled {
        task_id: String,
    },
    // ---- Sync ----
    SyncStarted {
        channel_id: String,
    },
    SyncProgress {
        channel_id: String,
        scanned: u64,
        imported: u64,
    },
    SyncCompleted {
        channel_id: String,
        imported: u64,
        removed: u64,
    },
    SyncFailed {
        channel_id: String,
        code: FfiErrorCode,
        message: String,
    },
    // ---- Bot pool & channel ----
    ChannelChanged {
        channel_id: String,
    },
    RolloverOccurred {
        from_channel_id: String,
        to_channel_id: String,
    },
    BotPoolChanged {
        channel_id: String,
        healthy: u32,
        total: u32,
    },
    BotPromoted {
        channel_id: String,
        bot_id: i64,
    },
    BotDemoted {
        channel_id: String,
        bot_id: i64,
    },
    AdminQuotaWarning {
        channel_id: String,
        used: u32,
        limit: u32,
    },
    // ---- Enkripsi & keamanan ----
    EncryptionStateChanged {
        enabled: bool,
        locked: bool,
    },
    KeyBackupCreated,
    KeyBackupRestored,
    SecurityWarning {
        kind: FfiSecurityWarningKind,
        detail: String,
    },
    // ---- Streaming & cache ----
    StreamTokenCreated {
        file_id: String,
        expires_at_unix: i64,
    },
    StreamTokenRevoked {
        file_id: String,
    },
    CacheCleared {
        category: FfiCacheCategory,
        freed_bytes: u64,
    },
    FileTreeChanged,
}

impl From<EngineEvent> for FfiEngineEvent {
    fn from(e: EngineEvent) -> Self {
        match e {
            EngineEvent::EngineStarted { account_id } => Self::EngineStarted { account_id },
            EngineEvent::EngineShutdown => Self::EngineShutdown,
            EngineEvent::AuthStateChanged { account_id, state } => Self::AuthStateChanged {
                account_id,
                state: state.into(),
            },
            EngineEvent::AccountChanged { account_id } => Self::AccountChanged { account_id },
            EngineEvent::SettingsChanged => Self::SettingsChanged,
            EngineEvent::TransferStarted {
                transfer_id,
                kind,
                name,
                total_bytes,
                file_id,
            } => Self::TransferStarted {
                transfer_id,
                kind: kind.into(),
                name,
                total_bytes,
                file_id,
            },
            EngineEvent::TransferProgress {
                transfer_id,
                transferred_bytes,
                total_bytes,
                bytes_per_sec,
            } => Self::TransferProgress {
                transfer_id,
                transferred_bytes,
                total_bytes,
                bytes_per_sec,
            },
            EngineEvent::TransferPaused { transfer_id } => Self::TransferPaused { transfer_id },
            EngineEvent::TransferResumed { transfer_id } => Self::TransferResumed { transfer_id },
            EngineEvent::TransferCompleted {
                transfer_id,
                file_id,
            } => Self::TransferCompleted {
                transfer_id,
                file_id,
            },
            EngineEvent::TransferFailed {
                transfer_id,
                code,
                message,
            } => Self::TransferFailed {
                transfer_id,
                code: code.into(),
                message,
            },
            EngineEvent::TransferCancelled { transfer_id } => {
                Self::TransferCancelled { transfer_id }
            }
            EngineEvent::DownloadTaskStarted {
                task_id,
                name,
                total_bytes,
            } => Self::DownloadTaskStarted {
                task_id,
                name,
                total_bytes,
            },
            EngineEvent::DownloadTaskProgress {
                task_id,
                downloaded_bytes,
                total_bytes,
                bytes_per_sec,
            } => Self::DownloadTaskProgress {
                task_id,
                downloaded_bytes,
                total_bytes,
                bytes_per_sec,
            },
            EngineEvent::DownloadTaskCompleted { task_id, dest_path } => {
                Self::DownloadTaskCompleted { task_id, dest_path }
            }
            EngineEvent::DownloadTaskFailed {
                task_id,
                code,
                message,
            } => Self::DownloadTaskFailed {
                task_id,
                code: code.into(),
                message,
            },
            EngineEvent::DownloadTaskCancelled { task_id } => {
                Self::DownloadTaskCancelled { task_id }
            }
            EngineEvent::SyncStarted { channel_id } => Self::SyncStarted { channel_id },
            EngineEvent::SyncProgress {
                channel_id,
                scanned,
                imported,
            } => Self::SyncProgress {
                channel_id,
                scanned,
                imported,
            },
            EngineEvent::SyncCompleted {
                channel_id,
                imported,
                removed,
            } => Self::SyncCompleted {
                channel_id,
                imported,
                removed,
            },
            EngineEvent::SyncFailed {
                channel_id,
                code,
                message,
            } => Self::SyncFailed {
                channel_id,
                code: code.into(),
                message,
            },
            EngineEvent::ChannelChanged { channel_id } => Self::ChannelChanged { channel_id },
            EngineEvent::RolloverOccurred {
                from_channel_id,
                to_channel_id,
            } => Self::RolloverOccurred {
                from_channel_id,
                to_channel_id,
            },
            EngineEvent::BotPoolChanged {
                channel_id,
                healthy,
                total,
            } => Self::BotPoolChanged {
                channel_id,
                healthy,
                total,
            },
            EngineEvent::BotPromoted { channel_id, bot_id } => {
                Self::BotPromoted { channel_id, bot_id }
            }
            EngineEvent::BotDemoted { channel_id, bot_id } => {
                Self::BotDemoted { channel_id, bot_id }
            }
            EngineEvent::AdminQuotaWarning {
                channel_id,
                used,
                limit,
            } => Self::AdminQuotaWarning {
                channel_id,
                used,
                limit,
            },
            EngineEvent::EncryptionStateChanged { enabled, locked } => {
                Self::EncryptionStateChanged { enabled, locked }
            }
            EngineEvent::KeyBackupCreated => Self::KeyBackupCreated,
            EngineEvent::KeyBackupRestored => Self::KeyBackupRestored,
            EngineEvent::SecurityWarning { kind, detail } => Self::SecurityWarning {
                kind: kind.into(),
                detail,
            },
            EngineEvent::StreamTokenCreated {
                file_id,
                expires_at_unix,
            } => Self::StreamTokenCreated {
                file_id,
                expires_at_unix,
            },
            EngineEvent::StreamTokenRevoked { file_id } => Self::StreamTokenRevoked { file_id },
            EngineEvent::CacheCleared {
                category,
                freed_bytes,
            } => Self::CacheCleared {
                category: category.into(),
                freed_bytes,
            },
            EngineEvent::FileTreeChanged => Self::FileTreeChanged,
        }
    }
}

/// Kunci throttling per objek untuk event progress; `None` = event non-progress
/// (terminal dll. selalu dikirim — kontrak §7).
pub(crate) fn progress_key(ev: &FfiEngineEvent) -> Option<String> {
    match ev {
        FfiEngineEvent::TransferProgress { transfer_id, .. } => Some(format!("t:{transfer_id}")),
        FfiEngineEvent::DownloadTaskProgress { task_id, .. } => Some(format!("d:{task_id}")),
        FfiEngineEvent::SyncProgress { channel_id, .. } => Some(format!("s:{channel_id}")),
        _ => None,
    }
}

/// State throttling progress di sisi Rust (kontrak §7).
#[derive(Default)]
pub(crate) struct ProgressThrottle {
    last: HashMap<String, Instant>,
}

impl ProgressThrottle {
    /// true bila event harus dikirim sekarang (non-progress selalu true).
    pub(crate) fn allow(&mut self, ev: &FfiEngineEvent, now: Instant) -> bool {
        let Some(key) = progress_key(ev) else {
            return true;
        };
        if let Some(prev) = self.last.get(&key) {
            if now.saturating_duration_since(*prev) < PROGRESS_THROTTLE {
                return false;
            }
        }
        self.last.insert(key, now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drive_core::error::ErrorCode;

    fn progress(id: &str) -> FfiEngineEvent {
        FfiEngineEvent::TransferProgress {
            transfer_id: id.to_string(),
            transferred_bytes: 1,
            total_bytes: 2,
            bytes_per_sec: 3,
        }
    }

    #[test]
    fn terminal_selalu_lolos() {
        let mut t = ProgressThrottle::default();
        let now = Instant::now();
        let done = FfiEngineEvent::TransferCompleted {
            transfer_id: "t1".into(),
            file_id: "f1".into(),
        };
        assert!(t.allow(&done, now));
        assert!(t.allow(&done, now)); // kedua kalinya pun tetap lolos
    }

    #[test]
    fn progress_di_throttle_per_objek() {
        let mut t = ProgressThrottle::default();
        let t0 = Instant::now();
        assert!(t.allow(&progress("a"), t0));
        assert!(!t.allow(&progress("a"), t0 + Duration::from_millis(50)));
        // objek lain tidak ikut tertahan.
        assert!(t.allow(&progress("b"), t0 + Duration::from_millis(50)));
        // lewat window → lolos lagi.
        assert!(t.allow(&progress("a"), t0 + PROGRESS_THROTTLE));
    }

    #[test]
    fn konversi_varian_lengkap() {
        let src = EngineEvent::SecurityWarning {
            kind: SecurityWarningKind::IntegrityMismatch,
            detail: "hash".into(),
        };
        let ffi = FfiEngineEvent::from(src);
        assert_eq!(
            ffi,
            FfiEngineEvent::SecurityWarning {
                kind: FfiSecurityWarningKind::IntegrityMismatch,
                detail: "hash".into()
            }
        );
        let _ = FfiErrorCode::from(ErrorCode::Internal);
    }
}
