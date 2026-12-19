// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Pictures of the window for the documentation: with `DRAFTWORK_SCREENSHOT=file.png` the
//! program sets itself up as `DRAFTWORK_SHOT` says, saves the window as a PNG and closes.
//! It then saves no settings and no automatic copies.
//!
//! `DRAFTWORK_SHOT` is a list separated by `;`: `tab=1` (ribbon tab), `theme=dark` or
//! `theme=light`, `lang=en` or `lang=it`, `open=Paste` (the menu of a ribbon split button,
//! by its English label), `select=all`, `properties`, `layers`, `clear` (the command line), or a command line with its
//! inputs separated by `,` (`ZOOM,E`).

use crate::app::DraftworkApp;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct Shot {
    pub path: PathBuf,
    setup: Vec<String>,
    frames: u32,
    image: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    asked: bool,
    /// The ribbon menu to keep open.
    pub open: Option<String>,
}

impl Shot {
    pub fn from_env() -> Option<Self> {
        let path = PathBuf::from(std::env::var_os("DRAFTWORK_SCREENSHOT")?);
        let setup = std::env::var("DRAFTWORK_SHOT").unwrap_or_default().split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        Some(Self { path, setup, frames: 0, image: Default::default(), asked: false, open: None })
    }
}

impl Shot {
    /// The language it asks for.
    pub fn language(&self) -> Option<String> {
        self.setup.iter().find_map(|s| s.strip_prefix("lang=").map(str::to_string))
    }
}

/// Once a frame: the setup at the start, the picture when everything is drawn.
pub fn tick(app: &mut DraftworkApp, ctx: &egui::Context) {
    let Some(shot) = app.shot.as_mut() else { return };
    shot.frames += 1;
    ctx.request_repaint();
    if shot.frames == 20 {
        let setup = std::mem::take(&mut shot.setup);
        for s in setup {
            match s.split_once('=') {
                Some(("tab", n)) => app.ribbon_tab = n.parse().unwrap_or(0),
                Some(("theme", t)) => app.settings.theme = if t == "light" { crate::settings::UiTheme::Light } else { crate::settings::UiTheme::Dark },
                Some(("lang", l)) => app.settings.language = l.to_string(),
                Some(("open", label)) => {
                    if let Some(s) = app.shot.as_mut() {
                        s.open = Some(label.to_string());
                    }
                }
                _ => match s.as_str() {
                    "select=all" | "selectall" => app.selection = app.doc.entities().map(|e| e.id).collect(),
                    "properties" => app.settings.show_properties = true,
                    "layers" => app.show_layers = true,
                    // What was printed so far (the path of the file, for one).
                    "clear" => app.engine.history.clear(),
                    cmd => {
                        let tokens: Vec<&str> = cmd.split(',').collect();
                        app.run_macro(&tokens);
                    }
                },
            }
        }
        return;
    }
    let Some(shot) = app.shot.as_mut() else { return };
    if shot.frames == 90 && !shot.asked {
        shot.asked = true;
        let slot = shot.image.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
            if let Ok(mut s) = slot.lock() {
                *s = Some(img);
            }
        })));
    }
    let image = shot.image.lock().ok().and_then(|mut s| s.take());
    if let Some(img) = image {
        let [w, h] = img.size;
        let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
        if let Ok(f) = std::fs::File::create(&shot.path) {
            let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            if let Ok(mut wr) = enc.write_header() {
                let _ = wr.write_image_data(&rgba);
            }
        }
        std::process::exit(0);
    }
    if shot.frames > 600 {
        std::process::exit(1);
    }
}
