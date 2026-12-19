// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Drawing settings and user interface preferences (persisted on disk).

use draftwork_core::OsnapModes;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiTheme {
    Dark,
    Light,
}

#[derive(Clone, Debug)]
pub struct DraftSettings {
    // --- Drawing aids (status bar)
    pub grid: bool,
    pub snap: bool,
    pub ortho: bool,
    pub polar: bool,
    pub osnap: bool,
    pub osnap_modes: OsnapModes,
    /// Object snap tracking (OTRACK, F11).
    pub otrack: bool,
    pub lineweight: bool,
    pub dynamic_input: bool,
    pub snap_spacing: f64,
    /// Polar tracking angle increment (degrees).
    pub polar_angle: f64,
    // --- Display
    /// Crosshair size in % of the view (CURSORSIZE).
    pub cursor_size: f32,
    /// Pickbox side in pixels.
    pub pickbox: f32,
    /// Snap aperture in pixels.
    pub aperture: f32,
    pub theme: UiTheme,
    /// Model space background color.
    pub canvas_bg: [u8; 3],
    pub show_ribbon: bool,
    pub show_cmdline: bool,
    pub show_statusbar: bool,
    pub show_properties: bool,
    /// Blocks palette, and the drawings it lists as libraries (separated by "|").
    pub show_blocks: bool,
    pub block_libs: String,
    /// Properties palette: "left", "right" or "float".
    pub props_dock: String,
    /// Docked Properties palette collapsed to a strip (auto-hide).
    pub props_collapsed: bool,
    pub show_ucs_icon: bool,
    /// History lines visible above the command line.
    pub cmdline_lines: usize,
    /// User interface scale factor.
    pub ui_scale: f32,
    /// DWG version used when saving (index into DwgVersion::ALL).
    pub dwg_version: usize,
    /// Use the Windows title bar instead of the integrated one (requires restart).
    pub native_titlebar: bool,
    /// Space bar acts as Enter / repeats the last command (AutoCAD default).
    pub space_is_enter: bool,
    /// Right click acts as Enter instead of opening the shortcut menu.
    pub right_click_enter: bool,
    /// Horizontal/vertical magnet when ORTHO and POLAR are off.
    pub axis_magnet: bool,
    /// Autosave interval in minutes (0 = disabled).
    pub autosave_minutes: u32,
    /// User interface language: "auto" (system), "en" or "it".
    pub language: String,
    /// Look for a new release at startup, and once a day.
    pub check_updates: bool,
    /// The release the user chose to skip.
    pub skip_version: String,
    /// Remind me later: no reminder before this time (seconds since 1970).
    pub remind_after: u64,
}

impl Default for DraftSettings {
    fn default() -> Self {
        Self {
            grid: false,
            snap: false,
            ortho: false,
            polar: true,
            osnap: true,
            osnap_modes: OsnapModes::autocad_default(),
            otrack: true,
            lineweight: false,
            dynamic_input: true,
            snap_spacing: 10.0,
            polar_angle: 45.0,
            cursor_size: 5.0,
            pickbox: 10.0,
            aperture: 12.0,
            theme: UiTheme::Dark,
            canvas_bg: [33, 40, 48],
            show_ribbon: true,
            show_cmdline: true,
            show_statusbar: true,
            show_properties: true,
            show_blocks: false,
            block_libs: String::new(),
            props_dock: "left".into(),
            props_collapsed: false,
            show_ucs_icon: true,
            cmdline_lines: 3,
            ui_scale: 1.0,
            dwg_version: 0,
            native_titlebar: false,
            space_is_enter: true,
            right_click_enter: false,
            axis_magnet: true,
            autosave_minutes: 10,
            language: "auto".into(),
            check_updates: true,
            skip_version: String::new(),
            remind_after: 0,
        }
    }
}

impl DraftSettings {
    /// Applies the configured user interface language.
    pub fn apply_language(&self) {
        let lang = draftwork_i18n::Lang::from_code(&self.language).unwrap_or_else(draftwork_i18n::Lang::system);
        draftwork_i18n::set_lang(lang);
    }

    pub const DARK_BG: [u8; 3] = [33, 40, 48];
    pub const WHITE_BG: [u8; 3] = [255, 255, 255];

    /// True if the drawing background is light (color 7 becomes black).
    pub fn light_canvas(&self) -> bool {
        let [r, g, b] = self.canvas_bg;
        (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) > 140.0
    }

    fn path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(PathBuf::from))?;
        Some(base.join("Draftwork").join("settings.ini"))
    }

    /// Loads the saved settings (missing values = defaults).
    pub fn load() -> Self {
        let mut s = Self::default();
        let Some(text) = Self::path().and_then(|p| std::fs::read_to_string(p).ok()) else { return s };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let b = v == "1" || v.eq_ignore_ascii_case("true");
            match k {
                "grid" => s.grid = b,
                "snap" => s.snap = b,
                "ortho" => s.ortho = b,
                "polar" => s.polar = b,
                "osnap" => s.osnap = b,
                "otrack" => s.otrack = b,
                "osmode" => s.osnap_modes = OsnapModes(v.parse().unwrap_or(s.osnap_modes.0)),
                "lineweight" => s.lineweight = b,
                "dynamic_input" => s.dynamic_input = b,
                "snap_spacing" => s.snap_spacing = v.parse().unwrap_or(s.snap_spacing),
                "polar_angle" => s.polar_angle = v.parse().unwrap_or(s.polar_angle),
                "cursor_size" => s.cursor_size = v.parse().unwrap_or(s.cursor_size),
                "pickbox" => s.pickbox = v.parse().unwrap_or(s.pickbox),
                "aperture" => s.aperture = v.parse().unwrap_or(s.aperture),
                "theme" => s.theme = if v == "light" { UiTheme::Light } else { UiTheme::Dark },
                "canvas_bg" => {
                    let c: Vec<u8> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if c.len() == 3 {
                        s.canvas_bg = [c[0], c[1], c[2]];
                    }
                }
                "show_ribbon" => s.show_ribbon = b,
                "show_cmdline" => s.show_cmdline = b,
                "show_statusbar" => s.show_statusbar = b,
                "show_properties" => s.show_properties = b,
                "show_blocks" => s.show_blocks = b,
                "block_libs" => s.block_libs = v.to_string(),
                "props_dock" => s.props_dock = v.to_string(),
                "props_collapsed" => s.props_collapsed = b,
                "show_ucs_icon" => s.show_ucs_icon = b,
                "cmdline_lines" => s.cmdline_lines = v.parse().unwrap_or(s.cmdline_lines),
                "ui_scale" => s.ui_scale = v.parse().unwrap_or(s.ui_scale),
                // "dwg_version" (before the native writer, AutoCAD 2018 by default) is ignored.
                "dwg_save_version" => s.dwg_version = v.parse().unwrap_or(s.dwg_version),
                "native_titlebar" => s.native_titlebar = b,
                "space_is_enter" => s.space_is_enter = b,
                "right_click_enter" => s.right_click_enter = b,
                "axis_magnet" => s.axis_magnet = b,
                "autosave_minutes" => s.autosave_minutes = v.parse().unwrap_or(s.autosave_minutes),
                "language" => s.language = v.to_string(),
                "check_updates" => s.check_updates = b,
                "skip_version" => s.skip_version = v.to_string(),
                "remind_after" => s.remind_after = v.parse().unwrap_or(0),
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        let b = |v: bool| if v { "1".to_string() } else { "0".to_string() };
        let [r, g, bl] = self.canvas_bg;
        let entries: Vec<(&str, String)> = vec![
            ("grid", b(self.grid)),
            ("snap", b(self.snap)),
            ("ortho", b(self.ortho)),
            ("polar", b(self.polar)),
            ("osnap", b(self.osnap)),
            ("otrack", b(self.otrack)),
            ("osmode", self.osnap_modes.0.to_string()),
            ("lineweight", b(self.lineweight)),
            ("dynamic_input", b(self.dynamic_input)),
            ("snap_spacing", self.snap_spacing.to_string()),
            ("polar_angle", self.polar_angle.to_string()),
            ("cursor_size", self.cursor_size.to_string()),
            ("pickbox", self.pickbox.to_string()),
            ("aperture", self.aperture.to_string()),
            ("theme", if self.theme == UiTheme::Light { "light" } else { "dark" }.to_string()),
            ("canvas_bg", format!("{r},{g},{bl}")),
            ("show_ribbon", b(self.show_ribbon)),
            ("show_cmdline", b(self.show_cmdline)),
            ("show_statusbar", b(self.show_statusbar)),
            ("show_properties", b(self.show_properties)),
            ("show_blocks", b(self.show_blocks)),
            ("block_libs", self.block_libs.clone()),
            ("props_dock", self.props_dock.clone()),
            ("props_collapsed", b(self.props_collapsed)),
            ("show_ucs_icon", b(self.show_ucs_icon)),
            ("cmdline_lines", self.cmdline_lines.to_string()),
            ("ui_scale", self.ui_scale.to_string()),
            ("dwg_save_version", self.dwg_version.to_string()),
            ("native_titlebar", b(self.native_titlebar)),
            ("space_is_enter", b(self.space_is_enter)),
            ("right_click_enter", b(self.right_click_enter)),
            ("axis_magnet", b(self.axis_magnet)),
            ("autosave_minutes", self.autosave_minutes.to_string()),
            ("language", self.language.clone()),
            ("check_updates", b(self.check_updates)),
            ("skip_version", self.skip_version.clone()),
            ("remind_after", self.remind_after.to_string()),
        ];
        let mut text = String::from("# Draftwork settings\n");
        for (k, v) in entries {
            text.push_str(&format!("{k}={v}\n"));
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, text) {
            log::warn!("cannot save the settings: {e}");
        }
    }
}
