// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Blocks palette: the blocks of the drawing, those used last and libraries (blocks of
//! other drawings), inserted with a click, a double click or by dragging them.

use crate::app::DraftworkApp;
use crate::raster::{Raster, Style};
use crate::view::View;
use egui::{Color32, Rect, RichText, Sense, Stroke, Ui, vec2};
use draftwork_core::entity::{EntityKind, Insert};
use draftwork_core::{Document, Entity};
use draftwork_geom::{Affine2, BBox, Point2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

/// Blocks with more objects than this are not drawn in the palette.
const MAX_PREVIEW: usize = 3000;

type Loaded = Result<Box<Document>, String>;

/// A library: a drawing whose blocks can be inserted in others.
pub struct Library {
    pub path: PathBuf,
    doc: Option<Arc<Document>>,
    error: Option<String>,
    rx: Option<Receiver<Loaded>>,
}

impl Library {
    fn open(path: PathBuf) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.clone();
        std::thread::spawn(move || {
            let dwg = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dwg"));
            let r = if dwg { draftwork_dwg::read_file(&p).map(|r| r.0).map_err(|e| e.to_string()) } else { draftwork_dxf::read_file(&p).map(|r| r.0).map_err(|e| e.to_string()) };
            let _ = tx.send(r.map(Box::new));
        });
        Self { path, doc: None, error: None, rx: Some(rx) }
    }

    fn poll(&mut self) {
        let Some(r) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.rx = None;
        match r {
            Ok(d) => self.doc = Some(Arc::new(*d)),
            Err(e) => self.error = Some(e),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Current,
    Recent,
    Libraries,
}

/// State of the palette (not of the drawing).
#[derive(Default)]
pub struct BlockPalette {
    tab: Tab,
    filter: String,
    /// Blocks inserted last, with the library they come from.
    recent: Vec<(String, Option<PathBuf>)>,
    libraries: Vec<Library>,
    /// The libraries of the settings were opened.
    ready: bool,
    selected: usize,
    /// References of each block (upper-case name) in the revision they were counted.
    counts: HashMap<String, usize>,
    counted: Option<(u64, u64)>,
}

enum Act {
    /// Ask for the point, or place it there.
    Insert(String, Option<PathBuf>, Option<egui::Pos2>),
    Edit(String),
    Rename(String),
    Select(String),
}

fn named_blocks(doc: &Document) -> Vec<String> {
    let mut v: Vec<String> = doc.blocks().filter(|b| !b.is_anonymous() && !b.name.contains('|')).map(|b| b.name.clone()).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

fn count_references(doc: &Document) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    let layouts = doc.layouts.iter().filter_map(|l| doc.block(&l.block)).flat_map(|b| b.entities.iter());
    for e in doc.entities().chain(layouts) {
        if let EntityKind::Insert(i) = &e.kind {
            *m.entry(i.block.to_uppercase()).or_default() += 1;
        }
    }
    m
}

/// Paints a block of `doc` fitted into `rect`.
fn preview(app: &DraftworkApp, ui: &Ui, rect: Rect, doc: &Document, name: &str) {
    let painter = ui.painter_at(rect);
    let c = crate::theme::ui(app.settings.theme);
    painter.rect_filled(rect, 4.0, c.input_bg);
    let Some(b) = doc.block(name) else { return };
    let nested: usize = b
        .entities
        .iter()
        .map(|e| if let EntityKind::Insert(i) = &e.kind { doc.block(&i.block).map_or(0, |n| n.entities.len()) } else { 1 })
        .sum();
    if nested > MAX_PREVIEW {
        crate::icons::paint(&painter, Rect::from_center_size(rect.center(), vec2(28.0, 28.0)), "block_insert", c.dark);
        return;
    }
    let ins = Entity::new(Insert::new(name, Point2::ZERO));
    let mut bb = BBox::EMPTY;
    doc.visit_world_kinds(&ins, &Affine2::IDENTITY, 0, &mut |k| bb = bb.union(&doc.kind_bbox(k)));
    if bb.is_empty() {
        return;
    }
    let mut view = View { center: bb.center(), scale: 1.0, rect: rect.shrink(5.0) };
    view.fit(&bb);
    let raster = Raster::new(&painter, &view, Style { lineweight: false, pdmode: 0, pdsize: 0.0, light_bg: !c.dark, mask: c.input_bg });
    raster.draw_entities(doc, &[ins], None);
}

/// A row of the list: preview, name and number of references.
fn row(app: &DraftworkApp, ui: &mut Ui, doc: &Document, name: &str, count: Option<usize>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        let c = crate::theme::ui(app.settings.theme);
        if resp.hovered() || resp.dragged() {
            ui.painter().rect_filled(rect, 4.0, c.hover);
        }
        preview(app, ui, Rect::from_min_size(rect.min + vec2(3.0, 3.0), vec2(ROW - 6.0, ROW - 6.0)), doc, name);
        let left = rect.left() + ROW + 4.0;
        let text = ui.painter().with_clip_rect(rect);
        text.text(egui::pos2(left, rect.center().y - if count.is_some() { 9.0 } else { 0.0 }), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), c.text);
        if let Some(n) = count {
            let label = match n {
                0 => t!("not used").to_string(),
                _ => tf!("{} references", n).to_string(),
            };
            text.text(egui::pos2(left, rect.center().y + 9.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(11.0), c.text_dim);
        }
        if resp.dragged() {
            // The name follows the cursor towards the drawing.
            if let Some(p) = ui.ctx().pointer_interact_pos() {
                let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::NULL.with("block_drag"));
                let painter = ui.ctx().layer_painter(layer);
                let size = vec2(64.0, 64.0);
                let r = Rect::from_min_size(p + vec2(10.0, 10.0), size);
                painter.rect_stroke(r, 4.0, Stroke::new(1.0, crate::theme::ACCENT), egui::StrokeKind::Inside);
                painter.text(r.center(), egui::Align2::CENTER_CENTER, name.chars().take(10).collect::<String>(), egui::FontId::proportional(11.0), Color32::GRAY);
            }
        }
    }
    resp
}

const ROW: f32 = 58.0;

/// The actions of a row; `lib` is the library of the block (`None`: this drawing).
fn row_actions(resp: &egui::Response, name: &str, lib: Option<&Path>, current: bool, canvas: Rect, act: &mut Option<Act>) {
    let insert = |at| Act::Insert(name.to_string(), lib.map(Path::to_path_buf), at);
    if resp.clicked() {
        *act = Some(insert(None));
    }
    if resp.drag_stopped()
        && let Some(p) = resp.ctx.pointer_interact_pos().filter(|p| canvas.contains(*p))
    {
        *act = Some(insert(Some(p)));
    }
    resp.context_menu(|ui| {
        if ui.button(t!("Insert")).clicked() {
            *act = Some(insert(None));
            ui.close();
        }
        if current {
            if ui.button(t!("Edit in the block editor")).clicked() {
                *act = Some(Act::Edit(name.to_string()));
                ui.close();
            }
            if ui.button(t!("Rename")).clicked() {
                *act = Some(Act::Rename(name.to_string()));
                ui.close();
            }
            if ui.button(t!("Select the references")).clicked() {
                *act = Some(Act::Select(name.to_string()));
                ui.close();
            }
        }
    });
}

pub fn show(app: &mut DraftworkApp, ui: &mut Ui) {
    if !app.settings.show_blocks {
        return;
    }
    let mut st = std::mem::take(&mut app.block_palette);
    if !st.ready {
        st.ready = true;
        st.libraries = app.settings.block_libs.split('|').filter(|s| !s.is_empty()).map(|s| Library::open(PathBuf::from(s))).collect();
    }
    for l in &mut st.libraries {
        l.poll();
        if l.rx.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
    let rev = (app.doc.uid(), app.doc.revision());
    if st.counted != Some(rev) {
        st.counted = Some(rev);
        st.counts = count_references(&app.doc);
    }
    let canvas = app.view.rect;
    let mut act: Option<Act> = None;
    egui::Panel::right("blocks_palette").resizable(true).default_size(250.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("Blocks")).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("✕").on_hover_text(t!("Close")).clicked() {
                    app.settings.show_blocks = false;
                }
            });
        });
        ui.horizontal(|ui| {
            for (t, label) in [(Tab::Current, "Drawing"), (Tab::Recent, "Recent"), (Tab::Libraries, "Libraries")] {
                if ui.selectable_label(st.tab == t, t!(label)).clicked() {
                    st.tab = t;
                }
            }
        });
        ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(t!("Filter by name")).desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            ui.label(t!("Scale:"));
            ui.add(egui::DragValue::new(&mut app.engine.vars.insert_scale).speed(0.05).range(0.0001..=1e6));
            ui.label(t!("Rotation:"));
            ui.add(egui::DragValue::new(&mut app.engine.vars.insert_rotation).speed(1.0).suffix("°"));
        });
        ui.separator();
        let filter = st.filter.to_lowercase();
        let pass = |n: &String| filter.is_empty() || n.to_lowercase().contains(&filter);
        match st.tab {
            Tab::Current => {
                let names: Vec<String> = named_blocks(&app.doc).into_iter().filter(pass).collect();
                if names.is_empty() {
                    ui.label(RichText::new(t!("The drawing contains no blocks. Use BLOCK to create one.")).weak());
                }
                egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, names.len(), |ui, range| {
                    for n in &names[range] {
                        let r = row(app, ui, &app.doc, n, Some(st.counts.get(&n.to_uppercase()).copied().unwrap_or(0)));
                        row_actions(&r, n, None, true, canvas, &mut act);
                    }
                });
            }
            Tab::Recent => {
                let list: Vec<(String, Option<PathBuf>)> = st.recent.iter().filter(|(n, _)| pass(n)).cloned().collect();
                if list.is_empty() {
                    ui.label(RichText::new(t!("The blocks inserted from this palette are listed here.")).weak());
                }
                egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, list.len(), |ui, range| {
                    for (n, lib) in &list[range] {
                        // From the drawing when it has the block, otherwise from its library.
                        let here = app.doc.block(n).is_some();
                        let doc = st.libraries.iter().find(|l| Some(&l.path) == lib.as_ref()).and_then(|l| l.doc.clone());
                        let r = match &doc {
                            _ if here => row(app, ui, &app.doc, n, None),
                            Some(d) => row(app, ui, d, n, None),
                            None => continue,
                        };
                        row_actions(&r, n, if here { None } else { lib.as_deref() }, here, canvas, &mut act);
                    }
                });
            }
            Tab::Libraries => libraries(app, ui, &mut st, &pass, canvas, &mut act),
        }
    });
    if let Some(Act::Insert(name, lib, _)) = &act {
        st.recent.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        st.recent.insert(0, (name.clone(), lib.clone()));
        st.recent.truncate(30);
    }
    let source = match &act {
        Some(Act::Insert(_, Some(p), _)) => st.libraries.iter().find(|l| l.path == *p).and_then(|l| l.doc.clone()),
        _ => None,
    };
    app.block_palette = st;
    if let Some(a) = act {
        run(app, a, source);
    }
}

fn libraries(app: &mut DraftworkApp, ui: &mut Ui, st: &mut BlockPalette, pass: &dyn Fn(&String) -> bool, canvas: Rect, act: &mut Option<Act>) {
    let mut changed = false;
    ui.horizontal(|ui| {
        let label = |l: &Library| l.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        st.selected = st.selected.min(st.libraries.len().saturating_sub(1));
        let text = st.libraries.get(st.selected).map(label).unwrap_or_else(|| t!("No library").to_string());
        egui::ComboBox::from_id_salt("block_library").width(ui.available_width() - 70.0).selected_text(text).show_ui(ui, |ui| {
            for (i, l) in st.libraries.iter().enumerate() {
                ui.selectable_value(&mut st.selected, i, label(l)).on_hover_text(l.path.display().to_string());
            }
        });
        if ui.button("+").on_hover_text(t!("Add a drawing as a library")).clicked()
            && let Some(p) = crate::files::pick_open()
        {
            match st.libraries.iter().position(|l| l.path == p) {
                Some(i) => st.selected = i,
                None => {
                    st.libraries.push(Library::open(p));
                    st.selected = st.libraries.len() - 1;
                    changed = true;
                }
            }
        }
        if ui.add_enabled(!st.libraries.is_empty(), egui::Button::new("−")).on_hover_text(t!("Remove the library from the list (the file stays)")).clicked() {
            st.libraries.remove(st.selected);
            changed = true;
        }
    });
    if changed {
        app.settings.block_libs = st.libraries.iter().map(|l| l.path.to_string_lossy().into_owned()).collect::<Vec<_>>().join("|");
        app.settings.save();
    }
    let Some(l) = st.libraries.get(st.selected) else {
        ui.label(RichText::new(t!("Add a DWG or DXF drawing: its blocks can be inserted in this one.")).weak());
        return;
    };
    if let Some(e) = &l.error {
        ui.colored_label(Color32::from_rgb(220, 90, 70), e);
    }
    let Some(doc) = l.doc.clone() else {
        if l.rx.is_some() {
            ui.spinner();
        }
        return;
    };
    let names: Vec<String> = named_blocks(&doc).into_iter().filter(|n| pass(n) && doc.block(n).is_some_and(|b| b.xref.is_none())).collect();
    let path = l.path.clone();
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, names.len(), |ui, range| {
        for n in &names[range] {
            let r = row(app, ui, &doc, n, None);
            row_actions(&r, n, Some(&path), false, canvas, act);
        }
    });
}

fn run(app: &mut DraftworkApp, act: Act, source: Option<Arc<Document>>) {
    match act {
        Act::Insert(name, lib, at) => {
            if app.in_block_editor() && app.block_edit.as_ref().is_some_and(|b| b.name.eq_ignore_ascii_case(&name)) {
                app.engine.print("A block cannot contain itself.");
                return;
            }
            let tol = app.pick_tol();
            app.engine.cancel(&mut app.doc, &mut app.selection, tol);
            if let (Some(_), Some(src)) = (&lib, &source) {
                app.doc.begin("INSERT");
                let copied = draftwork_commands::blocks::import_block(&mut app.doc, src, &name);
                app.doc.commit();
                if !copied {
                    app.engine.print(tf!("\"{}\" is already in the drawing: its definition is used.", name));
                }
            }
            match at {
                None => app.run_macro(&["INSERTCMD", &name]),
                Some(p) => {
                    let p = app.view.s2w(p);
                    app.run_macro(&["INSERTCMD", &name]);
                    let tol = app.pick_tol();
                    app.engine.point(p, &mut app.doc, &mut app.selection, tol);
                }
            }
        }
        Act::Edit(name) => app.open_block_editor(&name),
        Act::Rename(name) => app.run_macro(&["RENAME", "B", &name]),
        Act::Select(name) => {
            let ids: Vec<_> = app
                .doc
                .entities()
                .filter(|e| app.doc.is_visible(e) && matches!(&e.kind, EntityKind::Insert(i) if i.block.eq_ignore_ascii_case(&name)))
                .map(|e| e.id)
                .collect();
            app.engine.print(tf!("{} found", ids.len()));
            app.selection = ids;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_and_references() {
        let mut d = Document::new();
        for n in ["b", "A", "*U1", "x|y"] {
            d.insert_block(draftwork_core::Block::new(n, Point2::ZERO));
        }
        d.add(Entity::new(Insert::new("a", Point2::ZERO)));
        d.add(Entity::new(Insert::new("A", Point2::ZERO)));
        assert_eq!(named_blocks(&d), ["A", "b"]);
        assert_eq!(count_references(&d).get("A"), Some(&2));
    }
}
