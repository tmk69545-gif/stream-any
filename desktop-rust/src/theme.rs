use egui::{Color32, Stroke, Visuals};

use crate::models::{AccentPreset, ThemeMode};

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
    pub glass_fill: Color32,
    pub glass_outer_rim: Color32,
    pub glass_inner_rim: Color32,
    pub glass_active_pill: Color32,
}

impl Palette {
    pub fn build(mode: ThemeMode, accent: AccentPreset) -> Self {
        let [r, g, b] = accent.rgb();
        let accent_color = Color32::from_rgb(r, g, b);

        match mode {
            ThemeMode::PureDark => Self {
                bg: Color32::from_rgb(0x11, 0x11, 0x11),
                surface: Color32::from_rgb(0x18, 0x18, 0x18),
                card: Color32::from_rgb(0x1C, 0x1C, 0x1C),
                elevated: Color32::from_rgb(0x26, 0x26, 0x26),
                text: Color32::from_rgb(0xF5, 0xF5, 0xF5),
                muted: Color32::from_rgb(0x9E, 0x9E, 0x9E),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 36),
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                accent: accent_color,
                is_light: false,
                glass_fill: Color32::from_rgba_unmultiplied(24, 24, 24, 208),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 195),
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                glass_active_pill: Color32::from_rgba_unmultiplied(255, 255, 255, 38),
            },
            ThemeMode::Amoled => Self {
                bg: Color32::BLACK,
                surface: Color32::from_rgb(0x0B, 0x0B, 0x0B),
                card: Color32::from_rgb(0x11, 0x11, 0x11),
                elevated: Color32::from_rgb(0x19, 0x19, 0x19),
                text: Color32::from_rgb(0xF5, 0xF5, 0xF5),
                muted: Color32::from_rgb(0x9A, 0x9A, 0x9A),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                accent: accent_color,
                is_light: false,
                glass_fill: Color32::from_rgba_unmultiplied(10, 10, 10, 218),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 175),
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
                glass_active_pill: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
            },
            ThemeMode::Light => Self {
                bg: Color32::from_rgb(0xF2, 0xF2, 0xF7),
                surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                elevated: Color32::from_rgb(0xE5, 0xE5, 0xEA),
                text: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                muted: Color32::from_rgb(0x63, 0x63, 0x66),
                border: Color32::from_rgba_unmultiplied(0, 0, 0, 24),
                hairline: Color32::from_rgba_unmultiplied(0, 0, 0, 16),
                accent: accent_color,
                is_light: true,
                glass_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 215),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 245),
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 32),
                glass_active_pill: Color32::from_rgba_unmultiplied(0, 0, 0, 26),
            },
            ThemeMode::Dracula => Self {
                bg: Color32::from_rgb(0x28, 0x2A, 0x36),
                surface: Color32::from_rgb(0x32, 0x34, 0x42),
                card: Color32::from_rgb(0x37, 0x38, 0x44),
                elevated: Color32::from_rgb(0x44, 0x47, 0x5A),
                text: Color32::from_rgb(0xF8, 0xF8, 0xF2),
                muted: Color32::from_rgb(0xA4, 0xAF, 0xD4),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                accent: accent_color,
                is_light: false,
                glass_fill: Color32::from_rgba_unmultiplied(40, 42, 54, 212),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 190),
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                glass_active_pill: Color32::from_rgba_unmultiplied(255, 255, 255, 40),
            },
            ThemeMode::SilentBlue => Self {
                bg: Color32::from_rgb(0x15, 0x1A, 0x30),
                surface: Color32::from_rgb(0x1E, 0x25, 0x40),
                card: Color32::from_rgb(0x28, 0x2F, 0x49),
                elevated: Color32::from_rgb(0x3A, 0x44, 0x6A),
                text: Color32::from_rgb(0xE0, 0xE1, 0xF3),
                muted: Color32::from_rgb(0x95, 0x9E, 0xC6),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 36),
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                accent: accent_color,
                is_light: false,
                glass_fill: Color32::from_rgba_unmultiplied(26, 32, 54, 212),
                glass_outer_rim: Color32::from_rgba_unmultiplied(255, 255, 255, 190),
                glass_inner_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                glass_active_pill: Color32::from_rgba_unmultiplied(255, 255, 255, 40),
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
    }
}
