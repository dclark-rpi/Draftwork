//! SmartCAD — 2D CAD desktop application.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
extern crate smartcad_i18n;

mod app;
mod blockdlg;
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
mod options;
mod blockedit;
mod tabledlg;
mod raster;
mod ribbon;
mod settings;
mod statusbar;
mod tabs;
mod theme;
mod view;

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let file = std::env::args().nth(1).map(std::path::PathBuf::from);
    // As in AutoCAD: title bar integrated in the ribbon (system decorations disabled).
    let startup = settings::DraftSettings::load();
    startup.apply_language();
    let native_titlebar = startup.native_titlebar;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SmartCAD")
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([800.0, 500.0])
            .with_maximized(true)
            .with_decorations(native_titlebar)
            .with_icon(icons::app_icon()),
        ..Default::default()
    };
    eframe::run_native("SmartCAD", options, Box::new(move |cc| Ok(Box::new(app::SmartCadApp::new(cc, file)))))
}
