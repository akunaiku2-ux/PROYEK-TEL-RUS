//! Kontrak event engine — sumber kebenaran:
//! `docs/contracts/events-and-errors.md` §3–§4.

use crate::error::ErrorCode;

/// Status autentikasi akun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthState {
    LoggedOut,
    AwaitingCode,
    AwaitingPassword,
    AwaitingQr,
    Authorized,
}

/// Jenis transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    UploadPath,
    UploadFd,
    UploadFolder,
    DownloadFile,
}

/// Peringatan keamanan (event terminal — tidak pernah hilang karena throttling).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecurityWarningKind {
    IntegrityMismatch,
    UnexpectedAdminChange,
    KeyBackupMissing,
    SuspiciousConfig,
}

/// Kategori cache untuk pembersihan terarah.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheCategory {
    Thumbnails,
    Previews,
    Downloads,
    Logs,
}

/// Event engine (kontrak `events-and-errors.md` §3).
///
/// Aturan (§4): progress di-throttle 150–250 ms; event terminal
/// (`*Completed`, `*Failed`, `*Cancelled`, `EngineShutdown`, `SecurityWarning`,
/// `AdminQuotaWarning`, `RolloverOccurred`) tidak pernah digabung/dibuang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    // ---- Lifecycle ----
    EngineStarted {
        account_id: String,
    },
    EngineShutdown,
    AuthStateChanged {
        account_id: String,
        state: AuthState,
    },
    AccountChanged {
        account_id: String,
    },
    SettingsChanged,

    // ---- Transfer ----
    TransferStarted {
        transfer_id: String,
        kind: TransferKind,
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
        code: ErrorCode,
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
        code: ErrorCode,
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
        code: ErrorCode,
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

    // ---- Encryption & security ----
    EncryptionStateChanged {
        enabled: bool,
        locked: bool,
    },
    KeyBackupCreated,
    KeyBackupRestored,
    SecurityWarning {
        kind: SecurityWarningKind,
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
        category: CacheCategory,
        freed_bytes: u64,
    },
    FileTreeChanged,
}

impl EngineEvent {
    /// true bila event termasuk kelas terminal (tidak boleh hilang, kontrak §4).
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::EngineShutdown
                | Self::TransferCompleted { .. }
                | Self::TransferFailed { .. }
                | Self::TransferCancelled { .. }
                | Self::DownloadTaskCompleted { .. }
                | Self::DownloadTaskFailed { .. }
                | Self::DownloadTaskCancelled { .. }
                | Self::SyncCompleted { .. }
                | Self::SyncFailed { .. }
                | Self::AdminQuotaWarning { .. }
                | Self::RolloverOccurred { .. }
                | Self::SecurityWarning { .. }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_events_are_classified() {
        let terminal = EngineEvent::TransferCompleted {
            transfer_id: "t1".to_string(),
            file_id: "f1".to_string(),
        };
        assert!(terminal.is_terminal());
        let progress = EngineEvent::TransferProgress {
            transfer_id: "t1".to_string(),
            transferred_bytes: 1,
            total_bytes: 2,
            bytes_per_sec: 3,
        };
        assert!(!progress.is_terminal());
        let warn = EngineEvent::SecurityWarning {
            kind: SecurityWarningKind::IntegrityMismatch,
            detail: "chunk hash mismatch".to_string(),
        };
        assert!(warn.is_terminal());
    }
}
