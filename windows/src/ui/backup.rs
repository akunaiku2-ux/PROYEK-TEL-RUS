//! Backup folders.

use std::path::Path;

use eframe::egui::{Align, Layout, RichText, Ui};

use super::App;
use super::dialogs::{Confirm, Dialog, RuleForm};
use super::widgets::{Kind, badge, card, empty, header, icon, icon_button, muted, scroll};
use crate::model::{Command, Query, func};
use crate::theme::icons;
use crate::theme::palette::{semibold, space};

impl App {
    pub(super) fn backup(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let slot = std::mem::take(&mut self.store.rules);
        let rules = slot.data.as_deref().unwrap_or_default();
        header(ui, &p, self.t("backup_title"), |ui| {
            if self.command_button(ui, Kind::Primary, Some(icons::PLUS), "backup_add", func::SAVE_RULE, true) {
                self.dialog = Some(Dialog::Rule(RuleForm::add()));
            }
        });
        if self.slot(ui, &slot, &Query::BackupRules) {
            if rules.is_empty() {
                empty(ui, &p, icons::HISTORY, self.t("backup_empty"), self.t("backup_empty_body"), |_| {});
            } else {
                scroll(ui, "rules", |ui| {
                    muted(ui, &p, self.t("backup_watch_note"));
                    ui.add_space(space::S);
                    for rule in rules {
                        ui.push_id(&rule.id, |ui| {
                            card(ui, &p, |ui| {
                                let name = Path::new(&rule.source).file_name().map_or(rule.source.clone(), |n| n.to_string_lossy().into_owned());
                                ui.horizontal(|ui| {
                                    ui.label(icon(icons::FOLDER, 17.0, p.primary));
                                    ui.label(RichText::new(&name).font(semibold(14.0)));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if icon_button(ui, &p, icons::TRASH_2, self.t("action_delete"), self.engine.provides(func::DELETE_RULE)).clicked() {
                                            self.dialog = Some(Dialog::Confirm(Confirm {
                                                title: self.tf("proxy_delete_confirm", &[&name]),
                                                body: "backup_delete_body",
                                                action: "action_delete",
                                                danger: true,
                                                command: Command::DeleteRule(rule.id.clone()),
                                            }));
                                        }
                                        if icon_button(ui, &p, icons::PENCIL, self.t("backup_edit"), true).clicked() {
                                            self.dialog = Some(Dialog::Rule(RuleForm::edit(rule)));
                                        }
                                        if self.command_button(ui, Kind::Plain, Some(icons::UPLOAD), "backup_now", func::BACKUP_NOW, true) {
                                            self.run(Command::BackupNow(rule.id.clone()));
                                        }
                                    });
                                });
                                muted(ui, &p, &format!("{} \u{2192} {}", rule.source, rule.target));
                                ui.horizontal(|ui| {
                                    if rule.enabled {
                                        badge(ui, icons::CALENDAR_CLOCK, &self.tf("backup_interval", &[&rule.interval_hours.to_string()]), p.success);
                                    } else {
                                        badge(ui, icons::PAUSE, self.t("status_paused"), p.text_muted);
                                    }
                                    ui.add_space(space::S);
                                    let last = rule.last_success.map_or(self.t("backup_never").to_string(), |t| self.tf("backup_last_success", &[&self.when(t)]));
                                    muted(ui, &p, &last);
                                });
                            });
                        });
                    }
                });
            }
        }
        self.store.rules = slot;
    }
}
