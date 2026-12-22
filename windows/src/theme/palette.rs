//! Color roles, fonts and widget styling.

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Theme};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
    Black,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Petrol,
    Rust,
    Moss,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
    Black,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub outline: Color32,
    pub outline_strong: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_soft: Color32,
    pub on_primary_soft: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub on_error: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Palette {
    pub fn new(mode: Mode, accent: Accent) -> Self {
        let dark = mode != Mode::Light;
        let (primary, on_primary, soft, on_soft) = match (accent, dark) {
            (Accent::Petrol, false) => (0x0E5A63, 0xFFFFFF, 0xD3E8EA, 0x0A4149),
            (Accent::Petrol, true) => (0x7CC9D2, 0x05262B, 0x17434A, 0xC4EBEF),
            (Accent::Rust, false) => (0x9A4420, 0xFFFFFF, 0xF3DFD5, 0x6E2F14),
            (Accent::Rust, true) => (0xF0A583, 0x3A1505, 0x5A2C17, 0xFBDDCE),
            (Accent::Moss, false) => (0x47632A, 0xFFFFFF, 0xE0E9D3, 0x33491D),
            (Accent::Moss, true) => (0xB1CC8F, 0x1C2A0C, 0x36491F, 0xDCEAC7),
        };
        let base = match mode {
            Mode::Light => Self {
                background: rgb(0xFBFCFC),
                sidebar: rgb(0xF0F3F4),
                surface: rgb(0xFFFFFF),
                raised: rgb(0xF4F6F7),
                hover: rgb(0xE7ECED),
                outline: rgb(0xD5DCDE),
                outline_strong: rgb(0x6F7D81),
                text: rgb(0x172124),
                text_muted: rgb(0x526165),
                success: rgb(0x276B3C),
                warning: rgb(0x855200),
                error: rgb(0xB3261E),
                on_error: rgb(0xFFFFFF),
                ..Self::blank()
            },
            Mode::Dark => Self {
                background: rgb(0x14191B),
                sidebar: rgb(0x0F1315),
                surface: rgb(0x1B2224),
                raised: rgb(0x222A2D),
                hover: rgb(0x2B3538),
                outline: rgb(0x323D40),
                outline_strong: rgb(0x82949A),
                text: rgb(0xE6ECED),
                text_muted: rgb(0xA3B1B5),
                success: rgb(0x86D29B),
                warning: rgb(0xF0BE6C),
                error: rgb(0xFFB4AB),
                on_error: rgb(0x5C0A06),
                ..Self::blank()
            },
            Mode::Black => Self {
                background: rgb(0x000000),
                sidebar: rgb(0x000000),
                surface: rgb(0x0D1011),
                raised: rgb(0x161B1D),
                hover: rgb(0x20272A),
                outline: rgb(0x2A3336),
                outline_strong: rgb(0x7C8E94),
                text: rgb(0xECF1F2),
                text_muted: rgb(0xA3B1B5),
                success: rgb(0x86D29B),
                warning: rgb(0xF0BE6C),
                error: rgb(0xFFB4AB),
                on_error: rgb(0x5C0A06),
                ..Self::blank()
            },
        };
        Self { primary: rgb(primary), on_primary: rgb(on_primary), primary_soft: rgb(soft), on_primary_soft: rgb(on_soft), ..base }
    }

    const fn blank() -> Self {
        let c = Color32::BLACK;
        Self {
            background: c,
            sidebar: c,
            surface: c,
            raised: c,
            hover: c,
            outline: c,
            outline_strong: c,
            text: c,
            text_muted: c,
            primary: c,
            on_primary: c,
            primary_soft: c,
            on_primary_soft: c,
            success: c,
            warning: c,
            error: c,
            on_error: c,
        }
    }
}

/// Spacing steps used by every screen.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const M: f32 = 12.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
}

/// Corner radii: controls are tighter than the surfaces that contain them.
pub mod radius {
    pub const CONTROL: u8 = 6;
    pub const PANEL: u8 = 10;
    pub const DIALOG: u8 = 14;
}

pub const ICONS: &str = "icons";
pub const SEMIBOLD: &str = "semibold";

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    let mut add = |name: &str, data: &'static [u8]| {
        fonts.font_data.insert(name.to_string(), Arc::new(FontData::from_static(data)));
    };
    // Both text fonts carry tabular figures as their default digits.
    add("regular", include_bytes!("../../assets/fonts/TelRusSansTabular-Regular.ttf"));
    add(SEMIBOLD, include_bytes!("../../assets/fonts/TelRusSansTabular-SemiBold.ttf"));
    add(ICONS, include_bytes!("../../assets/fonts/lucide-subset.ttf"));
    let regular = vec!["regular".to_string(), ICONS.to_string()];
    fonts.families.insert(FontFamily::Proportional, regular.clone());
    fonts.families.insert(FontFamily::Monospace, regular);
    fonts.families.insert(FontFamily::Name(SEMIBOLD.into()), vec![SEMIBOLD.to_string(), "regular".into(), ICONS.into()]);
    fonts.families.insert(FontFamily::Name(ICONS.into()), vec![ICONS.to_string(), "regular".into()]);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, palette: &Palette, mode: Mode, reduce_motion: bool) {
    let theme = if mode == Mode::Light { Theme::Light } else { Theme::Dark };
    ctx.set_theme(theme);
    let p = *palette;
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, semibold(22.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Monospace, FontId::proportional(13.0)),
            (TextStyle::Small, FontId::proportional(12.5)),
        ]
        .into();
        style.animation_time = if reduce_motion { 0.0 } else { 0.14 };
        style.spacing.item_spacing = egui::vec2(space::S, space::S);
        style.spacing.button_padding = egui::vec2(space::M, 6.0);
        style.spacing.interact_size = egui::vec2(32.0, 32.0);
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.window_margin = Margin::same(20);

        let v = &mut style.visuals;
        v.dark_mode = mode != Mode::Light;
        v.override_text_color = None;
        v.panel_fill = p.background;
        v.window_fill = p.surface;
        v.window_stroke = Stroke::new(1.0, p.outline);
        v.window_corner_radius = CornerRadius::same(radius::DIALOG);
        v.menu_corner_radius = CornerRadius::same(radius::PANEL);
        v.window_shadow = Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(50) };
        v.popup_shadow = Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(40) };
        v.extreme_bg_color = p.surface;
        v.faint_bg_color = p.raised;
        v.hyperlink_color = p.primary;
        v.warn_fg_color = p.warning;
        v.error_fg_color = p.error;
        v.selection.bg_fill = p.primary_soft;
        v.slider_trailing_fill = true;
        v.selection.stroke = Stroke::new(1.5, p.on_primary_soft);
        let radius = CornerRadius::same(radius::CONTROL);
        let set = |w: &mut egui::style::WidgetVisuals, fill: Color32, border: Stroke, text: Color32| {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = border;
            w.fg_stroke = Stroke::new(1.0, text);
            w.corner_radius = radius;
            w.expansion = 0.0;
        };
        set(&mut v.widgets.noninteractive, p.surface, Stroke::new(1.0, p.outline), p.text);
        set(&mut v.widgets.inactive, p.raised, Stroke::new(1.0, p.outline_strong), p.text);
        set(&mut v.widgets.hovered, p.hover, Stroke::new(1.0, p.outline_strong), p.text);
        set(&mut v.widgets.active, p.hover, Stroke::new(2.0, p.primary), p.text);
        set(&mut v.widgets.open, p.hover, Stroke::new(1.0, p.outline_strong), p.text);
    });
}

/// WCAG 2 contrast ratio.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    fn luminance(c: Color32) -> f32 {
        let channel = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_meets_wcag_aa_in_every_theme() {
        for mode in [Mode::Light, Mode::Dark, Mode::Black] {
            for accent in [Accent::Petrol, Accent::Rust, Accent::Moss] {
                let p = Palette::new(mode, accent);
                let backgrounds = [p.background, p.sidebar, p.surface, p.raised, p.hover];
                for (name, color) in [("text", p.text), ("muted", p.text_muted), ("primary", p.primary), ("success", p.success), ("warning", p.warning), ("error", p.error)] {
                    for bg in backgrounds {
                        let ratio = contrast(color, bg);
                        assert!(ratio >= 4.5, "{mode:?} {accent:?} {name} on {bg:?}: {ratio:.2}");
                    }
                }
                for (name, fg, bg) in [
                    ("primary button", p.on_primary, p.primary),
                    ("selected", p.on_primary_soft, p.primary_soft),
                    ("selected muted", p.text, p.primary_soft),
                    ("danger button", p.on_error, p.error),
                ] {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 4.5, "{mode:?} {accent:?} {name}: {ratio:.2}");
                }
                assert!(contrast(p.outline_strong, p.surface) >= 3.0, "{mode:?} control outline");
            }
        }
    }

    #[test]
    fn black_theme_is_true_black_with_distinct_surfaces() {
        let p = Palette::new(Mode::Black, Accent::Petrol);
        assert_eq!(p.background, Color32::BLACK);
        assert_ne!(p.surface, p.background);
        assert_ne!(p.raised, p.surface);
    }
}
