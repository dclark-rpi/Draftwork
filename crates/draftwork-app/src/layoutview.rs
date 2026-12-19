// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Paper space layouts: tabs, layout management, editing of the paper space and
//! drawing of the sheet with the model seen through the viewports.
//!
//! While a layout is active, `app.doc` holds its paper space as a document of its
//! own (see `Document::extract_space`), so every command, selection, snap and undo
//! works on the paper as in the model; the drawing with the model space is kept in
//! `app.model_doc` and the paper space is stored back when leaving the layout.

use crate::app::DraftworkApp;
use crate::raster::{Raster, RenderCache, Style};
use crate::view::View;
use egui::{Color32, Painter, Rect, RichText, Stroke, Ui, pos2, vec2};
use draftwork_core::entity::{Layout, Viewport};
use draftwork_core::{Document, Entity, EntityId, EntityKind};
use draftwork_geom::{BBox, Point2};
use std::borrow::Cow;

/// Paper sizes offered for the layouts (name, width, height in mm, landscape).
const SHEETS: [(&str, f64, f64); 5] = [("A4", 297.0, 210.0), ("A3", 420.0, 297.0), ("A2", 594.0, 420.0), ("A1", 841.0, 594.0), ("A0", 1189.0, 841.0)];

impl DraftworkApp {
    /// True while a paper space layout is being edited.
    pub fn in_layout(&self) -> bool {
        self.model_doc.is_some() || self.mspace.is_some()
    }

    /// The document with the model space.
    pub fn model(&self) -> &Document {
        self.model_doc.as_ref().unwrap_or(&self.doc)
    }

    fn layout_block(&self) -> Option<String> {
        self.layout_block_of(None)
    }

    /// Block of the active layout, read from `paper` (or from `doc`).
    fn layout_block_of(&self, paper: Option<&Document>) -> Option<String> {
        let d = paper.unwrap_or(&self.doc);
        self.active_layout.and_then(|i| d.layouts.get(i)).map(|l| l.block.clone())
    }

    /// The whole drawing: the model with the paper space being edited stored back.
    pub fn full_document(&self) -> Cow<'_, Document> {
        if let Some(d) = self.outer_with_block() {
            return Cow::Owned(d);
        }
        // A viewport is active: the model is `doc`, the paper space waits in `mspace`.
        if let (Some(ms), Some(b)) = (&self.mspace, self.layout_block_of(self.mspace.as_ref().map(|m| &m.paper))) {
            let mut d = self.doc.clone();
            d.merge_space(&b, &ms.paper);
            d.file_path = ms.paper.file_path.clone();
            d.display_name = ms.paper.display_name.clone();
            d.modified = self.doc.modified || ms.paper.modified;
            return Cow::Owned(d);
        }
        match (&self.model_doc, self.layout_block()) {
            (Some(m), Some(b)) => {
                let mut d = m.clone();
                d.merge_space(&b, &self.doc);
                d.file_path = self.doc.file_path.clone();
                d.display_name = self.doc.display_name.clone();
                d.modified = self.doc.modified;
                Cow::Owned(d)
            }
            _ => Cow::Borrowed(&self.doc),
        }
    }

    /// Makes layout `i` active for editing (its paper space becomes the document).
    pub fn enter_layout(&mut self, i: usize) {
        if self.in_block_editor() {
            self.engine.print("Close the block editor first (BCLOSE).");
            return;
        }
        if self.refedit_open() {
            return;
        }
        self.leave_layout();
        let Some(l) = self.doc.layouts.get(i).cloned() else { return };
        let tol = self.pick_tol();
        self.engine.cancel(&mut self.doc, &mut self.selection, tol);
        if self.doc.block(&l.block).is_none() {
            self.doc.insert_block(draftwork_core::Block::new(&l.block, Point2::ZERO));
        }
        let mut paper = self.doc.extract_space(&l.block);
        paper.modified = self.doc.modified;
        // The UCS is the one of the model space: the paper is drawn in world coordinates.
        paper.header.ucs = draftwork_core::Ucs::WORLD;
        let model = std::mem::replace(&mut self.doc, paper);
        self.model_doc = Some(model);
        self.model_view = self.view;
        self.active_layout = Some(i);
        self.update_paper_info();
        self.selection.clear();
        self.grip = None;
        fit_paper(self);
        self.cache.invalidate();
        self.model_cache.invalidate();
    }

    /// Goes back to the model space storing the edited paper space. Returns the layout left.
    pub fn leave_layout(&mut self) -> Option<usize> {
        self.exit_mspace();
        let block = self.layout_block();
        let model = self.model_doc.take()?;
        let tol = self.pick_tol();
        self.engine.cancel(&mut self.doc, &mut self.selection, tol);
        let i = self.active_layout.take();
        let paper = std::mem::replace(&mut self.doc, model);
        self.engine.vars.paper = None;
        if let Some(b) = block {
            self.doc.merge_space(&b, &paper);
        }
        self.doc.file_path = paper.file_path;
        self.doc.display_name = paper.display_name;
        self.doc.modified = paper.modified;
        let rect = self.view.rect;
        self.paper_view = self.view;
        self.view = self.model_view;
        self.view.rect = rect;
        self.selection.clear();
        self.grip = None;
        self.cache.invalidate();
        i
    }

    /// Sheet size and model extents for the paper space commands (MVIEW).
    pub fn update_paper_info(&mut self) {
        let sheet = self.active_layout.and_then(|i| self.doc.layouts.get(i)).map(|l| (l.paper_width, l.paper_height));
        self.engine.vars.paper = match (sheet, &self.model_doc) {
            (Some((width, height)), Some(m)) => Some(draftwork_commands::PaperInfo { width, height, model_extents: m.extents() }),
            _ => None,
        };
    }

    /// Adds a new A3 landscape layout and makes it active.
    pub fn new_layout(&mut self) {
        let back = self.leave_layout();
        let _ = back;
        let mut n = self.doc.layouts.len() + 1;
        while self.doc.layouts.iter().any(|l| l.name.eq_ignore_ascii_case(&format!("Layout{n}"))) {
            n += 1;
        }
        let mut k = 0;
        while self.doc.block(&format!("*Paper_Space{k}")).is_some() || self.doc.layouts.iter().any(|l| l.block.eq_ignore_ascii_case(&format!("*Paper_Space{k}"))) {
            k += 1;
        }
        let block = if self.doc.layouts.iter().any(|l| l.block.eq_ignore_ascii_case("*Paper_Space")) { format!("*Paper_Space{k}") } else { "*Paper_Space".to_string() };
        self.doc.insert_block(draftwork_core::Block::new(&block, Point2::ZERO));
        let tab_order = self.doc.layouts.iter().map(|l| l.tab_order).max().unwrap_or(0) + 1;
        self.doc.layouts.push(Layout { name: format!("Layout{n}"), block, paper_width: 420.0, paper_height: 297.0, tab_order });
        self.doc.modified = true;
        let i = self.doc.layouts.len() - 1;
        self.engine.print(tf!("Layout \"{}\" created.", self.doc.layouts[i].name));
        self.enter_layout(i);
    }

    /// Deletes layout `i` and its paper space.
    pub fn delete_layout(&mut self, i: usize) {
        self.leave_layout();
        if i >= self.doc.layouts.len() {
            return;
        }
        let l = self.doc.layouts.remove(i);
        self.doc.remove_block(&l.block);
        self.doc.modified = true;
        self.engine.print(tf!("Layout \"{}\" deleted.", l.name));
    }

    /// Renames layout `i` (names are unique, case insensitive).
    pub fn rename_layout(&mut self, i: usize, name: &str) {
        let name = name.trim();
        let taken = self.doc.layouts.iter().enumerate().any(|(j, l)| j != i && l.name.eq_ignore_ascii_case(name));
        if name.is_empty() || name.eq_ignore_ascii_case("Model") || taken {
            self.engine.print("Invalid or already existing layout name.");
            return;
        }
        if let Some(l) = self.doc.layouts.get_mut(i) {
            l.name = name.to_string();
            self.doc.modified = true;
        }
    }

    /// Changes the sheet of layout `i`.
    pub fn set_layout_paper(&mut self, i: usize, w: f64, h: f64) {
        if let Some(l) = self.doc.layouts.get_mut(i) {
            l.paper_width = w;
            l.paper_height = h;
            self.doc.modified = true;
        }
        if self.active_layout == Some(i) {
            fit_paper(self);
            self.update_paper_info();
        }
    }
}

/// Model/Layout tabs (shown in the status bar, as in AutoCAD), with the layout menu.
pub fn tabs(app: &mut DraftworkApp, ui: &mut Ui) {
    enum Action {
        Select(Option<usize>),
        New,
        Delete(usize),
        Rename(usize),
        Paper(usize, f64, f64),
    }
    let mut action = None;
    if ui.selectable_label(app.active_layout.is_none(), RichText::new(t!("Model")).size(11.5).strong()).clicked() {
        action = Some(Action::Select(None));
    }
    for (i, l) in app.doc.layouts.iter().enumerate() {
        let resp = ui.selectable_label(app.active_layout == Some(i), RichText::new(&l.name).size(11.5)).on_hover_text(format!("{} × {} mm", l.paper_width, l.paper_height));
        if resp.clicked() {
            action = Some(Action::Select(Some(i)));
        }
        resp.context_menu(|ui| {
            if crate::icons::menu_item(ui, "layers", "New layout", "").clicked() {
                action = Some(Action::New);
                ui.close();
            }
            if crate::icons::menu_item(ui, "text", "Rename", "").clicked() {
                action = Some(Action::Rename(i));
                ui.close();
            }
            if crate::icons::menu_item(ui, "erase", "Delete", "").clicked() {
                action = Some(Action::Delete(i));
                ui.close();
            }
            ui.separator();
            ui.label(RichText::new(t!("Paper size")).strong());
            for (name, w, h) in SHEETS {
                if ui.button(format!("{name} {}  ({w} × {h})", t!("landscape"))).clicked() {
                    action = Some(Action::Paper(i, w, h));
                    ui.close();
                }
                if ui.button(format!("{name} {}  ({h} × {w})", t!("portrait"))).clicked() {
                    action = Some(Action::Paper(i, h, w));
                    ui.close();
                }
            }
        });
    }
    if ui.small_button("+").on_hover_text(t!("New layout")).clicked() {
        action = Some(Action::New);
    }
    // Rename: small inline editor kept in egui memory.
    let rename_id = egui::Id::NULL.with("layout_rename");
    if let Some((i, mut text)) = ui.data_mut(|d| d.get_temp::<(usize, String)>(rename_id)) {
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(90.0));
        r.request_focus();
        if r.lost_focus() || ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
            ui.data_mut(|d| d.remove::<(usize, String)>(rename_id));
            if !ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
                app.rename_layout(i, &text);
            }
        } else {
            ui.data_mut(|d| d.insert_temp(rename_id, (i, text)));
        }
    }
    match action {
        Some(Action::Select(s)) if s != app.active_layout => match s {
            Some(i) => app.enter_layout(i),
            None => {
                app.leave_layout();
            }
        },
        Some(Action::New) => app.new_layout(),
        Some(Action::Delete(i)) => app.delete_layout(i),
        Some(Action::Rename(i)) => {
            let name = app.doc.layouts.get(i).map(|l| l.name.clone()).unwrap_or_default();
            ui.data_mut(|d| d.insert_temp(rename_id, (i, name)));
        }
        Some(Action::Paper(i, w, h)) => app.set_layout_paper(i, w, h),
        _ => {}
    }
}

/// Fits the view of the active layout to its sheet and viewports.
pub fn fit_paper(app: &mut DraftworkApp) {
    let Some(l) = app.active_layout.and_then(|i| app.doc.layouts.get(i)) else { return };
    let mut bb = BBox::new(Point2::ZERO, Point2::new(l.paper_width, l.paper_height));
    if app.in_layout() {
        bb = bb.union(&app.doc.extents());
    }
    app.paper_view.rect = app.view.rect;
    app.paper_view.fit(&bb.inflate(bb.width().max(bb.height()) * 0.03));
    if app.in_layout() {
        app.view = app.paper_view;
    }
}

/// Background of the paper space: sheet, printable area and the model seen through
/// the viewports. Called by the canvas before the paper space entities.
pub fn draw_sheet(app: &mut DraftworkApp, painter: &Painter) {
    let Some(layout) = app.active_layout.and_then(|i| app.doc.layouts.get(i)).cloned() else { return };
    let rect = app.view.rect;
    painter.rect_filled(rect, 0.0, Color32::from_rgb(70, 76, 86));
    let pv = app.view;
    let sheet = Rect::from_two_pos(pv.w2s(Point2::ZERO), pv.w2s(Point2::new(layout.paper_width, layout.paper_height)));
    painter.rect_filled(sheet.translate(vec2(5.0, 5.0)), 0.0, Color32::from_black_alpha(90));
    painter.rect_filled(sheet, 0.0, Color32::WHITE);
    let m = (10.0 * pv.scale) as f32;
    let printable = sheet.shrink(m);
    let pts = [printable.left_top(), printable.right_top(), printable.right_bottom(), printable.left_bottom(), printable.left_top()];
    painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, Color32::from_rgb(180, 180, 190)), 4.0, 3.0));
    let viewports: Vec<Entity> = app.doc.entities().filter(|e| matches!(&e.kind, EntityKind::Viewport(v) if v.id > 1)).cloned().collect();
    let Some(model) = app.model_doc.as_ref() else { return };
    let style = Style { lineweight: app.settings.lineweight, pdmode: model.header.pdmode, pdsize: model.header.pdsize, light_bg: true, mask: Color32::WHITE };
    if app.gpu {
        draw_viewports_gpu(painter, &pv, &viewports, model, &mut app.model_cache, (&mut app.model_scene, &mut app.model_scene_key), rect, style, crate::gpu::Slot::VIEWPORTS);
    } else {
        draw_viewports(painter, &pv, &viewports, model, &mut app.model_cache, rect, style);
    }
}

/// The view of the model inside a viewport, with its screen rectangle.
fn viewport_view(pv: &View, e: &Entity) -> Option<View> {
    let EntityKind::Viewport(vp) = &e.kind else { return None };
    if vp.id <= 1 || vp.width <= 0.0 || vp.height <= 0.0 {
        return None;
    }
    let c = vp.corners();
    let vr = Rect::from_two_pos(pv.w2s(c[0]), pv.w2s(c[2]));
    Some(View { center: vp.view_center, scale: pv.scale * vp.scale(), rect: vr })
}

/// Entities of the model on the layers frozen in `v`, sorted.
pub fn frozen_ids(model: &Document, v: &Viewport) -> Vec<EntityId> {
    if v.frozen_layers.is_empty() {
        return vec![];
    }
    let mut ids: Vec<EntityId> = model.entities().filter(|e| v.is_frozen(&e.layer)).map(|e| e.id).collect();
    ids.sort();
    ids
}

/// The overlay items of the cache, without those of the entities in `skip` (sorted).
pub fn overlay_except(cache: &RenderCache, skip: &[EntityId]) -> Vec<(u32, u32)> {
    if skip.is_empty() {
        return cache.overlay.clone();
    }
    cache.overlay.iter().filter(|(e, _)| skip.binary_search(&cache.entries[*e as usize].id).is_err()).copied().collect()
}

/// Screen rectangle around the outline of a viewport (its clipping polygon or its
/// rectangle).
pub fn outline_rect(pv: &View, v: &Viewport) -> Rect {
    let pts: Vec<egui::Pos2> = v.outline().iter().map(|p| pv.w2s(*p)).collect();
    Rect::from_points(&pts)
}

/// Fills a polygon given in screen points (any shape: triangulated).
pub fn fill_polygon(painter: &Painter, pts: &[egui::Pos2], color: Color32) {
    let ring: Vec<Point2> = pts.iter().map(|p| Point2::new(p.x as f64, p.y as f64)).collect();
    fill_rings(painter, &[ring], color);
}

fn fill_rings(painter: &Painter, rings: &[Vec<Point2>], color: Color32) {
    let (verts, tris) = draftwork_geom::triangulate::triangulate(rings);
    let mut mesh = egui::epaint::Mesh::default();
    for v in &verts {
        mesh.colored_vertex(pos2(v.x as f32, v.y as f32), color);
    }
    for t in &tris {
        mesh.add_triangle(t[0], t[1], t[2]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Covers with `color` the part of the viewport's outline rectangle that is outside
/// its clipping polygon (the model drawn there is hidden). Nothing for rectangular
/// viewports.
pub fn mask_outside_clip(painter: &Painter, pv: &View, v: &Viewport, clip: Rect, color: Color32) {
    let Some(poly) = v.clip.as_ref().filter(|c| c.len() >= 3) else { return };
    let a = outline_rect(pv, v).expand(2.0).intersect(clip);
    if !a.is_positive() {
        return;
    }
    let outer = vec![Point2::new(a.min.x as f64, a.min.y as f64), Point2::new(a.max.x as f64, a.min.y as f64), Point2::new(a.max.x as f64, a.max.y as f64), Point2::new(a.min.x as f64, a.max.y as f64)];
    let inner: Vec<Point2> = poly
        .iter()
        .map(|p| {
            let s = pv.w2s(*p);
            Point2::new(s.x as f64, s.y as f64)
        })
        .collect();
    fill_rings(&painter.with_clip_rect(a), &[outer, inner], color);
}

/// [`draw_viewports`] on the GPU: the model is built once (at the scale of the most
/// enlarged viewport) and every viewport draws it with its own view.
#[allow(clippy::too_many_arguments)]
pub fn draw_viewports_gpu(
    painter: &Painter,
    pv: &View,
    entities: &[Entity],
    model: &Document,
    cache: &mut RenderCache,
    scene: (&mut Option<std::sync::Arc<crate::gpu::Scene>>, &mut Option<crate::gpu::SceneKey>),
    clip: Rect,
    style: Style,
    slot_base: usize,
) {
    let mut vps: Vec<(View, &Viewport)> = entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(vp) => Some((viewport_view(pv, e)?, vp)),
            _ => None,
        })
        .collect();
    // Clipped viewports first: their masks then never hide the other viewports.
    vps.sort_by_key(|(_, vp)| vp.clip.is_none());
    let Some(finest) = vps.iter().map(|(v, _)| v).max_by(|a, b| a.scale.total_cmp(&b.scale)) else { return };
    cache.update(model, finest, Some(painter.ctx()));
    // The model seen through viewports changes rarely: the scene follows every change.
    let key = crate::gpu::SceneKey { generation: cache.generation, lineweight: style.lineweight, light_bg: style.light_bg, mask: style.mask };
    if *scene.1 != Some(key) || scene.0.is_none() {
        *scene.0 = Some(std::sync::Arc::new(crate::gpu::Scene::build(cache, &style)));
        *scene.1 = Some(key);
    }
    let Some(s) = scene.0.clone() else { return };
    let ppp = painter.ctx().pixels_per_point();
    for (i, (mv, vp)) in vps.iter().enumerate() {
        let area = outline_rect(pv, vp);
        let clipped = painter.with_clip_rect(area.intersect(clip));
        let raster = Raster::new(&clipped, mv, style);
        let frozen = frozen_ids(model, vp);
        raster.draw_images(cache, &frozen);
        clipped.add(crate::gpu::Draw::new(s.clone(), mv, ppp).slot(crate::gpu::Slot(slot_base + i)).without(&frozen).shape(area));
        raster.draw_overlay(cache, &overlay_except(cache, &frozen));
        mask_outside_clip(painter, pv, vp, clip, style.mask);
    }
}

/// Draws the model seen through the viewports among `entities`.
pub fn draw_viewports(painter: &Painter, pv: &View, entities: &[Entity], model: &Document, cache: &mut RenderCache, clip: Rect, style: Style) {
    // Clipped viewports first (see `draw_viewports_gpu`).
    let mut entities: Vec<&Entity> = entities.iter().collect();
    entities.sort_by_key(|e| !matches!(&e.kind, EntityKind::Viewport(v) if v.clip.is_some()));
    for e in entities {
        let EntityKind::Viewport(vp) = &e.kind else { continue };
        if vp.id <= 1 || vp.width <= 0.0 || vp.height <= 0.0 {
            continue;
        }
        let c = vp.corners();
        let vr = Rect::from_two_pos(pv.w2s(c[0]), pv.w2s(c[2]));
        let mv = View { center: vp.view_center, scale: pv.scale * vp.scale(), rect: vr };
        let clipped = painter.with_clip_rect(outline_rect(pv, vp).intersect(clip));
        cache.update(model, &mv, None);
        Raster::new(&clipped, &mv, style).draw_cache(cache, &frozen_ids(model, vp));
        cache.invalidate();
        mask_outside_clip(painter, pv, vp, clip, style.mask);
    }
}

/// Draws a whole layout (model through the viewports, then the paper space entities)
/// with the paper view `pv`; used by the plot preview.
pub fn draw_layout_content(app: &mut DraftworkApp, painter: &Painter, pv: &View, layout: &Layout, clip: Rect, lineweight: bool) {
    // Paper entities: the live paper space when this layout is being edited.
    let live = app.mspace.as_ref().map(|m| &m.paper).unwrap_or(&app.doc);
    let paper: Vec<Entity> = if app.in_layout() && app.layout_block_of(Some(live)).is_some_and(|b| b.eq_ignore_ascii_case(&layout.block)) {
        live.entities().cloned().collect()
    } else {
        app.model().block(&layout.block).map(|b| b.entities.clone()).unwrap_or_default()
    };
    let model = app.model_doc.take();
    let mdoc = model.as_ref().unwrap_or(&app.doc);
    let style = Style { lineweight, pdmode: mdoc.header.pdmode, pdsize: mdoc.header.pdsize, light_bg: true, mask: Color32::WHITE };
    if app.gpu {
        draw_viewports_gpu(painter, pv, &paper, mdoc, &mut app.model_cache, (&mut app.model_scene, &mut app.model_scene_key), clip, style, crate::gpu::Slot::PREVIEW);
    } else {
        draw_viewports(painter, pv, &paper, mdoc, &mut app.model_cache, clip, style);
    }
    let visible: Vec<Entity> = paper.into_iter().filter(|e| !matches!(&e.kind, EntityKind::Viewport(v) if v.id <= 1)).collect();
    Raster::new(&painter.with_clip_rect(clip), pv, style).draw_entities(mdoc, &visible, None);
    app.model_doc = model;
}
