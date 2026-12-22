//! Storage breakdown and cache cleaning.

use drive_core::CacheCategory;
use eframe::egui::{Align, Layout, RichText, Slider, Ui};

use super::App;
use super::dialogs::{Confirm, Dialog};
use super::widgets::{Kind, card, header, icon, muted, row, scroll};
use crate::model::{Command, Query, func};
use crate::theme::icons;
use crate::theme::palette::{semibold, space};

const MIB: u64 = 1024 * 1024;

pub fn category_key(category: CacheCategory) -> &'static str {
    match category {
        CacheCategory::Thumbnails => "storage_thumbnails",
        CacheCategory::Previews => "storage_previews",
        CacheCategory::Downloads => "storage_downloads",
        CacheCategory::Logs => "storage_logs",
    }
}

impl App {
    pub(super) fn storage(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let slot = std::mem::take(&mut self.store.storage);
        let cache: u64 = slot.data.iter().flat_map(|s| &s.categories).map(|(_, bytes)| bytes).sum();
        header(ui, &p, self.t("storage_title"), |ui| {
            if self.command_button(ui, Kind::Plain, Some(icons::ERASER), "storage_clear_all", func::CLEAR_ALL_CACHE, cache > 0) {
                self.ask_clear(self.t("storage_clear_all"), Command::ClearAllCache);
            }
        });
        if self.slot(ui, &slot, &Query::Storage)
            && let Some(storage) = &slot.data
        {
            scroll(ui, "storage", |ui| {
                muted(ui, &p, &format!("{}. {}", self.tf("storage_free", &[&self.bytes(storage.free)]), self.tf("storage_measured_at", &[&self.clock(storage.measured_at)])));
                ui.add_space(space::S);
                card(ui, &p, |ui| {
                    ui.label(RichText::new(self.t("storage_can_rebuild")).font(semibold(14.0)));
                    for (category, bytes) in &storage.categories {
                        let key = category_key(*category);
                        row(ui, &p, self.t(key), |ui| {
                            ui.push_id(key, |ui| {
                                if self.command_button(ui, Kind::Quiet, None, "storage_clear", func::CLEAR_CACHE, *bytes > 0) {
                                    self.ask_clear(self.t(key), Command::ClearCache(*category));
                                }
                            });
                            ui.label(RichText::new(self.bytes(*bytes)).color(p.text_muted));
                        });
                    }
                });
                ui.add_space(space::S);
                card(ui, &p, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(self.t("storage_protected")).font(semibold(14.0)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(icon(icons::SHIELD, 16.0, p.text_muted)));
                    });
                    for (key, bytes) in [("storage_pinned", storage.pinned), ("storage_database", storage.database)] {
                        row(ui, &p, self.t(key), |ui| {
                            ui.label(RichText::new(self.bytes(bytes)).color(p.text_muted));
                        });
                    }
                });
                ui.add_space(space::S);
                card(ui, &p, |ui| {
                    let mut quota = self.forms.quota_mib.unwrap_or(storage.quota / MIB);
                    let label = ui.label(RichText::new(self.tf("storage_quota", &[&self.bytes(quota * MIB)])).font(semibold(14.0)));
                    ui.spacing_mut().slider_width = ui.available_width().min(420.0);
                    let slider = Slider::new(&mut quota, 64..=65_536).logarithmic(true).show_value(false);
                    let response = ui.add_enabled(self.engine.provides(func::SET_QUOTA), slider).labelled_by(label.id);
                    if response.changed() {
                        self.forms.quota_mib = Some(quota);
                    }
                    if response.drag_stopped() || (response.lost_focus() && self.forms.quota_mib.is_some()) {
                        self.run(Command::SetQuota(quota * MIB));
                    }
                    muted(ui, &p, self.t("storage_quota_note"));
                });
            });
        }
        self.store.storage = slot;
    }

    fn ask_clear(&mut self, what: &str, command: Command) {
        self.dialog =
            Some(Dialog::Confirm(Confirm { title: self.tf("storage_clear_confirm", &[what]), body: "storage_clear_body", action: "storage_clear", danger: false, command }));
    }
}
