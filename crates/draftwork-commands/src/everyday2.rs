// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! More everyday commands: COPYBASE, PASTEORIG, BOUNDARY, HATCHEDIT, SPLINEDIT, RENAME
//! and TEXTEDIT.

use crate::clipboard::make_clip_at;
use crate::engine::{Command, Ctx, Request};
use crate::prompt::{Input, InputMode, Prompt, Step};
use draftwork_core::entity::*;
use draftwork_core::{Document, Entity, EntityId};
use draftwork_geom::{Affine2, Point2};
use draftwork_i18n::tf;

// ------------------------------------------------------------------ COPYBASE / PASTEORIG

/// COPYBASE: copies to the clipboard with a chosen base point.
#[derive(Default)]
pub struct CopyBaseCmd {
    base: Option<Point2>,
    ids: Vec<EntityId>,
}

impl CopyBaseCmd {
    fn run(&self, ctx: &mut Ctx, ids: &[EntityId]) -> Step {
        if let (Some(base), false) = (self.base, ids.is_empty()) {
            let c = make_clip_at(ctx.doc, ids, base);
            ctx.print(tf!("{} objects copied to the clipboard.", c.entities.len()));
            ctx.vars.clipboard = Some(c);
            ctx.vars.clipboard_new = true;
        }
        Step::Done
    }
}

impl Command for CopyBaseCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        self.ids = std::mem::take(ctx.selection);
        Step::Prompt(Prompt::point("Specify base point"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Point(p) if self.base.is_none() => {
                self.base = Some(p);
                if self.ids.is_empty() { Step::Prompt(Prompt::select("Select objects")) } else { self.run(ctx, &self.ids) }
            }
            Input::SelectionDone => {
                let ids = std::mem::take(ctx.selection);
                self.run(ctx, &ids)
            }
            _ => Step::Done,
        }
    }
}

/// PASTEORIG: pastes where the objects were copied.
pub struct PasteOrigCmd;

impl Command for PasteOrigCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let Some(clip) = ctx.vars.clipboard.clone() else {
            ctx.print("The clipboard is empty.");
            return Step::Done;
        };
        for b in &clip.blocks {
            if ctx.doc.block(&b.name).is_none() {
                ctx.doc.insert_block(b.clone());
            }
        }
        let ids = crate::clipboard::paste(ctx.doc, &clip, &Affine2::translation(clip.origin - Point2::ZERO));
        ctx.print(tf!("{} objects pasted.", ids.len()));
        Step::Done
    }

    fn input(&mut self, _ctx: &mut Ctx, _input: Input) -> Step {
        Step::Done
    }
}

// ------------------------------------------------------------------ BOUNDARY

/// BOUNDARY: closed polylines (the outline and its islands) around a picked point.
pub struct BoundaryCmd;

impl Command for BoundaryCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::point("Pick internal point"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let Input::Point(p) = input else { return Step::Done };
        match crate::boundary::find_boundary(ctx.doc, p) {
            Ok(loops) => {
                let count = loops.len();
                for l in loops {
                    let e = ctx.doc.new_entity(Polyline { vertices: l.vertices, closed: true, frame: None });
                    ctx.doc.add(e);
                }
                ctx.print(tf!("{} polylines created.", count));
            }
            Err(m) => ctx.print(m),
        }
        Step::Prompt(Prompt::point("Pick internal point"))
    }
}

// ------------------------------------------------------------------ HATCHEDIT

/// HATCHEDIT: pattern, scale and angle of existing hatches.
#[derive(Default)]
pub struct HatchEditCmd {
    ids: Vec<EntityId>,
    option: String,
}

impl HatchEditCmd {
    fn options() -> Step {
        Step::Prompt(Prompt::new("Enter hatch option", InputMode::Keyword).keywords(&[("Pattern", "P"), ("Scale", "SC"), ("Angle", "A"), ("Pick internal points", "K"), ("Remove boundary", "R"), ("Recreate boundary", "B")]))
    }

    fn take(&mut self, ctx: &mut Ctx) -> Step {
        let all = ctx.take_selection();
        self.ids = all.into_iter().filter(|id| matches!(ctx.doc.entity(*id).map(|e| &e.kind), Some(EntityKind::Hatch(_)))).collect();
        if self.ids.is_empty() {
            ctx.print("No objects selected.");
            return Step::Done;
        }
        Self::options()
    }

    fn edit(&self, ctx: &mut Ctx, f: impl Fn(&mut Hatch)) -> Step {
        for id in &self.ids {
            ctx.doc.modify(*id, |e| {
                if let EntityKind::Hatch(h) = &mut e.kind {
                    f(h);
                }
            });
        }
        ctx.print(tf!("{} hatches changed.", self.ids.len()));
        Self::options()
    }
}

/// Scales and rotates the lines of a hatch defined in its file (the predefined
/// patterns are built from the scale and the angle).
fn transform_lines(h: &mut Hatch, scale: f64, angle: f64) {
    let t = Affine2::scale(scale, scale).then(&Affine2::rotation(angle));
    for l in &mut h.pattern_lines {
        l.angle += angle;
        l.base = t.apply(l.base);
        l.offset = t.apply_vec(l.offset);
        l.dashes.iter_mut().for_each(|d| *d *= scale);
    }
}

impl Command for HatchEditCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.selection.is_empty() { Step::Prompt(Prompt::select("Select hatch objects")) } else { self.take(ctx) }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => self.take(ctx),
            Input::Keyword(k) => {
                self.option = k;
                match self.option.as_str() {
                    "P" => Step::Prompt(Prompt::text(&tf!("Pattern name ({})", pattern_names().join(", ")))),
                    "SC" => Step::Prompt(Prompt::value("Pattern scale")),
                    "K" => Step::Prompt(Prompt::point("Pick internal point")),
                    "R" => Step::Prompt(Prompt::point("Pick a point on the boundary to remove")),
                    "B" => {
                        let mut count = 0;
                        for id in &self.ids {
                            let Some(EntityKind::Hatch(h)) = ctx.doc.entity(*id).map(|e| e.kind.clone()) else { continue };
                            for l in h.loops {
                                let e = ctx.doc.new_entity(Polyline { vertices: l.vertices, closed: true, frame: None });
                                ctx.doc.add(e);
                                count += 1;
                            }
                        }
                        ctx.print(tf!("{} polylines created.", count));
                        Self::options()
                    }
                    _ => Step::Prompt(Prompt::new("Pattern angle", InputMode::Value)),
                }
            }
            Input::Text(t) if self.option == "P" => {
                let name = t.trim().to_uppercase();
                if !pattern_names().iter().any(|n| *n == name) {
                    ctx.print(tf!("Unknown pattern \"{}\".", name));
                    return Self::options();
                }
                self.edit(ctx, |h| {
                    h.solid = name == "SOLID";
                    h.pattern = name.clone();
                    h.pattern_lines.clear();
                })
            }
            Input::Point(p) if self.option == "K" => match crate::boundary::find_boundary(ctx.doc, p) {
                // The area joins the first hatch selected.
                Ok(loops) => {
                    if let Some(id) = self.ids.first() {
                        ctx.doc.modify(*id, |e| {
                            if let EntityKind::Hatch(h) = &mut e.kind {
                                h.loops.extend(loops);
                            }
                        });
                    }
                    Self::options()
                }
                Err(m) => {
                    ctx.print(m);
                    Self::options()
                }
            },
            Input::Point(p) if self.option == "R" => {
                // The boundary nearest to the point.
                let dist = |l: &HatchLoop| {
                    let pl = EntityKind::Polyline(Polyline { vertices: l.vertices.clone(), closed: true, frame: None });
                    pl.curves().iter().map(|c| c.distance_to(p)).fold(f64::INFINITY, f64::min)
                };
                let mut best: Option<(f64, EntityId, usize, usize)> = None;
                for id in &self.ids {
                    let Some(EntityKind::Hatch(h)) = ctx.doc.entity(*id).map(|e| &e.kind) else { continue };
                    for (i, l) in h.loops.iter().enumerate() {
                        let d = dist(l);
                        if best.is_none_or(|b| d < b.0) {
                            best = Some((d, *id, i, h.loops.len()));
                        }
                    }
                }
                match best {
                    Some((_, _, _, 1)) => ctx.print("A hatch needs at least one boundary."),
                    Some((_, id, i, _)) => {
                        ctx.doc.modify(id, |e| {
                            if let EntityKind::Hatch(h) = &mut e.kind {
                                h.loops.remove(i);
                            }
                        });
                    }
                    None => {}
                }
                Self::options()
            }
            Input::Value(v) if self.option == "SC" && v > 0.0 => self.edit(ctx, |h| {
                let k = if h.scale > 0.0 { v / h.scale } else { 1.0 };
                transform_lines(h, k, 0.0);
                h.scale = v;
            }),
            Input::Value(v) if self.option == "A" => self.edit(ctx, |h| {
                let a = v.to_radians();
                transform_lines(h, 1.0, a - h.angle);
                h.angle = a;
            }),
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ SPLINEDIT

/// The same spline from its end to its start.
pub fn reversed_spline(s: &Spline) -> Spline {
    let mut r = s.clone();
    r.control_points.reverse();
    r.weights.reverse();
    r.fit_points.reverse();
    let (lo, hi) = (s.knots.first().copied().unwrap_or(0.0), s.knots.last().copied().unwrap_or(0.0));
    r.knots = s.knots.iter().rev().map(|k| lo + hi - k).collect();
    r
}

/// The spline closed smoothly: periodic, with the same control points.
pub fn closed_spline(s: &Spline) -> Option<Spline> {
    let (mut pts, d) = (s.control_points.clone(), s.degree);
    if s.closed || pts.len() <= d || d < 2 {
        return None;
    }
    let mut weights = s.weights.clone();
    let weighted = weights.len() == pts.len();
    if pts[0].approx_eq(pts[pts.len() - 1], 1e-9) {
        pts.pop();
        weights.pop();
    }
    if pts.len() < d.max(3) {
        return None;
    }
    pts.extend_from_within(0..d);
    if weighted {
        weights.extend_from_within(0..d);
    } else {
        weights.clear();
    }
    let knots = (0..pts.len() + d + 1).map(|i| i as f64).collect();
    Some(Spline { degree: d, control_points: pts, weights, knots, fit_points: vec![], closed: true })
}

/// The same curve with its ends unclamped (The NURBS Book, A12.1): a closed spline
/// rewritten by AutoCAD (end knots repeated, the first control point again at the end)
/// becomes periodic again, its first control points again at its end.
pub fn unclamped(s: &Spline) -> Option<Spline> {
    let p = s.degree;
    let n = s.control_points.len().checked_sub(1)?;
    let mut u = s.knots.clone();
    if p < 2 || n < 2 * p || u.len() != n + p + 2 {
        return None;
    }
    let clamped = (0..p).all(|i| (u[i] - u[p]).abs() < 1e-12 && (u[n + 1 + i] - u[n + 1]).abs() < 1e-12);
    if !clamped {
        return None;
    }
    let weighted = s.weights.len() == n + 1;
    // Homogeneous points.
    let mut pw: Vec<[f64; 3]> = s
        .control_points
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let w = if weighted { s.weights[i] } else { 1.0 };
            [c.x * w, c.y * w, w]
        })
        .collect();
    let mix = |a: [f64; 3], b: [f64; 3], alfa: f64, left: bool| -> [f64; 3] {
        std::array::from_fn(|i| if left { (a[i] - alfa * b[i]) / (1.0 - alfa) } else { (a[i] - (1.0 - alfa) * b[i]) / alfa })
    };
    for i in 0..=p - 2 {
        u[p - i - 1] = u[p - i] - (u[n - i + 1] - u[n - i]);
        let mut k = p - 1;
        for j in (0..=i).rev() {
            let alfa = (u[p] - u[k]) / (u[p + j + 1] - u[k]);
            pw[j] = mix(pw[j], pw[j + 1], alfa, true);
            k = k.wrapping_sub(1);
        }
    }
    u[0] = u[1] - (u[n - p + 2] - u[n - p + 1]);
    for i in 0..=p - 2 {
        u[n + i + 2] = u[n + i + 1] + (u[p + i + 1] - u[p + i]);
        for j in (0..=i).rev() {
            let alfa = (u[n + 1] - u[n - j]) / (u[n - j + i + 2] - u[n - j]);
            pw[n - j] = mix(pw[n - j], pw[n - j - 1], alfa, false);
        }
    }
    u[n + p + 1] = u[n + p] + (u[2 * p] - u[2 * p - 1]);
    if pw.iter().flatten().any(|v| !v.is_finite()) || pw.iter().any(|q| q[2].abs() < 1e-12) {
        return None;
    }
    let control_points = pw.iter().map(|q| Point2::new(q[0] / q[2], q[1] / q[2])).collect();
    let weights = if weighted { pw.iter().map(|q| q[2]).collect() } else { vec![] };
    Some(Spline { degree: p, control_points, weights, knots: u, fit_points: vec![], closed: s.closed })
}

/// A periodic spline as an open one with the same control points (what
/// [`closed_spline`] added is removed); also one AutoCAD rewrote with clamped ends.
pub fn opened_spline(s: &Spline) -> Option<Spline> {
    let wrapped = |s: &Spline| {
        let (k, d) = (s.control_points.len(), s.degree);
        let size = s.control_points.iter().fold(1.0f64, |m, p| m.max(p.x.abs()).max(p.y.abs()));
        s.closed && k > 2 * d && (0..d).all(|i| s.control_points[i].approx_eq(s.control_points[k - d + i], 1e-6 * size))
    };
    let unclamped_form;
    let s = if wrapped(s) {
        s
    } else {
        unclamped_form = unclamped(s).filter(|u| wrapped(u))?;
        &unclamped_form
    };
    let (k, d) = (s.control_points.len(), s.degree);
    let pts = s.control_points[..k - d].to_vec();
    let weights = if s.weights.len() == k { s.weights[..k - d].to_vec() } else { vec![] };
    let knots = draftwork_geom::spline::clamped_uniform_knots(pts.len(), d);
    Some(Spline { degree: d, control_points: pts, weights, knots, fit_points: vec![], closed: false })
}

/// SPLINEDIT: closes, opens and reverses a spline or converts it to a polyline.
#[derive(Default)]
pub struct SplineditCmd {
    id: Option<EntityId>,
}

impl SplineditCmd {
    fn options() -> Step {
        Step::Prompt(Prompt::new("Enter an option", InputMode::Keyword).keywords(&[("Close", "C"), ("Open", "O"), ("Reverse", "R"), ("Convert to polyline", "P")]))
    }
}

impl Command for SplineditCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::entity("Select spline"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.id, input) {
            (None, Input::Entity(id, _)) => {
                if ctx.doc.is_locked(id) {
                    ctx.print("The object is on a locked layer.");
                    return Step::Done;
                }
                if !matches!(ctx.doc.entity(id).map(|e| &e.kind), Some(EntityKind::Spline(_))) {
                    ctx.print("The object is not a spline.");
                    return Step::Done;
                }
                self.id = Some(id);
                Self::options()
            }
            (Some(id), Input::Keyword(k)) if k == "C" || k == "O" => {
                let new = match ctx.doc.entity(id).map(|e| &e.kind) {
                    Some(EntityKind::Spline(s)) if k == "C" => closed_spline(s),
                    Some(EntityKind::Spline(s)) => opened_spline(s),
                    _ => None,
                };
                match new {
                    Some(s) => {
                        ctx.doc.modify(id, |e| e.kind = EntityKind::Spline(s));
                    }
                    None => ctx.print(if k == "C" { "The spline cannot be closed." } else { "The spline is not a closed smooth one." }),
                }
                Self::options()
            }
            (Some(id), Input::Keyword(k)) => {
                let convert = k == "P";
                ctx.doc.modify(id, |e| {
                    if let EntityKind::Spline(s) = &e.kind {
                        e.kind = if convert {
                            let mut pts = draftwork_core::geometry::spline_points(s);
                            let closed = pts.len() > 3 && pts[0].approx_eq(pts[pts.len() - 1], 1e-9);
                            if closed {
                                pts.pop();
                            }
                            EntityKind::Polyline(Polyline::from_points(&pts, closed))
                        } else {
                            EntityKind::Spline(reversed_spline(s))
                        };
                    }
                });
                if convert { Step::Done } else { Self::options() }
            }
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ RENAME

/// RENAME: layers, blocks, text and dimension styles, linetypes, everywhere they are
/// named. In the model space only: a layout being edited is a drawing of its own.
#[derive(Default)]
pub struct RenameCmd {
    kind: String,
    old: String,
}

/// A name AutoCAD accepts.
pub fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 255 && !s.chars().any(|c| "<>/\\\":;?*|,=`".contains(c) || c.is_control())
}

/// Replaces the name in an entity.
fn rename_in(e: &mut Entity, kind: &str, old: &str, new: &str) {
    let set = |s: &mut String| {
        if s.eq_ignore_ascii_case(old) {
            *s = new.to_string();
        }
    };
    match kind {
        "L" => {
            e.layers_mut().into_iter().for_each(set);
            if let EntityKind::Viewport(v) = &mut e.kind {
                v.frozen_layers.iter_mut().for_each(set);
            }
        }
        "LT" => set(&mut e.linetype),
        "B" => {
            if let EntityKind::Insert(i) = &mut e.kind {
                set(&mut i.block);
            }
        }
        "T" => match &mut e.kind {
            EntityKind::Text(t) => set(&mut t.style),
            EntityKind::MText(m) => set(&mut m.style),
            EntityKind::AttDef(a) => set(&mut a.text.style),
            EntityKind::Insert(i) => i.attributes.iter_mut().for_each(|a| set(&mut a.text.style)),
            EntityKind::Leader(l) => l.text.iter_mut().for_each(|m| set(&mut m.style)),
            _ => {}
        },
        _ => match &mut e.kind {
            EntityKind::Dimension(d) => set(&mut d.style),
            EntityKind::Tolerance(t) => set(&mut t.style),
            EntityKind::Leader(l) => set(&mut l.style),
            _ => {}
        },
    }
}

/// Renames a named object and everything that names it; false when the new name is
/// taken.
pub fn rename(doc: &mut Document, kind: &str, old: &str, new: &str) -> bool {
    let new_s = new.to_string();
    let done = doc.edit_tables(|d| {
        let ok = match kind {
            "L" => d.layers.rename(old, new, |l| l.name = new_s),
            "B" => d.rename_block(old, new),
            "T" => d.text_styles.rename(old, new, |t| t.name = new_s),
            "D" => d.dim_styles.rename(old, new, |t| t.name = new_s),
            _ => d.linetypes.rename(old, new, |t| t.name = new_s),
        };
        if !ok {
            return false;
        }
        let set = |s: &mut String| {
            if s.eq_ignore_ascii_case(old) {
                *s = new.to_string();
            }
        };
        match kind {
            "L" => set(&mut d.header.current_layer),
            "T" => {
                set(&mut d.header.current_text_style);
                let mut styles: Vec<_> = d.dim_styles.iter().cloned().collect();
                for st in &mut styles {
                    set(&mut st.text_style);
                    d.dim_styles.insert(st.clone());
                }
            }
            "D" => set(&mut d.header.current_dim_style),
            "LT" => {
                set(&mut d.header.current_linetype);
                let mut layers: Vec<_> = d.layers.iter().cloned().collect();
                for l in &mut layers {
                    set(&mut l.linetype);
                    d.layers.insert(l.clone());
                }
            }
            _ => {}
        }
        d.retain_block_entities(|e| {
            rename_in(e, kind, old, new);
            true
        });
        true
    });
    if done {
        let ids: Vec<EntityId> = doc.entities().map(|e| e.id).collect();
        for id in ids {
            let Some(before) = doc.entity(id) else { continue };
            // Only the entities that name it are copied.
            let uses = match kind {
                "L" => before.layer.eq_ignore_ascii_case(old),
                "LT" => before.linetype.eq_ignore_ascii_case(old),
                _ => !matches!(before.kind, EntityKind::Polyline(_) | EntityKind::Hatch(_)),
            };
            if uses {
                let mut e = before.clone();
                rename_in(&mut e, kind, old, new);
                doc.replace(id, e);
            }
        }
    }
    done
}

impl Command for RenameCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.vars.paper.is_some() || ctx.vars.block_editor.is_some() {
            ctx.print("This command works in the model space only.");
            return Step::Done;
        }
        Step::Prompt(
            Prompt::new("Enter object type to rename", InputMode::Keyword)
                .keywords(&[("Layer", "L"), ("Block", "B"), ("Text style", "T"), ("Dimension style", "D"), ("Linetype", "LT")]),
        )
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Keyword(k) if self.kind.is_empty() => {
                self.kind = k;
                Step::Prompt(Prompt::text("Enter the old name"))
            }
            Input::Text(t) if !self.kind.is_empty() && self.old.is_empty() => {
                let t = t.trim().to_string();
                let exists = match self.kind.as_str() {
                    "L" => ctx.doc.layers.contains(&t),
                    "B" => ctx.doc.block(&t).is_some(),
                    "T" => ctx.doc.text_styles.contains(&t),
                    "D" => ctx.doc.dim_styles.contains(&t),
                    _ => ctx.doc.linetypes.contains(&t),
                };
                let fixed = t.starts_with('*')
                    || match self.kind.as_str() {
                        "L" => t == "0" || t.eq_ignore_ascii_case("Defpoints"),
                        "T" | "D" => t.eq_ignore_ascii_case("Standard"),
                        "LT" => ["BYLAYER", "BYBLOCK", "CONTINUOUS"].iter().any(|n| t.eq_ignore_ascii_case(n)),
                        _ => false,
                    };
                if !exists || fixed {
                    ctx.print(if exists { tf!("\"{}\" cannot be renamed.", t) } else { tf!("\"{}\" does not exist.", t) });
                    return Step::Done;
                }
                self.old = t;
                Step::Prompt(Prompt::text("Enter the new name"))
            }
            Input::Text(t) if !self.old.is_empty() => {
                let t = t.trim();
                if valid_name(t) && rename(ctx.doc, &self.kind, &self.old, t) {
                    if self.kind == "B"
                        && let Some(b) = ctx.vars.last_block.as_mut().filter(|b| b.eq_ignore_ascii_case(&self.old))
                    {
                        *b = t.to_string();
                    }
                    ctx.print(tf!("\"{}\" renamed to \"{}\".", self.old, t));
                } else {
                    ctx.print(tf!("The name \"{}\" is not valid or already exists.", t));
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ TEXTEDIT

/// TEXTEDIT: edits a text where it is.
pub struct TextEditCmd;

impl Command for TextEditCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        match ctx.selection.as_slice() {
            [id] => self.open(ctx, *id),
            _ => Step::Prompt(Prompt::entity("Select a text")),
        }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Entity(id, _) => self.open(ctx, id),
            _ => Step::Done,
        }
    }
}

impl TextEditCmd {
    fn open(&self, ctx: &mut Ctx, id: EntityId) -> Step {
        if ctx.doc.is_locked(id) {
            ctx.print("The object is on a locked layer.");
        } else if matches!(ctx.doc.entity(id).map(|e| &e.kind), Some(EntityKind::Text(_) | EntityKind::MText(_))) {
            ctx.requests.push(Request::TextEditor(id));
        } else {
            ctx.print("The object is not a text.");
        }
        Step::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, default_registry};

    struct H {
        e: Engine,
        d: Document,
        s: Vec<EntityId>,
    }

    impl H {
        fn new() -> Self {
            Self { e: Engine::new(default_registry()), d: Document::new(), s: vec![] }
        }
        fn run(&mut self, t: &[&str]) {
            for t in t {
                self.e.text(t, Point2::new(1e4, 1e4), &mut self.d, &mut self.s, 0.1);
            }
        }
        fn ids(&self) -> Vec<EntityId> {
            self.d.entities().map(|e| e.id).collect()
        }
    }

    #[test]
    fn copybase_and_pasteorig() {
        let mut h = H::new();
        h.run(&["CIRCLE", "10,10", "5"]);
        h.s = h.ids();
        h.run(&["COPYBASE", "10,10", "PASTECLIP", "100,0"]);
        let centers = |h: &H| -> Vec<Point2> {
            h.d.entities()
                .filter_map(|e| match &e.kind {
                    EntityKind::Circle(c) => Some(c.center),
                    _ => None,
                })
                .collect()
        };
        assert!(centers(&h)[1].approx_eq(Point2::new(100.0, 0.0), 1e-9));
        h.run(&["PASTEORIG"]);
        assert!(centers(&h)[2].approx_eq(Point2::new(10.0, 10.0), 1e-9));
        // Into another drawing.
        h.d = Document::new();
        h.run(&["PASTEORIG"]);
        assert!(centers(&h)[0].approx_eq(Point2::new(10.0, 10.0), 1e-9));
    }

    #[test]
    fn boundary_polyline() {
        let mut h = H::new();
        h.run(&["LINE", "0,0", "10,0", "10,10", "0,10", "0,0", "", "BOUNDARY", "5,5", ""]);
        let Some(EntityKind::Polyline(p)) = h.d.entities().last().map(|e| e.kind.clone()) else { panic!("{:?}", h.e.history) };
        assert!(p.closed);
        assert!((crate::everyday::object_area(&EntityKind::Polyline(p)).unwrap().0 - 100.0).abs() < 1e-6);
    }

    #[test]
    fn hatch_edit() {
        let mut h = H::new();
        let line = PatternLine { angle: 0.0, base: Point2::new(1.0, 0.0), offset: draftwork_geom::Vec2::new(0.0, 2.0), dashes: vec![3.0] };
        let hatch = Hatch { pattern: "CUSTOM".into(), solid: false, angle: 0.0, scale: 1.0, loops: vec![], pattern_lines: vec![line], flags: Default::default(), gradient: None };
        let id = h.d.add(Entity::new(hatch));
        h.s = vec![id];
        h.run(&["HATCHEDIT", "SC", "2", "A", "90", ""]);
        let get = |h: &H| match &h.d.entity(id).unwrap().kind {
            EntityKind::Hatch(x) => x.clone(),
            _ => panic!(),
        };
        let x = get(&h);
        let l = &x.pattern_lines[0];
        assert!(x.scale == 2.0 && l.dashes == [6.0] && l.base.approx_eq(Point2::new(0.0, 2.0), 1e-9), "{x:?}");
        assert!((l.offset.x + 4.0).abs() < 1e-9 && l.offset.y.abs() < 1e-9, "{x:?}");
        h.s = vec![id];
        h.run(&["HATCHEDIT", "P", "ANSI31", ""]);
        assert!(get(&h).pattern == "ANSI31" && get(&h).pattern_lines.is_empty());
    }

    #[test]
    fn reversed_spline_is_the_same_curve() {
        let s = Spline {
            degree: 2,
            control_points: vec![Point2::ZERO, Point2::new(5.0, 10.0), Point2::new(10.0, 0.0), Point2::new(15.0, 4.0)],
            weights: vec![],
            knots: vec![0.0, 0.0, 0.0, 0.3, 1.0, 1.0, 1.0],
            fit_points: vec![],
            closed: false,
        };
        let (a, mut b) = (draftwork_core::geometry::spline_points(&s), draftwork_core::geometry::spline_points(&reversed_spline(&s)));
        b.reverse();
        assert!(a.iter().zip(&b).all(|(p, q)| p.approx_eq(*q, 1e-9)));
    }

    #[test]
    fn rename_everywhere_and_undo() {
        let mut h = H::new();
        let mut line = Entity::new(Line::new(Point2::ZERO, Point2::new(1.0, 0.0)));
        line.layer = "Walls".into();
        let id = h.d.add(line.clone());
        let mut b = draftwork_core::Block::new("DOOR", Point2::ZERO);
        b.entities.push(line);
        b.entities.push(Entity::new(Viewport { id: 2, frozen_layers: vec!["WALLS".into()], ..Default::default() }));
        h.d.insert_block(b);
        let ins = h.d.add(Entity::new(Insert::new("DOOR", Point2::ZERO)));
        h.d.header.current_layer = "Walls".into();
        let names: Vec<String> = h.d.layers.iter().map(|l| l.name.clone()).collect();
        h.run(&["RENAME", "L", "walls", "Muri"]);
        assert!(h.d.layers.contains("MURI") && !h.d.layers.contains("Walls"), "{:?}", h.e.history);
        assert_eq!(h.d.header.current_layer, "Muri");
        assert_eq!(h.d.entity(id).unwrap().layer, "Muri");
        let x = h.d.block("DOOR").unwrap().entities.clone();
        assert!(x[0].layer == "Muri" && matches!(&x[1].kind, EntityKind::Viewport(v) if v.frozen_layers == ["Muri"]));
        h.run(&["RENAME", "B", "DOOR", "PORTA"]);
        assert!(h.d.block("DOOR").is_none() && h.d.block("PORTA").is_some());
        assert!(matches!(&h.d.entity(ins).unwrap().kind, EntityKind::Insert(i) if i.block == "PORTA"));
        // Two undo steps bring everything back, in the same order.
        h.run(&["U", "U"]);
        assert_eq!(h.d.layers.iter().map(|l| l.name.clone()).collect::<Vec<_>>(), names);
        assert_eq!(h.d.header.current_layer, "Walls");
        assert!(h.d.entity(id).unwrap().layer == "Walls" && h.d.block("DOOR").unwrap().entities[0].layer == "Walls");
        h.run(&["REDO"]);
        assert!(h.d.layers.contains("Muri") && h.d.block("DOOR").unwrap().entities[0].layer == "Muri");
        // Refused: taken, not valid, fixed names.
        h.run(&["RENAME", "L", "Muri", "0", "RENAME", "L", "Muri", "a/b", "RENAME", "L", "0", "RENAME", "T", "Standard"]);
        assert!(h.d.layers.contains("Muri") && h.d.layers.contains("0") && !h.e.is_active());
        // Only the case changes.
        h.run(&["RENAME", "L", "Muri", "MURI"]);
        assert_eq!(h.d.layers.get("muri").unwrap().name, "MURI");
    }

    #[test]
    fn spline_closes_smoothly_and_opens_again() {
        let pts: Vec<Point2> = [(0.0, 0.0), (10.0, 0.0), (12.0, 8.0), (5.0, 12.0), (-3.0, 6.0)].iter().map(|p| Point2::new(p.0, p.1)).collect();
        let s = Spline { degree: 3, control_points: pts.clone(), weights: vec![], knots: draftwork_geom::spline::clamped_uniform_knots(5, 3), fit_points: vec![], closed: false };
        let c = closed_spline(&s).unwrap();
        let t = draftwork_core::geometry::spline_points(&c);
        assert!(t[0].approx_eq(t[t.len() - 1], 1e-9));
        let (a, b) = ((t[1] - t[0]).normalize(), (t[t.len() - 1] - t[t.len() - 2]).normalize());
        assert!(a.dot(b) > 0.99, "no corner where it closes");
        assert!(closed_spline(&c).is_none() && opened_spline(&s).is_none());
        let o = opened_spline(&c).unwrap();
        assert_eq!((o.control_points, o.knots, o.closed), (pts.clone(), s.knots.clone(), false));
        // As AutoCAD writes it again: clamped ends, the curve point where it closes as the
        // first and last control point.
        let q = |i: usize| pts[i % 5];
        let at = |a: Point2, b: Point2, wa: f64| Point2::new(a.x * wa + b.x * (1.0 - wa), a.y * wa + b.y * (1.0 - wa));
        let seam = Point2::new((q(0).x + 4.0 * q(1).x + q(2).x) / 6.0, (q(0).y + 4.0 * q(1).y + q(2).y) / 6.0);
        let cps = vec![seam, at(q(1), q(2), 2.0 / 3.0), q(2), q(3), q(4), q(0), at(q(0), q(1), 1.0 / 3.0), seam];
        let knots = vec![3.0, 3.0, 3.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 8.0, 8.0, 8.0];
        let a = Spline { degree: 3, control_points: cps, weights: vec![], knots, fit_points: vec![], closed: true };
        let o = opened_spline(&a).unwrap();
        assert!(o.control_points.iter().zip(&pts).all(|(a, b)| a.approx_eq(*b, 1e-9)) && o.control_points.len() == 5, "{:?}", o.control_points);
        assert!(!o.closed && o.knots == s.knots);
        // A closed spline with a corner where it closes is not a smooth one.
        let mut corner = a.clone();
        corner.control_points[1].x += 3.0;
        assert!(opened_spline(&corner).is_none());
    }

    #[test]
    fn hatch_boundaries() {
        let sq = |x: f64, s: f64| HatchLoop { vertices: Polyline::from_points(&[Point2::new(x, 0.0), Point2::new(x + s, 0.0), Point2::new(x + s, s), Point2::new(x, s)], true).vertices };
        let mut d = Document::new();
        let id = d.add(Entity::new(Hatch { pattern: "ANSI31".into(), solid: false, angle: 0.0, scale: 1.0, loops: vec![sq(0.0, 10.0), sq(100.0, 10.0)], pattern_lines: vec![], flags: Default::default(), gradient: None }));
        let mut e = crate::Engine::new(crate::default_registry());
        let mut s = vec![id];
        for t in ["HATCHEDIT", "B", "R", "100,5", "R", "0,5", ""] {
            e.text(t, Point2::ZERO, &mut d, &mut s, 0.1);
        }
        assert_eq!(d.entity_count(), 3);
        let EntityKind::Hatch(h) = &d.entity(id).unwrap().kind else { panic!() };
        assert_eq!(h.loops, [sq(0.0, 10.0)], "the last boundary stays");
    }
}
