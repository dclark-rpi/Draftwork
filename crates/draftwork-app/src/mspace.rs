// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Model space inside a layout viewport (MSPACE / PSPACE), as in AutoCAD.
//!
//! While a viewport is active, `app.doc` is the model again (every command, selection,
//! snap and undo works on it) and the paper space waits in [`MSpace::paper`]. The
//! viewport entity is the source of truth of what it shows: every frame the model view
//! is derived from its view centre and height, so that the model lies exactly where the
//! viewport shows it on the sheet; zooming or panning changes the view, which is
//! written back to the viewport. The sheet does not move.

use crate::app::DraftworkApp;
use crate::raster::{Raster, Style};
use crate::view::View;
use egui::{Color32, Painter, Rect, Stroke};
use draftwork_core::entity::Viewport;
use draftwork_core::{Document, Entity, EntityId, EntityKind};
use draftwork_geom::{BBox, Point2};

/// The active viewport and the paper space it belongs to.
pub struct MSpace {
    pub viewport: EntityId,
    pub paper: Document,
    /// View of the sheet, fixed while the viewport is active.
    pub paper_view: View,
    /// Model view derived last frame (to see whether the user zoomed or panned).
    last: Option<(Point2, f64)>,
}

impl MSpace {
    /// The viewport being edited.
    pub fn active_viewport(&self) -> Option<Viewport> {
        self.viewport()
    }

    fn viewport(&self) -> Option<Viewport> {
        match self.paper.entity(self.viewport).map(|e| &e.kind) {
            Some(EntityKind::Viewport(v)) => Some(v.clone()),
            _ => None,
        }
    }

    /// Screen rectangle of the active viewport (around its clipping polygon, if any).
    pub fn screen_rect(&self) -> Option<Rect> {
        let v = self.viewport()?;
        Some(crate::layoutview::outline_rect(&self.paper_view, &v))
    }
}

/// Viewports of a paper space that show the model (the overall one, id 1, does not).
fn model_viewports(paper: &Document) -> Vec<(EntityId, Viewport)> {
    paper
        .entities()
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(v) if v.id > 1 && v.width > 0.0 && v.height > 0.0 => Some((e.id, v.clone())),
            _ => None,
        })
        .collect()
}

/// Model view showing `v` at its place on the sheet seen with `paper_view`, in a canvas
/// `rect`.
fn derived_view(v: &Viewport, paper_view: &View, rect: Rect) -> View {
    let c = v.corners();
    let vr = Rect::from_two_pos(paper_view.w2s(c[0]), paper_view.w2s(c[2]));
    let scale = paper_view.scale * v.scale();
    let (rc, vc) = (rect.center(), vr.center());
    let center = Point2::new(v.view_center.x - (vc.x - rc.x) as f64 / scale, v.view_center.y + (vc.y - rc.y) as f64 / scale);
    View { center, scale, rect }
}

impl DraftworkApp {
    /// True while the model is edited through a layout viewport.
    pub fn in_mspace(&self) -> bool {
        self.mspace.is_some()
    }

    /// Makes the viewport under the paper point `at` (or, without a point, the first
    /// one) active: the model is edited through it.
    pub fn enter_mspace(&mut self, at: Option<Point2>) -> bool {
        if self.in_mspace() || self.model_doc.is_none() {
            return false;
        }
        let vps = model_viewports(&self.doc);
        let pick = match at {
            Some(p) => vps.iter().rev().find(|(_, v)| match &v.clip {
                Some(poly) if poly.len() >= 3 => draftwork_core::document::point_in_polygon(p, poly),
                _ => BBox::from_points(v.corners()).contains_point(p),
            }),
            None => vps.first(),
        };
        let Some((id, _)) = pick.cloned() else { return false };
        let tol = self.pick_tol();
        self.engine.cancel(&mut self.doc, &mut self.selection, tol);
        let Some(model) = self.model_doc.take() else { return false };
        let paper = std::mem::replace(&mut self.doc, model);
        self.mspace = Some(MSpace { viewport: id, paper, paper_view: self.view, last: None });
        self.engine.vars.paper = None;
        self.selection.clear();
        self.grip = None;
        self.sync_mspace_view();
        self.cache.invalidate();
        self.model_cache.invalidate();
        true
    }

    /// Back to the paper space of the layout.
    pub fn exit_mspace(&mut self) {
        self.sync_mspace_view();
        let Some(ms) = self.mspace.take() else { return };
        let tol = self.pick_tol();
        self.engine.cancel(&mut self.doc, &mut self.selection, tol);
        let modified = self.doc.modified || ms.paper.modified;
        let model = std::mem::replace(&mut self.doc, ms.paper);
        self.doc.modified = modified;
        self.model_doc = Some(model);
        let rect = self.view.rect;
        self.view = ms.paper_view;
        self.view.rect = rect;
        self.selection.clear();
        self.grip = None;
        self.update_paper_info();
        self.cache.invalidate();
        self.model_cache.invalidate();
    }

    /// Writes a zoom or pan of the model view back to the active viewport, then derives
    /// the model view from the viewport (called every frame by the canvas).
    pub fn sync_mspace_view(&mut self) {
        let rect = self.view.rect;
        let Some(ms) = self.mspace.as_mut() else { return };
        ms.paper_view.rect = rect;
        let Some(mut v) = ms.viewport() else {
            // The viewport is gone: back to paper space next frame.
            self.mspace_lost = true;
            return;
        };
        if let Some((c, s)) = ms.last
            && (c != self.view.center || s != self.view.scale)
        {
            let corners = v.corners();
            let vr = Rect::from_two_pos(ms.paper_view.w2s(corners[0]), ms.paper_view.w2s(corners[2]));
            v.view_center = self.view.s2w(vr.center());
            v.view_height = v.height * ms.paper_view.scale / self.view.scale.max(1e-12);
            if let Some(mut e) = ms.paper.entity(ms.viewport).cloned() {
                e.kind = EntityKind::Viewport(v.clone());
                // No transaction is open on the paper space: nothing goes in its undo history.
                ms.paper.replace(ms.viewport, e);
                ms.paper.modified = true;
            }
        }
        let view = derived_view(&v, &ms.paper_view, rect);
        ms.last = Some((view.center, view.scale));
        self.view.center = view.center;
        self.view.scale = view.scale;
    }

    /// Zoom extents inside the active viewport: the model fits the viewport.
    pub fn zoom_mspace_extents(&mut self) -> bool {
        let Some(ms) = self.mspace.as_ref() else { return false };
        let Some(vr) = ms.screen_rect() else { return false };
        let ext = self.doc.extents();
        if ext.is_empty() {
            return true;
        }
        let s = (vr.width() as f64 / ext.width().max(1e-9)).min(vr.height() as f64 / ext.height().max(1e-9)) * 0.92;
        let mut v = View { center: self.view.center, scale: s, rect: self.view.rect };
        // The extents' centre goes to the viewport's centre.
        let ec = ext.center();
        let (rc, vc) = (v.rect.center(), vr.center());
        v.center = Point2::new(ec.x - (vc.x - rc.x) as f64 / s, ec.y + (vc.y - rc.y) as f64 / s);
        self.push_view();
        self.view.center = v.center;
        self.view.scale = v.scale;
        true
    }
}

/// Background while a viewport is active: the sheet, the paper space entities and the
/// other viewports, all fixed, and the active viewport's frame. The canvas then draws
/// the model clipped to [`MSpace::screen_rect`].
pub fn draw_background(app: &mut DraftworkApp, painter: &Painter) {
    let Some(ms) = app.mspace.as_ref() else { return };
    let Some(layout) = app.active_layout.and_then(|i| ms.paper.layouts.get(i)).cloned() else { return };
    let pv = ms.paper_view;
    let rect = pv.rect;
    painter.rect_filled(rect, 0.0, Color32::from_rgb(70, 76, 86));
    let sheet = Rect::from_two_pos(pv.w2s(Point2::ZERO), pv.w2s(Point2::new(layout.paper_width, layout.paper_height)));
    painter.rect_filled(sheet.translate(egui::vec2(5.0, 5.0)), 0.0, Color32::from_black_alpha(90));
    painter.rect_filled(sheet, 0.0, Color32::WHITE);
    let style = Style { lineweight: app.settings.lineweight, pdmode: app.doc.header.pdmode, pdsize: app.doc.header.pdsize, light_bg: true, mask: Color32::WHITE };
    // The other viewports, as on the sheet.
    let others: Vec<Entity> = ms.paper.entities().filter(|e| e.id != ms.viewport && matches!(&e.kind, EntityKind::Viewport(v) if v.id > 1)).cloned().collect();
    if app.gpu {
        crate::layoutview::draw_viewports_gpu(painter, &pv, &others, &app.doc, &mut app.model_cache, (&mut app.model_scene, &mut app.model_scene_key), rect, style, crate::gpu::Slot::VIEWPORTS);
    } else {
        crate::layoutview::draw_viewports(painter, &pv, &others, &app.doc, &mut app.model_cache, rect, style);
    }
    // Paper space entities, faded.
    let paper: Vec<Entity> = ms.paper.entities().filter(|e| !matches!(&e.kind, EntityKind::Viewport(v) if v.id <= 1)).cloned().collect();
    let faded = painter.clone();
    Raster::new(&faded, &pv, style).draw_entities(&ms.paper, &paper, None);
    painter.rect_filled(rect, 0.0, Color32::from_white_alpha(70));
    // The active viewport: white inside, thick accent frame.
    if let Some(v) = ms.viewport() {
        let pts: Vec<egui::Pos2> = v.outline().iter().map(|p| pv.w2s(*p)).collect();
        crate::layoutview::fill_polygon(painter, &pts, Color32::WHITE);
        painter.add(egui::Shape::closed_line(pts, Stroke::new(2.0, crate::theme::ACCENT)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn derived_view_puts_the_viewport_centre_under_its_frame() {
        let v = Viewport { center: Point2::new(100.0, 80.0), width: 160.0, height: 100.0, view_center: Point2::new(500.0, 250.0), view_height: 400.0, id: 2, ..Default::default() };
        let paper_view = View { center: Point2::new(210.0, 148.5), scale: 2.0, rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 700.0)) };
        let mv = derived_view(&v, &paper_view, paper_view.rect);
        // The model point shown at the viewport's centre is its view centre.
        let at = paper_view.w2s(v.center);
        let p = mv.s2w(at);
        assert!(p.distance(v.view_center) < 1e-6, "{p:?}");
        // Scale: 100 mm of paper show 400 model units.
        assert!((mv.scale - 2.0 * 100.0 / 400.0).abs() < 1e-12);
    }
}
