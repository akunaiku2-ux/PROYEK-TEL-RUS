//! Building blocks shared by all screens.

use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, Response, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo};

use super::App;
use crate::model::{Query, UiError};
use crate::state::app_state::Slot;
use crate::state::format;
use crate::theme::icons;
use crate::theme::palette::{Palette, icon_font, radius, semibold, space};

/// Widest line length for forms and settings.
pub const FORM_WIDTH: f32 = 620.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Plain,
    Quiet,
    Danger,
}

pub fn icon(glyph: char, size: f32, color: Color32) -> RichText {
    RichText::new(glyph).font(icon_font(size)).color(color)
}

/// A labeled button. The accessible name is the label without the icon.
pub fn button(ui: &mut Ui, p: &Palette, kind: Kind, glyph: Option<char>, label: &str, enabled: bool) -> Response {
    let (fill, text) = match kind {
        Kind::Primary => (p.primary, p.on_primary),
        Kind::Danger => (p.error, p.on_error),
        Kind::Plain => (p.raised, p.text),
        Kind::Quiet => (Color32::TRANSPARENT, p.primary),
    };
    let caption = RichText::new(label).color(text);
    let mut widget = match glyph {
        Some(glyph) => egui::Button::new((icon(glyph, 15.0, text), caption)),
        None => egui::Button::new(caption),
    }
    .fill(fill)
    .min_size(egui::vec2(0.0, 32.0));
    if kind != Kind::Plain {
        widget = widget.stroke(Stroke::NONE);
    }
    let response = ui.add_enabled(enabled, widget);
    let name = label.to_string();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &name));
    focus_ring(ui, p, &response);
    response
}

/// An icon-only button. The label is the tooltip and the accessible name.
pub fn icon_button(ui: &mut Ui, p: &Palette, glyph: char, label: &str, enabled: bool) -> Response {
    let widget = egui::Button::new(icon(glyph, 16.0, p.text)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).min_size(egui::vec2(32.0, 32.0));
    let response = ui.add_enabled(enabled, widget);
    let name = label.to_string();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &name));
    focus_ring(ui, p, &response);
    response.on_hover_text(label).on_disabled_hover_text(label)
}

pub fn focus_ring(ui: &Ui, p: &Palette, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect.expand(2.0), CornerRadius::same(radius::CONTROL + 2), Stroke::new(2.0, p.primary), StrokeKind::Outside);
    }
}

pub fn title(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(semibold(22.0)).color(p.text)).truncate());
}

pub fn heading(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).font(semibold(15.0)).color(p.text));
}

pub fn muted(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(p.text_muted)).wrap());
}

/// Screen title on the left, actions on the right.
pub fn header(ui: &mut Ui, p: &Palette, text: &str, actions: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        title(ui, p, text);
        ui.with_layout(Layout::right_to_left(Align::Center), actions);
    });
    ui.add_space(space::M);
}

pub fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = Frame::new().fill(p.surface).stroke(Stroke::new(1.0, p.outline)).corner_radius(CornerRadius::same(radius::PANEL)).inner_margin(Margin::same(14));
    frame
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Status with an icon and words, so color is never the only signal.
pub fn badge(ui: &mut Ui, glyph: char, text: &str, color: Color32) {
    ui.spacing_mut().item_spacing.x = 5.0;
    ui.label(icon(glyph, 14.0, color));
    ui.label(RichText::new(text).size(13.0).color(color));
}

/// A tinted strip across the content.
pub fn banner(ui: &mut Ui, p: &Palette, glyph: char, color: Color32, text: &str, action: impl FnOnce(&mut Ui)) {
    let frame = Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.outline)).corner_radius(CornerRadius::same(radius::CONTROL)).inner_margin(Margin::symmetric(12, 8));
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(icon(glyph, 16.0, color));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                action(ui);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(text).wrap()));
            });
        });
    });
    ui.add_space(space::S);
}

/// Centered message with an optional action below.
pub fn empty(ui: &mut Ui, p: &Palette, glyph: char, heading_text: &str, body: &str, action: impl FnOnce(&mut Ui)) {
    ui.add_space((ui.available_height() * 0.22).clamp(space::L, 140.0));
    ui.vertical_centered(|ui| {
        ui.label(icon(glyph, 34.0, p.text_muted));
        ui.add_space(space::S);
        ui.label(RichText::new(heading_text).font(semibold(17.0)).color(p.text));
        ui.scope(|ui| {
            ui.set_max_width(ui.available_width().min(440.0));
            muted(ui, p, body);
        });
        ui.add_space(space::M);
        action(ui);
    });
}

pub fn progress(ui: &mut Ui, p: &Palette, fraction: Option<f32>, color: Color32, label: &str) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, p.hover);
    if let Some(fraction) = fraction {
        let mut filled = rect;
        filled.set_width(rect.width() * fraction.clamp(0.0, 1.0));
        painter.rect_filled(filled, 3.0, color);
    }
    let name = label.to_string();
    response.widget_info(|| WidgetInfo { value: fraction.map(f64::from), ..WidgetInfo::labeled(Role::ProgressIndicator, true, &name) });
}

#[derive(Default)]
pub struct Field<'a> {
    pub label: &'a str,
    pub hint: &'a str,
    pub help: &'a str,
    pub error: Option<&'a str>,
    pub secret: bool,
    pub rows: usize,
}

/// Text field with a visible label. An error shows only after something was typed.
pub fn field(ui: &mut Ui, p: &Palette, value: &mut String, f: Field<'_>) -> Response {
    let label = ui.label(RichText::new(f.label).size(13.0).color(p.text));
    let show_error = f.error.filter(|_| !value.is_empty());
    let width = ui.available_width().min(FORM_WIDTH);
    let mut edit = if f.rows > 1 { TextEdit::multiline(value).desired_rows(f.rows) } else { TextEdit::singleline(value) };
    edit = edit.password(f.secret).hint_text(RichText::new(f.hint).color(p.text_muted)).desired_width(width).margin(Margin::symmetric(10, 7));
    let response = ui.add(edit).labelled_by(label.id);
    if show_error.is_some() {
        ui.painter().rect_stroke(response.rect, CornerRadius::same(radius::CONTROL), Stroke::new(1.5, p.error), StrokeKind::Inside);
    }
    if let Some(error) = show_error {
        ui.horizontal(|ui| badge(ui, icons::CIRCLE_ALERT, error, p.error));
    } else if !f.help.is_empty() {
        muted(ui, p, f.help);
    }
    ui.add_space(space::XS);
    response
}

/// A label on the left and a value on the right.
pub fn row(ui: &mut Ui, p: &Palette, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.label(RichText::new(label).color(p.text));
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}

pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (option, label) in options {
            let selected = *value == *option;
            let text = RichText::new(*label).color(if selected { p.on_primary_soft } else { p.text });
            let fill = if selected { p.primary_soft } else { Color32::TRANSPARENT };
            let response = ui.add(egui::Button::new(text).fill(fill).min_size(egui::vec2(0.0, 30.0)));
            let name = (*label).to_string();
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, &name));
            focus_ring(ui, p, &response);
            if response.clicked() && !selected {
                *value = *option;
                changed = true;
            }
        }
    });
    changed
}

pub fn scroll<R>(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, add).inner
}

impl App {
    /// Error message, including the wait time when Telegram gave one.
    pub fn error_text(&self, error: &UiError) -> String {
        match error.retry_after {
            Some(seconds) => self.tf("state_cooldown", &[&format::duration(seconds, self.lang)]),
            None => self.t(error.text_key()).to_string(),
        }
    }

    /// Button for an engine command. It is disabled with a reason when the engine lacks it.
    pub fn command_button(&self, ui: &mut Ui, kind: Kind, glyph: Option<char>, key: &'static str, function: &str, ready: bool) -> bool {
        let provided = self.engine.provides(function);
        let busy = self.store.is_busy(function);
        let response = button(ui, &self.palette, kind, glyph, self.t(key), provided && ready && !busy);
        if busy {
            ui.add(egui::Spinner::new().size(16.0)).widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, self.t("state_loading")));
        }
        let clicked = response.clicked();
        if !provided {
            response.on_disabled_hover_text(self.t("engine_missing_short"));
        }
        clicked
    }

    /// Says once per form why its main button is off.
    pub fn missing_note(&self, ui: &mut Ui, function: &str) {
        if !self.engine.provides(function) {
            let p = self.palette;
            ui.horizontal_wrapped(|ui| badge(ui, icons::INFO, self.t("engine_missing_short"), p.text_muted));
        }
    }

    /// Draws loading and error states. Returns true when there is data to show.
    pub fn slot<T>(&mut self, ui: &mut Ui, slot: &Slot<T>, query: &Query) -> bool {
        let p = self.palette;
        match (&slot.data, &slot.error) {
            (Some(_), Some(error)) => {
                let text = self.error_text(error);
                banner(ui, &p, icons::TRIANGLE_ALERT, p.warning, &text, |ui| {
                    if button(ui, &p, Kind::Quiet, None, self.t("action_retry"), !slot.loading).clicked() {
                        self.load(query.clone());
                    }
                });
                true
            }
            (Some(_), None) => true,
            (None, Some(error)) => {
                self.failed(ui, error, Some(query));
                false
            }
            (None, None) => {
                ui.add_space(space::XL);
                ui.vertical_centered(|ui| {
                    ui.add(egui::Spinner::new().size(24.0)).widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, self.t("state_loading")));
                    muted(ui, &p, self.t("state_loading"));
                });
                false
            }
        }
    }

    pub fn failed(&mut self, ui: &mut Ui, error: &UiError, query: Option<&Query>) {
        let p = self.palette;
        if let Some(function) = error.function {
            let detail = self.tf("engine_missing_detail", &[function]);
            empty(ui, &p, icons::INFO, self.t("engine_missing_title"), self.t("engine_missing_body"), |ui| {
                ui.label(RichText::new(detail).size(12.5).color(p.text_muted));
            });
            return;
        }
        let code = self.tf("error_code_label", &[&format!("{:?}", error.code)]);
        let text = self.error_text(error);
        empty(ui, &p, icons::CIRCLE_ALERT, &text, &code, |ui| {
            if let Some(query) = query.filter(|_| error.retryable())
                && button(ui, &p, Kind::Plain, Some(icons::REFRESH_CW), self.t("action_retry"), true).clicked()
            {
                self.load(query.clone());
            }
        });
    }

    pub fn bytes(&self, value: u64) -> String {
        format::bytes(value, self.lang)
    }

    pub fn when(&self, unix: i64) -> String {
        format::date_time(crate::platform::system::local_time(unix), self.lang)
    }

    pub fn clock(&self, unix: i64) -> String {
        format::clock(crate::platform::system::local_time(unix), self.lang)
    }
}
