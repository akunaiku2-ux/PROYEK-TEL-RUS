//! Encryption status and key management.

use eframe::egui::{RichText, Ui};

use super::App;
use super::dialogs::{Dialog, KeyTask};
use super::widgets::{Kind, badge, card, header, icon, muted, scroll};
use crate::model::{Command, Query, func};
use crate::theme::icons;
use crate::theme::palette::{semibold, space};

impl App {
    pub(super) fn encryption(&mut self, ui: &mut Ui) {
        let p = self.palette;
        header(ui, &p, self.t("crypto_title"), |_| {});
        let slot = std::mem::take(&mut self.store.encryption);
        if self.slot(ui, &slot, &Query::Encryption)
            && let Some(status) = &slot.data
        {
            scroll(ui, "crypto", |ui| {
                let (glyph, title, body, color) = match (status.enabled, status.locked) {
                    (false, _) => (icons::LOCK_OPEN, "crypto_off", "crypto_off_body", p.warning),
                    (true, true) => (icons::LOCK, "crypto_locked", "crypto_on_body", p.text_muted),
                    (true, false) => (icons::SHIELD, "crypto_unlocked", "crypto_on_body", p.success),
                };
                card(ui, &p, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(icon(glyph, 20.0, color));
                        ui.label(RichText::new(self.t(title)).font(semibold(16.0)));
                    });
                    muted(ui, &p, self.t(body));
                    ui.add_space(space::S);
                    ui.horizontal_wrapped(|ui| {
                        if !status.enabled {
                            if self.command_button(ui, Kind::Primary, None, "crypto_enable", func::ENABLE_ENCRYPTION, true) {
                                self.dialog = Some(Dialog::key(KeyTask::Enable));
                            }
                        } else if status.locked {
                            if self.command_button(ui, Kind::Primary, Some(icons::LOCK_OPEN), "crypto_unlock", func::UNLOCK, true) {
                                self.dialog = Some(Dialog::key(KeyTask::Unlock));
                            }
                        } else {
                            if self.command_button(ui, Kind::Plain, Some(icons::LOCK), "crypto_lock", func::LOCK, true) {
                                self.run(Command::Lock);
                            }
                            if self.command_button(ui, Kind::Plain, None, "crypto_change", func::CHANGE_PASSPHRASE, true) {
                                self.dialog = Some(Dialog::key(KeyTask::Change));
                            }
                        }
                        if status.enabled && self.command_button(ui, Kind::Plain, Some(icons::KEY_ROUND), "crypto_backup", func::BACKUP_KEY, !status.locked) {
                            self.dialog = Some(Dialog::key(KeyTask::Backup));
                        }
                        if self.command_button(ui, Kind::Plain, None, "crypto_restore", func::RESTORE_KEY, true) {
                            self.dialog = Some(Dialog::key(KeyTask::Restore));
                        }
                    });
                });
                if status.enabled {
                    ui.add_space(space::S);
                    ui.horizontal(|ui| {
                        if status.backup_exists {
                            badge(ui, icons::CIRCLE_CHECK, self.t("crypto_backup_exists"), p.success);
                        } else {
                            badge(ui, icons::TRIANGLE_ALERT, self.t("crypto_backup_missing"), p.warning);
                        }
                    });
                }
                ui.add_space(space::S);
                muted(ui, &p, self.t("crypto_scope_note"));
            });
        }
        self.store.encryption = slot;
    }
}
