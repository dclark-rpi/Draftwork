//! Paper space layouts: tabs, paper view with viewports, layout plotting.

use crate::app::SmartCadApp;
use crate::raster::{Raster, Style};
use crate::view::View;
use egui::{Color32, CursorIcon, Event, Painter, PointerButton, Rect, RichText, Sense, Stroke, Ui, vec2};
use smartcad_core::entity::Layout;
use smartcad_core::{Entity, EntityKind};
use smartcad_geom::{BBox, Point2};

/// Model/Layout tabs (shown in the status bar, as in AutoCAD).
pub fn tabs(app: &mut SmartCadApp, ui: &mut Ui) {
    let mut select: Option<Option<usize>> = None;
    if ui.selectable_label(app.active_layout.is_none(), RichText::new(t!("Model")).size(11.5).strong()).clicked() {
        select = Some(None);
    }
    for (i, l) in app.doc.layouts.iter().enumerate() {
        if ui.selectable_label(app.active_layout == Some(i), RichText::new(&l.name).size(11.5)).on_hover_text(format!("{} × {} mm", l.paper_width, l.paper_height)).clicked() {
            select = Some(Some(i));
        }
    }
    if let Some(s) = select {
        if s != app.active_layout {
            app.active_layout = s;
            if let Some(i) = s {
                fit_paper(app, i);
                app.engine.print(tf!("Layout \"{}\": view and plot only (edit in the Model).", app.doc.layouts[i].name));
            }
            app.cache.invalidate();
        }
    }
}

fn paper_box(l: &Layout) -> BBox {
    BBox::new(Point2::ZERO, Point2::new(l.paper_width, l.paper_height))
}

/// Fits the paper view to the sheet.
pub fn fit_paper(app: &mut SmartCadApp, i: usize) {
    let Some(l) = app.doc.layouts.get(i) else { return };
    let mut bb = paper_box(l);
    if let Some(b) = app.doc.block(&l.block) {
        for e in &b.entities {
            if let EntityKind::Viewport(v) = &e.kind {
                if v.id > 1 {
                    for c in v.corners() {
                        bb.add_point(c);
                    }
                }
            }
        }
    }
    app.paper_view.rect = app.view.rect;
    app.paper_view.fit(&bb.inflate(bb.width().max(bb.height()) * 0.03));
}

/// Draws the active layout; returns false when the model space is active.
pub fn show(app: &mut SmartCadApp, ui: &Ui, painter: &Painter, rect: Rect, resp: &egui::Response) -> bool {
    let Some(i) = app.active_layout else { return false };
    let Some(layout) = app.doc.layouts.get(i).cloned() else {
        app.active_layout = None;
        return false;
    };
    app.paper_view.rect = rect;
    // Navigation: wheel zoom, middle pan, middle double click fits the sheet.
    if let Some(hp) = resp.hover_pos() {
        let wheel: f32 = ui.ctx().input(|inp| {
            inp.events
                .iter()
                .map(|e| match e {
                    Event::MouseWheel { delta, unit, .. } => match unit {
                        egui::MouseWheelUnit::Point => delta.y / 50.0,
                        _ => delta.y,
                    },
                    _ => 0.0,
                })
                .sum()
        });
        if wheel != 0.0 {
            app.paper_view.zoom_at(hp, 1.25f64.powf(wheel as f64));
        }
        app.raw_cursor = Some(app.paper_view.s2w(hp));
        app.cursor = app.raw_cursor;
    }
    if resp.dragged_by(PointerButton::Middle) {
        let d = resp.drag_delta();
        app.paper_view.pan_pixels(d.x, d.y);
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    if resp.double_clicked_by(PointerButton::Middle) {
        fit_paper(app, i);
    }

    // Background, sheet with shadow and printable area.
    painter.rect_filled(rect, 0.0, Color32::from_rgb(70, 76, 86));
    let pv = app.paper_view;
    let sheet = Rect::from_two_pos(pv.w2s(Point2::ZERO), pv.w2s(Point2::new(layout.paper_width, layout.paper_height)));
    painter.rect_filled(sheet.translate(vec2(5.0, 5.0)), 0.0, Color32::from_black_alpha(90));
    painter.rect_filled(sheet, 0.0, Color32::WHITE);
    let m = (10.0 * pv.scale) as f32;
    let printable = sheet.shrink(m);
    let pts = [printable.left_top(), printable.right_top(), printable.right_bottom(), printable.left_bottom(), printable.left_top()];
    painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, Color32::from_rgb(180, 180, 190)), 4.0, 3.0));

    let lineweight = app.settings.lineweight;
    if !draw_layout_content(app, painter, &pv, &layout, rect, lineweight) {
        return true;
    }

    // Layout name badge.
    painter.text(rect.left_top() + vec2(12.0, 10.0), egui::Align2::LEFT_TOP, format!("Layout: {}  ({} × {} mm)", layout.name, layout.paper_width, layout.paper_height), egui::FontId::proportional(13.0), Color32::from_rgb(230, 233, 238));
    let _ = Sense::hover();
    true
}

/// Draws the content of a layout (model through the viewports, then the paper space
/// entities) with the paper view `pv`. Returns false if the layout block is missing.
pub fn draw_layout_content(app: &mut SmartCadApp, painter: &Painter, pv: &View, layout: &Layout, clip: Rect, lineweight: bool) -> bool {
    let style = || Style { lineweight, pdmode: app.doc.header.pdmode, pdsize: app.doc.header.pdsize, light_bg: true, mask: Color32::WHITE };
    let Some(block) = app.doc.block(&layout.block).cloned() else { return false };
    // Model space through each viewport.
    for e in &block.entities {
        let EntityKind::Viewport(vp) = &e.kind else { continue };
        if vp.id <= 1 || vp.width <= 0.0 || vp.height <= 0.0 {
            continue;
        }
        let c = vp.corners();
        let vr = Rect::from_two_pos(pv.w2s(c[0]), pv.w2s(c[2]));
        let mv = View { center: vp.view_center, scale: pv.scale * vp.scale(), rect: vr };
        let clipped = painter.with_clip_rect(vr.intersect(clip));
        app.cache.update(&app.doc, &mv);
        Raster::new(&clipped, &mv, style()).draw_cache(&app.cache, &[]);
    }
    // Paper space entities (viewport frames included).
    let paper: Vec<Entity> = block.entities.iter().filter(|e| !matches!(&e.kind, EntityKind::Viewport(v) if v.id <= 1)).cloned().collect();
    Raster::new(&painter.with_clip_rect(clip), pv, style()).draw_entities(&app.doc, &paper, None);
    true
}
