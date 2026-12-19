// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! HATCH, CHAMFER, BREAK, ARRAY, MATCHPROP, STRETCH and layer tools.

use crate::draw::ghost;
use crate::edit::{break_entity, chamfer_lines};
use crate::engine::{Command, Ctx};
use crate::prompt::{Input, InputMode, Prompt, Step};
use draftwork_core::entity::*;
use draftwork_core::geometry::{ellipse_points, spline_points};
use draftwork_core::{Document, Entity, EntityId};
use draftwork_geom::{Affine2, BBox, Point2, Vec2, deg_to_rad};
use std::f64::consts::TAU;

fn pre_or_select(ctx: &mut Ctx, ids: &mut Vec<EntityId>) -> bool {
    let pre = ctx.take_selection();
    if pre.is_empty() {
        false
    } else {
        ctx.print(draftwork_i18n::tf!("{} found", pre.len()));
        *ids = pre;
        true
    }
}

// ------------------------------------------------------------------ HATCH

/// Closed boundary taken from an entity (closed polyline, circle, ellipse, closed spline).
pub fn boundary_of(e: &EntityKind) -> Option<HatchLoop> {
    let vertices = match e {
        EntityKind::Polyline(pl) if pl.closed || pl.vertices.first().map(|v| v.pos) == pl.vertices.last().map(|v| v.pos) => {
            pl.vertices.clone()
        }
        EntityKind::Circle(c) => vec![
            PolyVertex::with_bulge(c.center.polar(0.0, c.radius), 1.0),
            PolyVertex::with_bulge(c.center.polar(std::f64::consts::PI, c.radius), 1.0),
        ],
        EntityKind::Ellipse(el) if el.is_full() => {
            let mut p = ellipse_points(el, el.major_axis.length() * 1e-3);
            p.pop();
            p.into_iter().map(PolyVertex::new).collect()
        }
        EntityKind::Spline(s) if s.closed => spline_points(s).into_iter().map(PolyVertex::new).collect(),
        _ => return None,
    };
    (vertices.len() >= 2).then_some(HatchLoop { vertices })
}

pub struct HatchCmd {
    stage: u8,
    /// GRADIENT: a gradient fill.
    gradient: bool,
    /// Boundaries collected by picking internal points.
    loops: Vec<HatchLoop>,
}

impl HatchCmd {
    fn main_prompt(&self, ctx: &Ctx) -> Step {
        if self.gradient {
            let g = &ctx.vars.gradient;
            return Step::Prompt(
                Prompt::point(&draftwork_i18n::tf!("Pick internal point (gradient {}, angle {}°)", g.name, deg_label(g.angle)))
                    .keywords(&[("Select objects", "S"), ("Type", "T"), ("Colors", "C"), ("Angle", "A"), ("Centered", "CE")]),
            );
        }
        Step::Prompt(
            Prompt::point(&draftwork_i18n::tf!(
                "Pick internal point (pattern {}, scale {}, angle {}°)",
                ctx.vars.hatch_pattern, ctx.vars.hatch_scale, ctx.vars.hatch_angle
            ))
            .keywords(&[("Select objects", "S"), ("Pattern", "P"), ("Scale", "SC"), ("Angle", "A")]),
        )
    }

    fn select_prompt() -> Step {
        Step::Prompt(Prompt::select("Select closed boundaries"))
    }

    fn create_loops(ctx: &mut Ctx, loops: Vec<HatchLoop>) -> Step {
        if loops.is_empty() {
            ctx.print("No valid closed boundary.");
            return Step::Done;
        }
        let gradient = ctx.vars.gradient_on;
        let solid = gradient || ctx.vars.hatch_pattern.eq_ignore_ascii_case("SOLID");
        let h = Hatch {
            pattern: ctx.vars.hatch_pattern.clone(),
            solid,
            angle: deg_to_rad(ctx.vars.hatch_angle),
            scale: ctx.vars.hatch_scale,
            loops,
            pattern_lines: vec![],
            flags: Default::default(),
            gradient: gradient.then(|| Box::new(ctx.vars.gradient.clone())),
        };
        ctx.doc.add(ctx.doc.new_entity(h));
        Step::Done
    }

    fn create(ctx: &mut Ctx, ids: Vec<EntityId>) -> Step {
        let loops: Vec<HatchLoop> = ids.iter().filter_map(|id| ctx.doc.entity(*id)).filter_map(|e| boundary_of(&e.kind)).collect();
        Self::create_loops(ctx, loops)
    }
}

impl HatchCmd {
    pub fn gradient() -> Self {
        Self { gradient: true, ..Self::default() }
    }
}

impl Default for HatchCmd {
    fn default() -> Self {
        Self { stage: 0, gradient: false, loops: vec![] }
    }
}

impl Command for HatchCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.vars.gradient_on = self.gradient;
        if self.gradient {
            let g = &ctx.vars.gradient;
            let line = draftwork_i18n::tf!("Gradient: {} from {} to {}, angle {}", g.name, rgb_name(g.color1), rgb_name(g.color2), deg_label(g.angle));
            ctx.print(line);
        }
        let mut ids = vec![];
        if pre_or_select(ctx, &mut ids) {
            return Self::create(ctx, ids);
        }
        self.main_prompt(ctx)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.stage, input) {
            (0, Input::Point(p)) => {
                ctx.print("Selecting everything... Analyzing the boundary.");
                match crate::boundary::find_boundary(ctx.doc, p) {
                    Ok(l) => {
                        ctx.print(draftwork_i18n::tf!("Boundary found ({} islands).", l.len() - 1));
                        self.loops.extend(l);
                    }
                    Err(m) => ctx.print(m),
                }
                self.main_prompt(ctx)
            }
            (0, Input::Enter) => Self::create_loops(ctx, std::mem::take(&mut self.loops)),
            (4, Input::SelectionDone) => {
                let ids = ctx.take_selection();
                let mut loops = std::mem::take(&mut self.loops);
                loops.extend(ids.iter().filter_map(|id| ctx.doc.entity(*id)).filter_map(|e| boundary_of(&e.kind)));
                Self::create_loops(ctx, loops)
            }
            (0, Input::Keyword(k)) if self.gradient && k != "S" => {
                let (s, p) = match k.as_str() {
                    "T" => (10, Step::Prompt(Prompt::text(&draftwork_i18n::tf!("Gradient type ({})", draftwork_core::entity::Gradient::NAMES.join(", "))))),
                    "C" => (11, Step::Prompt(Prompt::text("First color (index 1-255 or R,G,B)"))),
                    "CE" => {
                        let g = &mut ctx.vars.gradient;
                        g.shift = if g.shift == 0.0 { 0.25 } else { 0.0 };
                        let now = if g.shift == 0.0 { "Centered: yes" } else { "Centered: no" };
                        ctx.print(now);
                        (0, self.main_prompt(ctx))
                    }
                    _ => (13, Step::Prompt(Prompt::new("Gradient angle", InputMode::Value).with_default(deg_label(ctx.vars.gradient.angle)))),
                };
                self.stage = s;
                p
            }
            (10, Input::Text(t)) => {
                let name = t.trim().to_uppercase();
                if draftwork_core::entity::Gradient::NAMES.contains(&name.as_str()) {
                    ctx.vars.gradient.name = name;
                } else {
                    ctx.print(draftwork_i18n::tf!("Unknown gradient type \"{}\".", name));
                }
                self.stage = 0;
                self.main_prompt(ctx)
            }
            (11 | 12, Input::Text(t)) => match parse_rgb(&t) {
                Some(c) if self.stage == 11 => {
                    ctx.vars.gradient.color1 = c;
                    self.stage = 12;
                    Step::Prompt(Prompt::text("Second color (index 1-255, R,G,B, or Enter for one color)"))
                }
                Some(c) => {
                    (ctx.vars.gradient.color2, ctx.vars.gradient.one_color) = (c, false);
                    self.stage = 0;
                    self.main_prompt(ctx)
                }
                None if self.stage == 12 && t.trim().is_empty() => {
                    ctx.vars.gradient.one_color = true;
                    self.stage = 0;
                    self.main_prompt(ctx)
                }
                None => {
                    ctx.print("Invalid color.");
                    Step::Prompt(Prompt::text(if self.stage == 11 { "First color (index 1-255 or R,G,B)" } else { "Second color (index 1-255, R,G,B, or Enter for one color)" }))
                }
            },
            (12, Input::Enter) => {
                ctx.vars.gradient.one_color = true;
                self.stage = 0;
                self.main_prompt(ctx)
            }
            (13, Input::Value(v)) => {
                ctx.vars.gradient.angle = deg_to_rad(v);
                self.stage = 0;
                self.main_prompt(ctx)
            }
            (0, Input::Keyword(k)) => {
                let (s, p) = match k.as_str() {
                    "S" => (4, Self::select_prompt()),
                    "P" => (1, Step::Prompt(Prompt::text(&draftwork_i18n::tf!("Pattern name ({})", draftwork_core::entity::pattern_names().join(", "))))),
                    "SC" => (2, Step::Prompt(Prompt::value("Pattern scale").with_default(ctx.vars.hatch_scale))),
                    _ => (3, Step::Prompt(Prompt::new("Pattern angle", InputMode::Value).with_default(ctx.vars.hatch_angle))),
                };
                self.stage = s;
                p
            }
            (1, Input::Text(t)) => {
                let name = t.trim().to_uppercase();
                if draftwork_core::entity::pattern_names().iter().any(|n| *n == name) {
                    ctx.vars.hatch_pattern = name;
                } else {
                    ctx.print(draftwork_i18n::tf!("Unknown pattern \"{}\".", name));
                }
                self.stage = 0;
                self.main_prompt(ctx)
            }
            (2, Input::Value(v)) if v > 0.0 => {
                ctx.vars.hatch_scale = v;
                self.stage = 0;
                self.main_prompt(ctx)
            }
            (3, Input::Value(v)) => {
                ctx.vars.hatch_angle = v;
                self.stage = 0;
                self.main_prompt(ctx)
            }
            (0 | 4, _) => Self::create_loops(ctx, std::mem::take(&mut self.loops)),
            _ => {
                self.stage = 0;
                self.main_prompt(ctx)
            }
        }
    }

    fn preview(&self, _doc: &Document, _cursor: Point2) -> Vec<Entity> {
        // Boundaries found so far, highlighted while picking.
        self.loops
            .iter()
            .map(|l| ghost(Polyline { vertices: l.vertices.clone(), closed: true, frame: None }).with_color(draftwork_core::Color::Aci(4)))
            .collect()
    }
}

// ------------------------------------------------------------------ CHAMFER

#[derive(Default)]
pub struct ChamferCmd {
    first: Option<(EntityId, Point2)>,
    stage: u8,
}

impl ChamferCmd {
    fn first_prompt(ctx: &Ctx) -> Step {
        Step::Prompt(
            Prompt::entity(&draftwork_i18n::tf!("Select first line (dist1 = {}, dist2 = {})", ctx.vars.chamfer_d1, ctx.vars.chamfer_d2))
                .keywords(&[("Distance", "D"), ("Polyline", "P")]),
        )
    }
}

impl Command for ChamferCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.print(draftwork_i18n::tf!("(TRIM mode) Current chamfer Dist1 = {}, Dist2 = {}", ctx.vars.chamfer_d1, ctx.vars.chamfer_d2));
        Self::first_prompt(ctx)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let corner = crate::more2::Corner::Chamfer(ctx.vars.chamfer_d1, ctx.vars.chamfer_d2);
        match (self.stage, input) {
            (0, Input::Keyword(k)) if k == "P" => {
                self.stage = 3;
                Step::Prompt(Prompt::entity("Select 2D polyline"))
            }
            (3, Input::Entity(id, _)) => {
                if let Some(EntityKind::Polyline(pl)) = ctx.doc.entity(id).map(|e| e.kind.clone()) {
                    let (n, count) = crate::more2::polyline_all_corners(&pl, corner);
                    ctx.doc.modify(id, |e| e.kind = EntityKind::Polyline(n));
                    ctx.print(draftwork_i18n::tf!("{} lines chamfered.", count));
                }
                Step::Done
            }
            (0, Input::Keyword(_)) => {
                self.stage = 1;
                Step::Prompt(Prompt::value("Specify first chamfer distance").with_default(ctx.vars.chamfer_d1))
            }
            (1, inp) => {
                if let Input::Value(v) = inp {
                    ctx.vars.chamfer_d1 = v.max(0.0);
                }
                self.stage = 2;
                Step::Prompt(Prompt::value("Specify second chamfer distance").with_default(ctx.vars.chamfer_d1))
            }
            (2, inp) => {
                ctx.vars.chamfer_d2 = match inp {
                    Input::Value(v) => v.max(0.0),
                    _ => ctx.vars.chamfer_d1,
                };
                self.stage = 0;
                Self::first_prompt(ctx)
            }
            (0, Input::Entity(id, p)) => {
                if self.first.is_none() {
                    if !matches!(ctx.doc.entity(id).map(|e| &e.kind), Some(EntityKind::Line(_) | EntityKind::Polyline(_))) {
                        ctx.print("CHAMFER supports lines and polylines.");
                        return Self::first_prompt(ctx);
                    }
                    self.first = Some((id, p));
                    return Step::Prompt(Prompt::entity("Select second line"));
                }
                let (id1, q1) = self.first.unwrap();
                if id1 == id {
                    if let Some(EntityKind::Polyline(pl)) = ctx.doc.entity(id).map(|e| e.kind.clone()) {
                        match crate::more2::shared_vertex(&pl, q1, p).and_then(|k| crate::more2::polyline_corner(&pl, k, corner)) {
                            Some(n) => {
                                ctx.doc.modify(id, |e| e.kind = EntityKind::Polyline(n));
                            }
                            None => ctx.print("Select two adjacent straight segments of the polyline."),
                        }
                        return Step::Done;
                    }
                }
                let k1 = ctx.doc.entity(id1).map(|e| e.kind.clone());
                let k2 = ctx.doc.entity(id).map(|e| e.kind.clone());
                if let (Some(EntityKind::Line(l1)), Some(EntityKind::Line(l2))) = (k1, k2) {
                    if id1 == id {
                        ctx.print("Select two different lines.");
                        return Step::Prompt(Prompt::entity("Select second line"));
                    }
                    match chamfer_lines(&l1, q1, &l2, p, ctx.vars.chamfer_d1, ctx.vars.chamfer_d2) {
                        Ok((n1, n2, c)) => {
                            ctx.doc.modify(id1, |e| e.kind = EntityKind::Line(n1));
                            ctx.doc.modify(id, |e| e.kind = EntityKind::Line(n2));
                            if let Some(c) = c {
                                let props = ctx.doc.entity(id1).cloned().unwrap();
                                ctx.doc.add(Entity::new(c).with_props_of(&props));
                            }
                        }
                        Err(m) => ctx.print(m),
                    }
                } else {
                    ctx.print("CHAMFER currently supports lines only.");
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.first.map(|f| f.0).into_iter().collect()
    }
}

// ------------------------------------------------------------------ BREAK

#[derive(Default)]
pub struct BreakCmd {
    at_point: bool,
    target: Option<EntityId>,
    first: Option<Point2>,
    respecify: bool,
}

impl BreakCmd {
    pub fn at_point() -> Self {
        Self { at_point: true, ..Default::default() }
    }

    fn apply(&self, ctx: &mut Ctx, p2: Point2) -> Step {
        let (Some(id), Some(p1)) = (self.target, self.first) else { return Step::Done };
        match break_entity(ctx.doc, id, p1, p2) {
            Ok(pieces) => {
                let base = ctx.doc.entity(id).cloned().unwrap();
                ctx.doc.erase(id);
                for k in pieces {
                    let mut ne = base.clone();
                    ne.kind = k;
                    ctx.doc.add(ne);
                }
            }
            Err(m) => ctx.print(m),
        }
        Step::Done
    }
}

impl Command for BreakCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::entity("Select object"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Entity(id, p) if self.target.is_none() => {
                self.target = Some(id);
                if self.at_point {
                    return Step::Prompt(Prompt::point("Specify break point"));
                }
                self.first = Some(p);
                Step::Prompt(Prompt::point("Specify second break point").keywords(&[("First point", "F")]))
            }
            Input::Keyword(_) => {
                self.respecify = true;
                Step::Prompt(Prompt::point("Specify first break point"))
            }
            Input::Point(p) => {
                if self.at_point {
                    self.first = Some(p);
                    return self.apply(ctx, p);
                }
                if self.respecify {
                    self.respecify = false;
                    self.first = Some(p);
                    return Step::Prompt(Prompt::point("Specify second break point").with_base(p));
                }
                self.apply(ctx, p)
            }
            _ => Step::Done,
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.target.into_iter().collect()
    }
}

// ------------------------------------------------------------------ ARRAY

#[derive(Default)]
pub struct ArrayCmd {
    polar: bool,
    ids: Vec<EntityId>,
    stage: u8,
    center: Option<Point2>,
}

impl ArrayCmd {
    pub fn polar() -> Self {
        Self { polar: true, ..Default::default() }
    }

    fn after_select(&mut self, ctx: &mut Ctx) -> Step {
        self.stage = 1;
        if self.polar {
            Step::Prompt(Prompt::point("Specify center point of array"))
        } else {
            Step::Prompt(Prompt::value("Enter the number of rows").with_default(ctx.vars.array_rows))
        }
    }

    fn transforms(&self, vars: &crate::engine::Vars) -> Vec<Affine2> {
        let mut v = vec![];
        if self.polar {
            if let Some(c) = self.center {
                let n = vars.array_count.max(2);
                for i in 1..n {
                    v.push(Affine2::rotate_about(c, TAU * i as f64 / n as f64));
                }
            }
        } else {
            for r in 0..vars.array_rows.max(1) {
                for c in 0..vars.array_cols.max(1) {
                    if r == 0 && c == 0 {
                        continue;
                    }
                    v.push(Affine2::translation(Vec2::new(c as f64 * vars.array_col_dist, r as f64 * vars.array_row_dist)));
                }
            }
        }
        v
    }

    fn create(&self, ctx: &mut Ctx) -> Step {
        let mut n = 0;
        for t in self.transforms(ctx.vars) {
            for id in &self.ids {
                if let Some(e) = ctx.doc.entity(*id).cloned() {
                    ctx.doc.add(e.transformed(&t));
                    n += 1;
                }
            }
        }
        ctx.print(draftwork_i18n::tf!("{} copies created.", n));
        Step::Done
    }
}

impl Command for ArrayCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let mut ids = vec![];
        if pre_or_select(ctx, &mut ids) {
            self.ids = ids;
            return self.after_select(ctx);
        }
        Step::Prompt(Prompt::select("Select objects"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::SelectionDone = input {
            self.ids = ctx.take_selection();
            if self.ids.is_empty() {
                return Step::Done;
            }
            return self.after_select(ctx);
        }
        let v = match &input {
            Input::Value(v) => Some(*v),
            _ => None,
        };
        if self.polar {
            match self.stage {
                1 => {
                    let Input::Point(p) = input else { return Step::Done };
                    self.center = Some(p);
                    self.stage = 2;
                    Step::Prompt(Prompt::value("Enter number of items").with_default(ctx.vars.array_count))
                }
                _ => {
                    if let Some(v) = v {
                        ctx.vars.array_count = (v.round() as u32).clamp(2, 10_000);
                    }
                    self.create(ctx)
                }
            }
        } else {
            let vars = &mut *ctx.vars;
            match self.stage {
                1 => {
                    if let Some(v) = v {
                        vars.array_rows = (v.round() as u32).clamp(1, 10_000);
                    }
                    self.stage = 2;
                    Step::Prompt(Prompt::value("Enter the number of columns").with_default(vars.array_cols))
                }
                2 => {
                    if let Some(v) = v {
                        vars.array_cols = (v.round() as u32).clamp(1, 10_000);
                    }
                    self.stage = 3;
                    Step::Prompt(Prompt::value("Specify the distance between rows").with_default(vars.array_row_dist))
                }
                3 => {
                    if let Some(v) = v {
                        vars.array_row_dist = v;
                    }
                    self.stage = 4;
                    Step::Prompt(Prompt::value("Specify the distance between columns").with_default(vars.array_col_dist))
                }
                _ => {
                    if let Some(v) = v {
                        vars.array_col_dist = v;
                    }
                    self.create(ctx)
                }
            }
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.ids.clone()
    }
}

// ------------------------------------------------------------------ MATCHPROP

#[derive(Default)]
pub struct MatchPropCmd {
    source: Option<Entity>,
}

impl Command for MatchPropCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::entity("Select source object"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Entity(id, _) => {
                match &self.source {
                    None => {
                        self.source = ctx.doc.entity(id).cloned();
                        ctx.print("Current active settings: Color Layer Ltype Ltscale Lineweight");
                    }
                    Some(src) => {
                        if !ctx.doc.is_locked(id) {
                            let s = src.clone();
                            ctx.doc.modify(id, |e| {
                                e.layer = s.layer.clone();
                                e.color = s.color;
                                e.linetype = s.linetype.clone();
                                e.linetype_scale = s.linetype_scale;
                                e.lineweight = s.lineweight;
                            });
                        }
                    }
                }
                Step::Prompt(Prompt::entity("Select destination object(s)"))
            }
            _ => Step::Done,
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.source.as_ref().map(|e| e.id).into_iter().collect()
    }
}

// ------------------------------------------------------------------ STRETCH

#[derive(Default)]
pub struct StretchCmd {
    ids: Vec<EntityId>,
    window: Option<BBox>,
    base: Option<Point2>,
}

/// Stretches an entity: moves the definition points inside the window.
pub fn stretch_kind(k: &EntityKind, win: &BBox, d: Vec2) -> EntityKind {
    let mv = |p: &mut Point2| {
        if win.contains_point(*p) {
            *p += d;
        }
    };
    let mut n = k.clone();
    match &mut n {
        EntityKind::Line(l) => {
            mv(&mut l.start);
            mv(&mut l.end);
        }
        EntityKind::Polyline(pl) => pl.vertices.iter_mut().for_each(|v| mv(&mut v.pos)),
        EntityKind::Solid(s) => s.points.iter_mut().for_each(|p| mv(p)),
        EntityKind::Dimension(m) => {
            let before = (m.def_point2, m.def_point3, m.definition_point);
            mv(&mut m.def_point2);
            mv(&mut m.def_point3);
            mv(&mut m.def_point4);
            mv(&mut m.def_point5);
            mv(&mut m.text_mid_point);
            if matches!(m.dim_type, DimensionType::Linear | DimensionType::Aligned) {
                // Its line moves when it was in the window, not with the second point.
                let end = before.2;
                if win.contains_point(end) && (before.0 != m.def_point2) == (before.1 != m.def_point3) {
                    m.definition_point = end + d;
                }
            } else {
                mv(&mut m.definition_point);
            }
        }
        _ => {
            // Other objects move when their reference point is inside the window.
            let anchor = match k {
                EntityKind::Circle(c) => Some(c.center),
                EntityKind::Arc(a) => Some(a.center),
                EntityKind::Ellipse(e) => Some(e.center),
                EntityKind::Text(t) => Some(t.insert),
                EntityKind::MText(m) => Some(m.insert),
                EntityKind::Insert(i) => Some(i.insert),
                EntityKind::Point(p) => Some(p.pos),
                _ => None,
            };
            if anchor.is_some_and(|a| win.contains_point(a)) {
                n.transform(&Affine2::translation(d));
            }
        }
    }
    n
}

impl StretchCmd {
    fn stretched(&self, doc: &Document, d: Vec2) -> Vec<Entity> {
        let Some(win) = self.window else { return vec![] };
        self.ids
            .iter()
            .filter_map(|id| doc.entity(*id))
            .map(|e| {
                let mut ne = e.clone();
                ne.kind = if win.contains_box(&doc.bbox_of(e.id)) { e.kind.clone().tap(d) } else { stretch_kind(&e.kind, &win, d) };
                ne
            })
            .collect()
    }
}

trait Tap {
    fn tap(self, d: Vec2) -> Self;
}

impl Tap for EntityKind {
    fn tap(mut self, d: Vec2) -> Self {
        self.transform(&Affine2::translation(d));
        self
    }
}

impl Command for StretchCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.print("Select objects to stretch by crossing-window or crossing-polygon...");
        Step::Prompt(Prompt::select("Select objects"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.base, input) {
            (_, Input::SelectionDone) => {
                self.ids = ctx.take_selection();
                self.window = ctx.window;
                if self.ids.is_empty() || self.window.is_none() {
                    ctx.print("STRETCH requires a crossing window selection (right to left).");
                    return Step::Done;
                }
                Step::Prompt(Prompt::point("Specify base point"))
            }
            (None, Input::Point(p)) => {
                self.base = Some(p);
                Step::Prompt(Prompt::point("Specify second point").with_base(p))
            }
            (Some(b), Input::Point(p)) => {
                for e in self.stretched(ctx.doc, p - b) {
                    let (id, dim) = (e.id, matches!(&e.kind, EntityKind::Dimension(_)));
                    let moved = ctx.doc.entity(id).is_some_and(|old| dim && *old != e);
                    let whole = self.window.is_some_and(|w| w.contains_box(&ctx.doc.bbox_of(id)));
                    ctx.doc.replace(id, e);
                    if moved && !whole {
                        ctx.doc.regenerate_dimension(id);
                    }
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        match self.base {
            Some(b) => {
                let mut v = self.stretched(doc, cursor - b);
                v.push(ghost(Line::new(b, cursor)));
                v
            }
            None => vec![],
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.ids.clone()
    }
}

// ------------------------------------------------------------------ LAYER

#[derive(Clone, Copy, PartialEq)]
pub enum LayerTool {
    Off,
    Freeze,
    Lock,
    Unlock,
    MakeCurrent,
    AllOn,
    ThawAll,
}

pub struct LayerToolCmd(pub LayerTool);

impl Command for LayerToolCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        match self.0 {
            LayerTool::AllOn | LayerTool::ThawAll => {
                let layers: Vec<_> = ctx.doc.layers.iter().cloned().collect();
                for mut l in layers {
                    let before = l.clone();
                    if self.0 == LayerTool::AllOn {
                        l.on = true;
                    } else {
                        l.frozen = false;
                    }
                    if l != before {
                        ctx.doc.set_layer(l);
                    }
                }
                ctx.requests.push(crate::Request::Regen);
                ctx.print(if self.0 == LayerTool::AllOn { "All layers have been turned on." } else { "All layers have been thawed." });
                Step::Done
            }
            _ => Step::Prompt(Prompt::entity("Select an object on the layer")),
        }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let Input::Entity(id, _) = input else { return Step::Done };
        let Some(name) = ctx.doc.entity(id).map(|e| e.layer.clone()) else { return Step::Done };
        let mut l = ctx.doc.layer_or_default(&name).clone();
        let current = ctx.doc.header.current_layer.eq_ignore_ascii_case(&name);
        match self.0 {
            LayerTool::Off => {
                if current {
                    ctx.print("The current layer cannot be turned off.");
                    return Step::Done;
                }
                l.on = false;
                ctx.print(draftwork_i18n::tf!("Layer \"{}\" has been turned off.", name));
            }
            LayerTool::Freeze => {
                if current {
                    ctx.print("The current layer cannot be frozen.");
                    return Step::Done;
                }
                l.frozen = true;
                ctx.print(draftwork_i18n::tf!("Layer \"{}\" has been frozen.", name));
            }
            LayerTool::Lock => {
                l.locked = true;
                ctx.print(draftwork_i18n::tf!("Layer \"{}\" has been locked.", name));
            }
            LayerTool::Unlock => {
                l.locked = false;
                ctx.print(draftwork_i18n::tf!("Layer \"{}\" has been unlocked.", name));
            }
            LayerTool::MakeCurrent => {
                ctx.doc.header.current_layer = name.clone();
                ctx.print(draftwork_i18n::tf!("{} is now the current layer.", name));
                return Step::Done;
            }
            _ => {}
        }
        ctx.doc.set_layer(l);
        ctx.requests.push(crate::Request::Regen);
        if matches!(self.0, LayerTool::Off | LayerTool::Freeze | LayerTool::Lock | LayerTool::Unlock) {
            return Step::Prompt(Prompt::entity("Select an object on the layer"));
        }
        Step::Done
    }
}

fn rgb_name(c: draftwork_core::color::Rgb) -> String {
    format!("{},{},{}", c.0, c.1, c.2)
}

fn deg_label(a: f64) -> String {
    format!("{}", (a.to_degrees() * 100.0).round() / 100.0)
}

/// A colour typed as an index (1-255) or as R,G,B.
fn parse_rgb(t: &str) -> Option<draftwork_core::color::Rgb> {
    let parts: Vec<&str> = t.split(',').map(str::trim).collect();
    match parts.as_slice() {
        [i] => i.parse::<u8>().ok().filter(|i| *i >= 1).map(draftwork_core::color::aci_to_rgb),
        [r, g, b] => Some(draftwork_core::color::Rgb(r.parse().ok()?, g.parse().ok()?, b.parse().ok()?)),
        _ => None,
    }
}
