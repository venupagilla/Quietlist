use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle,
};

use crate::core::{OpacityPreset, Priority};

pub const CARD_RADIUS: u8 = 24;
pub const ROW_RADIUS: u8 = 8;

/// Dynamic macOS Sonoma / Sequoia translucent frosted-glass palette.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub card_bg_top: Color32,
    pub card_bg_bottom: Color32,
    pub card_border: Color32,
    pub divider: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted_label: Color32,
    pub text_done: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub accent: Color32,
    pub accent_done: Color32,
    pub badge_yellow: Color32,
    pub badge_track: Color32,
    pub badge_glyph: Color32,
    pub checkbox_idle: Color32,
    pub dot_inactive: Color32,
    pub toast_bg: Color32,
    pub danger: Color32,
}

impl Palette {
    pub fn resolve(is_dark: bool, opacity: OpacityPreset) -> Self {
        let alpha = opacity.alpha(is_dark);
        let alpha_bot = alpha.saturating_add(16);
        if is_dark {
            Self {
                is_dark: true,
                card_bg_top: Color32::from_rgba_unmultiplied(50, 50, 54, alpha),
                card_bg_bottom: Color32::from_rgba_unmultiplied(30, 30, 34, alpha_bot),
                card_border: Color32::from_rgba_unmultiplied(255, 255, 255, 35),
                divider: Color32::from_rgba_unmultiplied(255, 255, 255, 25),
                text_primary: Color32::from_rgb(244, 244, 246),
                text_secondary: Color32::from_rgba_unmultiplied(205, 206, 212, 138),
                text_muted_label: Color32::from_rgba_unmultiplied(220, 222, 228, 178),
                text_done: Color32::from_rgba_unmultiplied(195, 196, 202, 110),
                surface_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                surface_active: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                accent: Color32::from_rgb(255, 214, 10),
                accent_done: Color32::from_rgb(92, 224, 115),
                badge_yellow: Color32::from_rgb(250, 232, 0),
                badge_track: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                badge_glyph: Color32::from_rgb(30, 30, 32),
                checkbox_idle: Color32::from_rgba_unmultiplied(245, 245, 248, 205),
                dot_inactive: Color32::from_rgba_unmultiplied(245, 245, 248, 86),
                toast_bg: Color32::from_rgba_unmultiplied(36, 36, 40, 244),
                danger: Color32::from_rgb(255, 108, 108),
            }
        } else {
            Self {
                is_dark: false,
                card_bg_top: Color32::from_rgba_unmultiplied(252, 252, 254, alpha),
                card_bg_bottom: Color32::from_rgba_unmultiplied(236, 238, 244, alpha_bot),
                card_border: Color32::from_rgba_unmultiplied(0, 0, 0, 26),
                divider: Color32::from_rgba_unmultiplied(0, 0, 0, 22),
                text_primary: Color32::from_rgb(24, 26, 34),
                text_secondary: Color32::from_rgba_unmultiplied(50, 54, 66, 136),
                text_muted_label: Color32::from_rgba_unmultiplied(40, 44, 56, 175),
                text_done: Color32::from_rgba_unmultiplied(70, 76, 90, 105),
                surface_hover: Color32::from_rgba_unmultiplied(0, 0, 0, 14),
                surface_active: Color32::from_rgba_unmultiplied(255, 255, 255, 220),
                accent: Color32::from_rgb(230, 175, 0),
                accent_done: Color32::from_rgb(48, 184, 88),
                badge_yellow: Color32::from_rgb(250, 214, 0),
                badge_track: Color32::from_rgba_unmultiplied(0, 0, 0, 26),
                badge_glyph: Color32::from_rgb(30, 30, 32),
                checkbox_idle: Color32::from_rgba_unmultiplied(40, 44, 54, 175),
                dot_inactive: Color32::from_rgba_unmultiplied(40, 44, 54, 82),
                toast_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 244),
                danger: Color32::from_rgb(225, 68, 68),
            }
        }
    }

    pub fn priority_color(priority: Priority) -> Option<Color32> {
        match priority {
            Priority::None => None,
            Priority::Low => Some(Color32::from_rgb(94, 168, 255)),
            Priority::Medium => Some(Color32::from_rgb(242, 174, 48)),
            Priority::High => Some(Color32::from_rgb(255, 98, 98)),
        }
    }

    pub fn apply(self, ctx: &egui::Context) {
        let mut visuals = if self.is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = Color32::TRANSPARENT;
        visuals.window_stroke = Stroke::NONE;
        visuals.override_text_color = Some(self.text_primary);
        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(
            self.accent.r(),
            self.accent.g(),
            self.accent.b(),
            85,
        );
        visuals.selection.stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.hovered.bg_fill = self.surface_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::NONE;
        visuals.widgets.active.bg_fill = self.surface_active;
        visuals.widgets.active.bg_stroke = Stroke::NONE;
        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(6.0, 3.0);
        style.spacing.window_margin = Margin::ZERO;
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(20.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        );
        ctx.set_style(style);
    }
}

/// Attempts to load native Windows 11 `Segoe UI Variable` (or `Segoe UI`) from `C:\Windows\Fonts`.
/// Falls back silently to `egui`'s bundled fonts on other platforms or missing files.
pub fn load_system_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    let Some(bytes) = candidates.iter().find_map(|p| std::fs::read(p).ok()) else {
        return;
    };

    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "segoe_ui_var".to_owned(),
        Arc::new(FontData::from_owned(bytes)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "segoe_ui_var".to_owned());

    ctx.set_fonts(fonts);
}
