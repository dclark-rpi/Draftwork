// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! SmartCAD — 2D CAD desktop application.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
extern crate smartcad_i18n;

mod glyphs;
mod gpu;
mod app;
mod appicon;
mod shot;
mod update;
mod blockdlg;
mod blockpal;
mod canvas;
mod cmdline;
mod dialogs;
mod files;
mod grips;
mod icons;
mod keys;
mod layoutview;
mod menus;
mod plotdlg;
mod qselect;
mod appbar;
mod attedit;
mod mspace;
mod options;
mod blockedit;
mod tabledlg;
mod raster;
mod ribbon;
mod settings;
mod statusbar;
mod tabs;
mod pointstyle;
mod textedit;
mod unitsdlg;
mod theme;
mod view;

/// Writes panics to `%APPDATA%\SmartCAD\crash.log` (message, place and backtrace) before
/// the default report, so a crash can be diagnosed afterwards.
fn install_crash_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("SmartCAD")) {
            let _ = std::fs::create_dir_all(&dir);
            let bt = std::backtrace::Backtrace::force_capture();
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let text = format!("--- SmartCAD {} crash (unix time {secs})\n{info}\n{bt}\n", env!("CARGO_PKG_VERSION"));
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("crash.log")) {
                use std::io::Write;
                let _ = f.write_all(text.as_bytes());
            }
        }
        default(info);
    }));
}

fn main() -> eframe::Result {
    install_crash_log();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let file = std::env::args().nth(1).map(std::path::PathBuf::from);
    // As in AutoCAD: title bar integrated in the ribbon (system decorations disabled).
    let startup = settings::DraftSettings::load();
    startup.apply_language();
    let native_titlebar = startup.native_titlebar;
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SmartCAD")
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([800.0, 500.0])
            .with_maximized(true)
            .with_decorations(native_titlebar)
            .with_icon(icons::app_icon()),
        ..Default::default()
    };
    // Profiling measures the real frame cost, not the display refresh.
    if std::env::var_os("SMARTCAD_PROFILE").is_some() {
        options.wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
    }
    eframe::run_native("SmartCAD", options, Box::new(move |cc| Ok(Box::new(app::SmartCadApp::new(cc, file)))))
}
