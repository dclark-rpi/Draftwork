// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Multiple open drawings (file tabs), autosave and crash recovery.
//!
//! The active drawing lives in the `DraftworkApp` fields (`doc`, `view`, ...); the other
//! drawings are parked in `tabs`, where the slot of the active one is a placeholder.

use crate::app::DraftworkApp;
use crate::view::View;
use egui::vec2;
use draftwork_core::{Document, EntityId};
use draftwork_geom::Point2;
use std::path::PathBuf;

/// A parked drawing.
#[derive(Default)]
pub struct DocSlot {
    pub doc: Document,
    pub view: View,
    pub view_history: Vec<(Point2, f64)>,
    pub selection: Vec<EntityId>,
    /// Document revision at the last autosave.
    pub autosaved_rev: u64,
}

impl DraftworkApp {
    fn stash(&mut self) -> DocSlot {
        // The block being edited is kept: the editor closes saving it.
        self.close_block_editor(true);
        self.leave_layout();
        DocSlot {
            doc: std::mem::take(&mut self.doc),
            view: self.view,
            view_history: std::mem::take(&mut self.view_history),
            selection: std::mem::take(&mut self.selection),
            autosaved_rev: self.autosaved_rev,
        }
    }

    fn load(&mut self, s: DocSlot) {
        self.doc = s.doc;
        let rect = self.view.rect;
        self.view = s.view;
        self.view.rect = rect;
        self.view_history = s.view_history;
        self.selection = s.selection;
        self.autosaved_rev = s.autosaved_rev;
        self.grip = None;
        self.window_start = None;
        self.active_layout = None;
        self.cache.invalidate();
    }

    /// Number of open drawings.
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Title of tab `i` (the active one is read from the live document).
    pub fn tab_title(&self, i: usize) -> (String, bool) {
        if i == self.active_tab {
            (self.doc.title(), self.doc.modified)
        } else {
            (self.tabs[i].doc.title(), self.tabs[i].doc.modified)
        }
    }

    pub fn switch_tab(&mut self, i: usize) {
        if i == self.active_tab || i >= self.tabs.len() {
            return;
        }
        let tol = self.pick_tol();
        self.engine.cancel(&mut self.doc, &mut self.selection, tol);
        let cur = self.stash();
        self.tabs[self.active_tab] = cur;
        let next = std::mem::take(&mut self.tabs[i]);
        self.active_tab = i;
        self.load(next);
    }

    /// Opens a document in a new tab (or reuses an empty untouched drawing).
    pub fn open_in_tab(&mut self, mut doc: Document) {
        let reusable = self.doc.file_path.is_none() && !self.doc.modified && self.doc.entity_count() == 0;
        if doc.file_path.is_none() && doc.display_name.is_none() {
            self.untitled_counter += 1;
            doc.display_name = Some(tf!("Drawing{}.dxf", self.untitled_counter));
        }
        if reusable {
            self.set_document(doc);
            return;
        }
        let tol = self.pick_tol();
        self.engine.cancel(&mut self.doc, &mut self.selection, tol);
        let cur = self.stash();
        self.tabs[self.active_tab] = cur;
        self.tabs.push(DocSlot::default());
        self.active_tab = self.tabs.len() - 1;
        self.load(DocSlot { doc, ..Default::default() });
        self.zoom_extents_pending = true;
    }

    /// Closes the active tab (without asking: the caller handles unsaved changes).
    pub fn close_active_tab(&mut self) {
        let tol = self.pick_tol();
        self.engine.cancel(&mut self.doc, &mut self.selection, tol);
        remove_autosave(&self.doc);
        self.tabs.remove(self.active_tab);
        if self.tabs.is_empty() {
            self.tabs.push(DocSlot::default());
            self.active_tab = 0;
            self.untitled_counter += 1;
            let mut d = Document::new();
            d.display_name = Some(tf!("Drawing{}.dxf", self.untitled_counter));
            self.load(DocSlot { doc: d, ..Default::default() });
            return;
        }
        self.active_tab = self.active_tab.min(self.tabs.len() - 1);
        let next = std::mem::take(&mut self.tabs[self.active_tab]);
        self.load(next);
    }

    /// Index of the first modified drawing other than the active one.
    pub fn other_modified_tab(&self) -> Option<usize> {
        (0..self.tabs.len()).find(|&i| i != self.active_tab && self.tabs[i].doc.modified && self.tabs[i].doc.entity_count() > 0)
    }

    /// Writes autosave copies of the modified drawings every N minutes.
    pub fn autosave_tick(&mut self) {
        let mins = self.settings.autosave_minutes;
        if mins == 0 || self.now - self.last_autosave < mins as f64 * 60.0 {
            return;
        }
        self.last_autosave = self.now;
        if self.doc.refedit.is_none() && self.doc.modified && self.doc.revision() != self.autosaved_rev && self.doc.entity_count() > 0 {
            if write_autosave(&self.full_document()) {
                self.autosaved_rev = self.doc.revision();
            }
        }
        for i in 0..self.tabs.len() {
            if i == self.active_tab {
                continue;
            }
            let s = &mut self.tabs[i];
            if s.doc.modified && s.doc.revision() != s.autosaved_rev && s.doc.entity_count() > 0 && write_autosave(&s.doc) {
                s.autosaved_rev = s.doc.revision();
            }
        }
    }

    /// Removes the autosave files of every open drawing (normal exit).
    pub fn clear_autosaves(&self) {
        remove_autosave(&self.doc);
        for s in &self.tabs {
            remove_autosave(&s.doc);
        }
    }
}

// ------------------------------------------------------------------ autosave files

pub fn autosave_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA")).map(PathBuf::from)?;
    Some(base.join("Draftwork").join("autosave"))
}

fn autosave_path(doc: &Document) -> Option<PathBuf> {
    let stem: String = doc.title().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    Some(autosave_dir()?.join(format!("{stem}_{}.sv$.dxf", std::process::id())))
}

fn write_autosave(doc: &Document) -> bool {
    let Some(p) = autosave_path(doc) else { return false };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    draftwork_dxf::write_file(doc, &p).is_ok()
}

fn remove_autosave(doc: &Document) {
    if let Some(p) = autosave_path(doc) {
        let _ = std::fs::remove_file(p);
    }
}

/// Autosave files left by previous sessions (crash recovery).
pub fn orphan_autosaves() -> Vec<(PathBuf, std::time::SystemTime)> {
    let Some(dir) = autosave_dir() else { return vec![] };
    let pid = format!("_{}.sv$.dxf", std::process::id());
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<_> = rd
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".sv$.dxf") && !e.file_name().to_string_lossy().ends_with(&pid))
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?)))
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v
}

// ------------------------------------------------------------------ UI

/// File tabs bar above the drawing area (AutoCAD style).
/// Hover text of drawing tab `i`: its path.
pub fn tab_tooltip(app: &DraftworkApp, i: usize) -> String {
    let doc = if i == app.active_tab { &app.doc } else { &app.tabs[i].doc };
    match &doc.file_path {
        Some(p) => p.display().to_string(),
        None => "Drawing not saved yet".into(),
    }
}

/// Recovery window for autosave files left by a previous session.
pub fn show_recovery(app: &mut DraftworkApp, ctx: &egui::Context) {
    if app.recovery.is_empty() {
        return;
    }
    let mut open = true;
    let mut action: Option<(usize, bool)> = None;
    crate::dialogs::centered(egui::Window::new(t!("🛟 Drawing Recovery")).open(&mut open).collapsible(false), ctx, "recovery").show(ctx, |ui| {
        ui.label(t!("Draftwork was not closed properly. These automatic save copies are available:"));
        ui.add_space(6.0);
        egui::Grid::new("recovery").striped(true).num_columns(3).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
            for (i, (p, t)) in app.recovery.iter().enumerate() {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(name);
                let age = t.elapsed().map(|d| d.as_secs() / 60).unwrap_or(0);
                ui.label(tf!("{} minutes ago", age));
                ui.horizontal(|ui| {
                    if ui.button(t!("Open")).clicked() {
                        action = Some((i, true));
                    }
                    if ui.button(t!("Delete")).clicked() {
                        action = Some((i, false));
                    }
                });
                ui.end_row();
            }
        });
    });
    if let Some((i, open_it)) = action {
        let (p, _) = app.recovery.remove(i);
        if open_it {
            match draftwork_dxf::read_file(&p) {
                Ok((mut d, _)) => {
                    d.file_path = None;
                    d.display_name = Some(tf!("Recovered {}", p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()));
                    d.modified = true;
                    app.open_in_tab(d);
                    let _ = std::fs::remove_file(&p);
                }
                Err(e) => app.engine.print(tf!("Recovery error: {}", e)),
            }
        } else {
            let _ = std::fs::remove_file(&p);
        }
    }
    if !open {
        app.recovery.clear();
    }
}
