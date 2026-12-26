//! Welcome, API setup and sign-in.

use eframe::egui::{self, Color32, RichText, Ui};
use qrcodegen::{QrCode, QrCodeEcc};

use super::widgets::{Field, Kind, badge, button, field, header, icon, muted, scroll};
use super::{App, Screen};
use crate::model::{Command, Secret, func};
use crate::state::app_state::{AuthStep, Tone, remaining};
use crate::state::{format, validate};
use crate::theme::icons;
use crate::theme::palette::{semibold, space};

const API_SITE: &str = "https://my.telegram.org";
const QR_POLL_SECS: i64 = 2;

/// Values typed on full screens. Secrets are wiped when replaced.
#[derive(Default)]
pub struct Forms {
    api_id: String,
    api_hash: Secret,
    phone: Secret,
    code: Secret,
    password: Secret,
    polled_at: i64,
    pub quota_mib: Option<u64>,
    /// Settings changed while the pointer was still down.
    pub unsaved: bool,
}

impl App {
    fn seen(&mut self) {
        if !self.config.onboarding_seen {
            self.config.onboarding_seen = true;
            self.save_config();
        }
    }

    pub(super) fn welcome(&mut self, ui: &mut Ui) {
        let p = self.palette;
        scroll(ui, "welcome", |ui| {
            ui.set_max_width(ui.available_width().min(520.0));
            ui.add_space(space::XL);
            ui.add(egui::Label::new(RichText::new(self.t("onboarding_title")).font(semibold(28.0)).color(p.text)).wrap());
            ui.add_space(space::S);
            muted(ui, &p, self.t("onboarding_body"));
            ui.add_space(space::L);
            for (glyph, key) in [(icons::KEY_ROUND, "onboarding_point_own"), (icons::HARD_DRIVE, "onboarding_point_local"), (icons::CLOCK, "onboarding_point_limits")] {
                ui.horizontal(|ui| {
                    ui.label(icon(glyph, 17.0, p.primary));
                    ui.add(egui::Label::new(self.t(key)).wrap());
                });
                ui.add_space(space::XS);
            }
            ui.add_space(space::L);
            ui.horizontal(|ui| {
                if button(ui, &p, Kind::Primary, None, self.t("onboarding_start"), true).clicked() {
                    self.seen();
                    self.go(Screen::Setup);
                }
                if button(ui, &p, Kind::Quiet, None, self.t("onboarding_later"), true).clicked() {
                    self.seen();
                    self.go(Screen::Files);
                }
            });
            ui.add_space(space::L);
            self.language_choice(ui);
        });
    }

    pub(super) fn setup(&mut self, ui: &mut Ui) {
        let p = self.palette;
        header(ui, &p, self.t("setup_title"), |_| {});
        scroll(ui, "setup", |ui| {
            ui.set_max_width(ui.available_width().min(520.0));
            ui.horizontal_wrapped(|ui| badge(ui, icons::TRIANGLE_ALERT, self.t("auth_mock_only"), p.warning));
            ui.add_space(space::S);
            muted(ui, &p, self.t("setup_body"));
            if button(ui, &p, Kind::Quiet, Some(icons::EXTERNAL_LINK), self.t("setup_open_site"), true).clicked() {
                self.open_api_site(webbrowser::open);
            }
            ui.add_space(space::S);
            let id = validate::api_id(&self.forms.api_id);
            let hash = validate::api_hash(&self.forms.api_hash.0);
            let (id_error, hash_error) = (id.err().map(|k| self.t(k)), hash.err().map(|k| self.t(k)));
            let labels = [self.t("setup_api_id"), self.t("setup_api_hash"), self.t("setup_security")];
            field(ui, &p, &mut self.forms.api_id, Field { label: labels[0], error: id_error, ..Field::default() });
            field(ui, &p, &mut self.forms.api_hash.0, Field { label: labels[1], help: labels[2], error: hash_error, secret: true, ..Field::default() });
            if id.is_ok() && hash.is_ok() {
                ui.horizontal(|ui| badge(ui, icons::CHECK, self.t("setup_format_ok"), p.success));
            }
            self.missing_note(ui, func::SET_API);
            ui.horizontal(|ui| {
                if self.command_button(ui, Kind::Primary, None, "action_save", func::SET_API, id.is_ok() && hash.is_ok())
                    && let Ok(id) = id
                {
                    let hash = Secret(self.forms.api_hash.0.trim().to_string());
                    self.forms.api_hash = Secret::default();
                    self.run(Command::SetApi { id, hash });
                }
                if button(ui, &p, if self.store.api_saved { Kind::Primary } else { Kind::Quiet }, None, self.t("auth_title"), true).clicked() {
                    self.go(Screen::SignIn);
                }
            });
        });
    }

    pub(super) fn open_api_site(&mut self, open: impl FnOnce(&str) -> Result<(), std::io::Error>) {
        if open(API_SITE).is_err() {
            self.store.toast(Tone::Error, "setup_browser_unavailable", None, self.now);
        }
    }

    pub(super) fn sign_in(&mut self, ui: &mut Ui) {
        let p = self.palette;
        header(ui, &p, self.t("auth_title"), |_| {});
        scroll(ui, "sign-in", |ui| {
            ui.set_max_width(ui.available_width().min(520.0));
            ui.horizontal_wrapped(|ui| badge(ui, icons::TRIANGLE_ALERT, self.t("auth_mock_only"), p.warning));
            ui.add_space(space::S);
            match self.store.auth.step.clone() {
                AuthStep::Phone => self.phone_step(ui),
                AuthStep::Code { phone_masked, .. } => self.code_step(ui, &phone_masked),
                AuthStep::Password => self.password_step(ui),
                AuthStep::Qr { url, .. } => self.qr_step(ui, &url),
                AuthStep::Done => {
                    ui.horizontal(|ui| badge(ui, icons::CIRCLE_CHECK, self.t("auth_done"), p.success));
                    muted(ui, &p, self.t("auth_choose_channel"));
                    if button(ui, &p, Kind::Primary, None, self.t("auth_open_channels"), true).clicked() {
                        self.go(Screen::Channels);
                    }
                    return;
                }
            }
            if let Some(error) = &self.store.auth.error {
                let text = match self.store.auth.retry_at.map(|t| remaining(t, self.now)) {
                    Some(0) | None => self.t(error.text_key()).to_string(),
                    Some(wait) => self.tf("state_cooldown", &[&format::duration(wait, self.lang)]),
                };
                ui.add_space(space::S);
                ui.horizontal_wrapped(|ui| badge(ui, icons::CIRCLE_ALERT, &text, p.error));
            }
        });
    }

    /// Whether Telegram still wants us to wait.
    fn must_wait(&self) -> bool {
        self.store.auth.retry_at.is_some_and(|t| t > self.now)
    }

    fn cancel_sign_in(&mut self, ui: &mut Ui) {
        if !self.engine.provides(func::CANCEL_AUTH) {
            return;
        }
        let p = self.palette;
        if button(ui, &p, Kind::Quiet, None, self.t("auth_cancel"), true).clicked() {
            self.forms.code = Secret::default();
            self.forms.password = Secret::default();
            self.run(Command::CancelAuth);
        }
    }

    fn phone_step(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let phone = validate::phone(&self.forms.phone.0);
        let error = phone.as_ref().err().map(|k| self.t(k));
        let (label, help) = (self.t("auth_phone"), self.t("auth_phone_help"));
        field(ui, &p, &mut self.forms.phone.0, Field { label, help, hint: "+62", error, ..Field::default() });
        self.missing_note(ui, func::START_PHONE);
        ui.horizontal(|ui| {
            let ready = phone.is_ok() && !self.must_wait();
            if self.command_button(ui, Kind::Primary, None, "auth_send_code", func::START_PHONE, ready)
                && let Ok(phone) = phone
            {
                self.run(Command::StartPhone(Secret(phone)));
            }
            if self.engine.provides(func::START_QR) {
                if self.command_button(ui, Kind::Plain, Some(icons::QR_CODE), "auth_use_qr", func::START_QR, !self.must_wait()) {
                    self.run(Command::StartQr);
                }
            } else {
                self.missing_note(ui, func::START_QR);
            }
        });
        ui.add_space(space::S);
        if !self.store.api_saved && button(ui, &p, Kind::Quiet, None, self.t("onboarding_start"), true).clicked() {
            self.go(Screen::Setup);
        }
    }

    fn code_step(&mut self, ui: &mut Ui, phone_masked: &str) {
        let p = self.palette;
        muted(ui, &p, &self.tf("auth_code_sent", &[phone_masked]));
        let valid = validate::login_code(&self.forms.code.0);
        let (label, error) = (self.t("auth_code"), valid.err().map(|k| self.t(k)));
        field(ui, &p, &mut self.forms.code.0, Field { label, error, ..Field::default() });
        ui.horizontal(|ui| {
            if self.command_button(ui, Kind::Primary, None, "auth_check_code", func::SUBMIT_CODE, valid.is_ok() && !self.must_wait()) {
                let code = Secret(self.forms.code.0.trim().to_string());
                self.forms.code = Secret::default();
                self.run(Command::SubmitCode(code));
            }
            if self.engine.provides(func::RESEND_CODE) {
                let wait = self.store.auth.resend_in(self.now);
                if self.command_button(ui, Kind::Plain, None, "auth_resend", func::RESEND_CODE, wait == 0 && !self.must_wait()) {
                    self.run(Command::ResendCode);
                }
            }
            self.cancel_sign_in(ui);
        });
        let wait = self.store.auth.resend_in(self.now);
        if self.engine.provides(func::RESEND_CODE) && wait > 0 {
            muted(ui, &p, &self.tf("auth_resend_in", &[&format::duration(wait, self.lang)]));
        } else if !self.engine.provides(func::RESEND_CODE) {
            self.missing_note(ui, func::RESEND_CODE);
        }
    }

    fn password_step(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let (label, help) = (self.t("auth_password"), self.t("auth_password_help"));
        field(ui, &p, &mut self.forms.password.0, Field { label, help, secret: true, ..Field::default() });
        ui.horizontal(|ui| {
            let ready = !self.forms.password.is_empty() && !self.must_wait();
            if self.command_button(ui, Kind::Primary, None, "auth_submit_password", func::SUBMIT_PASSWORD, ready) {
                let password = std::mem::take(&mut self.forms.password);
                self.run(Command::SubmitPassword(password));
            }
            self.cancel_sign_in(ui);
        });
    }

    fn qr_step(&mut self, ui: &mut Ui, url: &str) {
        let p = self.palette;
        muted(ui, &p, self.t("auth_qr_help"));
        ui.add_space(space::S);
        if self.store.auth.qr_expired(self.now) {
            ui.horizontal(|ui| badge(ui, icons::CLOCK, self.t("auth_qr_expired"), p.warning));
            if self.command_button(ui, Kind::Primary, None, "auth_qr_new", func::START_QR, !self.must_wait()) {
                self.run(Command::StartQr);
            }
        } else {
            draw_qr(ui, url, self.t("auth_use_qr"));
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0));
                muted(ui, &p, self.t("auth_qr_waiting"));
            });
        }
        self.cancel_sign_in(ui);
    }

    /// Asks the engine about an open QR code while it is on screen.
    pub(super) fn onboarding_tick(&mut self) {
        let AuthStep::Qr { handle, .. } = &self.store.auth.step else { return };
        let due = self.now - self.forms.polled_at >= QR_POLL_SECS;
        if self.screen == Screen::SignIn && due && !self.store.auth.qr_expired(self.now) && !self.store.is_busy(func::POLL_QR) {
            let command = Command::PollQr(handle.clone());
            self.forms.polled_at = self.now;
            self.run(command);
        }
    }
}

/// Always dark on white with the four-module margin that scanners expect.
fn draw_qr(ui: &mut Ui, url: &str, label: &str) {
    let Ok(code) = QrCode::encode_text(url, QrCodeEcc::Medium) else { return };
    let modules = code.size() + 8;
    let side = (240.0 / modules as f32).floor().max(3.0);
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(side * modules as f32), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, label));
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, Color32::WHITE);
    for y in 0..code.size() {
        for x in 0..code.size() {
            if code.get_module(x, y) {
                let at = rect.min + egui::vec2((x + 4) as f32 * side, (y + 4) as f32 * side);
                painter.rect_filled(egui::Rect::from_min_size(at, egui::Vec2::splat(side)), 0.0, Color32::BLACK);
            }
        }
    }
}
