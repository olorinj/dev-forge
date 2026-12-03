//! Semantic design tokens & dual-theme styling (`DESIGN.md` contract).

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Visuals,
};
use std::path::Path;

#[derive(Clone, Copy)]
pub struct ThemeTokens {
    pub bg_canvas: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub border_subtle: Color32,
    pub border_bold: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_text: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
}

impl ThemeTokens {
    pub fn dark() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(11, 15, 23),       // #0B0F17
            bg_surface: Color32::from_rgb(19, 27, 38),      // #131B26
            bg_elevated: Color32::from_rgb(30, 41, 59),     // #1E293B
            text_primary: Color32::from_rgb(241, 245, 249), // #F1F5F9
            text_muted: Color32::from_rgb(148, 163, 184),   // #94A3B8
            border_subtle: Color32::from_rgb(36, 48, 66),   // #243042
            border_bold: Color32::from_rgb(59, 77, 102),    // #3B4D66
            accent: Color32::from_rgb(16, 185, 129),        // #10B981
            accent_hover: Color32::from_rgb(52, 211, 153),  // #34D399
            accent_text: Color32::from_rgb(6, 20, 14),
            success: Color32::from_rgb(16, 185, 129),
            warning: Color32::from_rgb(245, 158, 11),
            error: Color32::from_rgb(239, 68, 68),
        }
    }

    pub fn light() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(248, 250, 252),   // #F8FAFC
            bg_surface: Color32::from_rgb(255, 255, 255),  // #FFFFFF
            bg_elevated: Color32::from_rgb(241, 245, 249), // #F1F5F9
            text_primary: Color32::from_rgb(15, 23, 42),   // #0F172A
            text_muted: Color32::from_rgb(71, 85, 105),    // #475569
            border_subtle: Color32::from_rgb(226, 232, 240), // #E2E8F0
            border_bold: Color32::from_rgb(148, 163, 184), // #94A3B8
            accent: Color32::from_rgb(5, 150, 105),        // #059669
            accent_hover: Color32::from_rgb(4, 120, 87),   // #047857
            accent_text: Color32::WHITE,
            success: Color32::from_rgb(5, 150, 105),
            warning: Color32::from_rgb(217, 119, 6),
            error: Color32::from_rgb(220, 38, 38),
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, dark_mode: bool) -> ThemeTokens {
    let t = if dark_mode {
        ThemeTokens::dark()
    } else {
        ThemeTokens::light()
    };

    let mut visuals = if dark_mode {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = t.bg_canvas;
    visuals.window_fill = t.bg_surface;
    visuals.extreme_bg_color = t.bg_canvas;
    visuals.faint_bg_color = t.bg_elevated;
    visuals.override_text_color = Some(t.text_primary);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.window_stroke = Stroke::new(1.0_f32, t.border_subtle);

    // Cohesive 4px control radius & crisp 2px focus ring (DESIGN.md / ui-ux.md)
    let ctrl_radius = CornerRadius::same(4);
    visuals.widgets.noninteractive.bg_fill = t.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    visuals.widgets.noninteractive.corner_radius = ctrl_radius;

    visuals.widgets.inactive.bg_fill = t.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = t.bg_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.border_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    visuals.widgets.inactive.corner_radius = ctrl_radius;

    visuals.widgets.hovered.bg_fill = t.bg_elevated;
    visuals.widgets.hovered.weak_bg_fill = t.bg_elevated;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.5_f32, t.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, t.text_primary);
    visuals.widgets.hovered.corner_radius = ctrl_radius;

    visuals.widgets.active.bg_fill = t.accent;
    visuals.widgets.active.weak_bg_fill = t.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(2.0_f32, t.accent_hover);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, t.accent_text);
    visuals.widgets.active.corner_radius = ctrl_radius;

    visuals.widgets.open.bg_fill = t.bg_elevated;
    visuals.widgets.open.bg_stroke = Stroke::new(1.5_f32, t.border_bold);
    visuals.widgets.open.corner_radius = ctrl_radius;

    visuals.selection.bg_fill = t.accent.gamma_multiply(0.25);
    visuals.selection.stroke = Stroke::new(2.0_f32, t.accent);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.visuals = visuals;
    ctx.set_style(style);

    t
}

/// Loads a system CJK fallback font if available so Simplified Chinese (`zh`) renders crisply.
pub fn configure_fonts(ctx: &egui::Context) {
    let candidates = [
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\msyh.ttc",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    ];

    for path_str in candidates {
        let p = Path::new(path_str);
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(p) {
                let mut fonts = FontDefinitions::default();
                fonts.font_data.insert(
                    "cjk_fallback".to_owned(),
                    FontData::from_owned(bytes).into(),
                );
                if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
                    prop.push("cjk_fallback".to_owned());
                }
                if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
                    mono.push("cjk_fallback".to_owned());
                }
                ctx.set_fonts(fonts);
                break;
            }
        }
    }
}
