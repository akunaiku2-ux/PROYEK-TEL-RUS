//! Transfer manager.

use eframe::egui::{self, Align, Color32, Layout, RichText, Ui};

use super::App;
use super::dialogs::{Confirm, Dialog};
use super::widgets::{Kind, badge, button, card, choice, empty, header, icon, icon_button, progress};
use crate::model::{Command, Query, Transfer, TransferSource, TransferState, func};
use crate::state::app_state::TransferFilter;
use crate::state::format;
use crate::theme::icons;
use crate::theme::palette::{semibold, space};

impl App {
    fn transfer_status(&self, state: TransferState) -> (char, &'static str, Color32) {
        let p = self.palette;
        match state {
            TransferState::Queued => (icons::CLOCK, "status_queued", p.text_muted),
            TransferState::Running => (icons::ARROW_UP_DOWN, "status_running", p.primary),
            TransferState::Paused => (icons::PAUSE, "status_paused", p.warning),
            TransferState::Completed => (icons::CIRCLE_CHECK, "status_completed", p.success),
            TransferState::Failed => (icons::CIRCLE_ALERT, "status_failed", p.error),
            TransferState::Cancelled => (icons::CIRCLE_X, "status_cancelled", p.text_muted),
            TransferState::Unknown => (icons::CIRCLE_HELP, "status_unknown", p.text_muted),
        }
    }

    pub(super) fn transfers(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let slot = std::mem::take(&mut self.store.transfers);
        let items = slot.data.as_deref().unwrap_or_default();
        let (any_active, any_paused) = (items.iter().any(|t| t.state.can_pause()), items.iter().any(|t| t.state.can_resume()));
        header(ui, &p, self.t("transfers_title"), |ui| {
            if self.command_button(ui, Kind::Plain, Some(icons::PLAY), "transfer_resume_all", func::RESUME_ALL, any_paused) {
                self.run(Command::ResumeAll);
            }
            if self.command_button(ui, Kind::Plain, Some(icons::PAUSE), "transfer_pause_all", func::PAUSE_ALL, any_active) {
                self.run(Command::PauseAll);
            }
        });
        if self.slot(ui, &slot, &Query::Transfers) {
            let speed: u64 = items.iter().filter(|t| t.state == TransferState::Running).map(|t| t.speed).sum();
            let total = (speed > 0).then(|| RichText::new(self.tf("transfer_total_speed", &[&format::speed(speed, self.lang)])).color(p.text_muted));
            let roomy = ui.available_width() >= 640.0;
            ui.horizontal_wrapped(|ui| {
                let mut filter = self.transfer_filter;
                choice(ui, &p, &mut filter, &TransferFilter::ALL.map(|(f, key)| (f, self.t(key))));
                self.transfer_filter = filter;
                if roomy && let Some(total) = total.clone() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(total));
                }
            });
            ui.horizontal(|ui| {
                if self.command_button(ui, Kind::Plain, None, "transfer_limit", func::LIMIT_SPEED, true) {
                    self.dialog = Some(Dialog::SpeedLimit(self.store.speed_limit));
                }
                if !roomy && let Some(total) = total {
                    ui.label(total);
                }
            });
            ui.add_space(space::S);
            let shown: Vec<&Transfer> = items.iter().filter(|t| self.transfer_filter.matches(t)).collect();
            if shown.is_empty() {
                if self.transfer_filter != TransferFilter::All && !items.is_empty() {
                    let title = self.t("transfers_filter_empty");
                    let body = self.t("transfers_filter_empty_body");
                    let show_all = self.t("transfers_show_all");
                    empty(ui, &p, icons::ARROW_UP_DOWN, title, body, |ui| {
                        if button(ui, &p, Kind::Quiet, None, show_all, true).clicked() {
                            self.transfer_filter = TransferFilter::All;
                        }
                    });
                } else {
                    empty(ui, &p, icons::ARROW_UP_DOWN, self.t("transfers_empty"), self.t("transfers_empty_body"), |_| {});
                }
            } else {
                egui::ScrollArea::vertical().id_salt("transfers").auto_shrink([false, false]).show(ui, |ui| {
                    for transfer in shown {
                        ui.push_id(&transfer.id, |ui| self.transfer_card(ui, transfer));
                    }
                });
            }
        }
        self.store.transfers = slot;
    }

    fn transfer_card(&mut self, ui: &mut Ui, t: &Transfer) {
        let p = self.palette;
        let (glyph, key, color) = self.transfer_status(t.state);
        let source = match t.source {
            TransferSource::Upload => icons::UPLOAD,
            TransferSource::Download => icons::DOWNLOAD,
            TransferSource::Link => icons::LINK,
            TransferSource::Torrent => icons::MAGNET,
        };
        card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                ui.label(icon(source, 17.0, p.text_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let id = || t.id.clone();
                    if t.state.can_cancel() && icon_button(ui, &p, icons::X, self.t("transfer_cancel"), self.engine.provides(func::CANCEL)).clicked() {
                        self.dialog = Some(Dialog::Confirm(Confirm {
                            title: self.tf("transfer_cancel_confirm", &[&t.name]),
                            body: "transfer_cancel_body",
                            action: "transfer_cancel",
                            danger: true,
                            command: Command::Cancel(id()),
                        }));
                    }
                    if t.state.can_pause() && icon_button(ui, &p, icons::PAUSE, self.t("transfer_pause"), self.engine.provides(func::PAUSE)).clicked() {
                        self.run(Command::Pause(id()));
                    }
                    if t.state.can_resume() && icon_button(ui, &p, icons::PLAY, self.t("transfer_resume"), self.engine.provides(func::RESUME)).clicked() {
                        self.run(Command::Resume(id()));
                    }
                    if t.state.can_retry() && icon_button(ui, &p, icons::REFRESH_CW, self.t("transfer_retry"), self.engine.provides(func::RETRY)).clicked() {
                        self.run(Command::Retry(id()));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(&t.name).font(semibold(14.0))).truncate()));
                });
            });
            if t.state != TransferState::Completed {
                progress(ui, &p, t.fraction(), color, &t.name);
            }
            ui.horizontal(|ui| {
                badge(ui, glyph, self.t(key), color);
                ui.add_space(space::S);
                ui.spacing_mut().item_spacing.x = space::M;
                let amount = match t.total {
                    Some(total) if t.state == TransferState::Completed => self.bytes(total),
                    Some(total) => self.tf("transfer_progress", &[&self.bytes(t.done), &self.bytes(total)]),
                    None => self.bytes(t.done),
                };
                let mut facts = vec![amount];
                if t.state == TransferState::Running {
                    facts.extend(t.fraction().map(|f| format::percent(f, self.lang)));
                    facts.push(format::speed(t.speed, self.lang));
                    facts.push(match t.eta_secs() {
                        Some(eta) => self.tf("transfer_eta", &[&format::duration(eta, self.lang)]),
                        None => self.t("state_calculating").to_string(),
                    });
                }
                for fact in facts {
                    ui.label(RichText::new(fact).size(13.0).color(p.text_muted));
                }
            });
            if let Some(error) = &t.error {
                ui.add(egui::Label::new(RichText::new(self.error_text(error)).size(13.0).color(p.error)).wrap());
            }
        });
    }
}
