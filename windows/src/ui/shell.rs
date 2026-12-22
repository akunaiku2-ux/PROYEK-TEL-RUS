//! Sidebar, top bar, status bar, details panel, messages and the drop overlay.

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo};

use super::widgets::{Kind, badge, banner, button, icon, icon_button};
use super::{App, Screen};
use crate::model::Query;
use crate::state::app_state::{Arg, Tone};
use crate::theme::icons;
use crate::theme::palette::{icon_font, radius, semibold, space};

const GROUPS: [(&str, &[(Screen, char)]); 3] = [
    (
        "nav_group_drive",
        &[
            (Screen::Files, icons::FOLDER),
            (Screen::Transfers, icons::ARROW_UP_DOWN),
            (Screen::Backup, icons::HISTORY),
            (Screen::Offline, icons::HARD_DRIVE_DOWNLOAD),
            (Screen::Trash, icons::TRASH_2),
        ],
    ),
    (
        "nav_group_manage",
        &[
            (Screen::Accounts, icons::USERS),
            (Screen::Channels, icons::RADIO_TOWER),
            (Screen::Bots, icons::BOT),
            (Screen::Encryption, icons::LOCK),
            (Screen::Storage, icons::HARD_DRIVE),
            (Screen::Proxy, icons::GLOBE),
        ],
    ),
    ("nav_group_app", &[(Screen::Settings, icons::SETTINGS), (Screen::Diagnostics, icons::ACTIVITY)]),
];

impl App {
    pub(super) fn shell(&mut self, ui: &mut Ui) {
        let p = self.palette;
        egui::Panel::bottom("status").exact_size(28.0).frame(Frame::new().fill(p.sidebar).inner_margin(Margin::symmetric(14, 4))).show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("nav").exact_size(208.0).resizable(false).frame(Frame::new().fill(p.sidebar).inner_margin(Margin::symmetric(8, 12))).show(ui, |ui| self.sidebar(ui));
        if self.details && self.screen == Screen::Files {
            egui::Panel::right("details")
                .default_size(270.0)
                .size_range(230.0..=400.0)
                .resizable(true)
                .frame(Frame::new().fill(p.surface).inner_margin(Margin::same(16)))
                .show(ui, |ui| self.details_panel(ui));
        }
        egui::CentralPanel::default().frame(Frame::new().fill(p.background).inner_margin(Margin { left: 22, right: 22, top: 12, bottom: 12 })).show(ui, |ui| {
            if self.engine.is_preview() {
                banner(ui, &p, icons::INFO, p.warning, self.t("preview_banner"), |_| {});
            }
            if self.store.disconnected {
                banner(ui, &p, icons::WIFI_OFF, p.warning, self.t("state_offline"), |_| {});
            }
            self.top_bar(ui);
            self.content(ui);
        });
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new(self.t("app_name")).font(semibold(16.0)).color(p.text));
        });
        ui.add_space(space::S);
        egui::ScrollArea::vertical().id_salt("nav").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (index, &(group, items)) in GROUPS.iter().enumerate() {
                if index > 0 {
                    ui.add_space(space::M);
                }
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.label(RichText::new(self.t(group)).size(12.0).color(p.text_muted));
                });
                for &(screen, glyph) in items {
                    let count = if screen == Screen::Transfers { self.store.active_transfers() } else { 0 };
                    if self.nav_item(ui, screen, glyph, count) {
                        self.go(screen);
                    }
                }
            }
            if self.store.accounts.data.as_ref().is_none_or(Vec::is_empty) {
                ui.add_space(space::M);
                for (screen, glyph) in [(Screen::Setup, icons::KEY_ROUND), (Screen::SignIn, icons::SMARTPHONE)] {
                    if self.nav_item(ui, screen, glyph, 0) {
                        self.go(screen);
                    }
                }
            }
        });
    }

    fn nav_item(&self, ui: &mut Ui, screen: Screen, glyph: char, count: usize) -> bool {
        let p = self.palette;
        let selected = self.screen == screen;
        let label = self.t(screen.key());
        let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
        let fill = if selected {
            p.primary_soft
        } else if response.hovered() || response.has_focus() {
            p.hover
        } else {
            Color32::TRANSPARENT
        };
        let color = if selected { p.on_primary_soft } else { p.text };
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), fill);
        if response.has_focus() {
            painter.rect_stroke(rect, CornerRadius::same(radius::CONTROL), Stroke::new(2.0, p.primary), StrokeKind::Inside);
        }
        painter.text(rect.left_center() + egui::vec2(12.0, 0.0), Align2::LEFT_CENTER, glyph, icon_font(16.0), color);
        let font = if selected { semibold(14.0) } else { egui::FontId::proportional(14.0) };
        painter.text(rect.left_center() + egui::vec2(38.0, 0.0), Align2::LEFT_CENTER, label, font, color);
        if count > 0 {
            painter.text(rect.right_center() - egui::vec2(12.0, 0.0), Align2::RIGHT_CENTER, count.to_string(), semibold(12.5), p.primary);
        }
        response.clicked()
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            self.breadcrumb(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, &p, icons::KEYBOARD, self.t("desk_shortcuts"), true).clicked() {
                    self.dialog = Some(super::dialogs::Dialog::Shortcuts);
                }
                if self.screen == Screen::Files && icon_button(ui, &p, icons::PANEL_RIGHT, self.t("desk_details"), true).clicked() {
                    self.details = !self.details;
                }
                let has_text = !self.search_input.is_empty();
                if has_text && icon_button(ui, &p, icons::X, self.t("action_clear_field"), true).clicked() {
                    self.clear_search();
                }
                let width = ui.available_width().clamp(120.0, 260.0);
                let hint = RichText::new(self.t("files_search")).color(p.text_muted);
                let edit = TextEdit::singleline(&mut self.search_input)
                    .hint_text(hint)
                    .prefix(icon(icons::SEARCH, 14.0, p.text_muted))
                    .char_limit(512)
                    .desired_width(width)
                    .margin(Margin::symmetric(10, 7));
                let response = ui.add(edit);
                let name = self.lang.t("files_search");
                response.widget_info(|| WidgetInfo { label: Some(name.to_string()), ..WidgetInfo::text_edit(true, "", "", name) });
                if std::mem::take(&mut self.focus_search) {
                    response.request_focus();
                }
                if response.changed() || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    self.search_changed();
                }
            });
        });
        ui.add_space(space::M);
    }

    fn search_changed(&mut self) {
        let text = self.search_input.trim().to_string();
        if text == self.store.search {
            return;
        }
        if text.is_empty() {
            self.clear_search();
            return;
        }
        if self.screen != Screen::Files {
            self.go(Screen::Files);
        }
        self.selection.clear();
        self.store.search = text.clone();
        self.load(Query::Search(text));
    }

    fn breadcrumb(&mut self, ui: &mut Ui) {
        let p = self.palette;
        if self.screen != Screen::Files {
            ui.label(RichText::new(self.t(self.screen.key())).color(p.text_muted));
            return;
        }
        let path = self.store.path.clone();
        if path.is_empty() {
            ui.label(self.t("files_root"));
        } else if button(ui, &p, Kind::Quiet, None, self.t("files_root"), true).clicked() {
            self.open_folder(Vec::new());
        }
        // Long paths keep the first and the last two folders.
        let hidden = if path.len() > 3 { 1..path.len() - 2 } else { 0..0 };
        for (index, (_, name)) in path.iter().enumerate() {
            if hidden.contains(&index) {
                if index == hidden.start {
                    ui.label(icon(icons::CHEVRON_RIGHT, 13.0, p.text_muted));
                    ui.label("…");
                }
                continue;
            }
            ui.label(icon(icons::CHEVRON_RIGHT, 13.0, p.text_muted));
            let last = index + 1 == path.len();
            let short: String = if name.chars().count() > 28 { name.chars().take(27).chain(['…']).collect() } else { name.clone() };
            if last {
                ui.label(&short);
            } else if button(ui, &p, Kind::Quiet, None, &short, true).clicked() {
                self.open_folder(path[..=index].to_vec());
            }
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.horizontal_centered(|ui| {
            ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
            let offline = self.store.disconnected || self.store.accounts.error.as_ref().is_some_and(|e| e.code == drive_core::ErrorCode::Network);
            if offline {
                badge(ui, icons::WIFI_OFF, self.t("desk_status_offline"), p.warning);
            } else {
                let active = self.store.active_transfers();
                let text = if active == 0 { self.t("desk_status_ready").to_string() } else { self.tf("desk_status_active", &[&active.to_string()]) };
                ui.label(RichText::new(text).color(p.text_muted));
            }
            if let Some(channel) = self.store.channels.data.iter().flatten().find(|c| c.primary) {
                ui.add_space(space::M);
                ui.label(RichText::new(self.tf("files_active_channel", &[&channel.title])).color(p.text_muted));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(self.tf("desk_status_engine", &[drive_core::CORE_VERSION])).color(p.text_muted));
            });
        });
    }

    pub(super) fn toasts(&mut self, ctx: &egui::Context) {
        if self.store.toasts.is_empty() {
            return;
        }
        let p = self.palette;
        let mut closed = None;
        egui::Area::new(egui::Id::unique("toasts")).anchor(Align2::RIGHT_BOTTOM, [-20.0, -44.0]).order(egui::Order::Tooltip).show(ctx, |ui| {
            for (index, toast) in self.store.toasts.iter().enumerate() {
                let text = match &toast.arg {
                    None => self.t(toast.key).to_string(),
                    Some(Arg::Text(text)) => self.tf(toast.key, &[text]),
                    Some(Arg::Bytes(bytes)) => self.tf(toast.key, &[&self.bytes(*bytes)]),
                };
                let (glyph, color) = match toast.tone {
                    Tone::Info => (icons::INFO, p.primary),
                    Tone::Success => (icons::CIRCLE_CHECK, p.success),
                    Tone::Error => (icons::CIRCLE_ALERT, p.error),
                };
                Frame::popup(ui.style()).fill(p.surface).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.horizontal(|ui| {
                        ui.label(icon(glyph, 16.0, color));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, &p, icons::X, self.t("action_close"), true).clicked() {
                                closed = Some(index);
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(text).wrap()));
                        });
                    });
                });
            }
        });
        if let Some(index) = closed {
            self.store.toasts.remove(index);
        }
    }

    pub(super) fn drop_overlay(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let p = self.palette;
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
        painter.rect_filled(rect, 0.0, p.background.gamma_multiply(0.92));
        painter.rect_stroke(rect.shrink(18.0), CornerRadius::same(radius::DIALOG), Stroke::new(2.0, p.primary), StrokeKind::Inside);
        let folder = self.store.path.last().map_or(self.t("files_root"), |(_, name)| name.as_str());
        let provided = self.engine.provides(crate::model::func::UPLOAD_PATH);
        let text = if provided { self.tf("desk_drop", &[folder]) } else { self.t("engine_missing_title").to_string() };
        painter.text(rect.center() - egui::vec2(0.0, 26.0), Align2::CENTER_CENTER, if provided { icons::UPLOAD } else { icons::INFO }, icon_font(34.0), p.primary);
        painter.text(rect.center() + egui::vec2(0.0, 18.0), Align2::CENTER_CENTER, text, semibold(18.0), p.text);
    }
}
