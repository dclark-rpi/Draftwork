// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! AutoCAD-style light/dark themes and fonts.

use crate::settings::UiTheme;
use egui::{Color32, FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

// Colors drawn over the drawing (independent of the theme).
pub const AXIS_X: Color32 = Color32::from_rgb(150, 60, 60);
pub const AXIS_Y: Color32 = Color32::from_rgb(60, 130, 60);
/// Accent colour (selection, active tabs, primary buttons).
pub const ACCENT: Color32 = Color32::from_rgb(58, 136, 238);
pub const SNAP_MARKER: Color32 = Color32::from_rgb(220, 255, 0);
pub const GRIP: Color32 = Color32::from_rgb(30, 110, 255);
pub const GRIP_HOT: Color32 = Color32::from_rgb(255, 40, 40);
/// Grips of the parameters of dynamic blocks (AutoCAD draws them in cyan).
pub const DYNAMIC_GRIP: Color32 = Color32::from_rgb(0, 200, 255);
pub const SELECT_GLOW: Color32 = Color32::from_rgba_premultiplied(40, 110, 220, 110);
pub const HOVER_GLOW: Color32 = Color32::from_rgba_premultiplied(120, 140, 170, 80);
pub const WINDOW_FILL: Color32 = Color32::from_rgba_premultiplied(20, 40, 110, 60);
pub const CROSSING_FILL: Color32 = Color32::from_rgba_premultiplied(20, 90, 30, 60);

/// User interface colors for the current theme.
#[derive(Clone, Copy, Debug)]
pub struct Ui {
    pub dark: bool,
    /// Palettes, dialogs and the area around the ribbon card.
    pub panel: Color32,
    /// The ribbon card.
    pub ribbon: Color32,
    /// Status bar and other secondary bars.
    pub title: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub hover: Color32,
    /// Selected rows and pressed tools (soft accent).
    pub active: Color32,
    pub border: Color32,
    pub input_bg: Color32,
    /// Section headers and raised cards.
    pub panel_header: Color32,
    /// The application bar (title bar) and its text, hover fill and active document tab.
    pub app_bar: Color32,
    pub app_bar_text: Color32,
    pub app_bar_hover: Color32,
    pub app_bar_tab: Color32,
    /// Text on a soft accent fill.
    pub selected_ink: Color32,
}

/// Interface palettes, after SolidCraft's theme tokens (MIT OR Apache-2.0, see
/// docs/THIRD_PARTY.md).
pub fn ui(theme: UiTheme) -> Ui {
    match theme {
        UiTheme::Dark => Ui {
            dark: true,
            panel: Color32::from_rgb(39, 43, 52),
            ribbon: Color32::from_rgb(39, 43, 52),
            title: Color32::from_rgb(28, 31, 38),
            text: Color32::from_rgb(222, 226, 232),
            text_dim: Color32::from_rgb(148, 155, 168),
            hover: Color32::from_rgb(54, 61, 74),
            active: Color32::from_rgb(42, 70, 110),
            border: Color32::from_rgb(63, 69, 82),
            input_bg: Color32::from_rgb(31, 35, 43),
            panel_header: Color32::from_rgb(47, 52, 62),
            app_bar: Color32::from_rgb(28, 31, 38),
            app_bar_text: Color32::from_rgb(222, 226, 232),
            app_bar_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            app_bar_tab: Color32::from_rgb(53, 59, 71),
            selected_ink: Color32::from_rgb(156, 199, 245),
        },
        UiTheme::Light => Ui {
            dark: false,
            panel: Color32::from_rgb(250, 251, 252),
            ribbon: Color32::from_rgb(246, 247, 249),
            title: Color32::from_rgb(236, 238, 242),
            text: Color32::from_rgb(38, 42, 50),
            text_dim: Color32::from_rgb(110, 116, 128),
            hover: Color32::from_rgb(226, 234, 246),
            active: Color32::from_rgb(214, 230, 250),
            border: Color32::from_rgb(208, 212, 220),
            input_bg: Color32::WHITE,
            panel_header: Color32::from_rgb(236, 238, 242),
            app_bar: Color32::from_rgb(52, 56, 64),
            app_bar_text: Color32::from_rgb(230, 234, 242),
            app_bar_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 28),
            app_bar_tab: Color32::from_rgb(70, 77, 90),
            selected_ink: Color32::from_rgb(26, 80, 127),
        },
    }
}

/// Grid colors depending on the background.
pub fn grid_colors(bg: Color32) -> (Color32, Color32) {
    let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    let shift = |c: u8, d: i16| (c as i16 + d).clamp(0, 255) as u8;
    let (d1, d2) = if lum > 140.0 { (-18, -40) } else { (9, 20) };
    (
        Color32::from_rgb(shift(bg.r(), d1), shift(bg.g(), d1), shift(bg.b(), d1)),
        Color32::from_rgb(shift(bg.r(), d2), shift(bg.g(), d2), shift(bg.b(), d2)),
    )
}

/// Foreground color (crosshair, previews) suited to the background.
pub fn foreground(light_canvas: bool) -> Color32 {
    if light_canvas { Color32::from_rgb(20, 20, 20) } else { Color32::from_rgb(235, 235, 235) }
}

/// Font family used for drawing texts.
pub fn cad_family() -> FontFamily {
    FontFamily::Name("cad".into())
}

/// System fonts for the scripts IBM Plex Sans does not have (Chinese, Japanese, Korean,
/// Devanagari): Windows names first, then those of the usual Linux packages.
const SCRIPT_FONTS: [(&str, &[&str]); 4] = [
    ("zh", &["msyh.ttc", "simsun.ttc", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"]),
    ("ja", &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"]),
    ("ko", &["malgun.ttf", "/usr/share/fonts/truetype/nanum/NanumGothic.ttf"]),
    ("hi", &["Nirmala.ttf", "/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf"]),
];

/// A font file: by name in the Windows font folder, or by absolute path.
fn read_font(name: &str) -> Option<Vec<u8>> {
    if name.starts_with('/') {
        return std::fs::read(name).ok();
    }
    load_system_font(&[name])
}

pub(crate) fn load_system_font(names: &[&str]) -> Option<Vec<u8>> {
    let dir = std::env::var("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")).ok()?;
    names.iter().find_map(|n| std::fs::read(dir.join(n)).ok())
}

/// IBM Plex Sans, variable (SIL OFL 1.1, `assets/fonts/ibm-plex-sans/OFL.txt`).
pub(crate) const PLEX_SANS: &[u8] = include_bytes!("../assets/fonts/ibm-plex-sans/IBMPlexSans-Variable.ttf");

/// Semibold interface text (titles, active tabs).
pub fn semibold() -> FontFamily {
    FontFamily::Name("ui-semibold".into())
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallbacks = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    // Interface font: IBM Plex Sans at 400 (regular) and 600 (semibold), egui's faces after it
    // for the symbols it lacks.
    for (name, weight, family) in [("plex-sans", 400.0, FontFamily::Proportional), ("plex-sans-semibold", 600.0, semibold())] {
        let mut data = FontData::from_static(PLEX_SANS);
        data.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", weight)]);
        fonts.font_data.insert(name.into(), Arc::new(data));
        fonts.families.insert(family, std::iter::once(name.to_string()).chain(fallbacks.iter().cloned()).collect());
    }
    // The scripts of the other languages, after IBM Plex Sans: the language in use first
    // (Chinese and Japanese draw the same characters differently).
    let current = draftwork_i18n::lang().code();
    let mut scripts: Vec<&(&str, &[&str])> = SCRIPT_FONTS.iter().collect();
    scripts.sort_by_key(|(code, _)| *code != current);
    for (code, files) in scripts {
        let Some((file, data)) = files.iter().find_map(|f| read_font(f).map(|d| (*f, d))) else { continue };
        let name = format!("script-{code}");
        let mut data = FontData::from_owned(data);
        if file.starts_with("YuGoth") {
            // Yu Gothic sits too high next to IBM Plex Sans: bring it down to the same baseline.
            data.tweak.y_offset_factor = 0.3;
        }
        fonts.font_data.insert(name.clone(), Arc::new(data));
        for family in [FontFamily::Proportional, semibold(), FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&family) {
                // Before egui's last resort fonts (icons and emoji).
                let at = list.iter().position(|n| n == "egui-icons").unwrap_or(list.len());
                list.insert(at, name.clone());
            }
        }
    }
    let mut cad = vec![];
    if let Some(data) = load_system_font(&["arial.ttf"]) {
        fonts.font_data.insert("arial".into(), Arc::new(FontData::from_owned(data)));
        cad.push("arial".to_string());
    }
    cad.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    fonts.families.insert(cad_family(), cad);
    ctx.set_fonts(fonts);
}

/// Applies the theme and the user interface scale.
pub fn apply(ctx: &egui::Context, theme: UiTheme, scale: f32) {
    let c = ui(theme);
    let mut v = if c.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = c.panel;
    v.window_fill = c.panel;
    v.window_stroke = egui::Stroke::new(1.0, c.border);
    v.window_corner_radius = egui::CornerRadius::same(8);
    v.menu_corner_radius = egui::CornerRadius::same(6);
    v.extreme_bg_color = c.input_bg;
    v.faint_bg_color = c.panel_header;
    v.override_text_color = Some(c.text);
    v.selection.bg_fill = c.active;
    v.selection.stroke = egui::Stroke::new(1.0, c.selected_ink);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(6);
    }
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, c.border);
    let btn = c.panel_header;
    v.widgets.inactive.weak_bg_fill = btn;
    v.widgets.inactive.bg_fill = btn;
    v.widgets.hovered.weak_bg_fill = c.hover;
    v.widgets.hovered.bg_fill = c.hover;
    v.widgets.active.weak_bg_fill = c.active;
    let t = if c.dark { egui::Theme::Dark } else { egui::Theme::Light };
    ctx.set_theme(t);
    ctx.set_visuals_of(t, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(6.0, 2.0);
        // Smaller titles for windows and palettes, in the semibold face.
        s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::new(14.5, semibold()));
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
    });
    ctx.set_zoom_factor(scale.clamp(0.75, 2.0));
}

/// TrueType fonts of the text styles already loaded in egui (file name, lower case).
fn loaded_fonts() -> &'static std::sync::RwLock<std::collections::HashSet<String>> {
    static L: std::sync::OnceLock<std::sync::RwLock<std::collections::HashSet<String>>> = std::sync::OnceLock::new();
    L.get_or_init(Default::default)
}

/// Font family for the TrueType font of a text style (the default CAD font if the
/// font is not available).
pub fn family_for(font: Option<&str>) -> FontFamily {
    match font {
        Some(f) if loaded_fonts().read().is_ok_and(|l| l.contains(f)) => FontFamily::Name(format!("ttf:{f}").into()),
        _ => cad_family(),
    }
}

/// Loads the TrueType fonts used by the text styles of the drawing (once each).
pub fn load_document_fonts(ctx: &egui::Context, doc: &draftwork_core::Document, tried: &mut std::collections::HashSet<String>) {
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    // Fonts added in the previous frame are active now (egui applies them at the start
    // of the next pass): only then can the text use their family.
    static PENDING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    if let (Ok(mut p), Ok(mut l)) = (PENDING.lock(), loaded_fonts().write()) {
        l.extend(p.drain(..));
    }
    for st in doc.text_styles.iter() {
        let f = st.font.trim().to_lowercase();
        let f = f.rsplit(['\\', '/']).next().unwrap_or(&f).to_string();
        if !(f.ends_with(".ttf") || f.ends_with(".ttc") || f.ends_with(".otf")) || !tried.insert(f.clone()) {
            continue;
        }
        let Some(data) = load_system_font(&[f.as_str()]) else { continue };
        let family = FontFamily::Name(format!("ttf:{f}").into());
        ctx.add_font(FontInsert::new(&format!("ttf:{f}"), FontData::from_owned(data), vec![InsertFontFamily { family: family.clone(), priority: FontPriority::Highest }]));
        // Missing glyphs (e.g. Ø, ±) fall back to the default CAD font.
        if let Some(arial) = load_system_font(&["arial.ttf"]) {
            ctx.add_font(FontInsert::new(&format!("ttf:{f}:fallback"), FontData::from_owned(arial), vec![InsertFontFamily { family, priority: FontPriority::Lowest }]));
        }
        if let Ok(mut p) = PENDING.lock() {
            p.push(f);
        }
    }
}
