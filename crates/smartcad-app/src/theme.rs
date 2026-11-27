//! AutoCAD-style light/dark themes and fonts.

use crate::settings::UiTheme;
use egui::{Color32, FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

// Colors drawn over the drawing (independent of the theme).
pub const AXIS_X: Color32 = Color32::from_rgb(150, 60, 60);
pub const AXIS_Y: Color32 = Color32::from_rgb(60, 130, 60);
pub const ACCENT: Color32 = Color32::from_rgb(0, 122, 204);
pub const SNAP_MARKER: Color32 = Color32::from_rgb(220, 255, 0);
pub const GRIP: Color32 = Color32::from_rgb(30, 110, 255);
pub const GRIP_HOT: Color32 = Color32::from_rgb(255, 40, 40);
pub const SELECT_GLOW: Color32 = Color32::from_rgba_premultiplied(40, 110, 220, 110);
pub const HOVER_GLOW: Color32 = Color32::from_rgba_premultiplied(120, 140, 170, 80);
pub const WINDOW_FILL: Color32 = Color32::from_rgba_premultiplied(20, 40, 110, 60);
pub const CROSSING_FILL: Color32 = Color32::from_rgba_premultiplied(20, 90, 30, 60);

/// User interface colors for the current theme.
#[derive(Clone, Copy, Debug)]
pub struct Ui {
    pub dark: bool,
    pub panel: Color32,
    pub ribbon: Color32,
    pub title: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub hover: Color32,
    pub active: Color32,
    #[allow(dead_code)]
    pub border: Color32,
    pub input_bg: Color32,
}

pub fn ui(theme: UiTheme) -> Ui {
    match theme {
        UiTheme::Dark => Ui {
            dark: true,
            panel: Color32::from_rgb(59, 68, 83),
            ribbon: Color32::from_rgb(68, 77, 93),
            title: Color32::from_rgb(40, 47, 58),
            text: Color32::from_rgb(230, 233, 238),
            text_dim: Color32::from_rgb(160, 168, 180),
            hover: Color32::from_rgb(82, 93, 112),
            active: Color32::from_rgb(36, 101, 155),
            border: Color32::from_rgb(45, 52, 64),
            input_bg: Color32::from_rgb(38, 44, 54),
        },
        UiTheme::Light => Ui {
            dark: false,
            panel: Color32::from_rgb(233, 235, 238),
            ribbon: Color32::from_rgb(245, 246, 248),
            title: Color32::from_rgb(214, 218, 224),
            text: Color32::from_rgb(30, 34, 40),
            text_dim: Color32::from_rgb(95, 102, 112),
            hover: Color32::from_rgb(208, 222, 240),
            active: Color32::from_rgb(160, 196, 236),
            border: Color32::from_rgb(190, 195, 203),
            input_bg: Color32::WHITE,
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

fn load_system_font(names: &[&str]) -> Option<Vec<u8>> {
    let dir = std::env::var("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")).ok()?;
    names.iter().find_map(|n| std::fs::read(dir.join(n)).ok())
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Some(data) = load_system_font(&["segoeui.ttf"]) {
        fonts.font_data.insert("ui".into(), Arc::new(FontData::from_owned(data)));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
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
    v.extreme_bg_color = c.input_bg;
    v.faint_bg_color = if c.dark { Color32::from_rgb(64, 73, 88) } else { Color32::from_rgb(225, 228, 233) };
    v.override_text_color = Some(c.text);
    v.selection.bg_fill = c.active;
    let btn = if c.dark { Color32::from_rgb(72, 82, 99) } else { Color32::from_rgb(222, 226, 232) };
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
        // Smaller titles for windows and palettes.
        s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(14.5));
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
pub fn load_document_fonts(ctx: &egui::Context, doc: &smartcad_core::Document, tried: &mut std::collections::HashSet<String>) {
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
