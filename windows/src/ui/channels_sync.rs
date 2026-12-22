//! Storage channels, rollover and synchronization.

use eframe::egui::{Align, Checkbox, Layout, RichText, Ui};

use super::App;
use super::dialogs::{Confirm, Dialog};
use super::widgets::{Kind, badge, card, empty, header, icon, muted, progress, scroll};
use crate::model::{Command, Query, func};
use crate::theme::icons;
use crate::theme::palette::{semibold, space};

impl App {
    pub(super) fn channels(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let slot = std::mem::take(&mut self.store.channels);
        header(ui, &p, self.t("channels_title"), |ui| {
            if self.command_button(ui, Kind::Primary, Some(icons::PLUS), "channels_create", func::CREATE_CHANNEL, true) {
                self.dialog = Some(Dialog::CreateChannel { title: String::new(), about: String::new() });
            }
        });
        if self.slot(ui, &slot, &Query::Channels) {
            let channels = slot.data.as_deref().unwrap_or_default();
            if channels.is_empty() {
                empty(ui, &p, icons::RADIO_TOWER, self.t("channels_empty"), self.t("channels_empty_body"), |_| {});
            } else {
                scroll(ui, "channels", |ui| {
                    if let Some(settings) = self.store.settings.data {
                        let mut automatic = settings.auto_sync;
                        let change = Checkbox::new(&mut automatic, self.t("settings_auto_sync"));
                        if ui.add_enabled(self.engine.provides(func::UPDATE_SETTINGS), change).changed() {
                            self.run(Command::SetAutoSync(automatic));
                        }
                        ui.add_space(space::S);
                    }
                    for channel in channels {
                        ui.push_id(&channel.id, |ui| {
                            card(ui, &p, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(icon(icons::RADIO_TOWER, 17.0, p.text_muted));
                                    ui.label(RichText::new(&channel.title).font(semibold(14.0)));
                                    if channel.primary {
                                        badge(ui, icons::CIRCLE_CHECK, self.t("channels_primary"), p.success);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let used = match channel.capacity_bytes {
                                            Some(total) => self.tf("transfer_progress", &[&self.bytes(channel.used_bytes), &self.bytes(total)]),
                                            None => self.bytes(channel.used_bytes),
                                        };
                                        ui.label(RichText::new(used).size(13.0).color(p.text_muted));
                                    });
                                });
                                if let Some(total) = channel.capacity_bytes.filter(|t| *t > 0) {
                                    progress(ui, &p, Some(channel.used_bytes as f32 / total as f32), p.primary, &channel.title);
                                }
                                let synced = channel.last_sync.map_or(self.t("channels_never_synced").to_string(), |t| self.tf("channels_last_scan", &[&self.when(t)]));
                                let rollover = match channel.rollover {
                                    Some(percent) => format!("{}: {}", self.t("channels_rollover"), format_args!("{percent}%")),
                                    None => String::new(),
                                };
                                muted(ui, &p, format!("{synced}. {rollover}").trim_end_matches([' ', '.']));
                                ui.horizontal_wrapped(|ui| {
                                    if self.command_button(ui, Kind::Plain, Some(icons::REFRESH_CW), "channels_sync", func::SYNC_CHANNEL, true) {
                                        self.run(Command::SyncChannel(channel.id.clone()));
                                    }
                                    if self.command_button(ui, Kind::Plain, Some(icons::SCAN_SEARCH), "channels_scan", func::SCAN_CHANNEL, true) {
                                        self.store.scan = Default::default();
                                        self.dialog = Some(Dialog::Scan(channel.id.clone()));
                                    }
                                    if self.command_button(ui, Kind::Plain, None, "channels_rollover", func::SET_ROLLOVER, true) {
                                        self.dialog =
                                            Some(Dialog::Rollover { channel: channel.id.clone(), enabled: channel.rollover.is_some(), percent: channel.rollover.unwrap_or(90) });
                                    }
                                    if !channel.primary && self.command_button(ui, Kind::Plain, None, "channels_make_primary", func::SET_PRIMARY, true) {
                                        self.dialog = Some(Dialog::Confirm(Confirm {
                                            title: self.tf("channels_make_primary_confirm", &[&channel.title]),
                                            body: "channels_make_primary_body",
                                            action: "channels_make_primary",
                                            danger: false,
                                            command: Command::SetPrimary(channel.id.clone()),
                                        }));
                                    }
                                });
                            });
                        });
                        ui.add_space(space::XS);
                    }
                });
            }
        }
        self.store.channels = slot;
    }
}
