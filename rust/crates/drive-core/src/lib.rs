//! `drive-core` — facade API publik tunggal engine TelRus Drive.
//!
//! Crate ini dipakai langsung oleh `windows/` (path dependency) DAN oleh `drive-ffi`
//! untuk Android. Kontrak publik: `docs/contracts/core-api-spec.md` (v1.0.0).
//!
//! Status: lifecycle, DB SQLCipher, vault, bot pool, folder/file, cache,
//! settings, preview, stream, transfer/unduh/sync/backup query, redacted logs
//! terimplementasi (M2–M3). Transport MTProto ke DC + auth telepon/kode/2FA
//! nyata via `DcDriver` (M7, terverifikasi mock loopback) — tanpa stub
//! `NotImplementedYet`. Live/soak ke DC nyata menyusul (lihat CHANGELOG).

mod bot_api;
pub mod config;
pub mod dto;
pub mod engine;
pub mod error;
pub mod events;
pub mod logger;
pub mod ops;

pub use config::{DriveConfig, MasterKeyProvider};
pub use dto::{
    AccountInfo, AdminQuota, BackupRule, BotHealth, BotInfo, ChannelSyncReport, DownloadTaskInfo,
    EncryptionStatus, EngineSettings, FileInfo, FolderEntry, LogLine, PartInfo, QrLoginHandle,
    QrPollResult, ScanReport, StorageBreakdown, StreamUrl, SyncStatus, TransferInfo,
};
pub use engine::{ComponentStatus, DriveEngine, EVENT_CHANNEL_CAPACITY, SelfCheckReport};
pub use error::{DriveError, ErrorCode};
pub use events::{AuthState, CacheCategory, EngineEvent, SecurityWarningKind, TransferKind};
pub use logger::{LogLevel, RedactedRingLogger};

/// Versi crate = versi kontrak (`core-ready-v1.0.0`).
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

// Versi kontrak dikunci saat kompilasi. `==` pada &str memanggil PartialEq yang
// belum const-stable, jadi bandingkan byte-per-byte secara eksplisit.
const _: () = {
    const fn same(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < a.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }
    assert!(same(CORE_VERSION.as_bytes(), b"1.0.0"));
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_types_are_reexported() {
        let _provider = MasterKeyProvider::Internal;
        let _state = AuthState::LoggedOut;
        let _kind = TransferKind::UploadPath;
        let _code = ErrorCode::Internal;
    }
}
