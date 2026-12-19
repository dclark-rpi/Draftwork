// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! JOIN, LENGTHEN, ALIGN, ARRAYPATH and polyline corner editing (fillet/chamfer).

use crate::draw::ghost;
use crate::edit::{Path, Seg, chamfer_lines, fillet_lines};
use crate::engine::{Command, Ctx};
use crate::prompt::{Input, InputMode, Prompt, Step};
use draftwork_core::entity::*;
use draftwork_core::geometry::polyline_curves;
use draftwork_core::{Document, Entity, EntityId};
use draftwork_geom::{Affine2, BBox, Curve, Point2, ccw_sweep, normalize_angle};
use std::f64::consts::PI;

const TOL: f64 = 1e-6;

// ------------------------------------------------------------------ JOIN

fn reverse(segs: &[Seg]) -> Vec<Seg> {
    segs.iter().rev().map(|s| Seg { a: s.b, b: s.a, bulge: -s.bulge }).collect()
}

/// Joins paths touching end to end; returns the resulting entity kind.
pub fn join_kinds(kinds: &[EntityKind]) -> Option<EntityKind> {
    let mut pieces: Vec<Vec<Seg>> = kinds
        .iter()
        .filter_map(Path::from_kind)
        .filter(|p| !p.is_closed())
        .map(|p| p.segments().to_vec())
        .collect();
    if pieces.len() < 2 {
        return None;
    }
    let mut chain = pieces.remove(0);
    loop {
        let start = chain[0].a;
        let end = chain[chain.len() - 1].b;
        let found = pieces.iter().position(|p| {
            let (s, e) = (p[0].a, p[p.len() - 1].b);
            s.approx_eq(end, TOL) || e.approx_eq(end, TOL) || s.approx_eq(start, TOL) || e.approx_eq(start, TOL)
        });
        let Some(i) = found else { break };
        let p = pieces.remove(i);
        let (s, e) = (p[0].a, p[p.len() - 1].b);
        if s.approx_eq(end, TOL) {
            chain.extend(p);
        } else if e.approx_eq(end, TOL) {
            chain.extend(reverse(&p));
        } else if e.approx_eq(start, TOL) {
            let mut n = p;
            n.extend(chain);
            chain = n;
        } else {
            let mut n = reverse(&p);
            n.extend(chain);
            chain = n;
        }
    }
    if !pieces.is_empty() {
        return None;
    }
    // Collinear lines only: a single line.
    if chain.iter().all(|s| s.bulge == 0.0) {
        let (a, b) = (chain[0].a, chain[chain.len() - 1].b);
        let dir = (b - a).normalize();
        if chain.iter().all(|s| (s.b - a).cross(dir).abs() < TOL && (s.a - a).cross(dir).abs() < TOL) && a.distance(b) > TOL {
            return Some(EntityKind::Line(Line::new(a, b)));
        }
    }
    let closed = chain[0].a.approx_eq(chain[chain.len() - 1].b, TOL);
    let mut vertices: Vec<PolyVertex> = chain.iter().map(|s| PolyVertex::with_bulge(s.a, s.bulge)).collect();
    if !closed {
        vertices.push(PolyVertex::new(chain[chain.len() - 1].b));
    }
    Some(EntityKind::Polyline(Polyline { vertices, closed, frame: None }))
}

#[derive(Default)]
pub struct JoinCmd {
    ids: Vec<EntityId>,
}

impl JoinCmd {
    fn run(&self, ctx: &mut Ctx) -> Step {
        let ents: Vec<Entity> = self.ids.iter().filter_map(|id| ctx.doc.entity(*id).cloned()).collect();
        let kinds: Vec<EntityKind> = ents.iter().map(|e| e.kind.clone()).collect();
        match join_kinds(&kinds) {
            Some(k) => {
                for id in &self.ids {
                    ctx.doc.erase(*id);
                }
                let mut e = ents[0].clone();
                e.kind = k;
                ctx.doc.add(e);
                ctx.print(draftwork_i18n::tf!("{} objects joined into 1.", self.ids.len()));
            }
            None => ctx.print("Cannot join: the objects must touch at their ends."),
        }
        Step::Done
    }
}

impl Command for JoinCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let pre = ctx.take_selection();
        if pre.len() >= 2 {
            self.ids = pre;
            return self.run(ctx);
        }
        Step::Prompt(Prompt::select("Select objects to join"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::SelectionDone = input {
            self.ids = ctx.take_selection();
            return self.run(ctx);
        }
        Step::Done
    }
}

// ------------------------------------------------------------------ LENGTHEN

#[derive(Clone, Copy, PartialEq)]
enum LenMode {
    Delta,
    Percent,
    Total,
}

pub struct LengthenCmd {
    mode: LenMode,
    value: f64,
    asking: bool,
}

impl Default for LengthenCmd {
    fn default() -> Self {
        Self { mode: LenMode::Delta, value: 10.0, asking: false }
    }
}

fn kind_length(k: &EntityKind) -> Option<f64> {
    match k {
        EntityKind::Line(l) => Some(l.start.distance(l.end)),
        EntityKind::Arc(a) => Some(a.radius * ccw_sweep(a.start_angle, a.end_angle)),
        EntityKind::Polyline(p) => Some(polyline_curves(p).iter().map(|c| c.length()).sum()),
        _ => None,
    }
}

impl LengthenCmd {
    fn prompt(&self) -> Step {
        Step::Prompt(
            Prompt::entity("Select an object to change near its end")
                .keywords(&[("DElta", "DE"), ("Percent", "P"), ("Total", "T")]),
        )
    }

    /// New geometry with the end closest to `pick` lengthened.
    fn apply(&self, k: &EntityKind, pick: Point2) -> Option<EntityKind> {
        let cur = kind_length(k)?;
        let target = match self.mode {
            LenMode::Delta => cur + self.value,
            LenMode::Percent => cur * self.value / 100.0,
            LenMode::Total => self.value,
        };
        if target <= TOL {
            return None;
        }
        match k {
            EntityKind::Line(l) => {
                let at_end = pick.distance(l.end) < pick.distance(l.start);
                let (fixed, moving) = if at_end { (l.start, l.end) } else { (l.end, l.start) };
                let p = fixed + (moving - fixed).normalize() * target;
                Some(EntityKind::Line(if at_end { Line::new(fixed, p) } else { Line::new(p, fixed) }))
            }
            EntityKind::Arc(a) => {
                let at_end = pick.distance(a.end_point()) < pick.distance(a.start_point());
                let sweep = (target / a.radius).min(2.0 * PI - 1e-6);
                let mut n = *a;
                if at_end {
                    n.end_angle = normalize_angle(a.start_angle + sweep);
                } else {
                    n.start_angle = normalize_angle(a.end_angle - sweep);
                }
                Some(EntityKind::Arc(n))
            }
            _ => None,
        }
    }
}

impl Command for LengthenCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        self.value = ctx.vars.lengthen_value;
        self.prompt()
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if self.asking {
            self.asking = false;
            if let Input::Value(v) = input {
                self.value = v;
                ctx.vars.lengthen_value = v;
            }
            return self.prompt();
        }
        match input {
            Input::Keyword(k) => {
                self.mode = match k.as_str() {
                    "P" => LenMode::Percent,
                    "T" => LenMode::Total,
                    _ => LenMode::Delta,
                };
                self.asking = true;
                let msg = match self.mode {
                    LenMode::Delta => "Enter delta length",
                    LenMode::Percent => "Enter percentage length",
                    LenMode::Total => "Specify total length",
                };
                Step::Prompt(Prompt::value(msg).with_default(self.value))
            }
            Input::Entity(id, p) => {
                let k = ctx.doc.entity(id).map(|e| e.kind.clone());
                match k.as_ref().and_then(|k| self.apply(k, p)) {
                    Some(n) => {
                        ctx.doc.modify(id, |e| e.kind = n);
                    }
                    None => ctx.print("Cannot lengthen the object (lines and arcs)."),
                }
                self.prompt()
            }
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ ALIGN

#[derive(Default)]
pub struct AlignCmd {
    ids: Vec<EntityId>,
    pts: Vec<Point2>,
}

impl AlignCmd {
    fn transform(&self, scale: bool) -> Option<Affine2> {
        let (s1, d1) = (*self.pts.first()?, *self.pts.get(1)?);
        let mut t = Affine2::translation(d1 - s1);
        if let (Some(s2), Some(d2)) = (self.pts.get(2), self.pts.get(3)) {
            let a = (*d2 - d1).angle() - (*s2 - s1).angle();
            t = t.then(&Affine2::rotate_about(d1, a));
            if scale && s1.distance(*s2) > TOL {
                t = t.then(&Affine2::scale_about(d1, d1.distance(*d2) / s1.distance(*s2)));
            }
        }
        Some(t)
    }

    fn next(&self) -> Step {
        let msgs = ["Specify first source point", "Specify first destination point", "Specify second source point", "Specify second destination point"];
        match self.pts.len() {
            n if n < 4 => {
                let mut p = Prompt::point(msgs[n]);
                if n == 1 || n == 3 {
                    p = p.with_base(self.pts[n - 1]);
                }
                if n == 2 {
                    p = p.with_default("continue");
                }
                Step::Prompt(p)
            }
            _ => Step::Prompt(
                Prompt::new("Scale objects based on alignment points?", InputMode::Keyword)
                    .keywords(&[("Yes", "Y"), ("No", "N")])
                    .with_default("No"),
            ),
        }
    }
}

impl Command for AlignCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let pre = ctx.take_selection();
        if pre.is_empty() {
            return Step::Prompt(Prompt::select("Select objects"));
        }
        self.ids = pre;
        self.next()
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => {
                self.ids = ctx.take_selection();
                if self.ids.is_empty() { Step::Done } else { self.next() }
            }
            Input::Point(p) if self.pts.len() < 4 => {
                self.pts.push(p);
                self.next()
            }
            Input::Enter if self.pts.len() == 2 => {
                if let Some(t) = self.transform(false) {
                    ctx.doc.transform_entities(&self.ids, &t);
                }
                Step::Done
            }
            Input::Keyword(k) => {
                if let Some(t) = self.transform(k == "Y") {
                    ctx.doc.transform_entities(&self.ids, &t);
                }
                Step::Done
            }
            Input::Enter if self.pts.len() == 4 => {
                if let Some(t) = self.transform(false) {
                    ctx.doc.transform_entities(&self.ids, &t);
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        match self.pts.len() {
            1 | 3 => vec![ghost(Line::new(self.pts[self.pts.len() - 1], cursor))],
            _ => vec![],
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.ids.clone()
    }
}

// ------------------------------------------------------------------ ARRAYPATH

#[derive(Default)]
pub struct ArrayPathCmd {
    ids: Vec<EntityId>,
    path: Option<EntityId>,
    base: Option<Point2>,
}

/// Points and tangent angles at `count` equally spaced stations along an entity.
pub fn stations(doc: &Document, id: EntityId, count: usize) -> Vec<(Point2, f64)> {
    let Some(e) = doc.entity(id) else { return vec![] };
    let curves: Vec<Curve> = doc.world_curves(e);
    let mut pts: Vec<Point2> = vec![];
    for c in &curves {
        let t = c.tessellate(c.length().max(1e-9) / 512.0);
        if pts.last().is_some_and(|l: &Point2| l.approx_eq(t[0], 1e-9)) {
            pts.extend_from_slice(&t[1..]);
        } else {
            pts.extend(t);
        }
    }
    if pts.len() < 2 || count == 0 {
        return vec![];
    }
    let mut cum = vec![0.0];
    for w in pts.windows(2) {
        cum.push(cum.last().unwrap() + w[0].distance(w[1]));
    }
    let total = *cum.last().unwrap();
    let step = if count > 1 { total / (count - 1) as f64 } else { 0.0 };
    (0..count)
        .map(|i| {
            let d = (step * i as f64).min(total);
            let k = cum.partition_point(|x| *x < d).clamp(1, pts.len() - 1);
            let (a, b) = (pts[k - 1], pts[k]);
            let seg = cum[k] - cum[k - 1];
            let t = if seg > 0.0 { (d - cum[k - 1]) / seg } else { 0.0 };
            (a.lerp(b, t), (b - a).angle())
        })
        .collect()
}

impl Command for ArrayPathCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let pre = ctx.take_selection();
        if pre.is_empty() {
            return Step::Prompt(Prompt::select("Select objects"));
        }
        self.ids = pre;
        Step::Prompt(Prompt::entity("Select path curve"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => {
                self.ids = ctx.take_selection();
                if self.ids.is_empty() { Step::Done } else { Step::Prompt(Prompt::entity("Select path curve")) }
            }
            Input::Entity(id, _) if self.path.is_none() => {
                self.path = Some(id);
                Step::Prompt(Prompt::point("Specify base point of objects"))
            }
            Input::Point(p) if self.base.is_none() => {
                self.base = Some(p);
                Step::Prompt(Prompt::value("Enter number of items along the path").with_default(ctx.vars.array_count))
            }
            Input::Value(_) | Input::Enter => {
                if let Input::Value(v) = input {
                    ctx.vars.array_count = (v.round() as u32).clamp(2, 10_000);
                }
                let (Some(path), Some(base)) = (self.path, self.base) else { return Step::Done };
                let st = stations(ctx.doc, path, ctx.vars.array_count as usize);
                let first_angle = st.first().map(|s| s.1).unwrap_or(0.0);
                let ents: Vec<Entity> = self.ids.iter().filter_map(|id| ctx.doc.entity(*id).cloned()).collect();
                for (p, a) in st.iter().skip(1) {
                    let t = Affine2::translation(*p - base).then(&Affine2::rotate_about(*p, a - first_angle));
                    for e in &ents {
                        ctx.doc.add(e.transformed(&t));
                    }
                }
                // The originals move to the first station.
                if let Some((p0, _)) = st.first() {
                    ctx.doc.transform_entities(&self.ids, &Affine2::translation(*p0 - base));
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.ids.clone()
    }
}

// ------------------------------------------------------------------ polyline corners

/// Kind of corner edit.
#[derive(Clone, Copy)]
pub enum Corner {
    Fillet(f64),
    Chamfer(f64, f64),
}

/// Fillets/chamfers the corner at vertex `k` (between two line segments).
pub fn polyline_corner(pl: &Polyline, k: usize, corner: Corner) -> Option<Polyline> {
    let n = pl.vertices.len();
    if n < 3 || (!pl.closed && (k == 0 || k == n - 1)) {
        return None;
    }
    let (ip, inx) = ((k + n - 1) % n, (k + 1) % n);
    if pl.vertices[ip].bulge != 0.0 || pl.vertices[k].bulge != 0.0 {
        return None;
    }
    let (a, v, b) = (pl.vertices[ip].pos, pl.vertices[k].pos, pl.vertices[inx].pos);
    let l1 = Line::new(a, v);
    let l2 = Line::new(v, b);
    let (q1, q2) = (a.midpoint(v), v.midpoint(b));
    let (t1, t2, bulge) = match corner {
        Corner::Fillet(r) => {
            let (n1, n2, arc) = fillet_lines(&l1, q1, &l2, q2, r).ok()?;
            let arc = arc?;
            let (s, e) = (n1.end, n2.end);
            // Signed sweep from the end of the first segment to the start of the second.
            let d = normalize_angle((e - arc.center).angle() - (s - arc.center).angle());
            let d = if d > PI { d - 2.0 * PI } else { d };
            (s, e, (d / 4.0).tan())
        }
        Corner::Chamfer(d1, d2) => {
            let (n1, n2, _) = chamfer_lines(&l1, q1, &l2, q2, d1, d2).ok()?;
            (n1.end, n2.end, 0.0)
        }
    };
    let mut out = pl.clone();
    out.vertices[k] = PolyVertex { pos: t1, bulge, ..pl.vertices[k] };
    out.vertices.insert(k + 1, PolyVertex { pos: t2, bulge: 0.0, ..pl.vertices[k] });
    Some(out)
}

/// Applies the corner edit to every eligible vertex of the polyline.
pub fn polyline_all_corners(pl: &Polyline, corner: Corner) -> (Polyline, usize) {
    let mut cur = pl.clone();
    let mut done = 0;
    let mut k = 0;
    while k < cur.vertices.len() {
        if let Some(n) = polyline_corner(&cur, k, corner) {
            cur = n;
            done += 1;
            k += 2;
        } else {
            k += 1;
        }
    }
    (cur, done)
}

/// Index of the polyline vertex shared by the segments nearest to `p1` and `p2`.
pub fn shared_vertex(pl: &Polyline, p1: Point2, p2: Point2) -> Option<usize> {
    let nearest = |p: Point2| -> usize {
        (0..pl.segment_count())
            .min_by(|i, j| {
                let d = |s: usize| {
                    let (a, b) = pl.segment(s);
                    Curve::Segment { a: a.pos, b: b.pos }.distance_to(p)
                };
                d(*i).partial_cmp(&d(*j)).unwrap()
            })
            .unwrap_or(0)
    };
    let (i, j) = (nearest(p1), nearest(p2));
    let n = pl.vertices.len();
    if (i + 1) % n == j {
        Some(j)
    } else if (j + 1) % n == i {
        Some(i)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_three_lines_into_polyline() {
        let k = |a: (f64, f64), b: (f64, f64)| EntityKind::Line(Line::new(Point2::new(a.0, a.1), Point2::new(b.0, b.1)));
        let r = join_kinds(&[k((0.0, 0.0), (10.0, 0.0)), k((10.0, 10.0), (10.0, 0.0)), k((10.0, 10.0), (0.0, 10.0))]).unwrap();
        match r {
            EntityKind::Polyline(p) => assert_eq!(p.vertices.len(), 4),
            _ => panic!(),
        }
        let r = join_kinds(&[k((0.0, 0.0), (5.0, 0.0)), k((5.0, 0.0), (10.0, 0.0))]).unwrap();
        assert!(matches!(r, EntityKind::Line(l) if l.end.approx_eq(Point2::new(10.0, 0.0), 1e-9)));
    }

    #[test]
    fn fillet_rectangle_corners() {
        let pts = [Point2::new(0.0, 0.0), Point2::new(10.0, 0.0), Point2::new(10.0, 10.0), Point2::new(0.0, 10.0)];
        let pl = Polyline::from_points(&pts, true);
        let (f, n) = polyline_all_corners(&pl, Corner::Fillet(2.0));
        assert_eq!(n, 4);
        assert_eq!(f.vertices.len(), 8);
        let len: f64 = polyline_curves(&f).iter().map(|c| c.length()).sum();
        // 4 * (10 - 4) straight + full circle of radius 2.
        assert!((len - (24.0 + 2.0 * PI * 2.0)).abs() < 1e-6, "{len}");
    }

    #[test]
    fn stations_along_line() {
        let mut d = Document::new();
        let id = d.add(Entity::new(Line::new(Point2::ZERO, Point2::new(100.0, 0.0))));
        let s = stations(&d, id, 5);
        assert_eq!(s.len(), 5);
        assert!(s[2].0.approx_eq(Point2::new(50.0, 0.0), 1e-6));
    }

    #[test]
    fn lengthen_line_delta() {
        let c = LengthenCmd { mode: LenMode::Delta, value: 5.0, asking: false };
        let k = EntityKind::Line(Line::new(Point2::ZERO, Point2::new(10.0, 0.0)));
        match c.apply(&k, Point2::new(9.0, 0.0)).unwrap() {
            EntityKind::Line(l) => assert!(l.end.approx_eq(Point2::new(15.0, 0.0), 1e-9)),
            _ => panic!(),
        }
    }
}

// ------------------------------------------------------------------ MVIEW

/// MVIEW: creates a layout viewport showing the model extents (paper space only):
/// rectangular, polygonal or clipped by a closed object.
#[derive(Default)]
pub struct MviewCmd {
    first: Option<Point2>,
    /// Vertices of a polygonal viewport (`Some` while they are given).
    poly: Option<Vec<Point2>>,
    /// Waiting for the object that becomes the boundary.
    object: bool,
}

/// The next vertex of a clipping polygon, or its end.
fn polygon_input(poly: &mut Vec<Point2>, input: Input) -> Option<Option<Vec<Point2>>> {
    match input {
        Input::Point(p) => {
            poly.push(p);
            None
        }
        Input::Keyword(_) | Input::Enter if poly.len() >= 3 => Some(Some(std::mem::take(poly))),
        _ => Some(None),
    }
}

fn polygon_prompt(poly: &[Point2]) -> Step {
    match poly.last() {
        None => Step::Prompt(Prompt::point("Specify start point")),
        Some(p) if poly.len() < 3 => Step::Prompt(Prompt::point("Specify next point").with_base(*p)),
        Some(p) => Step::Prompt(Prompt::point("Specify next point or <close>").with_base(*p).keywords(&[("Close", "C")])),
    }
}

/// The closed outline of a paper space object picked as a clipping boundary.
fn boundary_of(ctx: &mut Ctx, id: EntityId) -> Option<Vec<Point2>> {
    let e = ctx.doc.entity(id)?;
    let poly = draftwork_core::geometry::closed_outline(&e.kind, 0.05);
    if poly.is_none() {
        ctx.print("The object must be a closed polyline, a circle, an ellipse or a spline.");
    }
    poly
}

impl MviewCmd {
    /// A viewport clipped by `poly`, framing the model as a rectangular one would.
    fn create_clipped(ctx: &mut Ctx, poly: Vec<Point2>) -> Step {
        let b = BBox::from_points(poly.iter().copied());
        Self::create(ctx, b.min, b.max);
        let last = ctx.doc.entities().last().map(|e| e.id);
        if let Some(id) = last {
            ctx.doc.modify(id, |e| {
                if let EntityKind::Viewport(v) = &mut e.kind {
                    v.set_clip(Some(poly));
                }
            });
        }
        Step::Done
    }

    fn create(ctx: &mut Ctx, a: Point2, b: Point2) -> Step {
        let Some(info) = ctx.vars.paper else { return Step::Done };
        let r = BBox::new(a, b);
        if r.width() <= 1e-6 || r.height() <= 1e-6 {
            ctx.print("Invalid viewport size.");
            return Step::Done;
        }
        let ext = if info.model_extents.is_empty() { BBox::new(Point2::ZERO, Point2::new(100.0, 100.0)) } else { info.model_extents };
        // Fit the model extents with a small margin.
        let scale = (r.width() / ext.width().max(1e-9)).min(r.height() / ext.height().max(1e-9)) * 0.95;
        let id = ctx
            .doc
            .entities()
            .filter_map(|e| match &e.kind {
                EntityKind::Viewport(v) => Some(v.id),
                _ => None,
            })
            .max()
            .unwrap_or(1)
            .max(1)
            + 1;
        let vp = Viewport { center: r.center(), width: r.width(), height: r.height(), view_center: ext.center(), view_height: r.height() / scale, id, ..Default::default() };
        ctx.doc.add(ctx.doc.new_entity(vp));
        ctx.print(draftwork_i18n::tf!("Viewport created (scale 1:{}).", format!("{:.4}", 1.0 / scale).trim_end_matches('0').trim_end_matches('.')));
        Step::Done
    }
}

impl Command for MviewCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.vars.paper.is_none() {
            ctx.print("MVIEW works in a layout: select a layout tab first.");
            return Step::Done;
        }
        Step::Prompt(Prompt::point("Specify corner of viewport").keywords(&[("Fit", "F"), ("Polygonal", "P"), ("Object", "O")]))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Some(poly) = self.poly.as_mut() {
            return match polygon_input(poly, input) {
                None => polygon_prompt(poly),
                Some(Some(p)) => Self::create_clipped(ctx, p),
                Some(None) => Step::Done,
            };
        }
        if self.object {
            let Input::Entity(id, _) = input else { return Step::Done };
            let Some(poly) = boundary_of(ctx, id) else { return Step::Done };
            // The object becomes the viewport's boundary.
            ctx.doc.erase(id);
            return Self::create_clipped(ctx, poly);
        }
        match (self.first, input) {
            (None, Input::Keyword(k)) if k == "P" => {
                self.poly = Some(vec![]);
                polygon_prompt(&[])
            }
            (None, Input::Keyword(k)) if k == "O" => {
                self.object = true;
                Step::Prompt(Prompt::entity("Select object to clip viewport"))
            }
            (_, Input::Keyword(_)) => {
                let Some(info) = ctx.vars.paper else { return Step::Done };
                // Fit: the printable area of the sheet (10 mm margins).
                let m = 10.0;
                Self::create(ctx, Point2::new(m, m), Point2::new(info.width - m, info.height - m))
            }
            (None, Input::Point(p)) => {
                self.first = Some(p);
                Step::Prompt(Prompt::point("Specify opposite corner").with_base(p))
            }
            (Some(a), Input::Point(b)) => Self::create(ctx, a, b),
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        if let Some(poly) = self.poly.as_ref().filter(|p| !p.is_empty()) {
            return vec![polygon_ghost(poly, cursor)];
        }
        self.first.map(|a| vec![crate::draw::ghost(crate::draw::rectangle(a, cursor))]).unwrap_or_default()
    }
}

/// The polygon being given, closed through the cursor.
fn polygon_ghost(poly: &[Point2], cursor: Point2) -> Entity {
    let mut pts = poly.to_vec();
    pts.push(cursor);
    crate::draw::ghost(EntityKind::Polyline(Polyline::from_points(&pts, true)))
}

// ------------------------------------------------------------------ VPCLIP

/// VPCLIP: clips a viewport by a closed object or a polygon, or removes its clipping.
#[derive(Default)]
pub struct VpclipCmd {
    viewport: Option<EntityId>,
    poly: Option<Vec<Point2>>,
}

impl VpclipCmd {
    fn apply(&self, ctx: &mut Ctx, poly: Option<Vec<Point2>>) -> Step {
        let Some(id) = self.viewport else { return Step::Done };
        let removed = poly.is_none();
        ctx.doc.modify(id, |e| {
            if let EntityKind::Viewport(v) = &mut e.kind {
                v.set_clip(poly);
            }
        });
        ctx.print(if removed { "Viewport clipping removed." } else { "Viewport clipped." });
        Step::Done
    }
}

impl Command for VpclipCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.vars.paper.is_none() {
            ctx.print("VPCLIP works in a layout: select a layout tab first.");
            return Step::Done;
        }
        Step::Prompt(Prompt::entity("Select viewport to clip"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Some(poly) = self.poly.as_mut() {
            return match polygon_input(poly, input) {
                None => polygon_prompt(poly),
                Some(p @ Some(_)) => self.apply(ctx, p),
                Some(None) => Step::Done,
            };
        }
        let Some(_) = self.viewport else {
            let Input::Entity(id, _) = input else { return Step::Done };
            if !matches!(ctx.doc.entity(id).map(|e| &e.kind), Some(EntityKind::Viewport(v)) if v.id > 1) {
                ctx.print("The object is not a viewport.");
                return Step::Done;
            }
            self.viewport = Some(id);
            return Step::Prompt(Prompt::entity("Select clipping object or").keywords(&[("Polygonal", "P"), ("Delete", "D")]));
        };
        match input {
            Input::Keyword(k) if k == "P" => {
                self.poly = Some(vec![]);
                polygon_prompt(&[])
            }
            Input::Keyword(k) if k == "D" => self.apply(ctx, None),
            Input::Entity(id, _) if Some(id) != self.viewport => {
                let Some(poly) = boundary_of(ctx, id) else { return Step::Done };
                ctx.doc.erase(id);
                self.apply(ctx, Some(poly))
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.poly.as_ref().filter(|p| !p.is_empty()).map(|p| vec![polygon_ghost(p, cursor)]).unwrap_or_default()
    }
}

// ------------------------------------------------------------------ VPLAYER

/// VPLAYER: freezes or thaws layers in some viewports only.
#[derive(Default)]
pub struct VplayerCmd {
    /// "F" freeze, "T" thaw, "R" reset (thaw all the layers).
    op: Option<String>,
    /// Layer names (wildcards * and ?) given.
    layers: Vec<String>,
    ids: Vec<EntityId>,
}

/// Whether `name` matches a layer pattern (`*` any text, `?` one character).
fn layer_matches(pattern: &str, name: &str) -> bool {
    fn m(p: &[char], n: &[char]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some('*'), _) => m(&p[1..], n) || (!n.is_empty() && m(p, &n[1..])),
            (Some('?'), Some(_)) => m(&p[1..], &n[1..]),
            (Some(a), Some(b)) => a.to_lowercase().eq(b.to_lowercase()) && m(&p[1..], &n[1..]),
            _ => false,
        }
    }
    let (p, n): (Vec<char>, Vec<char>) = (pattern.trim().chars().collect(), name.chars().collect());
    m(&p, &n)
}

impl VplayerCmd {
    fn apply(&mut self, ctx: &mut Ctx, ids: Vec<EntityId>) -> Step {
        let names: Vec<String> = ctx.doc.layers.iter().map(|l| l.name.clone()).collect();
        let chosen: Vec<String> = names.into_iter().filter(|n| self.layers.iter().any(|p| layer_matches(p, n))).collect();
        let op = self.op.clone().unwrap_or_default();
        let mut count = 0;
        for id in ids {
            let is_vp = matches!(ctx.doc.entity(id).map(|e| &e.kind), Some(EntityKind::Viewport(v)) if v.id > 1);
            if !is_vp {
                continue;
            }
            count += 1;
            let chosen = chosen.clone();
            let op = op.clone();
            ctx.doc.modify(id, |e| {
                let EntityKind::Viewport(v) = &mut e.kind else { return };
                match op.as_str() {
                    "F" => {
                        for l in chosen {
                            if !v.is_frozen(&l) {
                                v.frozen_layers.push(l);
                            }
                        }
                    }
                    "T" => v.frozen_layers.retain(|f| !chosen.iter().any(|c| c.eq_ignore_ascii_case(f))),
                    _ => v.frozen_layers.clear(),
                }
            });
        }
        ctx.print(draftwork_i18n::tf!("{} viewports changed.", count));
        Step::Done
    }

    fn viewports_prompt() -> Step {
        Step::Prompt(Prompt::select("Select viewports").keywords(&[("All", "A")]))
    }
}

impl Command for VplayerCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.vars.paper.is_none() {
            ctx.print("VPLAYER works in a layout: select a layout tab first.");
            return Step::Done;
        }
        Step::Prompt(Prompt::new("Enter an option", InputMode::Keyword).keywords(&[("Freeze", "F"), ("Thaw", "T"), ("Reset", "R")]))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (&self.op, input) {
            (None, Input::Keyword(k)) => {
                let reset = k == "R";
                self.op = Some(k);
                if reset {
                    self.layers = vec!["*".into()];
                    return Self::viewports_prompt();
                }
                Step::Prompt(Prompt::text("Enter layer names (separated by commas, * and ? allowed)"))
            }
            (Some(_), Input::Text(t)) if self.layers.is_empty() => {
                self.layers = t.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                if self.layers.is_empty() {
                    return Step::Done;
                }
                Self::viewports_prompt()
            }
            (Some(_), Input::Keyword(k)) if k == "A" => {
                let all: Vec<EntityId> = ctx.doc.entities().map(|e| e.id).collect();
                self.apply(ctx, all)
            }
            (Some(_), Input::SelectionDone) => {
                self.ids = ctx.take_selection();
                let ids = std::mem::take(&mut self.ids);
                self.apply(ctx, ids)
            }
            _ => Step::Done,
        }
    }
}
