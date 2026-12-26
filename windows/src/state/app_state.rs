//! Engine-facing state and its reducer. No drawing and no I/O happens here.

use std::collections::{BTreeSet, HashMap, VecDeque};

use drive_core::{AuthState, EngineEvent, ErrorCode, SelfCheckReport};

use crate::engine::{EngineNotice, Msg};
use crate::model::{
    Account, AdminQuota, BackupRule, Bot, BotState, Channel, Command, Data, Encryption, EngineSettings, Entry, FileKind, HttpProbe, Proxy, Query, Reply, ScanReport, Secret,
    Storage, Torrent, Transfer, TransferSource, TransferState, UiError,
};

fn mask_phone(phone: &str) -> String {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    let prefix: String = digits.chars().take(2).collect();
    let suffix: String = digits.chars().rev().take(2).collect::<String>().chars().rev().collect();
    let hidden = "•".repeat(digits.chars().count().saturating_sub(prefix.len() + suffix.len()).max(3));
    format!("+{prefix} {hidden} {suffix}")
}

/// Data that is loaded from the engine. Old data stays visible while it reloads.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot<T> {
    pub data: Option<T>,
    pub error: Option<UiError>,
    pub loading: bool,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self { data: None, error: None, loading: false }
    }
}

impl<T> Slot<T> {
    fn set(&mut self, result: Result<T, UiError>) {
        self.loading = false;
        match result {
            Ok(data) => {
                self.data = Some(data);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn started() -> Self {
        Self { loading: true, ..Self::default() }
    }

    pub fn is_idle(&self) -> bool {
        self.data.is_none() && self.error.is_none() && !self.loading
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum AuthStep {
    #[default]
    Phone,
    Code {
        phone_masked: String,
        resend_at: i64,
    },
    Password,
    Qr {
        handle: String,
        url: String,
        expires_at: i64,
    },
    Done,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Auth {
    pub step: AuthStep,
    pub error: Option<UiError>,
    pub retry_at: Option<i64>,
}

impl Auth {
    fn at(step: AuthStep) -> Self {
        Self { step, ..Self::default() }
    }

    pub fn resend_in(&self, now: i64) -> u64 {
        match self.step {
            AuthStep::Code { resend_at, .. } => remaining(resend_at, now),
            _ => 0,
        }
    }

    pub fn qr_expired(&self, now: i64) -> bool {
        matches!(self.step, AuthStep::Qr { expires_at, .. } if expires_at <= now)
    }
}

/// Seconds until `until`, or 0.
pub fn remaining(until: i64, now: i64) -> u64 {
    u64::try_from(until.saturating_sub(now)).unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Success,
    Error,
}

/// A short message. Byte counts are kept as numbers and formatted when drawn.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Text(String),
    Bytes(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub tone: Tone,
    pub key: &'static str,
    pub arg: Option<Arg>,
    pub until: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Query(Query),
    Execute(Command),
    ShowWindow,
    RequestExit,
    Incoming(Vec<String>),
}

const LOG_LIMIT: usize = 500;

#[derive(Debug, Default)]
pub struct Store {
    pub accounts: Slot<Vec<Account>>,
    pub channels: Slot<Vec<Channel>>,
    pub bots: Slot<Vec<Bot>>,
    pub quota: Slot<AdminQuota>,
    pub files: Slot<Vec<Entry>>,
    pub found: Slot<Vec<Entry>>,
    pub trash: Slot<Vec<Entry>>,
    pub offline: Slot<Vec<Entry>>,
    pub transfers: Slot<Vec<Transfer>>,
    pub encryption: Slot<Encryption>,
    pub rules: Slot<Vec<BackupRule>>,
    pub storage: Slot<Storage>,
    pub proxies: Slot<Vec<Proxy>>,
    pub settings: Slot<EngineSettings>,
    pub engine_log: Slot<Vec<(i64, String)>>,
    /// Limit accepted by the engine since the program started. The engine cannot be asked for it.
    pub speed_limit: Option<u64>,
    pub self_check: Slot<SelfCheckReport>,

    /// Open folder and its ancestors, root excluded.
    pub path: Vec<(String, String)>,
    pub search: String,
    pub auth: Auth,
    pub api_saved: bool,
    pub probe: Slot<HttpProbe>,
    pub torrent: Slot<Torrent>,
    pub scan: Slot<ScanReport>,
    pub text: Slot<String>,
    pub image: Slot<Vec<u8>>,
    pub latency: HashMap<String, (u32, i64)>,
    pub stream: Option<(Secret, i64)>,
    /// Windows has no network connection. What was loaded stays on screen.
    pub disconnected: bool,
    pub bots_checked: Option<i64>,

    busy: HashMap<&'static str, usize>,
    pub toasts: Vec<Toast>,
    /// Codes and function names only, so nothing private can appear here.
    pub log: VecDeque<(i64, String)>,
}

fn ask(query: Query) -> Vec<Effect> {
    vec![Effect::Query(query)]
}

impl Store {
    pub fn folder(&self) -> Option<String> {
        self.path.last().map(|(id, _)| id.clone())
    }

    pub fn is_busy(&self, function: &str) -> bool {
        self.busy.contains_key(function)
    }

    pub fn active_transfers(&self) -> usize {
        self.transfers.data.iter().flatten().filter(|t| t.state.can_pause()).count()
    }

    pub fn toast(&mut self, tone: Tone, key: &'static str, arg: Option<Arg>, now: i64) {
        self.toasts.retain(|t| t.key != key || t.arg != arg);
        self.toasts.push(Toast { tone, key, arg, until: now + if tone == Tone::Error { 8 } else { 4 } });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    fn note(&mut self, now: i64, text: String) {
        if self.log.len() == LOG_LIMIT {
            self.log.pop_front();
        }
        self.log.push_back((now, text));
    }

    /// Marks a query as running. Called when it is handed to the engine.
    pub fn querying(&mut self, query: &Query) {
        match query {
            Query::Accounts => self.accounts.loading = true,
            Query::Channels => self.channels.loading = true,
            Query::Bots => self.bots.loading = true,
            Query::AdminQuota(_) => self.quota.loading = true,
            Query::Folder(_) => self.files.loading = true,
            Query::Search(_) => self.found.loading = true,
            Query::Trash => self.trash.loading = true,
            Query::Offline => self.offline.loading = true,
            Query::Transfers => self.transfers.loading = true,
            Query::Encryption => self.encryption.loading = true,
            Query::BackupRules => self.rules.loading = true,
            Query::Storage => self.storage.loading = true,
            Query::Proxies => self.proxies.loading = true,
            Query::Settings => self.settings.loading = true,
            Query::EngineLog => self.engine_log.loading = true,
        }
    }

    pub fn executing(&mut self, command: &Command) {
        *self.busy.entry(command.function()).or_default() += 1;
        match command {
            Command::ProbeLink(_) => self.probe = Slot::started(),
            Command::InspectTorrent(_) | Command::InspectMagnet(_) => self.torrent = Slot::started(),
            Command::ScanChannel { .. } => self.scan = Slot::started(),
            Command::TextPreview(_) => self.text = Slot::started(),
            Command::Thumbnail(_) => self.image = Slot::started(),
            _ => {}
        }
    }

    pub fn apply(&mut self, msg: Msg, now: i64) -> Vec<Effect> {
        match msg {
            Msg::Loaded { query, result } => {
                self.loaded(&query, result, now);
                Vec::new()
            }
            Msg::Replied { command, result } => self.replied(command, result, now),
            Msg::Notice(EngineNotice::Missed) => {
                // The contract says events are best effort, so ask for the real state.
                for transfer in self.transfers.data.iter_mut().flatten().filter(|t| t.state.can_cancel()) {
                    transfer.state = TransferState::Unknown;
                    transfer.speed = 0;
                }
                vec![Effect::Query(Query::Transfers), Effect::Query(Query::Folder(self.folder()))]
            }
            Msg::Notice(EngineNotice::Event(event)) => self.event(event, now),
            Msg::SelfCheck(result) => {
                self.self_check.set(result);
                Vec::new()
            }
            Msg::Network(online) => {
                let returned = online && self.disconnected;
                self.disconnected = !online;
                if returned { vec![Effect::Query(Query::Transfers), Effect::Query(Query::Folder(self.folder()))] } else { Vec::new() }
            }
            Msg::TrayOpen => vec![Effect::ShowWindow],
            Msg::TrayPauseAll => vec![Effect::Execute(Command::PauseAll)],
            Msg::TrayResumeAll => vec![Effect::Execute(Command::ResumeAll)],
            Msg::TrayExit => vec![Effect::RequestExit],
            Msg::Forwarded(items) => vec![Effect::ShowWindow, Effect::Incoming(items)],
            Msg::FolderSettled(rule) => vec![Effect::Execute(Command::BackupNow(rule))],
        }
    }

    fn loaded(&mut self, query: &Query, result: Result<Data, UiError>, now: i64) {
        if let Err(error) = &result {
            self.note(now, format!("{} -> {:?}", query.function(), error.code));
        }
        macro_rules! put {
            ($slot:expr, $variant:ident) => {
                match result {
                    Ok(Data::$variant(value)) => $slot.set(Ok(value)),
                    Ok(_) => $slot.set(Err(UiError::new(ErrorCode::Internal))),
                    Err(error) => $slot.set(Err(error)),
                }
            };
        }
        match query {
            Query::Accounts => put!(self.accounts, Accounts),
            Query::Channels => put!(self.channels, Channels),
            Query::Bots => put!(self.bots, Bots),
            Query::AdminQuota(_) => put!(self.quota, AdminQuota),
            // A late answer for a folder or search that is no longer open is dropped.
            Query::Folder(id) if *id == self.folder() => put!(self.files, Entries),
            Query::Search(text) if *text == self.search => put!(self.found, Entries),
            Query::Folder(_) | Query::Search(_) => {}
            Query::Trash => put!(self.trash, Entries),
            Query::Offline => put!(self.offline, Entries),
            Query::Transfers => put!(self.transfers, Transfers),
            Query::Encryption => put!(self.encryption, Encryption),
            Query::BackupRules => put!(self.rules, BackupRules),
            Query::Storage => put!(self.storage, Storage),
            Query::Proxies => put!(self.proxies, Proxies),
            Query::Settings => put!(self.settings, Settings),
            Query::EngineLog => put!(self.engine_log, EngineLog),
        }
    }

    fn replied(&mut self, command: Command, result: Result<Reply, UiError>, now: i64) -> Vec<Effect> {
        let function = command.function();
        if let Some(count) = self.busy.get_mut(function) {
            *count -= 1;
            if *count == 0 {
                self.busy.remove(function);
            }
        }
        match result {
            Ok(reply) => {
                self.note(now, format!("{function} -> ok"));
                self.succeeded(command, reply, now)
            }
            Err(error) => {
                self.note(now, format!("{function} -> {:?}", error.code));
                self.failed(&command, error, now);
                Vec::new()
            }
        }
    }

    fn failed(&mut self, command: &Command, error: UiError, now: i64) {
        match command {
            Command::StartPhone(_) | Command::SubmitCode(_) | Command::ResendCode | Command::SubmitPassword(_) | Command::StartQr | Command::PollQr(_) => {
                if matches!(command, Command::SubmitCode(_)) && error.code == ErrorCode::AuthPassword {
                    self.auth = Auth::at(AuthStep::Password);
                    return;
                }
                self.auth.retry_at = error.retry_after.and_then(|s| i64::try_from(s).ok()).map(|s| now.saturating_add(s));
                if error.code == ErrorCode::AuthQr
                    && let AuthStep::Qr { expires_at, .. } = &mut self.auth.step
                {
                    *expires_at = now;
                }
                self.auth.error = Some(error);
            }
            Command::ProbeLink(_) => self.probe.set(Err(error)),
            Command::InspectTorrent(_) | Command::InspectMagnet(_) => self.torrent.set(Err(error)),
            Command::ScanChannel { .. } => self.scan.set(Err(error)),
            Command::TextPreview(_) => self.text.set(Err(error)),
            Command::Thumbnail(_) => self.image.set(Err(error)),
            _ => self.toast(Tone::Error, error.text_key(), None, now),
        }
    }

    fn succeeded(&mut self, command: Command, reply: Reply, now: i64) -> Vec<Effect> {
        match reply {
            Reply::Done | Reply::Freed(_) => self.finished(command, now),
            Reply::CodeSent { phone_masked, resend_after } => {
                let wait = i64::try_from(resend_after).unwrap_or(i64::MAX);
                self.auth = Auth::at(AuthStep::Code { phone_masked, resend_at: now.saturating_add(wait) });
                Vec::new()
            }
            Reply::PasswordNeeded => {
                self.auth = Auth::at(AuthStep::Password);
                Vec::new()
            }
            Reply::SignedIn => {
                self.auth = Auth::at(AuthStep::Done);
                vec![Effect::Query(Query::Accounts), Effect::Query(Query::Channels), Effect::Query(Query::Folder(self.folder()))]
            }
            Reply::Qr { handle, url, expires_at } => {
                self.auth = Auth::at(AuthStep::Qr { handle, url, expires_at });
                Vec::new()
            }
            Reply::QrPending => Vec::new(),
            Reply::Link(probe) => {
                self.probe.set(Ok(probe));
                Vec::new()
            }
            Reply::Torrent(torrent) => {
                self.torrent.set(Ok(torrent));
                Vec::new()
            }
            Reply::Text(text) => {
                self.text.set(Ok(text));
                Vec::new()
            }
            Reply::Image(bytes) => {
                self.image.set(Ok(bytes));
                Vec::new()
            }
            Reply::Stream { url, expires_at } => {
                self.stream = Some((url, expires_at));
                Vec::new()
            }
            Reply::Scan(report) => {
                self.scan.set(Ok(report));
                if matches!(command, Command::ScanChannel { dry_run: false, .. }) { ask(Query::Folder(self.folder())) } else { Vec::new() }
            }
            Reply::Latency(ms) => {
                if let Command::TestProxy(id) = command {
                    self.latency.insert(id, (ms, now));
                }
                Vec::new()
            }
        }
    }

    /// Decides what to reload after a command. Nothing is assumed about the new state.
    fn finished(&mut self, command: Command, now: i64) -> Vec<Effect> {
        let folder = Query::Folder(self.folder());
        match command {
            Command::SetApi { .. } => {
                self.api_saved = true;
                self.toast(Tone::Success, "setup_saved", None, now);
                Vec::new()
            }
            Command::StartPhone(phone) => {
                if self.auth.step != AuthStep::Done {
                    self.auth = Auth::at(AuthStep::Code { phone_masked: mask_phone(&phone.0), resend_at: now });
                }
                Vec::new()
            }
            Command::SubmitCode(_) | Command::SubmitPassword(_) => {
                self.auth = Auth::at(AuthStep::Done);
                vec![Effect::Query(Query::Accounts), Effect::Query(Query::Channels), Effect::Query(folder)]
            }
            Command::CancelAuth => {
                self.auth = Auth::default();
                Vec::new()
            }
            Command::SwitchAccount(_) | Command::Logout(_) => {
                self.path.clear();
                vec![Effect::Query(Query::Accounts), Effect::Query(Query::Channels), Effect::Query(Query::Folder(None)), Effect::Query(Query::Transfers)]
            }
            Command::CreateChannel { .. } | Command::SetPrimary(_) | Command::SetRollover { .. } | Command::SyncChannel(_) => ask(Query::Channels),
            Command::AddBot { channel, .. } | Command::RemoveBot { channel, .. } => vec![Effect::Query(Query::Bots), Effect::Query(Query::AdminQuota(channel))],
            Command::CheckBots => {
                self.bots_checked = Some(now);
                ask(Query::Bots)
            }
            Command::SetPreset(_) => vec![Effect::Query(Query::Settings), Effect::Query(Query::Bots)],
            Command::SetAutoSync(_) => ask(Query::Settings),
            Command::LimitSpeed(limit) => {
                self.speed_limit = Some(limit);
                self.toast(Tone::Success, "transfer_limit_set", None, now);
                Vec::new()
            }
            Command::SetBotRate { .. } => ask(Query::Bots),
            Command::Restore(ids) => {
                self.toast(Tone::Success, "trash_restored", Some(Arg::Text(ids.len().to_string())), now);
                ask(Query::Trash)
            }
            Command::DeleteForever(_) | Command::EmptyTrash => ask(Query::Trash),
            Command::Pin { .. } => vec![Effect::Query(Query::Offline), Effect::Query(folder)],
            Command::SaveNote { .. } => {
                self.toast(Tone::Success, "preview_note_saved", None, now);
                ask(folder)
            }
            Command::CreateFolder { .. } | Command::Rename { .. } | Command::Move { .. } | Command::Copy { .. } | Command::Trash(_) | Command::Favorite { .. } => ask(folder),
            Command::Upload { .. }
            | Command::Download { .. }
            | Command::Pause(_)
            | Command::Resume(_)
            | Command::Cancel(_)
            | Command::Retry(_)
            | Command::PauseAll
            | Command::ResumeAll
            | Command::DownloadLink { .. }
            | Command::DownloadTorrent { .. } => ask(Query::Transfers),
            Command::EnableEncryption(_) | Command::Unlock(_) | Command::Lock | Command::BackupKey { .. } | Command::RestoreKey { .. } | Command::ChangePassphrase { .. } => {
                self.toast(Tone::Success, "crypto_done", None, now);
                ask(Query::Encryption)
            }
            Command::SaveRule(_) | Command::DeleteRule(_) => ask(Query::BackupRules),
            Command::BackupNow(_) => {
                self.toast(Tone::Success, "backup_started", None, now);
                ask(Query::Transfers)
            }
            Command::ClearCache(_) | Command::ClearAllCache | Command::SetQuota(_) => ask(Query::Storage),
            Command::SaveProxy { .. } | Command::DeleteProxy(_) | Command::UseProxy(_) => ask(Query::Proxies),
            Command::ExportConfig { .. } | Command::ImportConfig { .. } => {
                self.toast(Tone::Success, "settings_saved", None, now);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn event(&mut self, event: EngineEvent, now: i64) -> Vec<Effect> {
        use TransferState::{Cancelled, Completed, Failed, Paused, Running};
        match event {
            EngineEvent::TransferProgress { transfer_id, transferred_bytes, total_bytes, bytes_per_sec } => {
                self.progress(&transfer_id, transferred_bytes, Some(total_bytes), bytes_per_sec)
            }
            EngineEvent::DownloadTaskProgress { task_id, downloaded_bytes, total_bytes, bytes_per_sec } => self.progress(&task_id, downloaded_bytes, total_bytes, bytes_per_sec),
            EngineEvent::TransferPaused { transfer_id } => self.transition(&transfer_id, Paused, None),
            EngineEvent::TransferResumed { transfer_id } => self.transition(&transfer_id, Running, None),
            EngineEvent::TransferCancelled { transfer_id: id } | EngineEvent::DownloadTaskCancelled { task_id: id } => self.transition(&id, Cancelled, None),
            EngineEvent::TransferFailed { transfer_id: id, code, .. } | EngineEvent::DownloadTaskFailed { task_id: id, code, .. } => {
                self.note(now, format!("transfer -> {code:?}"));
                self.transition(&id, Failed, Some(UiError::new(code)))
            }
            EngineEvent::TransferCompleted { transfer_id, .. } => {
                let mut effects = self.transition(&transfer_id, Completed, None);
                effects.push(Effect::Query(Query::Folder(self.folder())));
                effects
            }
            EngineEvent::DownloadTaskCompleted { task_id, .. } => self.transition(&task_id, Completed, None),
            EngineEvent::TransferStarted { .. } | EngineEvent::DownloadTaskStarted { .. } => ask(Query::Transfers),
            EngineEvent::FileTreeChanged => ask(Query::Folder(self.folder())),
            EngineEvent::ChannelChanged { .. } | EngineEvent::RolloverOccurred { .. } | EngineEvent::SyncCompleted { .. } => ask(Query::Channels),
            EngineEvent::SyncFailed { code, .. } => {
                self.note(now, format!("sync -> {code:?}"));
                self.toast(Tone::Error, UiError::new(code).text_key(), None, now);
                ask(Query::Channels)
            }
            EngineEvent::BotPoolChanged { .. } | EngineEvent::BotPromoted { .. } | EngineEvent::BotDemoted { .. } => ask(Query::Bots),
            EngineEvent::AdminQuotaWarning { used, limit, .. } => {
                self.quota.set(Ok(AdminQuota { used, limit }));
                Vec::new()
            }
            EngineEvent::EncryptionStateChanged { .. } | EngineEvent::KeyBackupCreated | EngineEvent::KeyBackupRestored => ask(Query::Encryption),
            EngineEvent::CacheCleared { freed_bytes, .. } => {
                // The figure comes from the engine, not from an estimate.
                self.toast(Tone::Success, "storage_freed", Some(Arg::Bytes(freed_bytes)), now);
                ask(Query::Storage)
            }
            EngineEvent::AuthStateChanged { state, .. } => {
                let authorized = state == AuthState::Authorized;
                match state {
                    AuthState::AwaitingPassword => self.auth = Auth::at(AuthStep::Password),
                    AuthState::Authorized => self.auth = Auth::at(AuthStep::Done),
                    AuthState::LoggedOut | AuthState::AwaitingCode | AuthState::AwaitingQr => {}
                }
                if authorized { vec![Effect::Query(Query::Accounts), Effect::Query(Query::Channels), Effect::Query(Query::Folder(self.folder()))] } else { ask(Query::Accounts) }
            }
            EngineEvent::AccountChanged { .. } => ask(Query::Accounts),
            EngineEvent::SecurityWarning { kind, .. } => {
                self.note(now, format!("security -> {kind:?}"));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn progress(&mut self, id: &str, done: u64, total: Option<u64>, speed: u64) -> Vec<Effect> {
        let Some(t) = self.transfers.data.iter_mut().flatten().find(|t| t.id == id) else {
            return ask(Query::Transfers);
        };
        // A late progress event must not revive a finished or paused transfer.
        if matches!(t.state, TransferState::Running | TransferState::Queued | TransferState::Unknown) {
            t.state = TransferState::Running;
            t.done = done;
            t.total = total.or(t.total);
            t.speed = speed;
        }
        Vec::new()
    }

    fn transition(&mut self, id: &str, state: TransferState, error: Option<UiError>) -> Vec<Effect> {
        let Some(t) = self.transfers.data.iter_mut().flatten().find(|t| t.id == id) else {
            return ask(Query::Transfers);
        };
        t.state = state;
        t.error = error;
        if state != TransferState::Running {
            t.speed = 0;
        }
        if state == TransferState::Completed {
            t.done = t.total.unwrap_or(t.done);
        }
        Vec::new()
    }
}

/// Seconds a bot still has to wait, if any.
pub fn bot_wait(bot: &Bot, now: i64) -> Option<u64> {
    let left = bot.wait_until.map_or(0, |until| remaining(until, now));
    (left > 0 && !matches!(bot.state, BotState::Revoked | BotState::Removing)).then_some(left)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileFilter {
    #[default]
    All,
    Images,
    Videos,
    Audio,
    Documents,
    Archives,
    Favorites,
}

impl FileFilter {
    pub const ALL: [(Self, &'static str); 7] = [
        (Self::All, "filter_all"),
        (Self::Images, "filter_images"),
        (Self::Videos, "filter_videos"),
        (Self::Audio, "filter_audio"),
        (Self::Documents, "filter_documents"),
        (Self::Archives, "filter_archives"),
        (Self::Favorites, "filter_favorites"),
    ];

    fn matches(self, e: &Entry) -> bool {
        match self {
            Self::All => true,
            Self::Images => e.kind == FileKind::Image,
            Self::Videos => e.kind == FileKind::Video,
            Self::Audio => e.kind == FileKind::Audio,
            Self::Documents => e.kind == FileKind::Document,
            Self::Archives => e.kind == FileKind::Archive,
            Self::Favorites => e.favorite,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Name,
    Date,
    Size,
    Type,
}

impl SortKey {
    pub const ALL: [(Self, &'static str); 4] = [(Self::Name, "sort_name"), (Self::Date, "sort_date"), (Self::Size, "sort_size"), (Self::Type, "sort_type")];
}

/// Filters and sorts what the engine returned. Folders stay first.
pub fn arrange(entries: &[Entry], filter: FileFilter, sort: SortKey, descending: bool) -> Vec<&Entry> {
    let mut list: Vec<&Entry> = entries.iter().filter(|e| filter.matches(e)).collect();
    list.sort_by(|a, b| {
        let by_name = || a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id));
        let order = match sort {
            SortKey::Name => by_name(),
            SortKey::Date => a.modified.cmp(&b.modified).then_with(by_name),
            SortKey::Size => a.size.cmp(&b.size).then_with(by_name),
            SortKey::Type => (a.kind as u8).cmp(&(b.kind as u8)).then_with(by_name),
        };
        b.is_folder().cmp(&a.is_folder()).then(if descending { order.reverse() } else { order })
    });
    list
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransferFilter {
    #[default]
    All,
    Uploads,
    Downloads,
    Links,
    Torrents,
}

impl TransferFilter {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::All, "transfer_tab_all"),
        (Self::Uploads, "transfer_tab_uploads"),
        (Self::Downloads, "transfer_tab_downloads"),
        (Self::Links, "transfer_tab_http"),
        (Self::Torrents, "transfer_tab_torrents"),
    ];

    pub fn matches(self, t: &Transfer) -> bool {
        match self {
            Self::All => true,
            Self::Uploads => t.source == TransferSource::Upload,
            Self::Downloads => t.source == TransferSource::Download,
            Self::Links => t.source == TransferSource::Link,
            Self::Torrents => t.source == TransferSource::Torrent,
        }
    }
}

/// Selected rows with Explorer rules: plain, Ctrl and Shift clicks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    ids: BTreeSet<String>,
    anchor: Option<String>,
}

impl Selection {
    pub fn click(&mut self, id: &str, order: &[&str], ctrl: bool, shift: bool) {
        let position = |wanted: &str| order.iter().position(|o| *o == wanted);
        if shift && let (Some(a), Some(b)) = (self.anchor.as_deref().and_then(position), position(id)) {
            if !ctrl {
                self.ids.clear();
            }
            self.ids.extend(order[a.min(b)..=a.max(b)].iter().map(|s| (*s).to_string()));
            return;
        }
        if !ctrl {
            self.ids = BTreeSet::from([id.to_string()]);
        } else if !self.ids.remove(id) {
            self.ids.insert(id.to_string());
        }
        self.anchor = Some(id.to_string());
    }

    /// A right click keeps a selection that already contains the row.
    pub fn context(&mut self, id: &str) {
        if !self.ids.contains(id) {
            self.click(id, &[], false, false);
        }
    }

    pub fn select_all(&mut self, order: &[&str]) {
        self.ids = order.iter().map(|s| (*s).to_string()).collect();
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Drops ids that no longer exist.
    pub fn retain(&mut self, order: &[&str]) {
        self.ids.retain(|id| order.contains(&id.as_str()));
    }

    pub fn contains(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn ids(&self) -> Vec<String> {
        self.ids.iter().cloned().collect()
    }
}

#[cfg(test)]
#[path = "app_state_tests.rs"]
mod tests;
