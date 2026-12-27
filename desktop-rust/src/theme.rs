use egui::style::{KineticScrollStyle, ScrollFadeStyle, ScrollStyle};
use egui::{Color32, Stroke, Visuals};

use crate::models::{AccentPreset, ThemeMode};

// Exact APK badge / semantic tokens from app/src/main/res/values/colors.xml & drawables
pub const APK_IMDB_GOLD: Color32 = Color32::from_rgb(0xF5, 0xC5, 0x18);
pub const APK_DUB_BLUE: Color32 = Color32::from_rgb(0x3B, 0x65, 0xF5);
pub const APK_SUB_PINK: Color32 = Color32::from_rgb(0xF5, 0x3B, 0x66);
pub const APK_TYPE_PURPLE: Color32 = Color32::from_rgb(0x37, 0x00, 0xB3);
pub const APK_ONGOING_RED: Color32 = Color32::from_rgb(0xFF, 0x38, 0x3C);
pub const APK_SUPPORT_PINK: Color32 = Color32::from_rgb(0xFF, 0x4F, 0x7B);
pub const APK_TEST_PASS: Color32 = Color32::from_rgb(0x48, 0xE4, 0x84);
pub const APK_TEST_WARN: Color32 = Color32::from_rgb(0xFF, 0x98, 0x00);

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub card: Color32,
    pub elevated: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub hairline: Color32,
    pub accent: Color32,
    pub is_light: bool,
    // Optical double-rim Liquid Glass tokens matching liquid_glass_*.xml & MainNavGlassBar.kt
    pub glass_fill: Color32,
    pub glass_clear_fill: Color32,
    pub glass_outer_rim: Color32,
    pub glass_inner_rim: Color32,
    pub glass_sheen_top: Color32,
    pub glass_sheen_bot: Color32,
    pub glass_active_pill: Color32,
    pub card_inner_rim: Color32,
    pub card_outer_rim: Color32,
}

impl Palette {
    pub fn build(mode: ThemeMode, accent: AccentPreset) -> Self {
        let [r, g, b] = accent.rgb();
        let accent_color = Color32::from_rgb(r, g, b);

        match mode {
            // Exact values/colors.xml primaryBlackBackground (#111111), boxItemBackground (#161616),
            // iconGrayBackground (#1A1A1A), primaryGrayBackground (#262626)
            ThemeMode::PureDark => Self {
                bg: Color32::from_rgb(0x11, 0x11, 0x11),
                surface: Color32::from_rgb(0x1A, 0x1A, 0x1A),
                card: Color32::from_rgb(0x16, 0x16, 0x16),
                elevated: Color32::from_rgb(0x26, 0x26, 0x26),
                text: Color32::from_rgb(0xF5, 0xF5, 0xF5),
                muted: Color32::from_rgb(0x9E, 0x9E, 0x9E),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 46), // #2EFFFFFF
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 34), // #22FFFFFF
                accent: accent_color,
                is_light: false,
                glass_fill: Color32::from_rgba_unmultiplied(12, 12, 14, 188),
                glass_clear_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 36), // #24FFFFFF
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 232), // #E6FFFFFF
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 92), // #5C000000
                glass_sheen_top: Color32::from_rgba_unmultiplied(255, 255, 255, 92), // #5CFFFFFF
                glass_sheen_bot: Color32::from_rgba_unmultiplied(255, 255, 255, 56), // #38FFFFFF
                glass_active_pill: Color32::from_rgba_unmultiplied(0, 0, 0, 96),
                card_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 77), // #4D000000
                card_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 46), // #2EFFFFFF
            },
            ThemeMode::Amoled => Self {
                bg: Color32::BLACK,
                surface: Color32::from_rgb(0x12, 0x12, 0x12),
                card: Color32::from_rgb(0x0E, 0x0E, 0x10),
                elevated: Color32::from_rgb(0x1A, 0x1A, 0x1C),
                text: Color32::from_rgb(0xF5, 0xF5, 0xF5),
                muted: Color32::from_rgb(0x9E, 0x9E, 0x9E),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                accent: accent_color,
                is_light: false,
                glass_fill: Color32::from_rgba_unmultiplied(6, 6, 8, 200),
                glass_clear_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 218),
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 128),
                glass_sheen_top: Color32::from_rgba_unmultiplied(255, 255, 255, 78),
                glass_sheen_bot: Color32::from_rgba_unmultiplied(255, 255, 255, 48),
                glass_active_pill: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                card_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                card_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 44),
            },
            // Exact Light Mode tokens from colors.xml
            ThemeMode::Light => Self {
                bg: Color32::from_rgb(0xF2, 0xF2, 0xF7),
                surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                elevated: Color32::from_rgb(0xE5, 0xE5, 0xEA),
                text: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                muted: Color32::from_rgb(0x63, 0x63, 0x66),
                border: Color32::from_rgba_unmultiplied(0, 0, 0, 26),
                hairline: Color32::from_rgba_unmultiplied(0, 0, 0, 18),
                accent: accent_color,
                is_light: true,
                glass_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 214),
                glass_clear_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 165),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 248),
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 28),
                glass_sheen_top: Color32::from_rgba_unmultiplied(255, 255, 255, 145),
                glass_sheen_bot: Color32::from_rgba_unmultiplied(255, 255, 255, 92),
                glass_active_pill: Color32::from_rgba_unmultiplied(0, 0, 0, 26),
                card_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 14),
                card_outer_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 24),
            },
            // Exact Dracula tokens from colors.xml
            ThemeMode::Dracula => Self {
                bg: Color32::from_rgb(0x28, 0x2A, 0x36),
                surface: Color32::from_rgb(0x41, 0x44, 0x50),
                card: Color32::from_rgb(0x37, 0x38, 0x44),
                elevated: Color32::from_rgb(0x44, 0x47, 0x5A),
                text: Color32::from_rgb(0xF8, 0xF8, 0xF2),
                muted: Color32::from_rgb(0x88, 0x97, 0xC8),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                accent: accent_color,
                is_light: false,
                glass_fill: Color32::from_rgba_unmultiplied(40, 42, 54, 206),
                glass_clear_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 212),
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                glass_sheen_top: Color32::from_rgba_unmultiplied(255, 255, 255, 76),
                glass_sheen_bot: Color32::from_rgba_unmultiplied(255, 255, 255, 44),
                glass_active_pill: Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                card_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 82),
                card_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            },
            // Exact Silent Blue tokens from colors.xml
            ThemeMode::SilentBlue => Self {
                bg: Color32::from_rgb(0x15, 0x1A, 0x30),
                surface: Color32::from_rgb(0x28, 0x2F, 0x49),
                card: Color32::from_rgb(0x1F, 0x25, 0x3E),
                elevated: Color32::from_rgb(0x3A, 0x44, 0x6A),
                text: Color32::from_rgb(0xE0, 0xE1, 0xF3),
                muted: Color32::from_rgb(0x7B, 0x83, 0xB0),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                accent: accent_color,
                is_light: false,
                glass_fill: Color32::from_rgba_unmultiplied(21, 26, 48, 206),
                glass_clear_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 212),
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                glass_sheen_top: Color32::from_rgba_unmultiplied(255, 255, 255, 76),
                glass_sheen_bot: Color32::from_rgba_unmultiplied(255, 255, 255, 44),
                glass_active_pill: Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                card_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 82),
                card_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 44),
            },
            // Exact Lavender Dreams tokens from colors.xml
            ThemeMode::Lavender => Self {
                bg: Color32::from_rgb(0xFD, 0xF0, 0xFB),
                surface: Color32::from_rgb(0xF7, 0xEE, 0xFC),
                card: Color32::from_rgb(0xF8, 0xF5, 0xFF),
                elevated: Color32::from_rgb(0xEB, 0xDE, 0xF9),
                text: Color32::from_rgb(0x2D, 0x1B, 0x47),
                muted: Color32::from_rgb(0x6D, 0x5A, 0x8F),
                border: Color32::from_rgba_unmultiplied(124, 58, 237, 42),
                hairline: Color32::from_rgba_unmultiplied(124, 58, 237, 24),
                accent: Color32::from_rgb(0x7C, 0x3A, 0xED),
                is_light: true,
                glass_fill: Color32::from_rgba_unmultiplied(250, 243, 255, 214),
                glass_clear_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 168),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 248),
                glass_inner_rim: Color32::from_rgba_unmultiplied(124, 58, 237, 36),
                glass_sheen_top: Color32::from_rgba_unmultiplied(255, 255, 255, 145),
                glass_sheen_bot: Color32::from_rgba_unmultiplied(255, 255, 255, 88),
                glass_active_pill: Color32::from_rgba_unmultiplied(124, 58, 237, 32),
                card_inner_rim: Color32::from_rgba_unmultiplied(124, 58, 237, 18),
                card_outer_rim: Color32::from_rgba_unmultiplied(124, 58, 237, 38),
            },
        }
    }

    pub fn apply_to_egui(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        visuals.panel_fill = self.bg;
        visuals.window_fill = self.surface;
        visuals.extreme_bg_color = self.card;
        visuals.faint_bg_color = self.card;
        visuals.override_text_color = Some(self.text);
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.selection.bg_fill = self.accent.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.noninteractive.bg_fill = self.card;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.inactive.bg_fill = self.elevated;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.hovered.bg_fill = self.elevated;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.active.bg_fill = self.accent;
        ctx.set_visuals(visuals);

        // Configure kinetic iOS/macOS-style inertia scrolling, edge fade gradients,
        // floating glass scrollbars, and snappy native UI animation timing across all views.
        ctx.all_styles_mut(|style| {
            style.animation_time = 0.22;
            let mut scroll = ScrollStyle::floating();
            scroll.bar_width = 7.0;
            scroll.floating_width = 3.0;
            scroll.handle_min_length = 28.0;
            scroll.bar_inner_margin = 4.0;
            scroll.dormant_background_opacity = 0.0;
            scroll.active_background_opacity = 0.14;
            scroll.interact_background_opacity = 0.28;
            scroll.dormant_handle_opacity = 0.14;
            scroll.active_handle_opacity = 0.56;
            scroll.interact_handle_opacity = 0.92;
            scroll.fade = ScrollFadeStyle {
                strength: 0.72,
                size: 28.0,
            };
            scroll.kinetic = KineticScrollStyle {
                decay_time: 0.55,
                stop_distance: 0.5,
                rubber_band: true,
            };
            style.spacing.scroll = scroll;
        });
    }
}
