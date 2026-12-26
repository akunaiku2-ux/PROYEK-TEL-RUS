//! Sample data for design work and interface tests. Release builds cannot contain it.

use std::sync::{Mutex, PoisonError, mpsc};

use drive_core::{CacheCategory, ComponentStatus, ErrorCode, SelfCheckReport};

use super::{EngineNotice, Gateway};
use crate::model::{
    Account, AdminQuota, BackupRule, Bot, BotState, Channel, Command, Data, Encryption, EngineSettings, Entry, FileKind, HttpProbe, Proxy, ProxyKind, Query, RatePreset, Reply,
    ScanReport, Secret, Storage, Torrent, TorrentFile, Transfer, TransferSource, TransferState, UiError,
};

pub struct PreviewGateway {
    now: i64,
    transfers: Mutex<Vec<Transfer>>,
    settings: Mutex<EngineSettings>,
    events: Mutex<mpsc::Receiver<EngineNotice>>,
    stop: Mutex<Option<mpsc::Sender<EngineNotice>>>,
}

fn entry(id: &str, name: &str, mime: &str, size: u64, modified: i64) -> Entry {
    Entry {
        id: id.into(),
        name: name.into(),
        path: format!("/{name}"),
        kind: if mime.is_empty() { FileKind::Folder } else { FileKind::from_mime(mime, name) },
        mime: mime.into(),
        size,
        modified,
        favorite: id == "f2",
        pinned: id == "f3",
        parts: if size > 1_900_000_000 { 2 } else { 1 },
        channel: "Sample channel".into(),
        encrypted: true,
        sha256: None,
    }
}

fn channel(id: &str, title: &str, primary: bool, used_bytes: u64, last_sync: Option<i64>) -> Channel {
    let (capacity_bytes, rollover) = if primary { (Some(100_000_000_000), Some(90)) } else { (None, None) };
    Channel { id: id.into(), title: title.into(), primary, used_bytes, capacity_bytes, rollover, last_sync }
}

impl PreviewGateway {
    pub fn new(now: i64) -> Self {
        let transfer = |id: &str, name: &str, source, state, done, speed| {
            let error = (state == TransferState::Failed).then(|| UiError::new(ErrorCode::Network));
            Transfer { id: id.into(), source, name: name.into(), state, done, total: Some(900_000_000), speed, error }
        };
        let transfers = vec![
            transfer("t1", "sample-video.mp4", TransferSource::Upload, TransferState::Running, 420_000_000, 5_400_000),
            transfer("t2", "sample-archive.zip", TransferSource::Download, TransferState::Paused, 120_000_000, 0),
            transfer("t3", "sample-disk.iso", TransferSource::Link, TransferState::Failed, 60_000_000, 0),
            transfer("t4", "sample-photos.tar", TransferSource::Torrent, TransferState::Completed, 900_000_000, 0),
        ];
        let (stop, events) = mpsc::channel();
        let settings = EngineSettings { preset: RatePreset::Balanced, auto_sync: true };
        Self { now, transfers: Mutex::new(transfers), settings: Mutex::new(settings), events: Mutex::new(events), stop: Mutex::new(Some(stop)) }
    }

    /// Changes one transfer, or all unfinished ones.
    fn set(&self, wanted: Option<&str>, state: TransferState) -> Reply {
        let mut all = self.transfers.lock().unwrap_or_else(PoisonError::into_inner);
        for t in all.iter_mut().filter(|t| wanted.map_or(t.state.can_cancel(), |id| t.id == id)) {
            t.state = state;
            t.speed = if state == TransferState::Running { 3_000_000 } else { 0 };
            t.error = None;
        }
        Reply::Done
    }

    fn configure(&self, change: impl FnOnce(&mut EngineSettings)) -> Reply {
        change(&mut self.settings.lock().unwrap_or_else(PoisonError::into_inner));
        Reply::Done
    }

    fn files(&self) -> Vec<Entry> {
        let now = self.now;
        vec![
            entry("d1", "Sample folder", "", 0, now - 86_400),
            entry("d2", "Another folder with a rather long name that has to be shortened somewhere", "", 0, now - 8_000),
            entry("f1", "sample-photo.jpg", "image/jpeg", 3_400_000, now - 3_600),
            entry("f2", "sample-video.mp4", "video/mp4", 2_900_000_000, now - 40_000),
            entry("f3", "notes.md", "text/markdown", 2_048, now - 500_000),
            entry("f4", "sample-report.pdf", "application/pdf", 910_000, now - 900_000),
            entry("f5", "sample-archive.zip", "application/zip", 120_000_000, now - 1_900_000),
        ]
    }
}

impl Gateway for PreviewGateway {
    fn provides(&self, _function: &str) -> bool {
        true
    }

    fn is_preview(&self) -> bool {
        true
    }

    fn query(&self, query: &Query) -> Result<Data, UiError> {
        let now = self.now;
        Ok(match query {
            Query::Accounts => {
                let account = |id: &str, phone: &str, active| Account { id: id.into(), phone_masked: phone.into(), active };
                Data::Accounts(vec![account("a1", "+62 *** 0001", true), account("a2", "+62 *** 0002", false)])
            }
            Query::Channels => {
                Data::Channels(vec![channel("c1", "Sample channel", true, 48_000_000_000, Some(now - 600)), channel("c2", "Sample archive", false, 9_000_000_000, None)])
            }
            Query::Bots => {
                let bot = |id: &str, name: &str, state, wait_until| Bot { id: id.into(), username: Some(name.into()), state, wait_until, interval_ms: 60, burst: 5 };
                Data::Bots(vec![
                    bot("1", "sample_one_bot", BotState::Healthy, None),
                    bot("2", "sample_two_bot", BotState::Healthy, Some(now + 600)),
                    bot("3", "sample_three_bot", BotState::Revoked, None),
                ])
            }
            Query::AdminQuota(_) => Data::AdminQuota(AdminQuota { used: 48, limit: 50 }),
            Query::Folder(None) => Data::Entries(self.files()),
            Query::Folder(Some(_)) => Data::Entries(Vec::new()),
            Query::Search(text) => Data::Entries(self.files().into_iter().filter(|f| f.name.to_lowercase().contains(&text.to_lowercase())).collect()),
            Query::Trash => {
                Data::Entries(vec![entry("x1", "old-sample.txt", "text/plain", 9_000, now - 90_000), entry("x2", "old-photo.jpg", "image/jpeg", 2_100_000, now - 95_000)])
            }
            Query::Offline => Data::Entries(vec![entry("f3", "notes.md", "text/markdown", 2_048, now - 500_000)]),
            Query::Transfers => Data::Transfers(self.transfers.lock().unwrap_or_else(PoisonError::into_inner).clone()),
            Query::Encryption => Data::Encryption(Encryption { enabled: true, locked: false, backup_exists: false }),
            Query::BackupRules => Data::BackupRules(vec![BackupRule {
                id: "r1".into(),
                source: "C:\\Sample\\Photos".into(),
                target: "/Backup/Photos".into(),
                interval_hours: 6,
                enabled: true,
                last_success: Some(now - 7_200),
                exclusions: vec!["*.tmp".into()],
            }]),
            Query::Storage => Data::Storage(Storage {
                measured_at: now,
                database: 14_000_000,
                pinned: 2_048,
                free: 210_000_000_000,
                quota: 2 << 30,
                categories: vec![(CacheCategory::Downloads, 640_000_000), (CacheCategory::Previews, 81_000_000), (CacheCategory::Thumbnails, 12_000_000), (CacheCategory::Logs, 0)],
            }),
            Query::Settings => Data::Settings(*self.settings.lock().unwrap_or_else(PoisonError::into_inner)),
            Query::EngineLog => Data::EngineLog(vec![(self.now - 60, "sample engine line".into()), (self.now - 30, "sample transfer t1 running".into())]),
            Query::Proxies => Data::Proxies(vec![Proxy { id: "p1".into(), kind: ProxyKind::Socks5, host: "proxy.example".into(), port: 1080, active: true }]),
        })
    }

    fn execute(&self, command: Command) -> Result<Reply, UiError> {
        let expires_at = self.now + 60;
        Ok(match command {
            Command::StartPhone(_) => Reply::CodeSent { phone_masked: "+62 *** 0001".into(), resend_after: 60 },
            Command::SubmitCode(_) => Reply::PasswordNeeded,
            Command::SubmitPassword(_) => Reply::SignedIn,
            Command::StartQr => Reply::Qr { handle: "sample".into(), url: "tg://login?token=sample".into(), expires_at },
            Command::PollQr(_) => Reply::QrPending,
            Command::SetPreset(preset) => self.configure(|s| s.preset = preset),
            Command::SetAutoSync(on) => self.configure(|s| s.auto_sync = on),
            Command::Pause(id) => self.set(Some(&id), TransferState::Paused),
            Command::Resume(id) | Command::Retry(id) => self.set(Some(&id), TransferState::Running),
            Command::Cancel(id) => self.set(Some(&id), TransferState::Cancelled),
            Command::PauseAll => self.set(None, TransferState::Paused),
            Command::ResumeAll => self.set(None, TransferState::Running),
            Command::ProbeLink(_) => Reply::Link(HttpProbe { size: Some(48_000_000), ranges: true, file_name: Some("sample.bin".into()) }),
            Command::InspectTorrent(_) | Command::InspectMagnet(_) => {
                let file = |path: &str, size| TorrentFile { path: path.into(), size };
                Reply::Torrent(Torrent { name: "Sample torrent".into(), files: vec![file("sample/disk.iso", 700_000_000), file("sample/readme.txt", 4_000)] })
            }
            Command::ScanChannel { dry_run, .. } => Reply::Scan(ScanReport { found: 12, imported: if dry_run { 0 } else { 9 }, skipped: 3, failed: 0 }),
            Command::StreamUrl { .. } => Reply::Stream { url: Secret("http://127.0.0.1:9/sample".into()), expires_at },
            Command::TextPreview(_) => Reply::Text("# Sample note\n\nThis text comes from the preview adapter.".into()),
            Command::Thumbnail(_) => return Err(UiError::new(ErrorCode::NotFound)),
            Command::TestProxy(_) => Reply::Latency(84),
            _ => Reply::Done,
        })
    }

    fn self_check(&self) -> Result<SelfCheckReport, UiError> {
        Ok(SelfCheckReport {
            ok: true,
            engine_version: "preview".into(),
            schema_version: 0,
            data_dir_writable: true,
            cache_dir_writable: true,
            db_open: false,
            components: vec![ComponentStatus { name: "database".into(), status: "not_wired".into(), detail: String::new() }],
        })
    }

    fn next_event(&self) -> Option<EngineNotice> {
        self.events.lock().unwrap_or_else(PoisonError::into_inner).recv().ok()
    }

    fn shutdown(&self) {
        self.stop.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
}
