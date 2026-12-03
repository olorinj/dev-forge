//! Semantic design tokens & WCAG 2.1 AA/AAA calibrated dual-theme styling (`DESIGN.md` contract).
//!
//! Follows `roles/common/egui-ui-agent.md`, `rules/core/ui-ux.md`, and `ui-ux-engine/references/palettes.md`.
//! Chromatic base derived from `assets/icon.png` (Deep Slate `#1E293B`, Crisp White `#F8FAFC`, Forge Emerald).
//!
//! Critical `egui` invariant:
//! - `Visuals::strong_text_color()` reads `widgets.active.fg_stroke.color`.
//! - `SelectableLabel` / `ComboBox` selected text reads `selection.stroke.color` against `selection.bg_fill`.
//!
//! Therefore `widgets.active.fg_stroke.color` MUST always be high-contrast ink (`#FFFFFF` in Dark,
//! `#090D16` in Light) against both surfaces AND `widgets.active.bg_fill`.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub struct ThemeTokens {
    pub bg_canvas: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub bg_subtle: Color32,
    pub text_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub border_subtle: Color32,
    pub border_bold: Color32,
    /// Accent color specifically calibrated for text/labels on `bg_surface` / `bg_canvas` (>= 5.0:1).
    pub accent_fg: Color32,
    /// Solid fill for primary CTA buttons (`>= 5.4:1` against `cta_text`).
    pub cta_fill: Color32,
    pub cta_text: Color32,
    pub danger_fill: Color32,
    pub success_fg: Color32,
    pub warning_fg: Color32,
    pub error_fg: Color32,
    pub bar_track: Color32,
}

impl ThemeTokens {
    pub fn dark() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(11, 15, 23),         // #0B0F17
            bg_surface: Color32::from_rgb(19, 26, 36),        // #131A24
            bg_elevated: Color32::from_rgb(30, 41, 59),       // #1E293B (matches icon.png tile)
            bg_subtle: Color32::from_rgb(14, 20, 29),         // #0E141D (console & inset)
            text_strong: Color32::from_rgb(255, 255, 255),    // #FFFFFF (16.5:1 vs surface)
            text_primary: Color32::from_rgb(241, 245, 249),   // #F1F5F9 (15.1:1 vs surface)
            text_secondary: Color32::from_rgb(203, 213, 225), // #CBD5E1 (11.6:1 vs surface)
            text_muted: Color32::from_rgb(148, 163, 184),     // #94A3B8 (6.1:1 vs surface)
            border_subtle: Color32::from_rgb(45, 59, 80),     // #2D3B50
            border_bold: Color32::from_rgb(82, 101, 128),     // #526580
            accent_fg: Color32::from_rgb(52, 211, 153), // #34D399 Emerald-400 (9.6:1 vs surface)
            cta_fill: Color32::from_rgb(4, 120, 87),    // #047857 Emerald-700 (5.48:1 w/ white)
            cta_text: Color32::WHITE,
            danger_fill: Color32::from_rgb(185, 28, 28), // #B91C1C Red-700 (6.47:1 w/ white)
            success_fg: Color32::from_rgb(52, 211, 153), // #34D399 (9.6:1)
            warning_fg: Color32::from_rgb(251, 191, 36), // #FBBF24 Amber-400 (11.2:1)
            error_fg: Color32::from_rgb(248, 113, 113),  // #F87171 Red-400 (6.8:1)
            bar_track: Color32::from_rgb(36, 49, 68),    // #243144 distinct track
        }
    }

    pub fn light() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(241, 245, 249), // #F1F5F9 Slate-100 soft daylight canvas
            bg_surface: Color32::from_rgb(255, 255, 255), // #FFFFFF crisp card surface
            bg_elevated: Color32::from_rgb(226, 232, 240), // #E2E8F0 Slate-200 toolbar/controls
            bg_subtle: Color32::from_rgb(248, 250, 252), // #F8FAFC console & inset
            text_strong: Color32::from_rgb(9, 13, 22),   // #090D16 (19.3:1 vs surface!)
            text_primary: Color32::from_rgb(15, 23, 42), // #0F172A Slate-900 (17.8:1 vs surface)
            text_secondary: Color32::from_rgb(51, 65, 85), // #334155 Slate-700 (10.3:1 vs surface)
            text_muted: Color32::from_rgb(71, 85, 105),  // #475569 Slate-600 (7.58:1 vs surface)
            border_subtle: Color32::from_rgb(203, 213, 225), // #CBD5E1 Slate-300 crisp border
            border_bold: Color32::from_rgb(100, 116, 139), // #64748B Slate-500
            accent_fg: Color32::from_rgb(4, 120, 87),    // #047857 Emerald-700 (5.48:1 vs white)
            cta_fill: Color32::from_rgb(4, 120, 87),     // #047857 Emerald-700 (5.48:1 w/ white)
            cta_text: Color32::WHITE,
            danger_fill: Color32::from_rgb(185, 28, 28), // #B91C1C Red-700 (6.47:1 w/ white)
            success_fg: Color32::from_rgb(4, 120, 87),   // #047857 (5.48:1 vs white)
            warning_fg: Color32::from_rgb(180, 83, 9),   // #B45309 Amber-700 (5.02:1 vs white)
            error_fg: Color32::from_rgb(185, 28, 28),    // #B91C1C Red-700 (6.47:1 vs white)
            bar_track: Color32::from_rgb(203, 213, 225), // #CBD5E1 distinct track on white card
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, dark_mode: bool) -> ThemeTokens {
    ctx.set_theme(if dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });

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

    // Never set override_text_color so selected/button states keep their calibrated strokes
    visuals.override_text_color = None;

    visuals.panel_fill = t.bg_canvas;
    visuals.window_fill = t.bg_surface;
    visuals.extreme_bg_color = t.bg_subtle;
    visuals.faint_bg_color = if dark_mode {
        Color32::from_rgb(24, 33, 46)
    } else {
        Color32::from_rgb(241, 245, 249)
    };
    visuals.code_bg_color = t.bg_subtle;
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.window_stroke = Stroke::new(1.0_f32, t.border_subtle);

    let ctrl_radius = CornerRadius::same(4);

    // Non-interactive labels & frames (`Visuals::text_color()` reads `noninteractive.fg_stroke`)
    visuals.widgets.noninteractive.bg_fill = t.bg_surface;
    visuals.widgets.noninteractive.weak_bg_fill = t.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    visuals.widgets.noninteractive.corner_radius = ctrl_radius;

    // Resting interactive buttons, checkboxes, inputs, combo boxes
    let inactive_fill = if dark_mode {
        Color32::from_rgb(30, 41, 59) // #1E293B
    } else {
        Color32::from_rgb(241, 245, 249) // #F1F5F9
    };
    visuals.widgets.inactive.bg_fill = inactive_fill;
    visuals.widgets.inactive.weak_bg_fill = inactive_fill;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.border_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    visuals.widgets.inactive.corner_radius = ctrl_radius;

    // Hovered interactive controls (crisp focus/hover border + strong ink)
    let hovered_fill = if dark_mode {
        Color32::from_rgb(41, 55, 77) // #29374D
    } else {
        Color32::from_rgb(226, 232, 240) // #E2E8F0
    };
    visuals.widgets.hovered.bg_fill = hovered_fill;
    visuals.widgets.hovered.weak_bg_fill = hovered_fill;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.5_f32, t.accent_fg);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, t.text_strong);
    visuals.widgets.hovered.corner_radius = ctrl_radius;

    // Active / pressed controls AND `Visuals::strong_text_color()` (`widgets.active.fg_stroke`)!
    // Must keep `fg_stroke` as `t.text_strong` so `.strong()` headings/titles have >15:1 contrast!
    let active_fill = if dark_mode {
        Color32::from_rgb(51, 65, 85) // #334155 (10.3:1 w/ #FFFFFF)
    } else {
        Color32::from_rgb(203, 213, 225) // #CBD5E1 (13.4:1 w/ #090D16)
    };
    visuals.widgets.active.bg_fill = active_fill;
    visuals.widgets.active.weak_bg_fill = active_fill;
    visuals.widgets.active.bg_stroke = Stroke::new(2.0_f32, t.accent_fg);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, t.text_strong);
    visuals.widgets.active.corner_radius = ctrl_radius;

    // Open ComboBox / menu header state
    visuals.widgets.open.bg_fill = hovered_fill;
    visuals.widgets.open.weak_bg_fill = hovered_fill;
    visuals.widgets.open.bg_stroke = Stroke::new(1.5_f32, t.border_bold);
    visuals.widgets.open.fg_stroke = Stroke::new(1.5_f32, t.text_strong);
    visuals.widgets.open.corner_radius = ctrl_radius;

    // Selected pills / tabs / text selection (`selection.stroke.color` is the selected label text!)
    if dark_mode {
        visuals.selection.bg_fill = Color32::from_rgb(6, 78, 59); // #064E3B Emerald-900
        visuals.selection.stroke = Stroke::new(1.5_f32, Color32::from_rgb(236, 253, 245));
    // #ECFDF5 (9.8:1)
    } else {
        visuals.selection.bg_fill = Color32::from_rgb(209, 250, 229); // #D1FAE5 Emerald-100
        visuals.selection.stroke = Stroke::new(1.5_f32, Color32::from_rgb(6, 78, 59));
        // #064E3B (9.0:1)
    }

    visuals.hyperlink_color = t.accent_fg;
    visuals.warn_fg_color = t.warning_fg;
    visuals.error_fg_color = t.error_fg;

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(19.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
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

/// Computes WCAG 2.1 relative luminance for an sRGB `Color32`.
#[cfg(test)]
pub fn relative_luminance(c: Color32) -> f64 {
    fn channel(v: u8) -> f64 {
        let s = (v as f64) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// Computes WCAG 2.1 contrast ratio (`1.0` to `21.0`) between two opaque colors.
#[cfg(test)]
pub fn contrast_ratio(a: Color32, b: Color32) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wcag_contrast_ratios_dark_and_light() {
        for (name, t) in [
            ("dark", ThemeTokens::dark()),
            ("light", ThemeTokens::light()),
        ] {
            for (bg_name, bg) in [
                ("canvas", t.bg_canvas),
                ("surface", t.bg_surface),
                ("elevated", t.bg_elevated),
                ("subtle", t.bg_subtle),
            ] {
                let cr_strong = contrast_ratio(t.text_strong, bg);
                assert!(
                    cr_strong >= 11.0,
                    "[{name}] text_strong vs {bg_name} contrast too low: {cr_strong:.2}:1 (expected >= 11:1 AAA)"
                );

                let cr_primary = contrast_ratio(t.text_primary, bg);
                assert!(
                    cr_primary >= 10.0,
                    "[{name}] text_primary vs {bg_name} contrast too low: {cr_primary:.2}:1 (expected >= 10:1 AAA)"
                );

                let cr_secondary = contrast_ratio(t.text_secondary, bg);
                assert!(
                    cr_secondary >= 7.0,
                    "[{name}] text_secondary vs {bg_name} contrast too low: {cr_secondary:.2}:1 (expected >= 7:1 AAA)"
                );

                let cr_muted = contrast_ratio(t.text_muted, bg);
                assert!(
                    cr_muted >= 4.5,
                    "[{name}] text_muted vs {bg_name} contrast too low: {cr_muted:.2}:1 (expected >= 4.5:1 AA)"
                );
            }

            // Accent & status foregrounds against card surface must all pass WCAG AA (>= 4.5:1)
            for (fg_name, fg) in [
                ("accent_fg", t.accent_fg),
                ("success_fg", t.success_fg),
                ("warning_fg", t.warning_fg),
                ("error_fg", t.error_fg),
            ] {
                let cr = contrast_ratio(fg, t.bg_surface);
                assert!(
                    cr >= 4.5,
                    "[{name}] {fg_name} vs surface contrast too low: {cr:.2}:1 (expected >= 4.5:1 AA)"
                );
            }

            // Primary CTA and Danger buttons
            let cr_cta = contrast_ratio(t.cta_text, t.cta_fill);
            assert!(
                cr_cta >= 4.5,
                "[{name}] cta_text vs cta_fill contrast too low: {cr_cta:.2}:1"
            );
            let cr_danger = contrast_ratio(Color32::WHITE, t.danger_fill);
            assert!(
                cr_danger >= 4.5,
                "[{name}] white vs danger_fill contrast too low: {cr_danger:.2}:1"
            );
        }

        // Verify egui Visuals strong_text_color() and selection contrast directly!
        let ctx = egui::Context::default();
        for dark in [true, false] {
            let t = apply_theme(&ctx, dark);
            let v = ctx.style().visuals.clone();
            let cr_heading = contrast_ratio(v.strong_text_color(), t.bg_canvas);
            assert!(
                cr_heading >= 12.0,
                "[dark={dark}] egui strong_text_color() vs bg_canvas failed: {cr_heading:.2}:1"
            );
            let cr_sel = contrast_ratio(v.selection.stroke.color, v.selection.bg_fill);
            assert!(
                cr_sel >= 7.0,
                "[dark={dark}] egui selection text vs selection bg failed: {cr_sel:.2}:1"
            );
        }
    }
}
