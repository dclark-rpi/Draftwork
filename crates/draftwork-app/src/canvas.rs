// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Drawing area: mouse interaction and rendering.

use crate::app::{GripDrag, DraftworkApp};
use crate::grips::{apply_grip, grip_points};
use crate::raster::{Raster, Style};
use crate::theme;
use egui::{Align2, Color32, CursorIcon, Event, FontId, Painter, PointerButton, Pos2, Rect, Sense, Shape, Stroke, pos2, vec2};
use draftwork_commands::InputMode;
use draftwork_core::{Entity, SnapKind};
use draftwork_geom::{BBox, Point2, Vec2, deg_to_rad};

const MAX_GRIP_ENTITIES: usize = 150;

pub fn show(app: &mut DraftworkApp, ui: &mut egui::Ui) {
    egui::CentralPanel::no_frame().show(ui, |ui| {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        app.view.rect = rect;
        // Model edited through a viewport: the view follows the viewport.
        if app.mspace_lost {
            app.mspace_lost = false;
            app.exit_mspace();
        }
        app.sync_mspace_view();
        if app.zoom_extents_pending && rect.width() > 10.0 {
            app.zoom_extents_pending = false;
            app.zoom_extents();
            app.view_history.clear();
        }
        handle_input(app, ui, &resp);
        // Double click: inside a viewport of the layout, edit the model through it;
        // outside the active viewport, back to the paper space (as in AutoCAD).
        if resp.double_clicked() && !app.engine.is_active()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            // A text is edited in place, a block in its editor (or its attributes).
            let picked = app.doc.pick(app.view.s2w(pos), app.pick_tol());
            let text = picked.and_then(|id| crate::textedit::TextEdit::open(app, id));
            let attributes = picked.and_then(|id| crate::attedit::AttEdit::open(app, id));
            let table = picked.filter(|id| app.doc.entity(*id).is_some_and(|e| crate::tabledlg::table(&app.doc, e).is_some()));
            let block = picked.and_then(|id| app.doc.entity(id)).and_then(|e| match &e.kind {
                draftwork_core::EntityKind::Insert(i) if !i.block.starts_with('*') => Some(i.block.clone()),
                _ => None,
            });
            if text.is_some() || attributes.is_some() || block.is_some() || table.is_some() {
                // The clicks of the double click may have taken a grip or a window corner.
                app.grip = None;
                app.window_start = None;
            }
            if text.is_some() {
                app.text_edit = text;
            } else if attributes.is_some() {
                app.att_edit = attributes;
            } else if table.is_some() {
                app.table_edit = table;
            } else if let Some(name) = block {
                if app.in_block_editor() {
                    app.engine.print(tf!("The block editor is already open on \"{}\".", app.block_edit.as_ref().map(|b| b.name.clone()).unwrap_or_default()));
                } else {
                    app.open_block_editor(&name);
                }
            } else if let Some(vr) = app.mspace.as_ref().and_then(|m| m.screen_rect()) {
                if !vr.contains(pos) {
                    app.exit_mspace();
                }
            } else if app.in_layout() {
                let p = app.view.s2w(pos);
                app.enter_mspace(Some(p));
            }
        }
        if !app.settings.right_click_enter || app.context_osnap {
            resp.context_menu(|ui| crate::menus::canvas_menu(app, ui));
        }
        let painter = ui.painter_at(rect);
        draw(app, &painter, resp.hovered());
        visibility_menu(app, ui);
    });
}

fn mode(app: &DraftworkApp) -> Option<InputMode> {
    app.engine.prompt().map(|p| p.mode)
}

/// The cursor must provide a point (with snaps) instead of selecting.
fn wants_point(app: &DraftworkApp) -> bool {
    app.grip.is_some() || matches!(mode(app), Some(InputMode::Point | InputMode::Value | InputMode::Angle))
}

fn selecting(app: &DraftworkApp) -> bool {
    app.grip.is_none() && matches!(mode(app), None | Some(InputMode::Selection))
}

fn base_point(app: &DraftworkApp) -> Option<Point2> {
    app.grip.map(|g| g.origin).or_else(|| app.engine.prompt().and_then(|p| p.base))
}

/// Applies OSNAP, grid snap, ORTHO and POLAR to the raw point.
fn effective_point(app: &mut DraftworkApp, raw: Point2) -> Point2 {
    app.snap_hit = None;
    app.polar_track = None;
    if !wants_point(app) {
        return raw;
    }
    let base = base_point(app);
    let modes = match app.osnap_override {
        Some(m) => Some(draftwork_core::OsnapModes(m)),
        None if app.settings.osnap => Some(app.settings.osnap_modes),
        None => None,
    };
    // With ORTHO on, snaps and tracking give the coordinate along the ortho direction
    // while the segment stays horizontal/vertical. An explicit snap override (Shift +
    // right click) uses the exact snap point, as in AutoCAD.
    let ortho_base = base.filter(|_| app.settings.ortho && app.osnap_override.is_none());
    // ORTHO, POLAR, snap and grid follow the axes of the current UCS.
    let ucs = app.doc.header.ucs;
    let ucs_angle = ucs.angle;
    if let Some(modes) = modes {
        let ap = app.view.px(app.settings.aperture as f64);
        if let Some(hit) = app.doc.find_snap(raw, ap, modes, base) {
            app.snap_hit = Some(hit);
            acquire_tracking_point(app, hit.point);
            app.track_lines.clear();
            if let Some(b) = ortho_base {
                let q = ortho_through(b, raw, hit.point, ucs_angle);
                if !q.approx_eq(hit.point, app.view.px(0.5)) {
                    app.track_lines = vec![(hit.point, (q - hit.point).angle())];
                }
                return q;
            }
            return hit.point;
        }
    }
    app.track_hover = None;
    if let Some(p) = tracking_point(app, raw) {
        match ortho_base {
            None => {
                // With POLAR or the horizontal/vertical magnet, as AutoCAD: when the segment
                // from the base point is also aligned, use the intersection of the two
                // alignments (e.g. the exact corner of a rectangle).
                let aligned = base.filter(|_| (app.settings.polar || app.settings.axis_magnet) && app.track_lines.len() == 1);
                if let Some(b) = aligned {
                    let inc = if app.settings.polar { deg_to_rad(app.settings.polar_angle) } else { std::f64::consts::FRAC_PI_2 };
                    if let Some((q, snapped)) = align_with_axis(b, p, app.track_lines[0], inc, ucs_angle, 12.0 / app.view.scale) {
                        app.polar_track = Some((b, snapped));
                        return q;
                    }
                }
                return p;
            }
            Some(b) => {
                // Intersection of the ortho line with the first alignment not parallel to it.
                let axis = ortho_axis(b, raw, ucs_angle);
                let lines = app.track_lines.clone();
                if let Some((t, a)) = lines.into_iter().find(|(_, a)| Vec2::from_angle(*a).cross(axis).abs() > 1e-6) {
                    if let Some((q, _, _)) = draftwork_geom::intersect::line_line(b, b + axis, t, t + Vec2::from_angle(a)) {
                        app.track_lines = vec![(t, a)];
                        return q;
                    }
                }
                app.track_lines.clear();
            }
        }
    }
    let mut p = raw;
    if app.settings.snap {
        let s = app.settings.snap_spacing;
        let l = ucs.to_ucs(p);
        p = ucs.to_world(Point2::new((l.x / s).round() * s, (l.y / s).round() * s));
    }
    if let Some(b) = base {
        let d = p - b;
        if app.settings.ortho {
            let axis = ortho_axis(b, p, ucs_angle);
            p = b + axis * d.dot(axis);
        } else if (app.settings.polar || app.settings.axis_magnet) && d.length() > 0.0 {
            // POLAR uses its increment; otherwise the horizontal/vertical magnet (90°).
            let inc = if app.settings.polar { deg_to_rad(app.settings.polar_angle) } else { std::f64::consts::FRAC_PI_2 };
            let a = d.angle();
            let snapped = ((a - ucs_angle) / inc).round() * inc + ucs_angle;
            // Snapping tolerance perpendicular to the ray: 10 pixels for POLAR, 8 for the magnet.
            let tol_px = if app.settings.polar { 10.0 } else { 8.0 };
            let perp = d.length() * (a - snapped).sin().abs();
            if perp * app.view.scale < tol_px {
                let dir = Vec2::from_angle(snapped);
                p = b + dir * d.dot(dir);
                app.polar_track = Some((b, snapped));
            }
        }
    }
    p
}

/// Intersection of a tracking alignment `(t, a)` with the polar/axis ray from `base`
/// closest to the tracked point `p`, when `p` is within `tol` (drawing units) of that
/// ray. Returns the point and the ray angle.
fn align_with_axis(base: Point2, p: Point2, (t, a): (Point2, f64), inc: f64, a0: f64, tol: f64) -> Option<(Point2, f64)> {
    let d = p - base;
    if d.length() <= 0.0 {
        return None;
    }
    let snapped = ((d.angle() - a0) / inc).round() * inc + a0;
    let dir = Vec2::from_angle(snapped);
    if d.cross(dir).abs() >= tol || Vec2::from_angle(a).cross(dir).abs() <= 1e-6 {
        return None;
    }
    draftwork_geom::intersect::line_line(base, base + dir, t, t + Vec2::from_angle(a)).map(|(q, _, _)| (q, snapped))
}

/// ORTHO direction (along the X or the Y axis of the UCS turned by `a0`) chosen by the
/// cursor position from the base.
fn ortho_axis(base: Point2, cursor: Point2, a0: f64) -> Vec2 {
    let d = (cursor - base).rotate(-a0);
    (if d.x.abs() >= d.y.abs() { Vec2::X } else { Vec2::Y }).rotate(a0)
}

/// Point on the ORTHO line from `base` at the coordinate of `target`.
fn ortho_through(base: Point2, cursor: Point2, target: Point2, a0: f64) -> Point2 {
    let axis = ortho_axis(base, cursor, a0);
    base + axis * (target - base).dot(axis)
}

/// Object snap tracking: hovering a snap point for a moment acquires it (again = release).
fn acquire_tracking_point(app: &mut DraftworkApp, p: Point2) {
    if !app.settings.otrack {
        return;
    }
    let tol = app.view.px(1.0);
    match app.track_hover {
        Some((q, t0, done)) if q.approx_eq(p, tol) => {
            if !done && app.now - t0 > 0.35 {
                if let Some(i) = app.track_points.iter().position(|t| t.approx_eq(p, tol)) {
                    app.track_points.remove(i);
                } else {
                    app.track_points.push(p);
                    if app.track_points.len() > 7 {
                        app.track_points.remove(0);
                    }
                }
                app.track_hover = Some((q, t0, true));
            }
        }
        _ => app.track_hover = Some((p, app.now, false)),
    }
}

/// Alignment with the acquired tracking points (horizontal, vertical and polar angles).
fn tracking_point(app: &mut DraftworkApp, raw: Point2) -> Option<Point2> {
    app.track_lines.clear();
    if !app.settings.otrack || app.track_points.is_empty() {
        return None;
    }
    let mut angles = vec![0.0, std::f64::consts::FRAC_PI_2];
    if app.settings.polar {
        let inc = deg_to_rad(app.settings.polar_angle);
        let n = (std::f64::consts::PI / inc).round() as usize;
        angles = (0..n.max(2)).map(|i| i as f64 * inc).collect();
    }
    let mut hits: Vec<(f64, Point2, f64)> = vec![];
    for t in &app.track_points {
        for &a in &angles {
            let dir = Vec2::from_angle(a);
            let d = raw - *t;
            let off = d.cross(dir).abs() * app.view.scale;
            if off < 8.0 {
                hits.push((off, *t, a));
            }
        }
    }
    hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let (_, t1, a1) = *hits.first()?;
    // Two alignments from different points or directions: snap to their intersection.
    if let Some(&(_, t2, a2)) = hits.iter().skip(1).find(|h| (h.2 - a1).abs() > 1e-6) {
        let (d1, d2) = (Vec2::from_angle(a1), Vec2::from_angle(a2));
        if let Some((p, _, _)) = draftwork_geom::intersect::line_line(t1, t1 + d1, t2, t2 + d2) {
            app.track_lines = vec![(t1, a1), (t2, a2)];
            return Some(p);
        }
    }
    let dir = Vec2::from_angle(a1);
    app.track_lines = vec![(t1, a1)];
    Some(t1 + dir * (raw - t1).dot(dir))
}

fn handle_input(app: &mut DraftworkApp, ui: &egui::Ui, resp: &egui::Response) {
    let ctx = ui.ctx().clone();
    // Profiling: no hover (the cursor may stay anywhere over the window).
    let hover_pos = resp.hover_pos().filter(|_| app.profile.is_none());
    if let Some(hp) = hover_pos {
        ctx.set_cursor_icon(CursorIcon::None);
        let raw = app.view.s2w(hp);
        app.raw_cursor = Some(raw);
        app.cursor = Some(effective_point(app, raw));
        // Mouse wheel zoom centered on the cursor.
        let wheel: f32 = ctx.input(|i| {
            i.events
                .iter()
                .map(|e| match e {
                    Event::MouseWheel { delta, unit, .. } => match unit {
                        egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => delta.y,
                        egui::MouseWheelUnit::Point => delta.y / 50.0,
                    },
                    _ => 0.0,
                })
                .sum()
        });
        if wheel != 0.0 {
            app.view.zoom_at(hp, 1.25f64.powf(wheel as f64));
        }
        let hover_pick = matches!(mode(app), None | Some(InputMode::Selection | InputMode::Entity)) && app.grip.is_none();
        app.hover = if hover_pick { app.doc.pick(raw, app.pick_tol()) } else { None };
    } else {
        app.raw_cursor = None;
        app.hover = None;
    }

    // Pan with the middle button, middle double click = zoom extents.
    if resp.dragged_by(PointerButton::Middle) {
        let d = resp.drag_delta();
        app.view.pan_pixels(d.x, d.y);
        ctx.set_cursor_icon(CursorIcon::Grabbing);
    }
    if resp.double_clicked_by(PointerButton::Middle) {
        app.zoom_extents();
    }

    // Right click: shortcut menu (or Enter if configured); Shift+right click: object snap menu.
    if resp.clicked_by(PointerButton::Secondary) {
        app.context_osnap = ctx.input(|i| i.modifiers.shift);
        if app.window_start.is_some() || app.grip.is_some() {
            app.window_start = None;
            app.grip = None;
        } else if app.settings.right_click_enter && !app.context_osnap {
            app.enter();
        }
    }

    let tol = app.pick_tol();

    // Left button: every press and release of the frame is handled, at its own
    // position (egui's click detection keeps one click per frame and drops the
    // ones where the mouse moved a few pixels, i.e. fast clicking). A point is
    // given on the press, as in AutoCAD; in selection the release tells a click
    // from a window drag.
    let events: Vec<(Pos2, bool, bool)> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers } => Some((*pos, *pressed, modifiers.shift)),
                _ => None,
            })
            .collect()
    });
    for (pos, pressed, shift) in events {
        if pressed {
            if !resp.rect.contains(pos) || ctx.layer_id_at(pos) != Some(resp.layer_id) {
                continue;
            }
            if selecting(app) {
                app.primary_press = Some(pos);
            } else {
                primary_point(app, pos, tol);
            }
        } else if let Some(p0) = app.primary_press.take() {
            if pos.distance(p0) > 4.0 {
                if let Some(a) = app.window_start {
                    finish_window(app, a, app.view.s2w(pos), shift);
                }
            } else {
                click_select(app, p0, shift, tol);
            }
        }
    }
    // Dragging from an empty point opens the selection window.
    if let (Some(p0), None, Some(now)) = (app.primary_press, app.window_start, ctx.input(|i| i.pointer.latest_pos())) {
        let w = app.view.s2w(p0);
        if now.distance(p0) > 4.0 && selecting(app) && app.doc.pick(w, tol).is_none() && grip_at(app, p0).is_none() {
            app.window_start = Some(w);
        }
    }
}

/// A point given with the left button at screen position `pos` (command input or
/// grip stretch).
fn primary_point(app: &mut DraftworkApp, pos: Pos2, tol: f64) {
    let raw = app.view.s2w(pos);
    let pt = effective_point(app, raw);
    if app.grip.is_some() {
        app.finish_grip(pt);
        return;
    }
    match mode(app) {
        Some(InputMode::Point | InputMode::Value | InputMode::Angle) => {
            app.input.clear();
            app.osnap_override = None;
            app.engine.point(pt, &mut app.doc, &mut app.selection, tol);
        }
        Some(InputMode::Entity) => {
            app.engine.point(raw, &mut app.doc, &mut app.selection, tol);
        }
        _ => {}
    }
}

/// A click while selecting: grip, object, or a corner of the selection window.
fn click_select(app: &mut DraftworkApp, pos: Pos2, shift: bool, tol: f64) {
    let raw = app.view.s2w(pos);
    if let Some(a) = app.window_start {
        finish_window(app, a, raw, shift);
        return;
    }
    if mode(app).is_none() {
        if let Some((id, index, origin)) = grip_at(app, pos) {
            // Those of a dynamic block that are clicked, not dragged.
            if index >= crate::grips::DYNAMIC
                && let Some(e) = app.doc.entity(id).cloned()
                && let Some(d) = app.doc.dynamic_grips(&e).get(index - crate::grips::DYNAMIC).cloned()
            {
                match d.kind {
                    draftwork_core::dynamic::GripKind::Flip => {
                        let now = app.doc.parameters(&e).iter().find(|p| p.node == d.node).map_or(0.0, |p| p.value);
                        app.doc.begin("GRIP_FLIP");
                        app.doc.set_parameter(id, d.node, if now == 0.0 { 1.0 } else { 0.0 });
                        app.doc.commit();
                        return;
                    }
                    draftwork_core::dynamic::GripKind::Visibility => {
                        app.visibility_menu = Some((id, pos));
                        return;
                    }
                    _ => {}
                }
            }
            app.grip = Some(GripDrag { id, index, origin });
            app.engine.print("** STRETCH ** Specify stretch point:");
            return;
        }
    }
    match app.doc.pick(raw, tol) {
        Some(id) => {
            let ids = app.engine.vars.expand_groups(&app.doc, vec![id]);
            let n = draftwork_core::change_selection(&mut app.selection, &ids, shift);
            if n > 0 && !shift && mode(app).is_some() {
                app.engine.print(if n == 1 { "1 found".into() } else { tf!("{} found", n) });
            }
        }
        None => app.window_start = Some(raw),
    }
}

fn finish_window(app: &mut DraftworkApp, a: Point2, b: Point2, remove: bool) {
    app.window_start = None;
    let area = BBox::new(a, b);
    // Left to right: window; right to left: crossing.
    let ids = if b.x >= a.x { app.doc.select_window(&area) } else { app.doc.select_crossing(&area) };
    let ids = app.engine.vars.expand_groups(&app.doc, ids);
    let n = ids.len();
    draftwork_core::change_selection(&mut app.selection, &ids, remove);
    if mode(app).is_some() {
        app.engine.print(tf!("{} found", n));
    }
}

/// Grip under screen point `p` (only when no command is active).
fn grip_at(app: &DraftworkApp, p: Pos2) -> Option<(draftwork_core::EntityId, usize, Point2)> {
    if app.engine.is_active() || app.selection.len() > MAX_GRIP_ENTITIES {
        return None;
    }
    for id in &app.selection {
        let e = app.doc.entity(*id)?;
        if app.doc.is_locked(*id) {
            continue;
        }
        for (i, g) in grip_points(&e.kind).into_iter().enumerate() {
            if app.view.w2s(g).distance(p) <= app.settings.pickbox * 0.6 + 2.0 {
                return Some((*id, i, g));
            }
        }
        for (i, g) in app.doc.dynamic_grips(e).into_iter().enumerate() {
            if app.view.w2s(g.at).distance(p) <= app.settings.pickbox * 0.8 + 2.0 {
                return Some((*id, crate::grips::DYNAMIC + i, g.at));
            }
        }
    }
    None
}

fn draw(app: &mut DraftworkApp, painter: &Painter, hovered: bool) {
    let rect = app.view.rect;
    // Paper space: white sheet with the model seen through the viewports.
    let paper = app.in_layout();
    let bg = if paper { Color32::WHITE } else { Color32::from_rgb(app.settings.canvas_bg[0], app.settings.canvas_bg[1], app.settings.canvas_bg[2]) };
    let light = paper || app.settings.light_canvas();
    // Model through a viewport: the sheet stays behind, the model is clipped to the viewport.
    let clipped;
    let painter = match app.mspace.as_ref().and_then(|m| m.screen_rect()) {
        Some(vr) => {
            crate::mspace::draw_background(app, painter);
            clipped = painter.with_clip_rect(vr.intersect(rect));
            &clipped
        }
        None => painter,
    };
    if paper {
        // With an active viewport the sheet is already drawn by `draw_background`.
        if !app.in_mspace() {
            crate::layoutview::draw_sheet(app, painter);
        }
    } else {
        painter.rect_filled(rect, 0.0, bg);
        if app.settings.grid {
            draw_grid(app, painter);
        }
    }
    let t_cache = std::time::Instant::now();
    app.cache.update(&app.doc, &app.view, app.gpu.then(|| painter.ctx()));
    let t_cache = t_cache.elapsed();
    let style = Style { lineweight: app.settings.lineweight, pdmode: app.doc.header.pdmode, pdsize: app.doc.header.pdsize, light_bg: light, mask: bg };
    // GPU: the edited entities are hidden in the base scene and drawn by the delta
    // scene. The base is rebuilt at once for another document or other colours,
    // and in a background thread (the current one staying on screen) when the cache
    // was rebuilt for another zoom or the edits since the base are many.
    if app.gpu {
        let key = crate::gpu::SceneKey { generation: app.cache.epoch, lineweight: style.lineweight, light_bg: light, mask: bg };
        let mut new_base = false;
        let done = app.scene_pending.as_mut().map(|p| p.take());
        if matches!(done, Some(Err(()))) {
            app.scene_pending = None;
        }
        if let Some(Ok(Some((scene, pkey, gens, ms)))) = done {
            app.scene_pending = None;
            if pkey == key && app.scene_key == Some(key) {
                app.scene = Some(std::sync::Arc::new(scene));
                app.scene_gen = gens;
                new_base = true;
                if app.profile.is_some() {
                    crate::app::profile_note(&format!("background scene {ms:.1} ms"));
                }
            }
        }
        if app.scene_key != Some(key) || app.scene.is_none() {
            let t = std::time::Instant::now();
            app.scene = Some(std::sync::Arc::new(crate::gpu::Scene::build(&app.cache, &style)));
            app.scene_key = Some(key);
            app.scene_gen = (app.cache.generation, app.cache.full_generation);
            app.scene_pending = None;
            new_base = true;
            if app.profile.is_some() {
                crate::app::profile_note(&format!("rebuild: cache {:.1} ms, scene {:.1} ms", t_cache.as_secs_f64() * 1000.0, t.elapsed().as_secs_f64() * 1000.0));
            }
        } else if app.scene_pending.is_none()
            && (app.scene_gen.1 != app.cache.full_generation || app.hidden_ids.len() > 4096 || app.hidden_ids.len() * 4 > app.cache.entries.len())
        {
            app.scene_pending = Some(crate::gpu::PendingScene::start(&app.cache, style, key, painter.ctx()));
        }
        if new_base {
            app.cache.forget_changes(app.scene_gen.0);
            app.delta = None;
            app.hidden = std::sync::Arc::new(vec![]);
            app.hidden_ids.clear();
            app.delta_generation = u64::MAX;
        }
        if app.delta_generation != app.cache.generation {
            app.delta_generation = app.cache.generation;
            if let Some(base) = app.scene.clone() {
                let ids: std::collections::HashSet<draftwork_core::EntityId> = app.cache.changed_since(app.scene_gen.0).collect();
                let new_ids: Vec<draftwork_core::EntityId> = ids.iter().filter(|id| !app.hidden_ids.contains(id)).copied().collect();
                if !new_ids.is_empty() {
                    let mut h = (*app.hidden).clone();
                    h.extend(base.parts_of(&new_ids));
                    app.hidden = std::sync::Arc::new(h);
                    app.hidden_ids.extend(new_ids);
                }
                app.delta = (!ids.is_empty()).then(|| std::sync::Arc::new(crate::gpu::Scene::build_subset(&app.cache, &style, &ids, base.origin)));
            }
        }
    }
    let raster = Raster::new(painter, &app.view, style);
    // Layers frozen in the active viewport (sorted ids of their entities).
    let frozen = app.mspace.as_ref().and_then(|m| m.active_viewport()).map(|v| crate::layoutview::frozen_ids(&app.doc, &v)).unwrap_or_default();
    let grip_entity: Vec<_> = app.grip.map(|g| g.id).into_iter().collect();
    let ppp = painter.ctx().pixels_per_point();
    match app.scene.as_ref().filter(|_| app.gpu) {
        Some(scene) => {
            raster.draw_images(&app.cache, &frozen);
            painter.add(crate::gpu::Draw::new(scene.clone(), &app.view, ppp).hide(app.hidden.clone()).without(&frozen).shape(rect));
            if let Some(d) = &app.delta {
                painter.add(crate::gpu::Draw::new(d.clone(), &app.view, ppp).without(&frozen).shape(rect));
            }
            raster.draw_overlay(&app.cache, &crate::layoutview::overlay_except(&app.cache, &frozen));
        }
        None => raster.draw_cache(&app.cache, &frozen),
    }
    // A clipped active viewport: the model outside its polygon is covered by the sheet.
    if let Some((ms, vp)) = app.mspace.as_ref().and_then(|m| Some((m, m.active_viewport()?))) {
        crate::layoutview::mask_outside_clip(painter, &ms.paper_view, &vp, rect, Color32::WHITE);
    }

    // Highlights: the lines on the GPU (cheap even for the whole drawing), the
    // rest with egui.
    let scene = app.scene.clone().filter(|_| app.gpu);
    let delta = app.delta.clone().filter(|_| app.gpu);
    let highlight = |ids: &[draftwork_core::EntityId], color: Color32, slot: crate::gpu::Slot| {
        if let Some(s) = &scene {
            // Edited entities are in the delta scene, the others in the base.
            let in_delta = |id: &&draftwork_core::EntityId| delta.as_ref().is_some_and(|d| d.has(**id));
            let base = s.ranges_of(ids.iter().filter(|id| !in_delta(id)));
            painter.add(crate::gpu::Draw::new(s.clone(), &app.view, ppp).highlight(slot, base, color, 2.0).shape(rect));
            if let Some(d) = &delta {
                let edited = d.ranges_of(ids.iter().filter(|id| in_delta(id)));
                painter.add(crate::gpu::Draw::new(d.clone(), &app.view, ppp).highlight(slot, edited, color, 2.0).shape(rect));
            }
        }
        raster.highlight(&app.cache, ids, color, 2.0, scene.is_none());
    };
    let mut hl = app.selection.clone();
    hl.extend(app.engine.highlighted());
    highlight(&hl, theme::SELECT_GLOW, crate::gpu::Slot::SELECTION);
    if let Some(h) = app.hover {
        if !hl.contains(&h) {
            highlight(&[h], theme::HOVER_GLOW, crate::gpu::Slot::HOVER);
        }
    }

    // Command and grip previews.
    if let Some(c) = app.cursor.filter(|_| hovered) {
        let mut prev: Vec<Entity> = app.engine.preview(&app.doc, c);
        if let Some(g) = app.grip {
            if let Some(e) = app.doc.entity(g.id) {
                if g.index >= crate::grips::DYNAMIC {
                    let grips = app.doc.dynamic_grips(e);
                    if let Some(d) = grips.get(g.index - crate::grips::DYNAMIC)
                        && let Some(v) = app.doc.grip_value(e, d.node, c)
                    {
                        prev.extend(app.doc.parameter_preview(e, d.node, v));
                    }
                } else if let Some(k) = apply_grip(&e.kind, g.index, c) {
                    prev.extend(crate::grips::preview_entities(&app.doc, e, k));
                }
            }
            highlight(&grip_entity, theme::SELECT_GLOW, crate::gpu::Slot::GRIP);
        }
        raster.draw_entities(&app.doc, &prev, None);
        // Rubber band from the base point.
        if let Some(b) = base_point(app).filter(|_| wants_point(app)) {
            let pts = [app.view.w2s(b), app.view.w2s(c)];
            painter.extend(Shape::dashed_line(&pts, Stroke::new(1.0, theme::foreground(light)), 6.0, 4.0));
        }
    }

    draw_grips(app, painter);

    // Selection window.
    if let (Some(a), Some(b)) = (app.window_start, app.raw_cursor) {
        let (sa, sb) = (app.view.w2s(a), app.view.w2s(b));
        let r = Rect::from_two_pos(sa, sb);
        let crossing = b.x < a.x;
        painter.rect_filled(r, 0.0, if crossing { theme::CROSSING_FILL } else { theme::WINDOW_FILL });
        let col = if crossing { Color32::from_rgb(120, 220, 120) } else { Color32::from_rgb(120, 160, 255) };
        if crossing {
            let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            painter.extend(Shape::dashed_line(&pts, Stroke::new(1.0, col), 5.0, 4.0));
        } else {
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, col), egui::StrokeKind::Middle);
        }
    }

    // Object snap tracking: acquired points and alignment lines.
    for t in &app.track_points {
        let s = app.view.w2s(*t);
        let st = Stroke::new(1.5, Color32::from_rgb(110, 220, 120));
        painter.line_segment([s - vec2(5.0, 0.0), s + vec2(5.0, 0.0)], st);
        painter.line_segment([s - vec2(0.0, 5.0), s + vec2(0.0, 5.0)], st);
    }
    if let Some(c) = app.cursor.filter(|_| !app.track_lines.is_empty()) {
        for (o, a) in &app.track_lines {
            let dir = Vec2::from_angle(*a);
            let reach = app.view.px(4000.0);
            let pts = [app.view.w2s(*o - dir * reach), app.view.w2s(*o + dir * reach)];
            painter.extend(Shape::dashed_line(&pts, Stroke::new(1.0, Color32::from_rgb(110, 220, 120)), 3.0, 3.0));
        }
        let (o, a) = app.track_lines[0];
        let label = if app.track_lines.len() > 1 { t!("Tracking intersection").to_string() } else { format!("{}: {:.4} < {:.0}°", t!("Tracking"), o.distance(c), draftwork_geom::rad_to_deg(draftwork_geom::normalize_angle(if (c - o).dot(Vec2::from_angle(a)) < 0.0 { a + std::f64::consts::PI } else { a }))) };
        tooltip(painter, app.view.w2s(c) + vec2(16.0, -34.0), &label);
    }
    // Polar tracking.
    if let (Some((b, ang)), Some(c)) = (app.polar_track, app.cursor) {
        let far = b + Vec2::from_angle(ang) * app.view.px(4000.0);
        let pts = [app.view.w2s(b), app.view.w2s(far)];
        painter.extend(Shape::dashed_line(&pts, Stroke::new(1.0, Color32::from_rgb(100, 200, 120)), 3.0, 3.0));
        let dist = b.distance(c);
        let label = format!("{}: {:.4} < {:.0}°", t!("Polar"), dist, draftwork_geom::rad_to_deg(draftwork_geom::normalize_angle(ang - app.doc.header.ucs.angle)));
        tooltip(painter, app.view.w2s(c) + vec2(16.0, 22.0), &label);
    }

    if let Some(h) = app.snap_hit.filter(|_| hovered) {
        draw_snap_marker(painter, app.view.w2s(h.point), h.kind);
    }

    if app.settings.show_ucs_icon {
        draw_ucs_icon(app, painter, rect);
    }

    if hovered {
        if let Some(raw) = app.raw_cursor {
            let sp = app.view.w2s(app.cursor.unwrap_or(raw));
            draw_crosshair(app, painter, sp);
            if app.settings.dynamic_input {
                draw_dynamic_input(app, painter, app.view.w2s(raw));
            }
        }
    }
}

fn draw_grid(app: &DraftworkApp, painter: &Painter) {
    let (minor, major) = theme::grid_colors(Color32::from_rgb(app.settings.canvas_bg[0], app.settings.canvas_bg[1], app.settings.canvas_bg[2]));
    let rect = app.view.rect;
    let mut step = app.settings.snap_spacing;
    while step * app.view.scale < 10.0 {
        step *= 5.0;
    }
    while step * app.view.scale > 80.0 {
        step /= 5.0;
    }
    // The grid of the UCS: the corners of the view in its coordinates.
    let ucs = app.doc.header.ucs;
    let vb = app.view.world_bbox();
    let corners = [vb.min, Point2::new(vb.max.x, vb.min.y), vb.max, Point2::new(vb.min.x, vb.max.y)].map(|c| ucs.to_ucs(c));
    let (mut lo, mut hi) = (corners[0], corners[0]);
    for c in corners {
        (lo.x, lo.y, hi.x, hi.y) = (lo.x.min(c.x), lo.y.min(c.y), hi.x.max(c.x), hi.y.max(c.y));
    }
    let i0 = (lo.x / step).floor() as i64;
    let i1 = (hi.x / step).ceil() as i64;
    let j0 = (lo.y / step).floor() as i64;
    let j1 = (hi.y / step).ceil() as i64;
    if (i1 - i0) > 600 || (j1 - j0) > 600 {
        return;
    }
    let painter = painter.with_clip_rect(rect);
    let seg = |a: Point2, b: Point2, c: Color32| {
        painter.line_segment([app.view.w2s(ucs.to_world(a)), app.view.w2s(ucs.to_world(b))], Stroke::new(1.0, c));
    };
    for i in i0..=i1 {
        let x = i as f64 * step;
        let c = if i == 0 { theme::AXIS_Y } else if i % 5 == 0 { major } else { minor };
        seg(Point2::new(x, lo.y), Point2::new(x, hi.y), c);
    }
    for j in j0..=j1 {
        let y = j as f64 * step;
        let c = if j == 0 { theme::AXIS_X } else if j % 5 == 0 { major } else { minor };
        seg(Point2::new(lo.x, y), Point2::new(hi.x, y), c);
    }
}

fn draw_grips(app: &DraftworkApp, painter: &Painter) {
    if app.engine.is_active() || app.selection.len() > MAX_GRIP_ENTITIES {
        return;
    }
    let s = app.settings.pickbox * 0.9;
    let hover = app.raw_cursor.map(|c| app.view.w2s(c));
    for id in &app.selection {
        let Some(e) = app.doc.entity(*id) else { continue };
        for (i, g) in grip_points(&e.kind).into_iter().enumerate() {
            let p = app.view.w2s(g);
            let hot = app.grip.is_some_and(|gd| gd.id == *id && gd.index == i)
                || hover.is_some_and(|h| h.distance(p) <= app.settings.pickbox * 0.6 + 2.0);
            let r = Rect::from_center_size(p, vec2(s, s));
            painter.rect_filled(r, 0.0, if hot { theme::GRIP_HOT } else { theme::GRIP });
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_rgb(10, 20, 40)), egui::StrokeKind::Outside);
        }
        for (i, g) in app.doc.dynamic_grips(e).into_iter().enumerate() {
            let p = app.view.w2s(g.at);
            let hot = app.grip.is_some_and(|gd| gd.id == *id && gd.index == crate::grips::DYNAMIC + i)
                || hover.is_some_and(|h| h.distance(p) <= app.settings.pickbox * 0.8 + 2.0);
            dynamic_grip(painter, p, s * 1.25, g.kind, if hot { theme::GRIP_HOT } else { theme::DYNAMIC_GRIP });
        }
    }
}

/// The grips of the parameters of dynamic blocks, as AutoCAD draws them.
fn dynamic_grip(painter: &Painter, p: Pos2, s: f32, kind: draftwork_core::dynamic::GripKind, fill: Color32) {
    use draftwork_core::dynamic::GripKind;
    let ink = Stroke::new(1.0, Color32::from_rgb(10, 20, 40));
    let h = s / 2.0;
    let poly = |pts: Vec<Pos2>| {
        painter.add(Shape::convex_polygon(pts, fill, ink));
    };
    match kind {
        GripKind::Linear { dir } => {
            // An arrow along the parameter (the screen has y downwards).
            let d = vec2(dir.x as f32, -dir.y as f32);
            let n = vec2(-d.y, d.x);
            poly(vec![p + d * h * 1.2, p - d * h * 0.8 + n * h, p - d * h * 0.8 - n * h]);
        }
        GripKind::Rotation => {
            painter.circle_filled(p, h, fill);
            painter.circle_stroke(p, h, ink);
        }
        GripKind::Flip => {
            // Two arrows, back to back.
            poly(vec![pos2(p.x - h * 1.3, p.y), pos2(p.x - h * 0.2, p.y - h), pos2(p.x - h * 0.2, p.y + h)]);
            poly(vec![pos2(p.x + h * 1.3, p.y), pos2(p.x + h * 0.2, p.y + h), pos2(p.x + h * 0.2, p.y - h)]);
        }
        GripKind::Visibility => {
            poly(vec![pos2(p.x - h, p.y - h * 0.6), pos2(p.x + h, p.y - h * 0.6), pos2(p.x, p.y + h * 0.8)]);
        }
    }
}

/// The list of the visibility states, opened by the grip of a dynamic block.
fn visibility_menu(app: &mut DraftworkApp, ui: &egui::Ui) {
    let Some((id, pos)) = app.visibility_menu else { return };
    let Some((_, states, now)) = app.doc.entity(id).and_then(|e| app.doc.visibility(e)) else {
        app.visibility_menu = None;
        return;
    };
    let mut chosen = None;
    let area = egui::Area::new(egui::Id::NULL.with("visibility_menu")).order(egui::Order::Foreground).fixed_pos(pos + vec2(10.0, 10.0)).show(ui.ctx(), |ui| {
        egui::Frame::menu(ui.style()).show(ui, |ui| {
            ui.set_min_width(160.0);
            for (i, s) in states.iter().enumerate() {
                let mark = if now == Some(i) { "✔ " } else { "    " };
                if ui.selectable_label(now == Some(i), format!("{mark}{s}")).clicked() {
                    chosen = Some(s.clone());
                }
            }
        });
    });
    if let Some(s) = chosen {
        app.doc.begin("PROPERTIES");
        app.doc.set_visibility(id, &s);
        app.doc.commit();
        app.visibility_menu = None;
    } else if ui.ctx().input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() || ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
        app.visibility_menu = None;
    }
}

fn draw_crosshair(app: &DraftworkApp, painter: &Painter, p: Pos2) {
    let rect = app.view.rect;
    let col = theme::foreground(app.settings.light_canvas());
    let st = Stroke::new(1.0, col);
    let entity_mode = mode(app) == Some(InputMode::Entity);
    if !entity_mode {
        let mut arm = rect.width().max(rect.height()) * app.settings.cursor_size / 100.0;
        let gap = if selecting(app) { app.settings.pickbox / 2.0 } else { 0.0 };
        // Along the axes of the UCS.
        let (ax, ay) = app.doc.header.ucs.axes();
        let (dx, dy) = (vec2(ax.x as f32, -ax.y as f32), vec2(ay.x as f32, -ay.y as f32));
        if app.doc.header.ucs.angle != 0.0 && app.settings.cursor_size >= 100.0 {
            // Full screen arms turned: long enough to cross the whole view.
            arm *= 1.5;
        }
        let paint = painter.with_clip_rect(rect);
        for d in [dx, dy] {
            paint.line_segment([p - d * arm, p - d * gap], st);
            paint.line_segment([p + d * gap, p + d * arm], st);
        }
    }
    if selecting(app) || entity_mode {
        let b = app.settings.pickbox;
        painter.rect_stroke(Rect::from_center_size(p, vec2(b, b)), 0.0, st, egui::StrokeKind::Middle);
    }
}

fn tooltip(painter: &Painter, at: Pos2, text: &str) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(12.0), Color32::from_rgb(230, 233, 238));
    let r = Rect::from_min_size(at, galley.size() + vec2(10.0, 6.0));
    painter.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(48, 56, 68, 235));
    painter.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::from_rgb(90, 100, 118)), egui::StrokeKind::Inside);
    painter.galley(at + vec2(5.0, 3.0), galley, Color32::from_rgb(230, 233, 238));
}

/// Dynamic input (F12): prompt and typed text next to the cursor.
fn draw_dynamic_input(app: &DraftworkApp, painter: &Painter, p: Pos2) {
    let mut text = match app.engine.prompt() {
        Some(pr) => pr.message.trim_end_matches(':').to_string(),
        None => String::new(),
    };
    if !app.input.is_empty() {
        if text.is_empty() {
            text = app.input.clone();
        } else {
            text = format!("{text}:  {}", app.input);
        }
    } else if let (Some(b), Some(c)) = (base_point(app).filter(|_| wants_point(app)), app.cursor) {
        let d = c - b;
        text = format!(
            "{text}   {:.4} < {:.0}°",
            d.length(),
            draftwork_geom::rad_to_deg(draftwork_geom::normalize_angle(d.angle() - app.doc.header.ucs.angle))
        );
    } else if text.is_empty() {
        return;
    }
    tooltip(painter, p + vec2(18.0, 18.0), &text);
}

/// The UCS icon: at the origin of the UCS when it is in sight, otherwise in the corner;
/// its axes are those of the UCS, a "W" marks the world.
fn draw_ucs_icon(app: &DraftworkApp, painter: &Painter, rect: Rect) {
    let ucs = app.doc.header.ucs;
    let len = 42.0;
    let corner = pos2(rect.left() + 30.0, rect.bottom() - 30.0);
    let at = app.view.w2s(ucs.origin);
    let inner = rect.shrink(len + 20.0);
    let o = if !ucs.is_world() && inner.contains(at) { at } else { corner };
    // Screen y grows downwards.
    let (ax, ay) = ucs.axes();
    let (dx, dy) = (vec2(ax.x as f32, -ax.y as f32), vec2(ay.x as f32, -ay.y as f32));
    let perp = |d: egui::Vec2| vec2(-d.y, d.x);
    let rx = Stroke::new(2.0, Color32::from_rgb(230, 70, 70));
    let gy = Stroke::new(2.0, Color32::from_rgb(90, 200, 90));
    for (d, st, name) in [(dx, rx, "X"), (dy, gy, "Y")] {
        painter.line_segment([o, o + d * len], st);
        painter.add(Shape::convex_polygon(vec![o + d * (len + 6.0), o + d * (len - 2.0) + perp(d) * 4.0, o + d * (len - 2.0) - perp(d) * 4.0], st.color, Stroke::NONE));
        painter.text(o + d * (len + 14.0), Align2::CENTER_CENTER, name, FontId::proportional(12.0), st.color);
    }
    painter.rect_filled(Rect::from_center_size(o, vec2(6.0, 6.0)), 0.0, Color32::from_rgb(200, 200, 200));
    if ucs.is_world() {
        painter.text(o + (dx + dy) * 14.0, Align2::CENTER_CENTER, "W", FontId::proportional(11.0), Color32::from_rgb(200, 200, 200));
    }
}

/// OSNAP marker with the standard shape for each snap kind.
fn draw_snap_marker(painter: &Painter, p: Pos2, kind: SnapKind) {
    let s = 7.0;
    let st = Stroke::new(2.0, theme::SNAP_MARKER);
    match kind {
        SnapKind::Endpoint => {
            painter.rect_stroke(Rect::from_center_size(p, vec2(2.0 * s, 2.0 * s)), 0.0, st, egui::StrokeKind::Middle);
        }
        SnapKind::Midpoint => {
            let pts = vec![pos2(p.x, p.y - s), pos2(p.x + s, p.y + s * 0.8), pos2(p.x - s, p.y + s * 0.8), pos2(p.x, p.y - s)];
            painter.add(Shape::line(pts, st));
        }
        SnapKind::Center => {
            painter.circle_stroke(p, s, st);
        }
        SnapKind::Node => {
            painter.circle_stroke(p, s, st);
            painter.line_segment([pos2(p.x - s * 0.7, p.y - s * 0.7), pos2(p.x + s * 0.7, p.y + s * 0.7)], st);
            painter.line_segment([pos2(p.x - s * 0.7, p.y + s * 0.7), pos2(p.x + s * 0.7, p.y - s * 0.7)], st);
        }
        SnapKind::Quadrant => {
            let pts = vec![pos2(p.x, p.y - s), pos2(p.x + s, p.y), pos2(p.x, p.y + s), pos2(p.x - s, p.y), pos2(p.x, p.y - s)];
            painter.add(Shape::line(pts, st));
        }
        SnapKind::Intersection => {
            painter.line_segment([pos2(p.x - s, p.y - s), pos2(p.x + s, p.y + s)], st);
            painter.line_segment([pos2(p.x - s, p.y + s), pos2(p.x + s, p.y - s)], st);
        }
        SnapKind::Insertion => {
            let pts = vec![
                pos2(p.x - s, p.y - s), pos2(p.x + 2.0, p.y - s), pos2(p.x + 2.0, p.y - 2.0), pos2(p.x + s, p.y - 2.0),
                pos2(p.x + s, p.y + s), pos2(p.x - 2.0, p.y + s), pos2(p.x - 2.0, p.y + 2.0), pos2(p.x - s, p.y + 2.0), pos2(p.x - s, p.y - s),
            ];
            painter.add(Shape::line(pts, st));
        }
        SnapKind::Perpendicular => {
            painter.line_segment([pos2(p.x - s, p.y + s), pos2(p.x + s, p.y + s)], st);
            painter.line_segment([pos2(p.x - s, p.y + s), pos2(p.x - s, p.y - s)], st);
            painter.add(Shape::line(vec![pos2(p.x - s, p.y), pos2(p.x, p.y), pos2(p.x, p.y + s)], st));
        }
        SnapKind::Tangent => {
            painter.circle_stroke(p, s * 0.8, st);
            painter.line_segment([pos2(p.x - s, p.y - s * 0.8), pos2(p.x + s, p.y - s * 0.8)], st);
        }
        SnapKind::Nearest => {
            let pts = vec![pos2(p.x - s, p.y - s), pos2(p.x + s, p.y - s), pos2(p.x - s, p.y + s), pos2(p.x + s, p.y + s), pos2(p.x - s, p.y - s)];
            painter.add(Shape::line(pts, st));
        }
        SnapKind::Grid => {
            painter.circle_filled(p, 3.0, theme::SNAP_MARKER);
        }
    }
    painter.text(p + vec2(12.0, 12.0), Align2::LEFT_TOP, t!(snap_name(kind)), FontId::proportional(11.0), theme::SNAP_MARKER);
}

fn snap_name(k: SnapKind) -> &'static str {
    match k {
        SnapKind::Endpoint => "Endpoint",
        SnapKind::Midpoint => "Midpoint",
        SnapKind::Center => "Center",
        SnapKind::Node => "Node",
        SnapKind::Quadrant => "Quadrant",
        SnapKind::Intersection => "Intersection",
        SnapKind::Insertion => "Insertion",
        SnapKind::Perpendicular => "Perpendicular",
        SnapKind::Tangent => "Tangent",
        SnapKind::Nearest => "Nearest",
        SnapKind::Grid => "Grid",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangle_corner_from_tracking_and_axis() {
        // Rectangle 100 x 60: drawing the top side from (100, 60) to the left; the first
        // point (0, 0) is acquired: vertical tracking line x = 0. The tracked point is a
        // little below the top side: the result is the exact corner (0, 60).
        let corner = align_with_axis(Point2::new(100.0, 60.0), Point2::new(0.0, 59.2), (Point2::ZERO, std::f64::consts::FRAC_PI_2), std::f64::consts::FRAC_PI_2, 0.0, 2.0);
        let (q, ang) = corner.unwrap();
        assert!(q.approx_eq(Point2::new(0.0, 60.0), 1e-9), "{q:?}");
        assert!((draftwork_geom::normalize_angle(ang) - std::f64::consts::PI).abs() < 1e-9);
        // Too far from the horizontal: no alignment with the axis.
        assert!(align_with_axis(Point2::new(100.0, 60.0), Point2::new(0.0, 40.0), (Point2::ZERO, std::f64::consts::FRAC_PI_2), std::f64::consts::FRAC_PI_2, 0.0, 2.0).is_none());
    }
}
