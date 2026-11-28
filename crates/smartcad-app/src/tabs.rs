//! Multiple open drawings (file tabs), autosave and crash recovery.
//!
//! The active drawing lives in the `SmartCadApp` fields (`doc`, `view`, ...); the other
//! drawings are parked in `tabs`, where the slot of the active one is a placeholder.

use crate::app::SmartCadApp;
use crate::theme;
use crate::view::View;
use egui::{Align2, FontId, Frame, Margin, Rect, Sense, Stroke, Ui, vec2};
use smartcad_core::{Document, EntityId};
use smartcad_geom::Point2;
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

impl SmartCadApp {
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
        if self.doc.modified && self.doc.revision() != self.autosaved_rev && self.doc.entity_count() > 0 {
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
    Some(base.join("SmartCAD").join("autosave"))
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
    smartcad_dxf::write_file(doc, &p).is_ok()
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
pub fn show_bar(app: &mut SmartCadApp, ui: &mut Ui) {
    let c = theme::ui(app.settings.theme);
    let mut switch = None;
    let mut close = None;
    let mut new = false;
    egui::Panel::top("doc_tabs")
        .resizable(false)
        .frame(Frame::NONE.fill(c.title).inner_margin(Margin { left: 6, right: 6, top: 3, bottom: 0 }))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for i in 0..app.tab_count() {
                    let (title, modified) = app.tab_title(i);
                    let active = i == app.active_tab;
                    let label = if modified { format!("{title} *") } else { title };
                    let font = FontId::proportional(12.5);
                    let w = ui.painter().layout_no_wrap(label.clone(), font.clone(), c.text).size().x + 52.0;
                    let (rect, resp) = ui.allocate_exact_size(vec2(w.min(260.0), 26.0), Sense::click());
                    let radius = egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 };
                    let fill = if active { theme::ui(app.settings.theme).panel } else if resp.hovered() { c.hover.gamma_multiply(0.6) } else { c.title };
                    ui.painter().rect_filled(rect, radius, fill);
                    if active {
                        ui.painter().rect_filled(Rect::from_min_size(rect.min + vec2(3.0, 0.0), vec2(rect.width() - 6.0, 2.0)), 1.0, theme::ACCENT);
                    }
                    crate::icons::paint(ui.painter(), Rect::from_min_size(rect.min + vec2(6.0, 5.0), vec2(16.0, 16.0)), "app", c.dark);
                    let text_col = if active { c.text } else { c.text_dim };
                    ui.painter().with_clip_rect(rect.shrink2(vec2(26.0, 0.0))).text(rect.left_center() + vec2(26.0, 1.0), Align2::LEFT_CENTER, &label, font, text_col);
                    let xr = Rect::from_center_size(rect.right_center() - vec2(12.0, -1.0), vec2(16.0, 16.0));
                    let xresp = ui.interact(xr, ui.make_persistent_id(("tab_close", i)), Sense::click());
                    if xresp.hovered() {
                        ui.painter().rect_filled(xr, 3.0, egui::Color32::from_rgb(200, 60, 60));
                    }
                    if resp.hovered() || active || xresp.hovered() {
                        let s = Stroke::new(1.2, if xresp.hovered() { egui::Color32::WHITE } else { text_col });
                        ui.painter().line_segment([xr.center() - vec2(4.0, 4.0), xr.center() + vec2(4.0, 4.0)], s);
                        ui.painter().line_segment([xr.center() + vec2(-4.0, 4.0), xr.center() + vec2(4.0, -4.0)], s);
                    }
                    if xresp.clicked() {
                        close = Some(i);
                    } else if resp.clicked() {
                        switch = Some(i);
                    }
                    resp.on_hover_text(app_tab_tooltip(app, i));
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect.shrink(2.0), 4.0, c.hover);
                }
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(18.0), c.text);
                if resp.on_hover_text(t!("New drawing (Ctrl+N)")).clicked() {
                    new = true;
                }
            });
        });
    if let Some(i) = switch {
        app.switch_tab(i);
    }
    if let Some(i) = close {
        app.switch_tab(i);
        app.request_pending(crate::app::Pending::Close);
    }
    if new {
        app.open_in_tab(Document::new());
    }
}

fn app_tab_tooltip(app: &SmartCadApp, i: usize) -> String {
    let doc = if i == app.active_tab { &app.doc } else { &app.tabs[i].doc };
    match &doc.file_path {
        Some(p) => p.display().to_string(),
        None => "Drawing not saved yet".into(),
    }
}

/// Recovery window for autosave files left by a previous session.
pub fn show_recovery(app: &mut SmartCadApp, ctx: &egui::Context) {
    if app.recovery.is_empty() {
        return;
    }
    let mut open = true;
    let mut action: Option<(usize, bool)> = None;
    crate::dialogs::centered(egui::Window::new(t!("🛟 Drawing Recovery")).open(&mut open).collapsible(false), ctx, "recovery").show(ctx, |ui| {
        ui.label(t!("SmartCAD was not closed properly. These automatic save copies are available:"));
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
            match smartcad_dxf::read_file(&p) {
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
