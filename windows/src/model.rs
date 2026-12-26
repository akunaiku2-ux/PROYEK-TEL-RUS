//! Interface view of the DTOs described in `docs/contracts/core-api-spec.md` §1.

use std::fmt;
use std::path::PathBuf;

use drive_core::{CacheCategory, DriveError, ErrorCode};
use zeroize::Zeroize;

/// A value that must not reach logs. Memory is wiped when it is dropped.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(pub String);

impl Secret {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(redacted)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// What the interface knows about a failure. The engine message is not shown to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiError {
    pub code: ErrorCode,
    pub retry_after: Option<u64>,
    pub function: Option<&'static str>,
}

impl UiError {
    pub fn new(code: ErrorCode) -> Self {
        Self { code, retry_after: None, function: None }
    }

    pub fn not_provided(function: &'static str) -> Self {
        Self { code: ErrorCode::NotImplemented, retry_after: None, function: Some(function) }
    }

    pub fn text_key(&self) -> &'static str {
        #[allow(clippy::match_wildcard_for_single_variants)]
        match self.code {
            ErrorCode::InvalidArgument => "error_invalid_argument",
            ErrorCode::AuthRequired => "error_auth_required",
            ErrorCode::AuthCode => "error_auth_code",
            ErrorCode::AuthPassword => "error_auth_password",
            ErrorCode::AuthQr => "error_auth_qr",
            ErrorCode::NotAuthorized => "error_not_authorized",
            ErrorCode::Network => "error_network",
            ErrorCode::Proxy => "error_proxy",
            ErrorCode::DcMigrate => "error_dc_migrate",
            ErrorCode::Rpc => "error_rpc",
            ErrorCode::FloodWait => "error_flood_wait",
            ErrorCode::Database => "error_database",
            ErrorCode::NotFound => "error_not_found",
            ErrorCode::Integrity => "error_integrity",
            ErrorCode::KeyUnavailable => "error_key_unavailable",
            ErrorCode::Io => "error_io",
            ErrorCode::PathBlocked => "error_path_blocked",
            ErrorCode::Cancelled => "error_cancelled",
            ErrorCode::Shutdown => "error_shutdown",
            ErrorCode::Conflict => "error_conflict",
            ErrorCode::NotImplemented => "error_not_implemented",
            ErrorCode::Unsupported => "error_unsupported",
            // Future core error codes remain safe and non-sensitive in the UI.
            _ => "error_internal",
        }
    }

    /// Whether offering "Try again" makes sense.
    pub fn retryable(&self) -> bool {
        matches!(
            self.code,
            ErrorCode::Network
                | ErrorCode::Proxy
                | ErrorCode::DcMigrate
                | ErrorCode::Rpc
                | ErrorCode::FloodWait
                | ErrorCode::Database
                | ErrorCode::Io
                | ErrorCode::Conflict
                | ErrorCode::Internal
        )
    }
}

impl From<DriveError> for UiError {
    fn from(error: DriveError) -> Self {
        let retry_after = match &error {
            DriveError::FloodWait { seconds } | DriveError::FloodWaitBot { seconds, .. } => u64::try_from(*seconds).ok(),
            DriveError::RateLimited { retry_after_secs } => u64::try_from(*retry_after_secs).ok(),
            _ => None,
        };
        Self { code: error.code(), retry_after, function: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub phone_masked: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub title: String,
    pub primary: bool,
    pub used_bytes: u64,
    pub capacity_bytes: Option<u64>,
    pub rollover: Option<u8>,
    pub last_sync: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotState {
    Healthy,
    Cold,
    Revoked,
    Removing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bot {
    pub id: String,
    pub username: Option<String>,
    pub state: BotState,
    /// Unix time at which a cooldown ends.
    pub wait_until: Option<i64>,
    pub interval_ms: u64,
    pub burst: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdminQuota {
    pub used: u32,
    pub limit: u32,
}

impl AdminQuota {
    pub fn is_full(self) -> bool {
        self.used >= self.limit
    }

    /// The contract warns from 48 of 50, two seats before the limit.
    pub fn is_near(self) -> bool {
        !self.is_full() && self.used + 2 >= self.limit
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RatePreset {
    Gentle,
    Balanced,
    Fast,
}

/// Settings kept by the engine rather than by this program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineSettings {
    pub preset: RatePreset,
    pub auto_sync: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    Folder,
    Image,
    Video,
    Audio,
    Document,
    Archive,
    Other,
}

impl FileKind {
    pub fn from_mime(mime: &str, name: &str) -> Self {
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        if mime.starts_with("image/") {
            Self::Image
        } else if mime.starts_with("video/") {
            Self::Video
        } else if mime.starts_with("audio/") {
            Self::Audio
        } else if ["zip", "rar", "7z", "tar", "gz", "xz", "zst"].contains(&ext.as_str()) {
            Self::Archive
        } else if mime.starts_with("text/") || mime == "application/pdf" || ["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "md", "txt"].contains(&ext.as_str()) {
            Self::Document
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub path: String,
    pub kind: FileKind,
    pub mime: String,
    pub size: u64,
    pub modified: i64,
    pub favorite: bool,
    pub pinned: bool,
    pub parts: u32,
    pub channel: String,
    pub encrypted: bool,
    pub sha256: Option<String>,
}

impl Entry {
    pub fn is_folder(&self) -> bool {
        self.kind == FileKind::Folder
    }
}

/// The engine exposes distinct move methods; mixed selections cannot use one command safely.
pub fn move_folders(entries: &[Entry]) -> Option<bool> {
    let first = entries.first()?.is_folder();
    entries.iter().all(|entry| entry.is_folder() == first).then_some(first)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferSource {
    Upload,
    Download,
    Link,
    Torrent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferState {
    Queued,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
    /// The last event was missed and the engine has not confirmed the state yet.
    Unknown,
}

impl TransferState {
    pub fn can_pause(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
    pub fn can_resume(self) -> bool {
        self == Self::Paused
    }
    pub fn can_cancel(self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Paused)
    }
    pub fn can_retry(self) -> bool {
        matches!(self, Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    pub id: String,
    pub source: TransferSource,
    pub name: String,
    pub state: TransferState,
    pub done: u64,
    pub total: Option<u64>,
    pub speed: u64,
    pub error: Option<UiError>,
}

impl Transfer {
    pub fn fraction(&self) -> Option<f32> {
        match self.total {
            Some(total) if total > 0 => Some((self.done as f64 / total as f64).clamp(0.0, 1.0) as f32),
            _ => None,
        }
    }

    pub fn eta_secs(&self) -> Option<u64> {
        let total = self.total?;
        (self.state == TransferState::Running && self.speed > 0).then(|| total.saturating_sub(self.done).div_ceil(self.speed))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encryption {
    pub enabled: bool,
    pub locked: bool,
    pub backup_exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRule {
    pub id: String,
    pub source: String,
    pub target: String,
    pub interval_hours: u32,
    pub enabled: bool,
    pub last_success: Option<i64>,
    pub exclusions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Storage {
    pub measured_at: i64,
    pub database: u64,
    pub pinned: u64,
    pub free: u64,
    pub quota: u64,
    pub categories: Vec<(CacheCategory, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyKind {
    Socks5,
    Http,
    Mtproto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proxy {
    pub id: String,
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpProbe {
    pub size: Option<u64>,
    pub ranges: bool,
    pub file_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentFile {
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Torrent {
    pub name: String,
    pub files: Vec<TorrentFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanReport {
    pub found: u64,
    pub imported: u64,
    pub skipped: u64,
    pub failed: u64,
}

/// Everything the interface reads. Each query maps to one contract method.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Query {
    Accounts,
    Channels,
    Bots,
    AdminQuota(String),
    Folder(Option<String>),
    Search(String),
    Trash,
    Offline,
    Transfers,
    Encryption,
    BackupRules,
    Storage,
    Proxies,
    Settings,
    EngineLog,
}

impl Query {
    pub fn function(&self) -> &'static str {
        match self {
            Self::Accounts => "list_accounts",
            Self::Channels => "list_channels",
            Self::Bots => "list_bots",
            Self::AdminQuota(_) => "get_channel_admin_quota",
            Self::Folder(_) => "list_folder",
            Self::Search(_) => "search_files_fts",
            Self::Trash => "list_trash",
            Self::Offline => "list_offline_files",
            Self::Transfers => "list_transfers",
            Self::Encryption => "get_encryption_status",
            Self::BackupRules => "list_backup_rules",
            Self::Storage => "get_storage_breakdown",
            Self::Proxies => "list_proxies",
            Self::Settings => "get_settings",
            Self::EngineLog => "get_redacted_logs",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    Accounts(Vec<Account>),
    Channels(Vec<Channel>),
    Bots(Vec<Bot>),
    AdminQuota(AdminQuota),
    Entries(Vec<Entry>),
    Transfers(Vec<Transfer>),
    Encryption(Encryption),
    BackupRules(Vec<BackupRule>),
    Storage(Storage),
    Proxies(Vec<Proxy>),
    Settings(EngineSettings),
    /// Time and text, already redacted by the engine.
    EngineLog(Vec<(i64, String)>),
}

/// Everything the interface asks the engine to do.
///
/// `LimitSpeed` is in bytes per second, zero for no limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    SetApi { id: i32, hash: Secret },
    StartPhone(Secret),
    SubmitCode(Secret),
    ResendCode,
    SubmitPassword(Secret),
    StartQr,
    PollQr(String),
    CancelAuth,
    SwitchAccount(String),
    Logout(String),
    CreateChannel { title: String, about: String },
    SetPrimary(String),
    SetRollover { channel: String, enabled: bool, percent: u8 },
    SyncChannel(String),
    ScanChannel { channel: String, dry_run: bool },
    AddBot { channel: String, token: Secret },
    RemoveBot { channel: String, bot: String },
    CheckBots,
    SetPreset(RatePreset),
    SetAutoSync(bool),
    SetBotRate { bot: String, interval_ms: u64, burst: u32 },
    CreateFolder { parent: Option<String>, name: String },
    Rename { id: String, folder: bool, name: String },
    Move { ids: Vec<String>, to: Option<String>, folders: bool },
    Copy { ids: Vec<String>, to: Option<String> },
    Trash(Vec<String>),
    Restore(Vec<String>),
    DeleteForever(Vec<String>),
    EmptyTrash,
    Favorite { ids: Vec<String>, on: bool },
    Pin { ids: Vec<String>, on: bool },
    SaveNote { id: String, text: String },
    Upload { paths: Vec<PathBuf>, parent: Option<String> },
    Download { ids: Vec<String>, folder: PathBuf },
    Pause(String),
    Resume(String),
    Cancel(String),
    Retry(String),
    PauseAll,
    LimitSpeed(u64),
    ResumeAll,
    ProbeLink(String),
    DownloadLink { url: String, folder: PathBuf, sha256: Option<String>, segments: u8, upload: bool },
    InspectTorrent(PathBuf),
    InspectMagnet(String),
    DownloadTorrent { source: String, folder: PathBuf, files: Vec<usize>, upload: bool },
    StreamUrl { file: String },
    TextPreview(String),
    Thumbnail(String),
    EnableEncryption(Secret),
    Unlock(Secret),
    Lock,
    BackupKey { passphrase: Secret, file: PathBuf },
    RestoreKey { passphrase: Secret, file: PathBuf },
    ChangePassphrase { old: Secret, new: Secret },
    SaveRule(BackupRule),
    DeleteRule(String),
    BackupNow(String),
    SetQuota(u64),
    ClearCache(CacheCategory),
    ClearAllCache,
    SaveProxy { proxy: Proxy, user: String, password: Secret },
    DeleteProxy(String),
    UseProxy(Option<String>),
    TestProxy(String),
    ExportConfig { passphrase: Secret, file: PathBuf },
    ImportConfig { passphrase: Secret, file: PathBuf },
}

impl Command {
    /// Contract method behind this command, used to decide whether a control is enabled.
    pub fn function(&self) -> &'static str {
        match self {
            Self::SetApi { .. } => func::SET_API,
            Self::StartPhone(_) => func::START_PHONE,
            Self::SubmitCode(_) => func::SUBMIT_CODE,
            Self::ResendCode => func::RESEND_CODE,
            Self::SubmitPassword(_) => func::SUBMIT_PASSWORD,
            Self::StartQr => func::START_QR,
            Self::PollQr(_) => func::POLL_QR,
            Self::CancelAuth => func::CANCEL_AUTH,
            Self::SwitchAccount(_) => func::SWITCH_ACCOUNT,
            Self::Logout(_) => func::LOGOUT,
            Self::CreateChannel { .. } => func::CREATE_CHANNEL,
            Self::SetPrimary(_) => func::SET_PRIMARY,
            Self::SetRollover { .. } => func::SET_ROLLOVER,
            Self::SyncChannel(_) => func::SYNC_CHANNEL,
            Self::ScanChannel { .. } => func::SCAN_CHANNEL,
            Self::AddBot { .. } => func::ADD_BOT,
            Self::RemoveBot { .. } => func::REMOVE_BOT,
            Self::CheckBots => func::CHECK_BOTS,
            Self::SetPreset(_) => func::SET_PRESET,
            Self::SetAutoSync(_) => func::UPDATE_SETTINGS,
            Self::SetBotRate { .. } => func::SET_BOT_RATE,
            Self::CreateFolder { .. } => func::CREATE_FOLDER,
            Self::Rename { folder: true, .. } => func::RENAME_FOLDER,
            Self::Rename { folder: false, .. } => func::RENAME_FILE,
            Self::Move { folders: true, .. } => func::MOVE_FOLDER,
            Self::Move { folders: false, .. } => func::MOVE_FILE,
            Self::Copy { .. } => func::COPY_FILE,
            Self::Trash(_) => func::TRASH_FILE,
            Self::Restore(_) => func::RESTORE_FILE,
            Self::DeleteForever(_) => func::DELETE_FILE,
            Self::EmptyTrash => func::EMPTY_TRASH,
            Self::Favorite { .. } => func::SET_FAVORITE,
            Self::Pin { .. } => func::SET_PINNED,
            Self::SaveNote { .. } => func::SAVE_NOTE,
            Self::Upload { .. } => func::UPLOAD_PATH,
            Self::Download { .. } => func::DOWNLOAD_FILE,
            Self::Pause(_) => func::PAUSE,
            Self::Resume(_) => func::RESUME,
            Self::Cancel(_) => func::CANCEL,
            Self::Retry(_) => func::RETRY,
            Self::PauseAll => func::PAUSE_ALL,
            Self::LimitSpeed(_) => func::LIMIT_SPEED,
            Self::ResumeAll => func::RESUME_ALL,
            Self::ProbeLink(_) => func::PROBE_LINK,
            Self::DownloadLink { .. } => func::DOWNLOAD_LINK,
            Self::InspectTorrent(_) => func::INSPECT_TORRENT,
            Self::InspectMagnet(_) => func::INSPECT_MAGNET,
            Self::DownloadTorrent { .. } => func::DOWNLOAD_TORRENT,
            Self::StreamUrl { .. } => func::STREAM_URL,
            Self::TextPreview(_) => func::TEXT_PREVIEW,
            Self::Thumbnail(_) => func::THUMBNAIL,
            Self::EnableEncryption(_) => func::ENABLE_ENCRYPTION,
            Self::Unlock(_) => func::UNLOCK,
            Self::Lock => func::LOCK,
            Self::BackupKey { .. } => func::BACKUP_KEY,
            Self::RestoreKey { .. } => func::RESTORE_KEY,
            Self::ChangePassphrase { .. } => func::CHANGE_PASSPHRASE,
            Self::SaveRule(_) => func::SAVE_RULE,
            Self::DeleteRule(_) => func::DELETE_RULE,
            Self::BackupNow(_) => func::BACKUP_NOW,
            Self::SetQuota(_) => func::SET_QUOTA,
            Self::ClearCache(_) => func::CLEAR_CACHE,
            Self::ClearAllCache => func::CLEAR_ALL_CACHE,
            Self::SaveProxy { .. } => func::SAVE_PROXY,
            Self::DeleteProxy(_) => func::DELETE_PROXY,
            Self::UseProxy(_) => func::USE_PROXY,
            Self::TestProxy(_) => func::TEST_PROXY,
            Self::ExportConfig { .. } => func::EXPORT_CONFIG,
            Self::ImportConfig { .. } => func::IMPORT_CONFIG,
        }
    }
}

macro_rules! functions {
    ($($konst:ident = $name:literal,)*) => {
        /// Names of the contract methods the interface depends on.
        pub mod func {
            $(pub const $konst: &str = $name;)*
            pub const COMMANDS: &[&str] = &[$($name),*];
        }
    };
}

functions! {
    SET_API = "set_api_credentials",
    START_PHONE = "start_phone_login",
    SUBMIT_CODE = "submit_login_code",
    RESEND_CODE = "resend_login_code",
    SUBMIT_PASSWORD = "submit_2fa_password",
    START_QR = "start_qr_login",
    POLL_QR = "poll_qr_login",
    CANCEL_AUTH = "cancel_auth",
    SWITCH_ACCOUNT = "switch_account",
    LOGOUT = "logout_account",
    CREATE_CHANNEL = "create_storage_channel",
    SET_PRIMARY = "set_primary_channel",
    SET_ROLLOVER = "update_channel_rollover",
    SYNC_CHANNEL = "sync_channel_now",
    SCAN_CHANNEL = "scan_and_import_channel",
    ADD_BOT = "add_bot_to_channel",
    REMOVE_BOT = "remove_bot_from_channel",
    CHECK_BOTS = "check_bots_health",
    SET_PRESET = "set_rate_limit_preset",
    UPDATE_SETTINGS = "update_settings",
    SET_BOT_RATE = "update_bot_rate_limit",
    CREATE_FOLDER = "create_folder",
    RENAME_FOLDER = "rename_folder",
    RENAME_FILE = "rename_file",
    MOVE_FILE = "move_file",
    MOVE_FOLDER = "move_folder",
    COPY_FILE = "copy_file",
    TRASH_FILE = "trash_file",
    RESTORE_FILE = "restore_file",
    DELETE_FILE = "delete_file_permanently",
    EMPTY_TRASH = "empty_trash",
    SET_FAVORITE = "set_favorite",
    SET_PINNED = "set_offline_pinned",
    SAVE_NOTE = "create_or_update_note",
    UPLOAD_PATH = "enqueue_upload_path",
    DOWNLOAD_FILE = "enqueue_download_file",
    PAUSE = "pause_transfer",
    RESUME = "resume_transfer",
    CANCEL = "cancel_transfer",
    RETRY = "retry_transfer",
    PAUSE_ALL = "pause_all_transfers",
    LIMIT_SPEED = "update_download_speed_limits",
    RESUME_ALL = "resume_all_transfers",
    PROBE_LINK = "probe_http_url",
    DOWNLOAD_LINK = "enqueue_http_download",
    INSPECT_TORRENT = "inspect_torrent_file",
    INSPECT_MAGNET = "inspect_magnet_uri",
    DOWNLOAD_TORRENT = "enqueue_torrent_download",
    STREAM_URL = "create_stream_url",
    TEXT_PREVIEW = "read_file_text_preview",
    THUMBNAIL = "fetch_decrypted_thumbnail",
    ENABLE_ENCRYPTION = "enable_drive_encryption",
    UNLOCK = "unlock_drive",
    LOCK = "lock_drive",
    BACKUP_KEY = "create_key_backup",
    RESTORE_KEY = "restore_key_backup",
    CHANGE_PASSPHRASE = "change_passphrase",
    SAVE_RULE = "upsert_backup_rule",
    DELETE_RULE = "delete_backup_rule",
    BACKUP_NOW = "trigger_backup_now",
    SET_QUOTA = "set_cache_quota_bytes",
    CLEAR_CACHE = "clear_cache_category",
    CLEAR_ALL_CACHE = "clear_all_non_pinned_cache",
    SAVE_PROXY = "upsert_proxy",
    DELETE_PROXY = "delete_proxy",
    USE_PROXY = "set_active_proxy",
    TEST_PROXY = "probe_proxy",
    EXPORT_CONFIG = "export_encrypted_config",
    IMPORT_CONFIG = "import_encrypted_config",
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Done,
    CodeSent { phone_masked: String, resend_after: u64 },
    PasswordNeeded,
    SignedIn,
    Qr { handle: String, url: String, expires_at: i64 },
    QrPending,
    Link(HttpProbe),
    Torrent(Torrent),
    Stream { url: Secret, expires_at: i64 },
    Text(String),
    Image(Vec<u8>),
    Scan(ScanReport),
    Freed(u64),
    Latency(u32),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_redacted_in_debug_output() {
        let command = Command::AddBot { channel: "c".into(), token: Secret("12345:abcdef".into()) };
        let text = format!("{command:?}");
        assert!(!text.contains("abcdef"), "{text}");
    }

    #[test]
    fn flood_wait_keeps_its_countdown() {
        let error = UiError::from(DriveError::FloodWait { seconds: 42 });
        assert_eq!(error.retry_after, Some(42));
        assert_eq!(error.text_key(), "error_flood_wait");
        assert_eq!(UiError::from(DriveError::FloodWait { seconds: -1 }).retry_after, None);
    }

    #[test]
    fn internal_errors_use_generic_copy() {
        assert_eq!(UiError::new(ErrorCode::Internal).text_key(), "error_internal");
    }

    #[test]
    fn quota_warns_before_the_limit() {
        let at = |used| AdminQuota { used, limit: 50 };
        assert!(!at(47).is_near());
        assert!(at(48).is_near() && at(49).is_near());
        assert!(!at(49).is_full());
        assert!(at(50).is_full() && !at(50).is_near());
    }

    #[test]
    fn eta_needs_speed_and_size() {
        let mut t =
            Transfer { id: "1".into(), source: TransferSource::Upload, name: "a".into(), state: TransferState::Running, done: 50, total: Some(100), speed: 20, error: None };
        assert_eq!(t.eta_secs(), Some(3));
        t.speed = 0;
        assert_eq!(t.eta_secs(), None);
        t.total = None;
        assert_eq!(t.fraction(), None);
    }

    #[test]
    fn move_batches_must_have_one_item_kind_and_route_to_matching_contract() {
        let entry = |id: &str, kind| Entry {
            id: id.into(),
            name: id.into(),
            path: format!("/{id}"),
            kind,
            mime: String::new(),
            size: 0,
            modified: 0,
            favorite: false,
            pinned: false,
            parts: 1,
            channel: String::new(),
            encrypted: false,
            sha256: None,
        };
        let files = vec![entry("file", FileKind::Other)];
        let folders = vec![entry("folder", FileKind::Folder)];
        let mixed = vec![files[0].clone(), folders[0].clone()];
        assert_eq!(move_folders(&files), Some(false));
        assert_eq!(move_folders(&folders), Some(true));
        assert_eq!(move_folders(&mixed), None);
        assert_eq!(move_folders(&[]), None);
        assert_eq!(Command::Move { ids: vec!["f".into()], to: None, folders: false }.function(), func::MOVE_FILE);
        assert_eq!(Command::Move { ids: vec!["d".into()], to: None, folders: true }.function(), func::MOVE_FOLDER);
    }

    #[test]
    fn file_kind_uses_mime_then_extension() {
        assert_eq!(FileKind::from_mime("image/png", "a"), FileKind::Image);
        assert_eq!(FileKind::from_mime("application/zip", "a.ZIP"), FileKind::Archive);
        assert_eq!(FileKind::from_mime("", "notes.md"), FileKind::Document);
        assert_eq!(FileKind::from_mime("", "firmware"), FileKind::Other);
    }
}
