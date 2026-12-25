//! Settings, proxies and diagnostics.

use eframe::egui::{self, Align, Layout, RichText, Slider, Ui};

use super::dialogs::{Confirm, Dialog, KeyTask, proxy_kind_name};
use super::widgets::{Kind, badge, button, card, choice, empty, header, heading, icon_button, muted, row, scroll};
use super::{App, Pick};
use crate::model::{Command, Query, func};
use crate::platform::dpapi::{self, Protection};
use crate::state::app_state::{Slot, Tone};
use crate::theme::icons;
use crate::theme::palette::{Accent, ThemeChoice, semibold, space};

/// Contract version this interface was written against.
const CONTRACT: &str = "1.0.0";

impl App {
    fn appearance(&mut self, ui: &mut Ui) {
        let p = self.palette;
        heading(ui, &p, self.t("settings_appearance"));
        ui.label(self.t("settings_theme"));
        let themes = [
            (ThemeChoice::System, self.t("theme_system")),
            (ThemeChoice::Light, self.t("theme_light")),
            (ThemeChoice::Dark, self.t("theme_dark")),
            (ThemeChoice::Black, self.t("theme_amoled")),
        ];
        choice(ui, &p, &mut self.config.theme, &themes);
        ui.label(self.t("settings_palette"));
        let accents = [(Accent::Petrol, self.t("palette_petrol")), (Accent::Rust, self.t("palette_rust")), (Accent::Moss, self.t("palette_moss"))];
        choice(ui, &p, &mut self.config.accent, &accents);
        ui.label(self.t("settings_language"));
        self.language_choice(ui);
        let label = ui.label(self.tf("settings_text_scale", &[&format!("{}%", self.config.scale)]));
        let slider = ui.add(Slider::new(&mut self.config.scale, 80..=160).step_by(5.0).show_value(false)).labelled_by(label.id);
        // Applied on release, otherwise the slider moves away under the pointer.
        if slider.drag_stopped() || (slider.changed() && !slider.dragged()) {
            ui.ctx().set_zoom_factor(f32::from(self.config.scale) / 100.0);
        }
        let (reduce, tray) = (self.t("settings_reduce_motion"), self.t("settings_tray_close"));
        ui.checkbox(&mut self.config.reduce_motion, reduce);
        ui.checkbox(&mut self.config.close_to_tray, tray);
    }

    pub(super) fn settings(&mut self, ui: &mut Ui) {
        let p = self.palette;
        header(ui, &p, self.t("settings_title"), |_| {});
        scroll(ui, "settings", |ui| {
            ui.set_max_width(ui.available_width().min(720.0));
            let before = self.config.clone();
            card(ui, &p, |ui| self.appearance(ui));
            self.forms.unsaved |= self.config != before;
            if self.forms.unsaved && !ui.input(|i| i.pointer.any_down()) {
                self.forms.unsaved = false;
                self.save_config();
            }
            ui.add_space(space::S);
            card(ui, &p, |ui| {
                heading(ui, &p, self.t("settings_player"));
                let player = self.config.player.as_ref().map_or(self.t("settings_player_none").to_string(), |path| path.to_string_lossy().into_owned());
                row(ui, &p, &player, |ui| {
                    if button(ui, &p, Kind::Plain, None, self.t("action_choose_file"), true).clicked() {
                        self.pick(ui.ctx(), Pick::Player);
                    }
                    if self.config.player.is_some() && icon_button(ui, &p, icons::X, self.t("action_clear_field"), true).clicked() {
                        self.config.player = None;
                        self.save_config();
                    }
                });
            });
            ui.add_space(space::S);
            card(ui, &p, |ui| {
                heading(ui, &p, self.t("settings_data_folder"));
                ui.add(egui::Label::new(self.paths.root.to_string_lossy()).wrap().selectable(true));
                muted(ui, &p, self.t(if self.paths.portable { "settings_mode_portable" } else { "settings_mode_installed" }));
                ui.add_space(space::S);
                heading(ui, &p, self.t("settings_protection"));
                let key = match dpapi::protection(&self.paths.key_file(), self.paths.portable) {
                    Protection::None => "protection_none",
                    Protection::Dpapi => "protection_dpapi",
                    Protection::Passphrase => "protection_passphrase",
                };
                muted(ui, &p, self.t(key));
            });
            ui.add_space(space::S);
            card(ui, &p, |ui| {
                heading(ui, &p, self.t("settings_config"));
                ui.horizontal_wrapped(|ui| {
                    if self.command_button(ui, Kind::Plain, None, "settings_export", func::EXPORT_CONFIG, true) {
                        self.dialog = Some(Dialog::key(KeyTask::Export));
                    }
                    if self.command_button(ui, Kind::Plain, None, "settings_import", func::IMPORT_CONFIG, true) {
                        self.dialog = Some(Dialog::key(KeyTask::Import));
                    }
                });
                self.missing_note(ui, func::EXPORT_CONFIG);
            });
            ui.add_space(space::S);
            card(ui, &p, |ui| {
                heading(ui, &p, self.t("settings_about"));
                row(ui, &p, self.t("diag_app_version"), |ui| {
                    ui.label(crate::APP_VERSION);
                });
                if button(ui, &p, Kind::Plain, None, self.t("settings_licenses"), true).clicked() {
                    self.dialog = Some(Dialog::Notices);
                }
            });
        });
    }

    pub(super) fn proxy(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let slot = std::mem::take(&mut self.store.proxies);
        let any_active = slot.data.iter().flatten().any(|x| x.active);
        header(ui, &p, self.t("proxy_title"), |ui| {
            if self.command_button(ui, Kind::Primary, Some(icons::PLUS), "proxy_add", func::SAVE_PROXY, true) {
                self.dialog = Some(Dialog::proxy(None));
            }
            if any_active && self.command_button(ui, Kind::Plain, None, "proxy_off", func::USE_PROXY, true) {
                self.run(Command::UseProxy(None));
            }
        });
        if self.slot(ui, &slot, &Query::Proxies) {
            let proxies = slot.data.as_deref().unwrap_or_default();
            if proxies.is_empty() {
                empty(ui, &p, icons::GLOBE, self.t("proxy_empty"), self.t("proxy_empty_body"), |_| {});
            } else {
                scroll(ui, "proxies", |ui| {
                    for proxy in proxies {
                        ui.push_id(&proxy.id, |ui| card(ui, &p, |ui| self.proxy_card(ui, proxy)));
                    }
                    if !self.store.latency.is_empty() {
                        muted(ui, &p, self.t("proxy_result_note"));
                    }
                });
            }
        }
        self.store.proxies = slot;
    }

    fn proxy_card(&mut self, ui: &mut Ui, proxy: &crate::model::Proxy) {
        let p = self.palette;
        let address = format!("{}:{}", proxy.host, proxy.port);
        ui.horizontal(|ui| {
            ui.label(RichText::new(&address).font(semibold(14.0)));
            ui.label(RichText::new(proxy_kind_name(proxy.kind)).size(13.0).color(p.text_muted));
            if proxy.active {
                badge(ui, icons::CIRCLE_CHECK, self.t("proxy_in_use"), p.success);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, &p, icons::TRASH_2, self.t("action_delete"), self.engine.provides(func::DELETE_PROXY)).clicked() {
                    self.dialog = Some(Dialog::Confirm(Confirm {
                        title: self.tf("proxy_delete_confirm", &[&address]),
                        body: "proxy_delete_body",
                        action: "action_delete",
                        danger: true,
                        command: Command::DeleteProxy(proxy.id.clone()),
                    }));
                }
                if icon_button(ui, &p, icons::PENCIL, self.t("proxy_edit"), true).clicked() {
                    self.dialog = Some(Dialog::proxy(Some(proxy)));
                }
                if self.command_button(ui, Kind::Plain, None, "proxy_test", func::TEST_PROXY, true) {
                    self.run(Command::TestProxy(proxy.id.clone()));
                }
                if !proxy.active && self.command_button(ui, Kind::Plain, None, "proxy_use", func::USE_PROXY, true) {
                    self.run(Command::UseProxy(Some(proxy.id.clone())));
                }
            });
        });
        if let Some((ms, at)) = self.store.latency.get(&proxy.id) {
            muted(ui, &p, &self.tf("proxy_result", &[&ms.to_string(), &self.clock(*at)]));
        }
    }

    fn provided_commands(&self) -> usize {
        func::COMMANDS.iter().filter(|f| self.engine.provides(f)).count()
    }

    /// Plain report. It holds versions, states and error codes, nothing personal.
    fn report(&self) -> String {
        let mut lines = vec![
            format!("{} {}", crate::APP_NAME, crate::APP_VERSION),
            format!("engine {}", drive_core::CORE_VERSION),
            format!("contract {CONTRACT}"),
            format!("platform windows {}", std::env::consts::ARCH),
            format!("commands {}/{}", self.provided_commands(), func::COMMANDS.len()),
        ];
        if let Some(check) = &self.store.self_check.data {
            lines.extend(check.components.iter().map(|part| format!("{}: {}", part.name, part.status)));
        }
        lines.extend(self.store.log.iter().map(|(at, line)| format!("{at} {line}")));
        lines.extend(self.store.engine_log.data.iter().flatten().map(|(at, line)| format!("engine {at} {line}")));
        lines.join("\n")
    }

    /// Known engine parts get a readable name. A part this version does not know keeps its own.
    fn part_name<'a>(&self, name: &'a str) -> &'a str {
        match name {
            "database" => self.t("storage_database"),
            "mtproto" => self.t("diag_part_mtproto"),
            other => other,
        }
    }

    fn check_result(&self, ui: &mut Ui, status: &str) {
        let p = self.palette;
        let (glyph, key, color) = match status {
            "ok" => (icons::CIRCLE_CHECK, "diag_check_ok", p.success),
            "not_wired" => (icons::INFO, "diag_check_not_wired", p.text_muted),
            _ => (icons::CIRCLE_ALERT, "diag_check_failed", p.error),
        };
        ui.label(RichText::new(self.t(key)).size(13.0).color(color));
        ui.label(super::widgets::icon(glyph, 14.0, color));
    }

    pub(super) fn diagnostics(&mut self, ui: &mut Ui) {
        let p = self.palette;
        header(ui, &p, self.t("diag_title"), |ui| {
            if button(ui, &p, Kind::Plain, Some(icons::COPY), self.t("diag_copy"), true).clicked() {
                ui.ctx().copy_text(self.report());
                self.store.toast(Tone::Success, "diag_copied", None, self.now);
            }
            if button(ui, &p, Kind::Plain, Some(icons::REFRESH_CW), self.t("diag_self_check"), true).clicked() {
                self.engine.self_check();
            }
        });
        scroll(ui, "diagnostics", |ui| {
            ui.set_max_width(ui.available_width().min(720.0));
            card(ui, &p, |ui| {
                let facts = [
                    ("diag_app_version", crate::APP_VERSION.to_string()),
                    ("diag_engine_version", drive_core::CORE_VERSION.to_string()),
                    ("diag_contract", CONTRACT.to_string()),
                    ("diag_platform", format!("Windows {}", std::env::consts::ARCH)),
                    ("diag_functions", self.tf("diag_functions_value", &[&self.provided_commands().to_string(), &func::COMMANDS.len().to_string()])),
                ];
                for (key, value) in facts {
                    row(ui, &p, self.t(key), |ui| {
                        ui.label(RichText::new(value).color(p.text_muted));
                    });
                }
            });
            ui.add_space(space::S);
            if let Some(check) = &self.store.self_check.data {
                card(ui, &p, |ui| {
                    for (key, ok) in [("diag_data_writable", check.data_dir_writable), ("diag_cache_writable", check.cache_dir_writable)] {
                        row(ui, &p, self.t(key), |ui| self.check_result(ui, if ok { "ok" } else { "error" }));
                    }
                    // The two folders are already listed above.
                    for part in check.components.iter().filter(|c| c.name != "data_dir" && c.name != "cache_dir") {
                        row(ui, &p, self.part_name(&part.name), |ui| self.check_result(ui, &part.status));
                    }
                });
            } else if let Some(error) = &self.store.self_check.error {
                ui.colored_label(p.error, self.error_text(error));
            }
            ui.add_space(space::S);
            heading(ui, &p, self.t("diag_logs"));
            muted(ui, &p, self.t("diag_logs_note"));
            if self.store.log.is_empty() {
                muted(ui, &p, self.t("diag_logs_empty"));
            }
            for (at, line) in self.store.log.iter().rev().take(100) {
                ui.label(RichText::new(format!("{}  {line}", self.clock(*at))).monospace().size(12.5));
            }
            ui.add_space(space::S);
            heading(ui, &p, self.t("diag_engine_log"));
            match &self.store.engine_log {
                Slot { data: Some(lines), .. } if lines.is_empty() => muted(ui, &p, self.t("diag_logs_empty")),
                Slot { data: Some(lines), .. } => {
                    for (at, line) in lines.iter().rev().take(100) {
                        ui.label(RichText::new(format!("{}  {line}", self.clock(*at))).monospace().size(12.5));
                    }
                }
                Slot { error: Some(_), .. } => muted(ui, &p, self.t("diag_engine_log_missing")),
                _ => muted(ui, &p, self.t("state_loading")),
            }
        });
    }
}
