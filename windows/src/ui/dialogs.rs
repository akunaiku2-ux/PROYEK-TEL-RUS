//! Modal dialogs. A dialog holds its own form until it is submitted or closed.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align, ComboBox, CornerRadius, Frame, Id, Key, Layout, Margin, Modal, RichText, Slider, Stroke, Ui};

use super::widgets::{Field, Kind, badge, button, choice, field, heading, muted, row};
use super::{App, Pick};
use crate::model::{BackupRule, Command, Proxy, ProxyKind, Secret, func};
use crate::state::format;
use crate::state::i18n::LanguageChoice;
use crate::state::shortcuts::BINDINGS;
use crate::state::validate;
use crate::theme::icons;
use crate::theme::palette::{radius, semibold, space};

pub struct Confirm {
    pub title: String,
    pub body: &'static str,
    pub action: &'static str,
    pub danger: bool,
    pub command: Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyTask {
    Enable,
    Unlock,
    Change,
    Backup,
    Restore,
    Export,
    Import,
}

impl KeyTask {
    fn title(self) -> &'static str {
        match self {
            Self::Enable => "crypto_enable",
            Self::Unlock => "crypto_unlock",
            Self::Change => "crypto_change",
            Self::Backup => "crypto_backup",
            Self::Restore => "crypto_restore",
            Self::Export => "settings_export",
            Self::Import => "settings_import",
        }
    }

    /// Whether a new passphrase is chosen, so it is typed twice.
    fn is_new(self) -> bool {
        matches!(self, Self::Enable | Self::Change | Self::Export)
    }

    fn file(self) -> Option<Pick> {
        match self {
            Self::Backup => Some(Pick::KeyBackupSave),
            Self::Restore => Some(Pick::KeyBackupOpen),
            Self::Export => Some(Pick::ConfigSave),
            Self::Import => Some(Pick::ConfigOpen),
            _ => None,
        }
    }
}

pub struct KeyForm {
    task: KeyTask,
    current: Secret,
    first: Secret,
    second: Secret,
    file: Option<PathBuf>,
    understood: bool,
}

pub struct RuleForm {
    rule: BackupRule,
    exclusions: String,
}

impl RuleForm {
    pub fn add() -> Self {
        let rule = BackupRule { id: String::new(), source: String::new(), target: "/Backup".into(), interval_hours: 24, enabled: true, last_success: None, exclusions: Vec::new() };
        Self { rule, exclusions: String::new() }
    }

    pub fn edit(rule: &BackupRule) -> Self {
        Self { rule: rule.clone(), exclusions: rule.exclusions.join("\n") }
    }
}

pub struct LinkForm {
    url: String,
    checksum: String,
    folder: PathBuf,
    segments: u8,
    upload: bool,
}

pub struct TorrentForm {
    source: String,
    folder: PathBuf,
    picked: Vec<bool>,
    upload: bool,
}

pub struct ProxyForm {
    id: String,
    kind: ProxyKind,
    host: String,
    port: String,
    user: String,
    password: Secret,
    active: bool,
}

/// `SpeedLimit` is in bytes per second: zero for no limit, nothing before a choice.
pub enum Dialog {
    Confirm(Confirm),
    Leave,
    Shortcuts,
    Notices,
    NewFolder(String),
    Rename { id: String, folder: bool, name: String },
    CreateChannel { title: String, about: String },
    Rollover { channel: String, enabled: bool, percent: u8 },
    Scan(String),
    AddBot(Secret),
    BotRate { bot: String, interval_ms: u64, burst: u32 },
    Key(KeyForm),
    Rule(RuleForm),
    Link(LinkForm),
    Torrent(TorrentForm),
    Proxy(ProxyForm),
    Note { id: String, text: String },
    SpeedLimit(Option<u64>),
}

impl Dialog {
    pub fn key(task: KeyTask) -> Self {
        Self::Key(KeyForm { task, current: Secret::default(), first: Secret::default(), second: Secret::default(), file: None, understood: false })
    }

    pub fn unlock() -> Self {
        Self::key(KeyTask::Unlock)
    }

    pub fn link(folder: PathBuf) -> Self {
        Self::Link(LinkForm { url: String::new(), checksum: String::new(), folder, segments: 4, upload: true })
    }

    pub fn torrent(folder: PathBuf, source: String) -> Self {
        Self::Torrent(TorrentForm { source, folder, picked: Vec::new(), upload: true })
    }

    pub fn proxy(proxy: Option<&Proxy>) -> Self {
        let form = match proxy {
            Some(p) => {
                ProxyForm { id: p.id.clone(), kind: p.kind, host: p.host.clone(), port: p.port.to_string(), user: String::new(), password: Secret::default(), active: p.active }
            }
            None => {
                ProxyForm { id: String::new(), kind: ProxyKind::Socks5, host: String::new(), port: String::new(), user: String::new(), password: Secret::default(), active: false }
            }
        };
        Self::Proxy(form)
    }

    /// Receives the result of a file dialog that was opened from here.
    pub fn set_path(&mut self, path: PathBuf) {
        match self {
            Self::Key(form) => form.file = Some(path),
            Self::Rule(form) => form.rule.source = path.to_string_lossy().into_owned(),
            Self::Link(form) => form.folder = path,
            Self::Torrent(form) => form.folder = path,
            _ => {}
        }
    }
}

pub fn proxy_kind_name(kind: ProxyKind) -> &'static str {
    match kind {
        ProxyKind::Socks5 => "SOCKS5",
        ProxyKind::Http => "HTTP",
        ProxyKind::Mtproto => "MTProto",
    }
}

/// What the footer buttons said.
#[derive(PartialEq, Eq)]
enum Answer {
    Waiting,
    Cancel,
    Submit,
}

struct Footer<'a> {
    action: &'static str,
    kind: Kind,
    ready: bool,
    function: Option<&'a str>,
    /// Enter was pressed in a single-line field.
    entered: bool,
}

/// Text field that takes the focus when nothing has it, and reports Enter.
fn input(app: &App, ui: &mut Ui, value: &mut String, f: Field<'_>, entered: &mut bool) {
    let single = f.rows <= 1;
    let response = field(ui, &app.palette, value, f);
    if single && response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        *entered = true;
    } else if ui.memory(|m| m.focused().is_none()) {
        response.request_focus();
    }
}

impl App {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let p = self.palette;
        let screen = ctx.content_rect();
        let frame = Frame::new().fill(p.surface).stroke(Stroke::new(1.0, p.outline)).corner_radius(CornerRadius::same(radius::DIALOG)).inner_margin(Margin::same(20));
        let shown = Modal::new(Id::unique("dialog")).frame(frame).show(ctx, |ui| {
            ui.set_width((screen.width() - 80.0).min(480.0));
            egui::ScrollArea::vertical().max_height((screen.height() - 90.0).max(200.0)).show(ui, |ui| self.dialog_body(ui, &mut dialog)).inner
        });
        if shown.inner && !shown.should_close() && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    fn footer(&self, ui: &mut Ui, f: Footer<'_>) -> Answer {
        let p = self.palette;
        let provided = f.function.is_none_or(|name| self.engine.provides(name));
        ui.add_space(space::M);
        if let Some(function) = f.function {
            self.missing_note(ui, function);
        }
        let mut answer = Answer::Waiting;
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if button(ui, &p, f.kind, None, self.t(f.action), f.ready && provided).clicked() || (f.entered && f.ready && provided) {
                answer = Answer::Submit;
            }
            if button(ui, &p, Kind::Plain, None, self.t("action_cancel"), true).clicked() {
                answer = Answer::Cancel;
            }
        });
        answer
    }

    /// Runs the command on submit. Returns whether the dialog stays open.
    fn finish(&mut self, answer: Answer, command: impl FnOnce() -> Command) -> bool {
        match answer {
            Answer::Waiting => true,
            Answer::Cancel => false,
            Answer::Submit => {
                self.run(command());
                false
            }
        }
    }

    fn dialog_title(&self, ui: &mut Ui, text: &str) {
        ui.add(egui::Label::new(RichText::new(text).font(semibold(18.0)).color(self.palette.text)).wrap());
        ui.add_space(space::S);
    }

    /// Text for an invalid value, or nothing.
    fn problem<T>(&self, check: &Result<T, &'static str>) -> Option<&'static str> {
        check.as_ref().err().map(|key| self.t(key))
    }

    fn folder_row(&self, ui: &mut Ui, key: &'static str, folder: &Path, purpose: Pick) {
        let p = self.palette;
        row(ui, &p, self.t(key), |ui| {
            if button(ui, &p, Kind::Plain, Some(icons::FOLDER), self.t("action_choose_folder"), true).clicked() {
                self.pick(ui.ctx(), purpose);
            }
        });
        ui.add(egui::Label::new(RichText::new(folder.to_string_lossy()).size(13.0).color(p.text_muted)).truncate());
        ui.add_space(space::XS);
    }

    fn close_button(&self, ui: &mut Ui) -> bool {
        let p = self.palette;
        ui.add_space(space::M);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| button(ui, &p, Kind::Plain, None, self.t("action_close"), true).clicked()).inner
    }

    fn dialog_body(&mut self, ui: &mut Ui, dialog: &mut Dialog) -> bool {
        let p = self.palette;
        let mut entered = false;
        match dialog {
            Dialog::Confirm(c) => {
                self.dialog_title(ui, &c.title);
                muted(ui, &p, self.t(c.body));
                let kind = if c.danger { Kind::Danger } else { Kind::Primary };
                let answer = self.footer(ui, Footer { action: c.action, kind, ready: true, function: Some(c.command.function()), entered });
                self.finish(answer, || c.command.clone())
            }
            Dialog::Leave => {
                self.dialog_title(ui, self.t("desk_close_title"));
                muted(ui, &p, self.t("desk_close_body"));
                match self.footer(ui, Footer { action: "desk_exit", kind: Kind::Danger, ready: true, function: None, entered }) {
                    Answer::Waiting => true,
                    Answer::Cancel => false,
                    Answer::Submit => {
                        self.leave(ui.ctx());
                        false
                    }
                }
            }
            Dialog::Shortcuts => {
                self.dialog_title(ui, self.t("desk_shortcuts"));
                for binding in BINDINGS {
                    row(ui, &p, self.t(binding.label), |ui| {
                        ui.label(RichText::new(ui.ctx().format_shortcut(&binding.keys)).color(p.text_muted));
                    });
                }
                !self.close_button(ui)
            }
            Dialog::Notices => {
                self.dialog_title(ui, self.t("settings_licenses"));
                egui::ScrollArea::vertical().id_salt("notices").max_height(340.0).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(include_str!("../../../NOTICE-UI.md")).size(13.0)).wrap().selectable(true));
                });
                !self.close_button(ui)
            }
            Dialog::NewFolder(name) => {
                self.dialog_title(ui, self.t("files_new_folder"));
                let error = self.problem(&validate::item_name(name));
                input(self, ui, name, Field { label: self.t("files_folder_name"), error, ..Field::default() }, &mut entered);
                let answer = self.footer(ui, Footer { action: "files_create", kind: Kind::Primary, ready: error.is_none(), function: Some(func::CREATE_FOLDER), entered });
                let parent = self.store.folder();
                self.finish(answer, || Command::CreateFolder { parent, name: name.trim().to_string() })
            }
            Dialog::Rename { id, folder, name } => {
                self.dialog_title(ui, self.t("file_rename"));
                let error = self.problem(&validate::item_name(name));
                input(self, ui, name, Field { label: self.t("file_new_name"), error, ..Field::default() }, &mut entered);
                let command = Command::Rename { id: id.clone(), folder: *folder, name: name.trim().to_string() };
                let answer = self.footer(ui, Footer { action: "action_save", kind: Kind::Primary, ready: error.is_none(), function: Some(command.function()), entered });
                self.finish(answer, || command)
            }
            Dialog::CreateChannel { title, about } => {
                self.dialog_title(ui, self.t("channels_create"));
                muted(ui, &p, self.t("channels_local_note"));
                let error = self.problem(&validate::channel_title(title));
                input(self, ui, title, Field { label: self.t("channels_name"), error, ..Field::default() }, &mut entered);
                input(self, ui, about, Field { label: self.t("channels_about"), rows: 3, ..Field::default() }, &mut entered);
                let answer = self.footer(ui, Footer { action: "channels_create", kind: Kind::Primary, ready: error.is_none(), function: Some(func::CREATE_CHANNEL), entered });
                self.finish(answer, || Command::CreateChannel { title: title.trim().to_string(), about: about.trim().to_string() })
            }
            Dialog::Rollover { channel, enabled, percent } => {
                self.dialog_title(ui, self.t("channels_rollover"));
                ui.checkbox(enabled, self.t("backup_enabled"));
                let label = ui.label(self.tf("channels_rollover_at", &[&format!("{percent}%")]));
                ui.add_enabled(*enabled, Slider::new(percent, 50..=95).show_value(false)).labelled_by(label.id);
                muted(ui, &p, self.t("channels_rollover_note"));
                let answer = self.footer(ui, Footer { action: "action_save", kind: Kind::Primary, ready: true, function: Some(func::SET_ROLLOVER), entered });
                self.finish(answer, || Command::SetRollover { channel: channel.clone(), enabled: *enabled, percent: *percent })
            }
            Dialog::Scan(channel) => self.scan_dialog(ui, channel),
            Dialog::AddBot(token) => {
                self.dialog_title(ui, self.t("bots_add"));
                let error = self.problem(&validate::bot_token(&token.0));
                input(self, ui, &mut token.0, Field { label: self.t("bots_token"), help: self.t("bots_token_note"), error, secret: true, ..Field::default() }, &mut entered);
                let channel = self.primary_channel();
                let answer =
                    self.footer(ui, Footer { action: "bots_add", kind: Kind::Primary, ready: error.is_none() && channel.is_some(), function: Some(func::ADD_BOT), entered });
                self.finish(answer, || Command::AddBot { channel: channel.unwrap_or_default(), token: Secret(token.0.trim().to_string()) })
            }
            Dialog::BotRate { bot, interval_ms, burst } => {
                self.dialog_title(ui, self.t("bots_advanced"));
                let label = ui.label(self.tf("bots_interval", &[&interval_ms.to_string()]));
                ui.add(Slider::new(interval_ms, 10..=10_000).logarithmic(true).show_value(false)).labelled_by(label.id);
                let label = ui.label(self.tf("bots_burst", &[&burst.to_string()]));
                ui.add(Slider::new(burst, 1..=1_000).logarithmic(true).show_value(false)).labelled_by(label.id);
                muted(ui, &p, self.t("bots_preset_fast_note"));
                let answer = self.footer(ui, Footer { action: "action_save", kind: Kind::Primary, ready: true, function: Some(func::SET_BOT_RATE), entered });
                self.finish(answer, || Command::SetBotRate { bot: bot.clone(), interval_ms: *interval_ms, burst: *burst })
            }
            Dialog::SpeedLimit(limit) => {
                self.dialog_title(ui, self.t("transfer_limit"));
                muted(ui, &p, self.t("transfer_limit_note"));
                const MIB: u64 = 1 << 20;
                let labels =
                    [0, MIB, 2 * MIB, 5 * MIB, 10 * MIB, 20 * MIB].map(|v| (Some(v), if v == 0 { self.t("transfer_limit_none").to_string() } else { format::speed(v, self.lang) }));
                choice(ui, &p, limit, &labels.each_ref().map(|(v, label)| (*v, label.as_str())));
                let answer = self.footer(ui, Footer { action: "action_save", kind: Kind::Primary, ready: limit.is_some(), function: Some(func::LIMIT_SPEED), entered });
                self.finish(answer, || Command::LimitSpeed(limit.unwrap_or_default()))
            }
            Dialog::Key(form) => self.key_dialog(ui, form),
            Dialog::Rule(form) => self.rule_dialog(ui, form),
            Dialog::Link(form) => self.link_dialog(ui, form),
            Dialog::Torrent(form) => self.torrent_dialog(ui, form),
            Dialog::Proxy(form) => self.proxy_dialog(ui, form),
            Dialog::Note { id, text } => {
                self.dialog_title(ui, self.t("preview_edit_note"));
                let size = self.tf("preview_note_size", &[&self.bytes(text.len() as u64)]);
                input(self, ui, text, Field { label: &size, rows: 12, ..Field::default() }, &mut entered);
                let too_long = text.len() > validate::NOTE_MAX;
                if too_long {
                    ui.horizontal(|ui| badge(ui, icons::CIRCLE_ALERT, self.t("invalid_note_size"), p.error));
                }
                let answer = self.footer(ui, Footer { action: "action_save", kind: Kind::Primary, ready: !too_long, function: Some(func::SAVE_NOTE), entered });
                self.finish(answer, || Command::SaveNote { id: id.clone(), text: text.clone() })
            }
        }
    }

    fn scan_dialog(&mut self, ui: &mut Ui, channel: &str) -> bool {
        let p = self.palette;
        self.dialog_title(ui, self.t("channels_scan"));
        muted(ui, &p, self.t("channels_scan_body"));
        ui.add_space(space::S);
        if let Some(r) = self.store.scan.data {
            let counts = [r.found, r.imported, r.skipped, r.failed].map(|n| n.to_string());
            ui.label(self.tf("channels_scan_result", &[&counts[0], &counts[1], &counts[2], &counts[3]]));
        } else if let Some(error) = &self.store.scan.error {
            ui.colored_label(p.error, self.error_text(error));
        }
        let checked = self.store.scan.data.is_some();
        ui.horizontal(|ui| {
            if self.command_button(ui, Kind::Plain, Some(icons::SCAN_SEARCH), "channels_scan_check", func::SCAN_CHANNEL, true) {
                self.run(Command::ScanChannel { channel: channel.to_string(), dry_run: true });
            }
            if self.command_button(ui, Kind::Primary, None, "channels_scan_import", func::SCAN_CHANNEL, checked) {
                self.run(Command::ScanChannel { channel: channel.to_string(), dry_run: false });
            }
        });
        !self.close_button(ui)
    }

    fn key_dialog(&mut self, ui: &mut Ui, form: &mut KeyForm) -> bool {
        let p = self.palette;
        let task = form.task;
        let mut entered = false;
        self.dialog_title(ui, self.t(task.title()));
        if task == KeyTask::Import {
            muted(ui, &p, self.t("settings_import_confirm"));
        }
        if task == KeyTask::Change {
            input(self, ui, &mut form.current.0, Field { label: self.t("crypto_current_passphrase"), secret: true, ..Field::default() }, &mut entered);
        }
        let label = if task == KeyTask::Change { "crypto_new_passphrase" } else { "crypto_passphrase" };
        let short = self.problem(&validate::passphrase(&form.first.0, &form.first.0)).filter(|_| task.is_new());
        input(self, ui, &mut form.first.0, Field { label: self.t(label), error: short, secret: true, ..Field::default() }, &mut entered);
        let mut valid = !form.first.is_empty() && short.is_none();
        if task.is_new() {
            if valid {
                let (glyph, key, color) = match validate::passphrase_strength(&form.first.0) {
                    0 => (icons::TRIANGLE_ALERT, "crypto_strength_weak", p.warning),
                    1 => (icons::INFO, "crypto_strength_fair", p.text_muted),
                    _ => (icons::CIRCLE_CHECK, "crypto_strength_good", p.success),
                };
                ui.horizontal(|ui| badge(ui, glyph, self.t(key), color));
                muted(ui, &p, self.t("crypto_strength_note"));
            }
            let differs = self.problem(&validate::passphrase(&form.first.0, &form.second.0)).filter(|_| valid);
            input(self, ui, &mut form.second.0, Field { label: self.t("crypto_passphrase_repeat"), error: differs, secret: true, ..Field::default() }, &mut entered);
            valid &= differs.is_none();
        }
        if matches!(task, KeyTask::Enable | KeyTask::Change) {
            ui.horizontal_wrapped(|ui| badge(ui, icons::TRIANGLE_ALERT, self.t("crypto_loss_warning"), p.warning));
            ui.checkbox(&mut form.understood, self.t("crypto_loss_ack"));
            valid &= form.understood;
        }
        if task == KeyTask::Change {
            valid &= !form.current.is_empty();
        }
        if let Some(purpose) = task.file() {
            let name = form.file.as_ref().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            row(ui, &p, &name, |ui| {
                if button(ui, &p, Kind::Plain, Some(icons::FILE), self.t("action_choose_file"), true).clicked() {
                    self.pick(ui.ctx(), purpose);
                }
            });
            valid &= form.file.is_some();
        }
        let command = || {
            let passphrase = form.first.clone();
            let file = form.file.clone().unwrap_or_default();
            match task {
                KeyTask::Enable => Command::EnableEncryption(passphrase),
                KeyTask::Unlock => Command::Unlock(passphrase),
                KeyTask::Change => Command::ChangePassphrase { old: form.current.clone(), new: passphrase },
                KeyTask::Backup => Command::BackupKey { passphrase, file },
                KeyTask::Restore => Command::RestoreKey { passphrase, file },
                KeyTask::Export => Command::ExportConfig { passphrase, file },
                KeyTask::Import => Command::ImportConfig { passphrase, file },
            }
        };
        let answer = self.footer(ui, Footer { action: task.title(), kind: Kind::Primary, ready: valid, function: Some(command().function()), entered });
        self.finish(answer, command)
    }

    fn rule_dialog(&mut self, ui: &mut Ui, form: &mut RuleForm) -> bool {
        let p = self.palette;
        let mut entered = false;
        self.dialog_title(ui, self.t(if form.rule.id.is_empty() { "backup_add" } else { "backup_edit" }));
        self.folder_row(ui, "backup_source", Path::new(&form.rule.source), Pick::DialogFolder);
        input(self, ui, &mut form.rule.target, Field { label: self.t("backup_target"), ..Field::default() }, &mut entered);
        ui.checkbox(&mut form.rule.enabled, self.t("backup_enabled"));
        let label = ui.label(self.tf("backup_interval", &[&form.rule.interval_hours.to_string()]));
        ui.add_enabled(form.rule.enabled, Slider::new(&mut form.rule.interval_hours, 1..=168).show_value(false)).labelled_by(label.id);
        let patterns = validate::exclusions(&form.exclusions);
        let error = self.problem(&patterns);
        input(
            self,
            ui,
            &mut form.exclusions,
            Field { label: self.t("backup_exclusions"), help: self.t("backup_exclusion_hint"), error, rows: 3, ..Field::default() },
            &mut entered,
        );
        muted(ui, &p, self.t("backup_watch_note"));
        let ready = patterns.is_ok() && !form.rule.source.is_empty() && !form.rule.target.trim().is_empty();
        let answer = self.footer(ui, Footer { action: "action_save", kind: Kind::Primary, ready, function: Some(func::SAVE_RULE), entered });
        self.finish(answer, || Command::SaveRule(BackupRule { exclusions: patterns.unwrap_or_default(), ..form.rule.clone() }))
    }

    fn link_dialog(&mut self, ui: &mut Ui, form: &mut LinkForm) -> bool {
        let p = self.palette;
        let mut entered = false;
        self.dialog_title(ui, self.t("http_title"));
        let url = validate::download_url(&form.url);
        let error = self.problem(&url);
        input(self, ui, &mut form.url, Field { label: self.t("http_url"), hint: "https://", error, ..Field::default() }, &mut entered);
        ui.horizontal(|ui| {
            if self.command_button(ui, Kind::Plain, Some(icons::SEARCH), "http_probe", func::PROBE_LINK, url.is_ok())
                && let Ok(url) = &url
            {
                self.run(Command::ProbeLink(url.clone()));
            }
        });
        if let Some(probe) = &self.store.probe.data {
            let size = probe.size.map_or(self.t("http_probe_size_unknown").to_string(), |s| self.tf("http_probe_size", &[&self.bytes(s)]));
            muted(ui, &p, &size);
            muted(ui, &p, self.t(if probe.ranges { "http_range_yes" } else { "http_range_no" }));
        } else if let Some(error) = &self.store.probe.error {
            ui.colored_label(p.error, self.error_text(error));
        }
        let parallel = self.store.probe.data.as_ref().is_none_or(|p| p.ranges);
        let segments = if parallel { form.segments } else { 1 };
        let label = ui.label(self.tf("http_segments", &[&segments.to_string()]));
        ui.add_enabled(parallel, Slider::new(&mut form.segments, 1..=16).show_value(false)).labelled_by(label.id);
        let sum = validate::sha256(&form.checksum);
        let error = self.problem(&sum);
        input(self, ui, &mut form.checksum, Field { label: self.t("http_checksum"), error, ..Field::default() }, &mut entered);
        self.folder_row(ui, "http_destination", &form.folder, Pick::DialogFolder);
        ui.checkbox(&mut form.upload, self.t("http_auto_upload"));
        let answer = self.footer(ui, Footer { action: "http_start", kind: Kind::Primary, ready: url.is_ok() && sum.is_ok(), function: Some(func::DOWNLOAD_LINK), entered });
        let (folder, upload) = (form.folder.clone(), form.upload);
        self.finish(answer, || Command::DownloadLink { url: url.unwrap_or_default(), folder, sha256: sum.unwrap_or_default(), segments, upload })
    }

    fn torrent_dialog(&mut self, ui: &mut Ui, form: &mut TorrentForm) -> bool {
        let p = self.palette;
        let mut entered = false;
        self.dialog_title(ui, self.t("torrent_title"));
        let from_file = !form.source.starts_with("magnet:") && Path::new(&form.source).is_absolute();
        let error = if from_file { None } else { self.problem(&validate::magnet(&form.source)) };
        input(self, ui, &mut form.source, Field { label: self.t("torrent_magnet"), hint: "magnet:?xt=", error, ..Field::default() }, &mut entered);
        ui.horizontal_wrapped(|ui| {
            if self.command_button(ui, Kind::Plain, Some(icons::SEARCH), "torrent_inspect", func::INSPECT_MAGNET, error.is_none()) {
                form.picked.clear();
                self.run(if from_file { Command::InspectTorrent(PathBuf::from(&form.source)) } else { Command::InspectMagnet(form.source.trim().to_string()) });
            }
            if self.command_button(ui, Kind::Plain, Some(icons::FILE), "torrent_choose_file", func::INSPECT_TORRENT, true) {
                self.pick(ui.ctx(), Pick::TorrentFile);
            }
        });
        if let Some(error) = &self.store.torrent.error {
            ui.colored_label(p.error, self.error_text(error));
        }
        if let Some(torrent) = &self.store.torrent.data {
            if form.picked.len() != torrent.files.len() {
                form.picked = vec![true; torrent.files.len()];
            }
            ui.add_space(space::S);
            heading(ui, &p, &torrent.name);
            if torrent.files.is_empty() {
                muted(ui, &p, self.t("torrent_no_metadata"));
            }
            egui::ScrollArea::vertical().id_salt("torrent").max_height(150.0).show(ui, |ui| {
                for (file, picked) in torrent.files.iter().zip(&mut form.picked) {
                    ui.horizontal(|ui| {
                        ui.checkbox(picked, &file.path);
                        ui.label(RichText::new(self.bytes(file.size)).size(13.0).color(p.text_muted));
                    });
                }
            });
            let total: u64 = torrent.files.iter().map(|f| f.size).sum();
            let chosen: u64 = torrent.files.iter().zip(&form.picked).filter(|(_, on)| **on).map(|(f, _)| f.size).sum();
            muted(ui, &p, &self.tf("torrent_total", &[&self.bytes(total)]));
            muted(ui, &p, &self.tf("torrent_selected", &[&self.bytes(chosen)]));
        }
        self.folder_row(ui, "http_destination", &form.folder, Pick::DialogFolder);
        ui.checkbox(&mut form.upload, self.t("http_auto_upload"));
        muted(ui, &p, self.t("torrent_seeding_note"));
        let files: Vec<usize> = form.picked.iter().enumerate().filter(|(_, on)| **on).map(|(i, _)| i).collect();
        let known = self.store.torrent.data.is_some();
        if known && files.is_empty() && !form.picked.is_empty() {
            ui.colored_label(p.error, self.t("torrent_no_files"));
        }
        let ready = error.is_none() && known && !files.is_empty();
        let answer = self.footer(ui, Footer { action: "http_start", kind: Kind::Primary, ready, function: Some(func::DOWNLOAD_TORRENT), entered });
        self.finish(answer, || Command::DownloadTorrent { source: form.source.trim().to_string(), folder: form.folder.clone(), files, upload: form.upload })
    }

    fn proxy_dialog(&mut self, ui: &mut Ui, form: &mut ProxyForm) -> bool {
        let mut entered = false;
        self.dialog_title(ui, self.t(if form.id.is_empty() { "proxy_add" } else { "proxy_edit" }));
        let label = ui.label(self.t("proxy_kind"));
        let kinds = ComboBox::from_id_salt("proxy-kind").selected_text(proxy_kind_name(form.kind)).show_ui(ui, |ui| {
            for kind in [ProxyKind::Socks5, ProxyKind::Http, ProxyKind::Mtproto] {
                ui.selectable_value(&mut form.kind, kind, proxy_kind_name(kind));
            }
        });
        kinds.response.labelled_by(label.id);
        ui.add_space(space::XS);
        let host = self.problem(&validate::host(&form.host));
        input(self, ui, &mut form.host, Field { label: self.t("proxy_host"), error: host, ..Field::default() }, &mut entered);
        let port = validate::port(&form.port);
        let error = self.problem(&port);
        input(self, ui, &mut form.port, Field { label: self.t("proxy_port"), error, ..Field::default() }, &mut entered);
        let mtproto = form.kind == ProxyKind::Mtproto;
        if !mtproto {
            input(self, ui, &mut form.user, Field { label: self.t("proxy_user"), ..Field::default() }, &mut entered);
        }
        let label = self.t(if mtproto { "proxy_secret" } else { "proxy_password" });
        input(self, ui, &mut form.password.0, Field { label, secret: true, ..Field::default() }, &mut entered);
        let ready = host.is_none() && port.is_ok() && (!mtproto || !form.password.is_empty());
        let answer = self.footer(ui, Footer { action: "action_save", kind: Kind::Primary, ready, function: Some(func::SAVE_PROXY), entered });
        self.finish(answer, || Command::SaveProxy {
            proxy: Proxy { id: form.id.clone(), kind: form.kind, host: form.host.trim().to_string(), port: port.unwrap_or_default(), active: form.active },
            user: if mtproto { String::new() } else { form.user.trim().to_string() },
            password: form.password.clone(),
        })
    }

    pub(super) fn language_choice(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let mut language = self.config.language;
        let options = [(LanguageChoice::System, self.t("language_system")), (LanguageChoice::En, self.t("language_en")), (LanguageChoice::Id, self.t("language_id"))];
        if choice(ui, &p, &mut language, &options) {
            self.config.language = language;
            self.save_config();
        }
    }
}
