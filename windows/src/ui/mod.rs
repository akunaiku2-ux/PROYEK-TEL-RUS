//! Window, navigation and message handling.

mod accounts_bots;
mod backup;
mod channels_sync;
mod cleaner;
mod crypto_wizard;
mod dialogs;
mod files;
mod onboarding;
mod preview;
mod settings;
mod shell;
mod transfers;
pub mod widgets;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, Key, ViewportCommand};

use crate::engine::{Engine, Gateway, Msg};
use crate::model::{BackupRule, Command, Query, func};
use crate::platform::{external_player, network, single_instance, system, tray, watcher};
use crate::portable::DataPaths;
use crate::state::app_state::{Effect, FileFilter, Selection, SortKey, Store, Tone, TransferFilter};
use crate::state::config::UiConfig;
use crate::state::i18n::Lang;
use crate::state::shortcuts::{BINDINGS, Shortcut};
use crate::state::validate::{self, Incoming};
use crate::theme::palette::{self, Mode, Palette, ThemeChoice};
use crate::{APP_NAME, APP_VERSION};
use dialogs::Dialog;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Welcome,
    Setup,
    SignIn,
    Files,
    Transfers,
    Backup,
    Offline,
    Trash,
    Accounts,
    Bots,
    Channels,
    Encryption,
    Storage,
    Proxy,
    Settings,
    Diagnostics,
    Preview,
}

impl Screen {
    pub const EVERY: [Self; 17] = [
        Self::Welcome,
        Self::Setup,
        Self::SignIn,
        Self::Files,
        Self::Transfers,
        Self::Backup,
        Self::Offline,
        Self::Trash,
        Self::Accounts,
        Self::Bots,
        Self::Channels,
        Self::Encryption,
        Self::Storage,
        Self::Proxy,
        Self::Settings,
        Self::Diagnostics,
        Self::Preview,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Welcome => "app_name",
            Self::Setup => "nav_setup",
            Self::SignIn => "nav_signin",
            Self::Files => "nav_files",
            Self::Transfers => "nav_transfers",
            Self::Backup => "nav_backup",
            Self::Offline => "nav_offline",
            Self::Trash => "nav_trash",
            Self::Accounts => "nav_accounts",
            Self::Bots => "nav_bots",
            Self::Channels => "nav_channels",
            Self::Encryption => "nav_encryption",
            Self::Storage => "nav_storage",
            Self::Proxy => "nav_proxy",
            Self::Settings => "nav_settings",
            Self::Diagnostics => "nav_diagnostics",
            Self::Preview => "nav_preview",
        }
    }
}

type Picked = (Pick, Vec<PathBuf>);

/// Why a stream link was requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkUse {
    Player,
    Copy,
}

/// What a file dialog was opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    UploadFiles,
    UploadFolder,
    DownloadTo,
    DialogFolder,
    TorrentFile,
    Player,
    LocalPreview,
    KeyBackupSave,
    KeyBackupOpen,
    ConfigSave,
    ConfigOpen,
}

pub struct App {
    pub paths: DataPaths,
    pub config: UiConfig,
    pub lang: Lang,
    pub palette: Palette,
    mode: Option<(Mode, Palette, bool)>,
    system_lang: String,
    pub engine: Engine,
    messages: Receiver<Msg>,
    sender: Sender<Msg>,
    pub store: Store,
    todo: Vec<Effect>,

    pub screen: Screen,
    pub dialog: Option<Dialog>,
    pub search_input: String,
    focus_search: bool,
    pub selection: Selection,
    pub filter: FileFilter,
    pub sort: SortKey,
    pub descending: bool,
    pub transfer_filter: TransferFilter,
    pub details: bool,
    /// Files waiting for a destination, and whether they are copied.
    pub carrying: Option<(Vec<String>, bool, bool)>,
    /// Set while a stream link was requested.
    link_use: Option<LinkUse>,
    /// Items ticked in the trash.
    trash_chosen: BTreeSet<String>,
    pub forms: onboarding::Forms,
    pub viewer: preview::Viewer,

    picks: (Sender<Picked>, Receiver<Picked>),
    tray: Option<tray::Tray>,
    watch: Option<watcher::FolderWatch>,
    watched: Vec<(String, PathBuf)>,
    pub now: i64,
    leaving: bool,
}

impl App {
    pub fn new(ctx: &egui::Context, paths: DataPaths, gateway: Arc<dyn Gateway>, incoming: Vec<String>) -> Self {
        palette::install_fonts(ctx);
        let config = UiConfig::load(&paths.config_file());
        let system_lang = system::locale();
        let (sender, messages) = channel();
        let repaint = ctx.clone();
        let engine = Engine::start(gateway, sender.clone(), Arc::new(move || repaint.request_repaint()));
        let mut app = Self {
            lang: config.language.resolve(&system_lang),
            palette: Palette::new(Mode::Light, config.accent),
            mode: None,
            screen: if config.onboarding_seen { Screen::Files } else { Screen::Welcome },
            paths,
            config,
            system_lang,
            engine,
            messages,
            sender,
            store: Store::default(),
            todo: Vec::new(),
            dialog: None,
            search_input: String::new(),
            focus_search: false,
            selection: Selection::default(),
            filter: FileFilter::All,
            sort: SortKey::Name,
            descending: false,
            transfer_filter: TransferFilter::All,
            details: false,
            carrying: None,
            link_use: None,
            trash_chosen: BTreeSet::new(),
            forms: onboarding::Forms::default(),
            viewer: preview::Viewer::default(),
            picks: channel(),
            tray: None,
            watch: None,
            watched: Vec::new(),
            now: system::now(),
            leaving: false,
        };
        for query in [Query::Accounts, Query::Channels, Query::Encryption, Query::Transfers, Query::BackupRules] {
            app.load(query);
        }
        app.go(app.screen);
        if !incoming.is_empty() {
            app.todo.push(Effect::Incoming(incoming));
        }
        app
    }

    pub fn attach_desktop(&mut self, ctx: &egui::Context, instance: &str) {
        let (sender, wake) = (self.sender.clone(), ctx.clone());
        let send = move |msg| {
            let _ = sender.send(msg);
            wake.request_repaint();
        };
        self.tray = tray::Tray::new(send.clone());
        let report = send.clone();
        network::watch(move |online| report(Msg::Network(online)));
        single_instance::listen(instance, move |items| {
            send(Msg::Forwarded(items));
            true
        });
    }

    pub fn t(&self, key: &'static str) -> &'static str {
        self.lang.t(key)
    }

    pub fn tf(&self, key: &'static str, args: &[&str]) -> String {
        self.lang.tf(key, args)
    }

    /// Queues a read. Everything queued runs after the frame is drawn.
    pub fn load(&mut self, query: Query) {
        self.todo.push(Effect::Query(query));
    }

    pub fn run(&mut self, command: Command) {
        self.todo.push(Effect::Execute(command));
    }

    pub fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.trash_chosen.clear();
        let queries: &[Query] = match screen {
            Screen::Files => &[Query::Folder(None)],
            Screen::Transfers => &[Query::Transfers],
            Screen::Backup => &[Query::BackupRules],
            Screen::Offline => &[Query::Offline],
            Screen::Trash => &[Query::Trash],
            Screen::Accounts => &[Query::Accounts],
            Screen::Bots => &[Query::Channels, Query::Bots, Query::Settings],
            Screen::Channels => &[Query::Channels, Query::Settings],
            Screen::Encryption => &[Query::Encryption],
            Screen::Storage => &[Query::Storage],
            Screen::Proxy => &[Query::Proxies],
            Screen::Diagnostics => {
                self.engine.self_check();
                &[Query::EngineLog]
            }
            Screen::Welcome | Screen::Setup | Screen::SignIn | Screen::Settings | Screen::Preview => &[],
        };
        for query in queries {
            let query = if let Query::Folder(_) = query { Query::Folder(self.store.folder()) } else { query.clone() };
            self.load(query);
        }
        if screen == Screen::Bots
            && let Some(channel) = self.primary_channel()
        {
            self.load(Query::AdminQuota(channel));
        }
    }

    pub fn primary_channel(&self) -> Option<String> {
        self.store.channels.data.iter().flatten().find(|c| c.primary).map(|c| c.id.clone())
    }

    pub fn open_folder(&mut self, path: Vec<(String, String)>) {
        self.store.path = path;
        self.store.files = Default::default();
        self.selection.clear();
        self.clear_search();
        self.go(Screen::Files);
    }

    pub fn clear_search(&mut self) {
        self.search_input.clear();
        self.store.search.clear();
        self.store.found = Default::default();
    }

    pub fn save_config(&mut self) {
        if self.config.save(&self.paths.config_file()).is_err() {
            self.store.toast(Tone::Error, "error_io", None, self.now);
        }
    }

    /// Opens a Windows file dialog without blocking the window.
    pub fn pick(&self, ctx: &egui::Context, purpose: Pick) {
        let (sender, wake) = (self.picks.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new();
            let one = |path: Option<PathBuf>| path.into_iter().collect::<Vec<_>>();
            let paths = match purpose {
                Pick::UploadFiles => dialog.pick_files().unwrap_or_default(),
                Pick::UploadFolder | Pick::DownloadTo | Pick::DialogFolder => one(dialog.pick_folder()),
                Pick::TorrentFile => one(dialog.add_filter("Torrent", &["torrent"]).pick_file()),
                Pick::Player => one(dialog.add_filter("EXE", &["exe"]).pick_file()),
                Pick::LocalPreview => one(dialog.pick_file()),
                Pick::KeyBackupSave => one(dialog.set_file_name("telrus.keybackup").add_filter("Key backup", &["keybackup"]).save_file()),
                Pick::KeyBackupOpen => one(dialog.add_filter("Key backup", &["keybackup"]).pick_file()),
                Pick::ConfigSave => one(dialog.set_file_name("telrus-settings.bin").save_file()),
                Pick::ConfigOpen => one(dialog.pick_file()),
            };
            if !paths.is_empty() {
                let _ = sender.send((purpose, paths));
                wake.request_repaint();
            }
        });
    }

    fn picked(&mut self, ctx: &egui::Context, purpose: Pick, paths: Vec<PathBuf>) {
        let Some(first) = paths.first().cloned() else { return };
        match purpose {
            Pick::UploadFiles | Pick::UploadFolder => self.run(Command::Upload { paths, parent: self.store.folder() }),
            Pick::DownloadTo => self.run(Command::Download { ids: self.selection.ids(), folder: first }),
            Pick::TorrentFile => self.open_torrent(first),
            Pick::Player => match external_player::check_player(&first) {
                Ok(()) => {
                    self.config.player = Some(first);
                    self.save_config();
                }
                Err(_) => self.store.toast(Tone::Error, "preview_no_player", None, self.now),
            },
            Pick::LocalPreview => self.viewer.open_local(ctx, &first),
            Pick::DialogFolder | Pick::KeyBackupSave | Pick::KeyBackupOpen | Pick::ConfigSave | Pick::ConfigOpen => {
                if let Some(dialog) = &mut self.dialog {
                    dialog.set_path(first);
                }
            }
        }
    }

    fn open_torrent(&mut self, path: PathBuf) {
        self.store.torrent = Default::default();
        self.dialog = Some(Dialog::torrent(self.paths.downloads(), path.to_string_lossy().into_owned()));
        self.run(Command::InspectTorrent(path));
    }

    /// Handles dropped files, forwarded arguments and command line items.
    pub fn receive(&mut self, items: Vec<Incoming>, rejected: &[String]) {
        let mut uploads = Vec::new();
        for item in items {
            match item {
                Incoming::Upload(path) => uploads.push(path),
                Incoming::Torrent(path) => self.open_torrent(path),
                Incoming::Magnet(link) => {
                    self.store.torrent = Default::default();
                    self.dialog = Some(Dialog::torrent(self.paths.downloads(), link.clone()));
                    self.run(Command::InspectMagnet(link));
                }
            }
        }
        if !uploads.is_empty() {
            self.run(Command::Upload { paths: uploads, parent: self.store.folder() });
        }
        if !rejected.is_empty() {
            let names = rejected.join(", ");
            self.store.toast(Tone::Error, "desk_drop_rejected", Some(crate::state::app_state::Arg::Text(names)), self.now);
        }
    }

    fn perform(&mut self, ctx: &egui::Context, effect: Effect) {
        match effect {
            Effect::Query(query) => {
                self.store.querying(&query);
                self.engine.query(query);
            }
            Effect::Execute(command) => {
                if self.engine.provides(command.function()) {
                    self.store.executing(&command);
                    self.engine.execute(command);
                } else {
                    // Reached by keyboard, drop or tray, where no disabled button explains it.
                    let error = crate::model::UiError::not_provided(command.function());
                    self.store.executing(&command);
                    let more = self.store.apply(Msg::Replied { command, result: Err(error) }, self.now);
                    self.todo.extend(more);
                }
            }
            Effect::ShowWindow => {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            Effect::RequestExit => self.request_exit(ctx),
            Effect::Incoming(items) => {
                let accepted = items.iter().filter_map(|i| validate::incoming_argument(i)).collect();
                let rejected: Vec<String> = items.iter().filter(|i| validate::incoming_argument(i).is_none()).cloned().collect();
                self.receive(accepted, &rejected);
            }
        }
    }

    fn request_exit(&mut self, ctx: &egui::Context) {
        if self.store.active_transfers() > 0 && !self.leaving {
            self.dialog = Some(Dialog::Leave);
            self.perform(ctx, Effect::ShowWindow);
        } else {
            self.leave(ctx);
        }
    }

    pub fn leave(&mut self, ctx: &egui::Context) {
        self.leaving = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn refresh_theme(&mut self, ctx: &egui::Context) {
        let mode = match self.config.theme {
            ThemeChoice::Light => Mode::Light,
            ThemeChoice::Dark => Mode::Dark,
            ThemeChoice::Black => Mode::Black,
            ThemeChoice::System if ctx.system_theme() == Some(egui::Theme::Dark) => Mode::Dark,
            ThemeChoice::System => Mode::Light,
        };
        let wanted = (mode, Palette::new(mode, self.config.accent), self.config.reduce_motion || !system::animations_enabled());
        if self.mode != Some(wanted) {
            self.palette = wanted.1;
            palette::apply(ctx, &wanted.1, mode, wanted.2);
            self.mode = Some(wanted);
        }
        self.lang = self.config.language.resolve(&self.system_lang);
    }

    /// Keeps the folder watcher in line with the backup rules the engine returned.
    fn refresh_watch(&mut self, ctx: &egui::Context) {
        let usable = |r: &&BackupRule| r.enabled && !r.source.is_empty();
        let wanted: Vec<(String, PathBuf)> = self.store.rules.data.iter().flatten().filter(usable).map(|r| (r.id.clone(), PathBuf::from(&r.source))).collect();
        if wanted == self.watched {
            return;
        }
        self.watched = wanted.clone();
        self.watch = None;
        if wanted.is_empty() || self.engine.is_preview() {
            return;
        }
        let (sender, wake) = (self.sender.clone(), ctx.clone());
        let started = watcher::FolderWatch::start(wanted, move |rule| {
            let _ = sender.send(Msg::FolderSettled(rule));
            wake.request_repaint();
        });
        match started {
            Ok((watch, failed)) => {
                self.watch = Some(watch);
                if !failed.is_empty() {
                    self.store.toast(Tone::Error, "error_io", None, self.now);
                }
            }
            Err(_) => self.store.toast(Tone::Error, "error_io", None, self.now),
        }
    }

    fn use_link_when_ready(&mut self, ctx: &egui::Context) {
        let Some(purpose) = self.link_use else { return };
        let Some((url, expires_at)) = self.store.stream.take() else { return };
        self.link_use = None;
        if purpose == LinkUse::Copy {
            if validate::stream_url(&url.0) {
                ctx.copy_text(url.0.clone());
                self.store.toast(Tone::Info, "file_link_note", Some(crate::state::app_state::Arg::Text(self.clock(expires_at))), self.now);
            } else {
                self.store.toast(Tone::Error, "error_path_blocked", None, self.now);
            }
            return;
        }
        let result = match &self.config.player {
            Some(player) => external_player::open(player, &url.0, expires_at, self.now),
            None => Err(external_player::PlayerError::NotFound),
        };
        if result.is_err() {
            self.store.toast(Tone::Error, "preview_no_player", None, self.now);
        }
    }

    pub fn open_in_player(&mut self, ctx: &egui::Context, file: String) {
        if self.config.player.is_none() {
            self.pick(ctx, Pick::Player);
            return;
        }
        self.request_link(LinkUse::Player, file);
    }

    /// Links expire, so every use asks the engine for a new one.
    fn request_link(&mut self, purpose: LinkUse, file: String) {
        self.link_use = Some(purpose);
        self.store.stream = None;
        self.run(Command::StreamUrl { file });
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.text_edit_focused();
        let pressed: Vec<Shortcut> =
            BINDINGS.iter().filter(|b| !(typing && b.yields_to_text)).filter(|b| ctx.input_mut(|i| i.consume_shortcut(&b.keys))).map(|b| b.action).collect();
        if typing && ctx.input(|i| i.key_pressed(Key::Escape)) && self.dialog.is_none() {
            self.clear_search();
        }
        for action in pressed {
            self.shortcut(ctx, action);
        }
    }

    pub fn shortcut(&mut self, ctx: &egui::Context, action: Shortcut) {
        if self.dialog.is_some() {
            if action == Shortcut::Close {
                self.dialog = None;
            }
            return;
        }
        let on_files = self.screen == Screen::Files;
        match action {
            Shortcut::Search => {
                if !on_files {
                    self.go(Screen::Files);
                }
                self.focus_search = true;
            }
            Shortcut::Upload if self.engine.provides(func::UPLOAD_PATH) => self.pick(ctx, Pick::UploadFiles),
            Shortcut::Upload => self.run(Command::Upload { paths: Vec::new(), parent: None }),
            Shortcut::NewFolder if on_files => self.dialog = Some(Dialog::NewFolder(String::new())),
            Shortcut::SelectAll if on_files => self.select_all(),
            Shortcut::Delete if on_files && !self.selection.is_empty() => self.ask_trash(),
            Shortcut::Rename if on_files && self.selection.len() == 1 => self.ask_rename(),
            Shortcut::Refresh => self.go(self.screen),
            Shortcut::Close => {
                self.selection.clear();
                self.details = false;
                self.carrying = None;
            }
            Shortcut::Help => self.dialog = Some(Dialog::Shortcuts),
            _ => {}
        }
    }

    fn dropped(&mut self, ctx: &egui::Context) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        if files.is_empty() {
            return;
        }
        let (accepted, rejected) = validate::incoming_paths(files.iter().map(|f| f.path()));
        self.receive(accepted, &rejected);
    }

    /// Applies messages and queued work. Also runs while the window is hidden.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.now = system::now();
        while let Ok(msg) = self.messages.try_recv() {
            let effects = self.store.apply(msg, self.now);
            self.todo.extend(effects);
        }
        while let Ok((purpose, paths)) = self.picks.1.try_recv() {
            self.picked(ctx, purpose, paths);
        }
        self.use_link_when_ready(ctx);
        self.flush(ctx);
        self.refresh_watch(ctx);
        self.store.toasts.retain(|t| t.until > self.now);
        self.onboarding_tick();

        let can = |f: &str| self.engine.provides(f);
        let paused = self.store.transfers.data.iter().flatten().any(|t| t.state.can_resume());
        let active = self.store.active_transfers();
        let status = tray::Status { active, can_pause: active > 0 && can(func::PAUSE_ALL), can_resume: paused && can(func::RESUME_ALL), lang: self.lang };
        if let Some(tray) = &mut self.tray {
            tray.update(status);
        }
    }

    fn flush(&mut self, ctx: &egui::Context) {
        while !self.todo.is_empty() {
            for effect in std::mem::take(&mut self.todo) {
                self.perform(ctx, effect);
            }
        }
    }

    fn close_requested(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) || self.leaving {
            return;
        }
        if self.config.close_to_tray && self.tray.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        } else if self.store.active_transfers() > 0 {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::Leave);
        }
    }

    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.refresh_theme(&ctx);
        self.shortcuts(&ctx);
        self.dropped(&ctx);
        self.shell(ui);
        self.dialogs(&ctx);
        self.toasts(&ctx);
        self.drop_overlay(&ctx);
        self.flush(&ctx);
        if self.counting() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// Whether something on screen changes with the clock.
    fn counting(&self) -> bool {
        !self.store.toasts.is_empty()
            || self.store.auth.resend_in(self.now) > 0
            || self.store.auth.retry_at.is_some_and(|t| t > self.now)
            || (self.screen == Screen::SignIn && matches!(self.store.auth.step, crate::state::app_state::AuthStep::Qr { .. }) && !self.store.auth.qr_expired(self.now))
            || (self.screen == Screen::Bots && self.store.bots.data.iter().flatten().any(|b| b.wait_until.is_some_and(|t| t > self.now)))
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        match self.screen {
            Screen::Welcome => self.welcome(ui),
            Screen::Setup => self.setup(ui),
            Screen::SignIn => self.sign_in(ui),
            Screen::Files => self.files(ui),
            Screen::Transfers => self.transfers(ui),
            Screen::Backup => self.backup(ui),
            Screen::Offline => self.offline(ui),
            Screen::Trash => self.trash(ui),
            Screen::Accounts => self.accounts(ui),
            Screen::Bots => self.bots(ui),
            Screen::Channels => self.channels(ui),
            Screen::Encryption => self.encryption(ui),
            Screen::Storage => self.storage(ui),
            Screen::Proxy => self.proxy(ui),
            Screen::Settings => self.settings(ui),
            Screen::Diagnostics => self.diagnostics(ui),
            Screen::Preview => self.preview(ui),
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
        self.close_requested(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn on_exit(&mut self) {
        self.engine.shutdown();
    }
}

#[cfg(all(feature = "preview", debug_assertions))]
fn gateway(_paths: &DataPaths) -> Result<Arc<dyn Gateway>, String> {
    Ok(Arc::new(crate::engine::preview::PreviewGateway::new(system::now())))
}

#[cfg(not(all(feature = "preview", debug_assertions)))]
fn gateway(paths: &DataPaths) -> Result<Arc<dyn Gateway>, String> {
    use crate::engine::live;

    let gateway = live::LiveGateway::open(live::config(paths, system::device_name())).map_err(|e| format!("engine: {:?}", e.code))?;
    Ok(Arc::new(gateway))
}

pub fn run(paths: DataPaths, instance: &str, incoming: Vec<String>) -> Result<(), String> {
    let gateway = gateway(&paths)?;
    let scale = f32::from(UiConfig::load(&paths.config_file()).scale) / 100.0;
    let icon = egui::IconData { rgba: include_bytes!("../../assets/app-32.rgba").to_vec(), width: 32, height: 32 };
    let viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size([1120.0, 720.0])
        .with_min_inner_size([760.0, 480.0])
        .with_icon(icon)
        .with_drag_and_drop(true)
        .with_app_id("id.telrus.drive");
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Wgpu, ..Default::default() };
    let instance = instance.to_string();
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_zoom_factor(scale);
            let mut app = App::new(&cc.egui_ctx, paths, gateway, incoming);
            app.attach_desktop(&cc.egui_ctx, &instance);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| format!("{e} ({APP_VERSION})"))
}
