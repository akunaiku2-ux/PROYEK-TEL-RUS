//! Accounts and the bot pool.

use eframe::egui::{Align, Layout, RichText, Ui};

use super::dialogs::{Confirm, Dialog};
use super::widgets::{Kind, badge, button, card, choice, empty, header, heading, icon, icon_button, muted, scroll};
use super::{App, Screen};
use crate::model::{Bot, BotState, Command, Query, RatePreset, func};
use crate::state::app_state::bot_wait;
use crate::state::format;
use crate::theme::icons;
use crate::theme::palette::{semibold, space};

impl App {
    pub(super) fn accounts(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let slot = std::mem::take(&mut self.store.accounts);
        let can_add = self.engine.provides(func::START_PHONE);
        header(ui, &p, self.t("accounts_title"), |ui| {
            let response = button(ui, &p, Kind::Primary, Some(icons::PLUS), self.t("accounts_add"), can_add);
            let clicked = response.clicked();
            if !can_add {
                response.on_disabled_hover_text(self.t("engine_missing_short"));
            }
            if clicked {
                self.go(Screen::SignIn);
            }
        });
        if self.slot(ui, &slot, &Query::Accounts) {
            let accounts = slot.data.as_deref().unwrap_or_default();
            if accounts.is_empty() {
                empty(ui, &p, icons::USER, self.t("accounts_empty"), self.t("accounts_empty_body"), |_| {});
            } else {
                scroll(ui, "accounts", |ui| {
                    if accounts.len() > 1 {
                        muted(ui, &p, self.t("accounts_switch_note"));
                        ui.add_space(space::S);
                    }
                    for account in accounts {
                        ui.push_id(&account.id, |ui| {
                            card(ui, &p, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(icon(icons::USER, 18.0, p.text_muted));
                                    ui.label(RichText::new(&account.phone_masked).font(semibold(14.0)));
                                    if account.active {
                                        badge(ui, icons::CIRCLE_CHECK, self.t("accounts_active"), p.success);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if self.command_button(ui, Kind::Quiet, Some(icons::LOG_OUT), "accounts_logout", func::LOGOUT, true) {
                                            self.dialog = Some(Dialog::Confirm(Confirm {
                                                title: self.tf("accounts_logout_confirm", &[&account.phone_masked]),
                                                body: "accounts_logout_body",
                                                action: "accounts_logout",
                                                danger: true,
                                                command: Command::Logout(account.id.clone()),
                                            }));
                                        }
                                        if !account.active && self.command_button(ui, Kind::Plain, None, "accounts_switch", func::SWITCH_ACCOUNT, true) {
                                            self.run(Command::SwitchAccount(account.id.clone()));
                                        }
                                    });
                                });
                            });
                        });
                    }
                });
            }
        }
        self.store.accounts = slot;
    }

    pub(super) fn bots(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let channel = self.primary_channel();
        let quota = self.store.quota.data;
        let full = quota.is_some_and(|q| q.is_full());
        let slot = std::mem::take(&mut self.store.bots);
        header(ui, &p, self.t("bots_title"), |ui| {
            if self.command_button(ui, Kind::Primary, Some(icons::PLUS), "bots_add", func::ADD_BOT, channel.is_some() && !full) {
                self.dialog = Some(Dialog::AddBot(Default::default()));
            }
            if self.command_button(ui, Kind::Plain, Some(icons::REFRESH_CW), "bots_check", func::CHECK_BOTS, channel.is_some()) {
                self.run(Command::CheckBots);
            }
        });
        if self.slot(ui, &slot, &Query::Bots) {
            scroll(ui, "bots", |ui| {
                ui.horizontal(|ui| {
                    if let Some(q) = quota {
                        let text = self.tf("bots_quota", &[&q.used.to_string(), &q.limit.to_string()]);
                        let (glyph, color) = if q.is_full() {
                            (icons::CIRCLE_ALERT, p.error)
                        } else if q.is_near() {
                            (icons::TRIANGLE_ALERT, p.warning)
                        } else {
                            (icons::SHIELD, p.text_muted)
                        };
                        badge(ui, glyph, &text, color);
                        ui.add_space(space::M);
                    }
                    let checked = self.store.bots_checked.map_or(self.t("bots_never_checked").to_string(), |t| self.tf("bots_checked_at", &[&self.when(t)]));
                    muted(ui, &p, &checked);
                });
                if let Some(q) = quota.filter(|q| q.is_near() || q.is_full()) {
                    let text = if q.is_full() { self.t("bots_quota_full").to_string() } else { self.tf("bots_quota_warning", &[&q.limit.to_string()]) };
                    muted(ui, &p, &text);
                }
                ui.add_space(space::S);
                let bots = slot.data.as_deref().unwrap_or_default();
                if bots.is_empty() {
                    empty(ui, &p, icons::BOT, self.t("bots_empty"), self.t("bots_empty_body"), |_| {});
                    return;
                }
                for bot in bots {
                    ui.push_id(&bot.id, |ui| self.bot_card(ui, bot, channel.as_deref()));
                }
                ui.add_space(space::M);
                self.pace(ui);
            });
        }
        self.store.bots = slot;
    }

    fn bot_card(&mut self, ui: &mut Ui, bot: &Bot, channel: Option<&str>) {
        let p = self.palette;
        let bot_label = bot.username.as_ref().map(|name| format!("@{name}")).unwrap_or_else(|| bot.id.clone());
        card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                let roomy = ui.available_width() > 520.0;
                ui.label(icon(icons::BOT, 18.0, p.text_muted));
                ui.label(RichText::new(&bot_label).font(semibold(14.0)));
                if let Some(wait) = bot_wait(bot, self.now) {
                    badge(ui, icons::CLOCK, &self.tf("bot_state_cooldown", &[&format::duration(wait, self.lang)]), p.warning);
                } else {
                    let (glyph, key, color) = match bot.state {
                        BotState::Healthy => (icons::CIRCLE_CHECK, "bot_state_healthy", p.success),
                        BotState::Cold => (icons::PAUSE, "bot_state_cold", p.text_muted),
                        BotState::Revoked => (icons::CIRCLE_X, "bot_state_revoked", p.error),
                        BotState::Removing => (icons::CLOCK, "bot_state_removing", p.text_muted),
                    };
                    badge(ui, glyph, self.t(key), color);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let removable = bot.state != BotState::Removing && self.engine.provides(func::REMOVE_BOT);
                    if let Some(channel) = channel
                        && icon_button(ui, &p, icons::TRASH_2, self.t("action_delete"), removable).clicked()
                    {
                        self.dialog = Some(Dialog::Confirm(Confirm {
                            title: self.tf("bots_remove_confirm", &[&bot_label]),
                            body: "bots_remove_body",
                            action: "action_delete",
                            danger: true,
                            command: Command::RemoveBot { channel: channel.to_string(), bot: bot.id.clone() },
                        }));
                    }
                    if icon_button(ui, &p, icons::SLIDERS_HORIZONTAL, self.t("bots_advanced"), self.engine.provides(func::SET_BOT_RATE)).clicked() {
                        self.dialog = Some(Dialog::BotRate { bot: bot.id.clone(), interval_ms: bot.interval_ms, burst: bot.burst });
                    }
                    // The pace dialog shows it too, so it goes first when space is short.
                    if roomy {
                        ui.label(RichText::new(self.tf("bots_interval", &[&bot.interval_ms.to_string()])).size(13.0).color(p.text_muted));
                    }
                });
            });
        });
    }

    fn pace(&mut self, ui: &mut Ui) {
        let p = self.palette;
        heading(ui, &p, self.t("bots_pace"));
        let presets = [
            (RatePreset::Gentle, "bots_preset_gentle", "bots_preset_gentle_note"),
            (RatePreset::Balanced, "bots_preset_balanced", "bots_preset_balanced_note"),
            (RatePreset::Fast, "bots_preset_fast", "bots_preset_fast_note"),
        ];
        let current = self.store.settings.data.map(|s| s.preset);
        let mut preset = current;
        ui.add_enabled_ui(self.engine.provides(func::SET_PRESET), |ui| choice(ui, &p, &mut preset, &presets.map(|(v, key, _)| (Some(v), self.t(key)))));
        if let Some(value) = preset
            && preset != current
        {
            self.run(Command::SetPreset(value));
        }
        if let Some((_, _, note)) = presets.iter().find(|(v, _, _)| Some(*v) == current) {
            muted(ui, &p, self.t(note));
        }
    }
}
