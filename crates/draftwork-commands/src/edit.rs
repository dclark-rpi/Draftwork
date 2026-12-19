// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! OFFSET, TRIM, EXTEND, FILLET.

use crate::engine::{Command, Ctx};
use crate::prompt::{Input, Prompt, Step};
use draftwork_core::entity::*;
use draftwork_core::{Document, Entity, EntityId};
use draftwork_geom::intersect::{intersect, intersect_extended, line_line};
use draftwork_geom::{BBox, Curve, Point2, bulge_to_arc, ccw_sweep, normalize_angle};
use std::f64::consts::{PI, TAU};

const EPS: f64 = 1e-9;

// ------------------------------------------------------------------ paths

/// Oriented segment with bulge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: Point2,
    pub b: Point2,
    pub bulge: f64,
}

impl Seg {
    fn arc(&self) -> Option<(Point2, f64, f64, f64)> {
        bulge_to_arc(self.a, self.b, self.bulge)
    }

    pub fn curve(&self) -> Curve {
        match self.arc() {
            Some((center, radius, start, sweep)) => {
                let (s, e) = if sweep > 0.0 { (start, start + sweep) } else { (start + sweep, start) };
                Curve::Arc { center, radius, start: normalize_angle(s), end: normalize_angle(e) }
            }
            None => Curve::Segment { a: self.a, b: self.b },
        }
    }

    /// Local parameter [0,1] of a point on the segment.
    pub fn param(&self, p: Point2) -> f64 {
        match self.arc() {
            Some((c, _, start, sweep)) => {
                let ang = (p - c).angle();
                let rel = if sweep > 0.0 { normalize_angle(ang - start) } else { normalize_angle(start - ang) };
                let rel = if rel > sweep.abs() + 1e-9 && rel > TAU - 1e-9 { 0.0 } else { rel };
                (rel / sweep.abs()).clamp(0.0, 1.0)
            }
            None => {
                let d = self.b - self.a;
                let l2 = d.length_sq();
                if l2 == 0.0 { 0.0 } else { ((p - self.a).dot(d) / l2).clamp(0.0, 1.0) }
            }
        }
    }

    pub fn point(&self, t: f64) -> Point2 {
        match self.arc() {
            Some((c, r, start, sweep)) => c.polar(start + sweep * t, r),
            None => self.a.lerp(self.b, t),
        }
    }

    pub fn sub(&self, t0: f64, t1: f64) -> Seg {
        let a = self.point(t0);
        let b = self.point(t1);
        let bulge = match self.arc() {
            Some((_, _, _, sweep)) => (sweep * (t1 - t0) / 4.0).tan(),
            None => 0.0,
        };
        Seg { a, b, bulge }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Orig {
    Line,
    Arc(Point2),
    Circle(Point2),
    Polyline,
}

#[derive(Clone, Debug)]
pub struct Path {
    segs: Vec<Seg>,
    closed: bool,
    orig: Orig,
}

impl Path {
    pub fn from_kind(k: &EntityKind) -> Option<Path> {
        Some(match k {
            EntityKind::Line(l) => Path { segs: vec![Seg { a: l.start, b: l.end, bulge: 0.0 }], closed: false, orig: Orig::Line },
            EntityKind::Arc(a) => {
                let sweep = ccw_sweep(a.start_angle, a.end_angle);
                Path {
                    segs: vec![Seg { a: a.start_point(), b: a.end_point(), bulge: (sweep / 4.0).tan() }],
                    closed: false,
                    orig: Orig::Arc(a.center),
                }
            }
            EntityKind::Circle(c) => {
                let p0 = c.center.polar(0.0, c.radius);
                let p1 = c.center.polar(PI, c.radius);
                Path {
                    segs: vec![Seg { a: p0, b: p1, bulge: 1.0 }, Seg { a: p1, b: p0, bulge: 1.0 }],
                    closed: true,
                    orig: Orig::Circle(c.center),
                }
            }
            EntityKind::Polyline(pl) => {
                let segs: Vec<Seg> = (0..pl.segment_count())
                    .map(|i| {
                        let (a, b) = pl.segment(i);
                        Seg { a: a.pos, b: b.pos, bulge: a.bulge }
                    })
                    .filter(|s| s.a.distance(s.b) > 0.0)
                    .collect();
                if segs.is_empty() {
                    return None;
                }
                Path { segs, closed: pl.closed, orig: Orig::Polyline }
            }
            _ => return None,
        })
    }

    /// Oriented segments of the path.
    pub fn segments(&self) -> &[Seg] {
        &self.segs
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    fn n(&self) -> f64 {
        self.segs.len() as f64
    }

    /// Global parameter of the path point closest to `p`.
    pub fn param_near(&self, p: Point2) -> f64 {
        let mut best = (f64::INFINITY, 0.0);
        for (i, s) in self.segs.iter().enumerate() {
            let q = s.curve().nearest_point(p);
            let d = q.distance(p);
            if d < best.0 {
                best = (d, i as f64 + s.param(q));
            }
        }
        best.1
    }

    /// Global parameters of the intersections with the given curves.
    pub fn cut_params(&self, cutters: &[Curve]) -> Vec<f64> {
        let mut out = Vec::new();
        for (i, s) in self.segs.iter().enumerate() {
            let c = s.curve();
            let bb = c.bbox().inflate(1e-6);
            for cut in cutters {
                if !bb.intersects(&cut.bbox()) {
                    continue;
                }
                for p in intersect(&c, cut, 1e-9) {
                    out.push(i as f64 + s.param(p));
                }
            }
        }
        out.sort_by(|a, b| a.partial_cmp(b).unwrap());
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        out
    }

    /// Sub-path between s0 and s1 (s1 may exceed n for closed paths).
    pub fn sub(&self, s0: f64, s1: f64) -> Vec<Seg> {
        let n = self.segs.len();
        let mut out = Vec::new();
        let mut cur = s0;
        let mut guard = 0;
        while cur < s1 - EPS && guard < 4 * n + 4 {
            guard += 1;
            let i = cur.floor();
            let next = (i + 1.0).min(s1);
            let seg = self.segs[(i as usize) % n];
            let (t0, t1) = (cur - i, next - i);
            if t1 - t0 > EPS {
                out.push(seg.sub(t0, t1));
            }
            cur = next;
        }
        out
    }

    /// Converts a piece back to the original entity type.
    fn to_kind(&self, segs: &[Seg]) -> Option<EntityKind> {
        let first = segs.first()?;
        let last = segs.last()?;
        Some(match self.orig {
            Orig::Line => EntityKind::Line(Line::new(first.a, last.b)),
            Orig::Arc(c) | Orig::Circle(c) => EntityKind::Arc(Arc {
                center: c,
                radius: c.distance(first.a),
                start_angle: normalize_angle((first.a - c).angle()),
                end_angle: normalize_angle((last.b - c).angle()),
            }),
            Orig::Polyline => {
                let mut v: Vec<PolyVertex> = segs.iter().map(|s| PolyVertex::with_bulge(s.a, s.bulge)).collect();
                v.push(PolyVertex::new(last.b));
                EntityKind::Polyline(Polyline { vertices: v, closed: false, frame: None })
            }
        })
    }
}

/// Curves of all other visible objects near `area`.
fn cutters(doc: &Document, exclude: EntityId, area: &BBox) -> Vec<Curve> {
    doc.query(area)
        .into_iter()
        .filter(|id| *id != exclude)
        .filter_map(|id| doc.entity(id))
        .flat_map(|e| doc.world_curves(e))
        .collect()
}

/// Trims the part of the entity around point `pick`. Returns the new pieces.
pub fn trim_entity(doc: &Document, id: EntityId, pick: Point2) -> Result<Vec<EntityKind>, String> {
    let e = doc.entity(id).ok_or("object does not exist")?;
    let path = Path::from_kind(&e.kind).ok_or_else(|| draftwork_i18n::tf!("Cannot trim a {} object.", e.type_name()))?;
    let cuts = path.cut_params(&cutters(doc, id, &doc.bbox_of(id).inflate(1e-6)));
    let tp = path.param_near(pick);
    let n = path.n();
    if !path.closed {
        let ta = cuts.iter().copied().filter(|c| *c < tp && *c > EPS).fold(0.0, f64::max);
        let tb = cuts.iter().copied().filter(|c| *c > tp && *c < n - EPS).fold(n, f64::min);
        let mut out = Vec::new();
        if ta > EPS {
            out.extend(path.to_kind(&path.sub(0.0, ta)));
        }
        if tb < n - EPS {
            out.extend(path.to_kind(&path.sub(tb, n)));
        }
        Ok(out)
    } else {
        if cuts.is_empty() {
            return Ok(vec![]);
        }
        if cuts.len() == 1 {
            return Err("The closed boundary must be intersected in at least two points.".into());
        }
        let ta = cuts.iter().copied().filter(|c| *c <= tp).fold(f64::NEG_INFINITY, f64::max);
        let tb = cuts.iter().copied().filter(|c| *c >= tp).fold(f64::INFINITY, f64::min);
        let ta = if ta.is_finite() { ta } else { cuts[cuts.len() - 1] - n };
        let tb = if tb.is_finite() { tb } else { cuts[0] + n };
        // Kept part: from tb to ta (+n).
        let keep = path.sub(tb, ta + n);
        Ok(path.to_kind(&keep).into_iter().collect())
    }
}

/// Extends the end closest to `pick` up to the first boundary.
pub fn extend_entity(doc: &Document, id: EntityId, pick: Point2) -> Result<EntityKind, String> {
    let e = doc.entity(id).ok_or("object does not exist")?;
    let bounds: Vec<Curve> = doc
        .entities()
        .filter(|o| o.id != id && doc.is_visible(o))
        .flat_map(|o| doc.world_curves(o))
        .collect();
    let none = || "No boundary found in the extension direction.".to_string();
    match &e.kind {
        EntityKind::Line(l) => {
            let at_end = pick.distance(l.end) < pick.distance(l.start);
            let p = extend_segment(l.start, l.end, at_end, &bounds).ok_or_else(none)?;
            Ok(EntityKind::Line(if at_end { Line::new(l.start, p) } else { Line::new(p, l.end) }))
        }
        EntityKind::Arc(a) => {
            let at_end = pick.distance(a.end_point()) < pick.distance(a.start_point());
            let carrier = Curve::Circle { center: a.center, radius: a.radius };
            let sweep = ccw_sweep(a.start_angle, a.end_angle);
            let mut best: Option<f64> = None;
            for b in &bounds {
                for p in intersect_extended(&carrier, b, 1e-9) {
                    let ang = (p - a.center).angle();
                    let rel = if at_end { normalize_angle(ang - a.end_angle) } else { normalize_angle(a.start_angle - ang) };
                    if rel > 1e-9 && rel < TAU - sweep - 1e-9 && best.is_none_or(|r| rel < r) {
                        best = Some(rel);
                    }
                }
            }
            let rel = best.ok_or_else(none)?;
            let mut na = *a;
            if at_end {
                na.end_angle = normalize_angle(a.end_angle + rel);
            } else {
                na.start_angle = normalize_angle(a.start_angle - rel);
            }
            Ok(EntityKind::Arc(na))
        }
        EntityKind::Polyline(pl) if !pl.closed && pl.vertices.len() >= 2 => {
            let n = pl.vertices.len();
            let at_end = pick.distance(pl.vertices[n - 1].pos) < pick.distance(pl.vertices[0].pos);
            let mut np = pl.clone();
            if at_end {
                let (a, b) = (pl.vertices[n - 2], pl.vertices[n - 1]);
                if a.bulge != 0.0 {
                    return Err("Extending arc segments is not supported yet.".into());
                }
                np.vertices[n - 1].pos = extend_segment(a.pos, b.pos, true, &bounds).ok_or_else(none)?;
            } else {
                let (a, b) = (pl.vertices[0], pl.vertices[1]);
                if a.bulge != 0.0 {
                    return Err("Extending arc segments is not supported yet.".into());
                }
                np.vertices[0].pos = extend_segment(a.pos, b.pos, false, &bounds).ok_or_else(none)?;
            }
            Ok(EntityKind::Polyline(np))
        }
        _ => Err(draftwork_i18n::tf!("Cannot extend a {} object.", e.type_name())),
    }
}

fn extend_segment(a: Point2, b: Point2, at_end: bool, bounds: &[Curve]) -> Option<Point2> {
    let seg = Curve::Segment { a, b };
    let mut best: Option<(f64, Point2)> = None;
    for bd in bounds {
        for p in intersect_extended(&seg, bd, 1e-9) {
            let t = seg.param_of(p);
            let ok = if at_end { t > 1.0 + 1e-9 } else { t < -1e-9 };
            if ok {
                let d = if at_end { t - 1.0 } else { -t };
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, p));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Offsets an entity towards the side of point `side`.
pub fn offset_kind(k: &EntityKind, dist: f64, side: Point2) -> Option<EntityKind> {
    match k {
        EntityKind::Line(l) => {
            let d = (l.end - l.start).normalize();
            let s = (l.end - l.start).cross(side - l.start).signum();
            let n = d.perp() * dist * s;
            Some(EntityKind::Line(Line::new(l.start + n, l.end + n)))
        }
        EntityKind::Circle(c) => {
            let r = if side.distance(c.center) < c.radius { c.radius - dist } else { c.radius + dist };
            (r > EPS).then(|| EntityKind::Circle(Circle { center: c.center, radius: r }))
        }
        EntityKind::Arc(a) => {
            let r = if side.distance(a.center) < a.radius { a.radius - dist } else { a.radius + dist };
            (r > EPS).then(|| EntityKind::Arc(Arc { radius: r, ..*a }))
        }
        EntityKind::Polyline(pl) => offset_polyline(pl, dist, side).map(EntityKind::Polyline),
        _ => None,
    }
}

fn offset_seg(s: &Seg, d: f64) -> Option<Seg> {
    match s.arc() {
        Some((c, r, _, sweep)) => {
            let nr = if sweep > 0.0 { r - d } else { r + d };
            if nr <= EPS {
                return None;
            }
            let k = nr / r;
            Some(Seg { a: c + (s.a - c) * k, b: c + (s.b - c) * k, bulge: s.bulge })
        }
        None => {
            let n = (s.b - s.a).normalize().perp() * d;
            Some(Seg { a: s.a + n, b: s.b + n, bulge: 0.0 })
        }
    }
}

fn offset_polyline(pl: &Polyline, dist: f64, side: Point2) -> Option<Polyline> {
    let path = Path::from_kind(&EntityKind::Polyline(pl.clone()))?;
    // Side: positive = left of the direction of travel.
    let tp = path.param_near(side);
    let i = (tp.floor() as usize).min(path.segs.len() - 1);
    let s = path.segs[i];
    let sign = match s.arc() {
        Some((c, r, _, sweep)) => {
            let inside = side.distance(c) < r;
            if inside == (sweep > 0.0) { 1.0 } else { -1.0 }
        }
        None => (s.b - s.a).cross(side - s.a).signum(),
    };
    let d = dist * sign;
    let segs: Vec<Seg> = path.segs.iter().filter_map(|s| offset_seg(s, d)).collect();
    if segs.is_empty() {
        return None;
    }
    let m = segs.len();
    let join = |s1: &Seg, s2: &Seg| -> Point2 {
        if s1.bulge == 0.0 && s2.bulge == 0.0 {
            if let Some((p, _, _)) = line_line(s1.a, s1.b, s2.a, s2.b) {
                return p;
            }
        }
        s1.b.midpoint(s2.a)
    };
    let mut verts = Vec::with_capacity(m + 1);
    if pl.closed {
        for k in 0..m {
            let prev = &segs[(k + m - 1) % m];
            verts.push(PolyVertex::with_bulge(join(prev, &segs[k]), segs[k].bulge));
        }
    } else {
        verts.push(PolyVertex::with_bulge(segs[0].a, segs[0].bulge));
        for k in 1..m {
            verts.push(PolyVertex::with_bulge(join(&segs[k - 1], &segs[k]), segs[k].bulge));
        }
        verts.push(PolyVertex::new(segs[m - 1].b));
    }
    Some(Polyline { vertices: verts, closed: pl.closed, frame: None })
}

/// Breaks an object between points `p1` and `p2` (equal = break at a point).
pub fn break_entity(doc: &Document, id: EntityId, p1: Point2, p2: Point2) -> Result<Vec<EntityKind>, String> {
    let e = doc.entity(id).ok_or("object does not exist")?;
    let path = Path::from_kind(&e.kind).ok_or_else(|| draftwork_i18n::tf!("Cannot break a {} object.", e.type_name()))?;
    let n = path.n();
    let (t1, t2) = (path.param_near(p1), path.param_near(p2));
    if !path.closed {
        let (a, b) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
        let mut out = Vec::new();
        if a > EPS {
            out.extend(path.to_kind(&path.sub(0.0, a)));
        }
        if b < n - EPS {
            out.extend(path.to_kind(&path.sub(b, n)));
        }
        Ok(out)
    } else {
        if (t1 - t2).abs() < EPS {
            return Err("A closed object cannot be broken at a single point.".into());
        }
        // As in AutoCAD: removes the counter-clockwise part from the first to the second point.
        let end = if t1 < t2 { t1 + n } else { t1 };
        Ok(path.to_kind(&path.sub(t2, end)).into_iter().collect())
    }
}

/// Chamfer between two lines with distances `d1` and `d2`.
pub fn chamfer_lines(l1: &Line, q1: Point2, l2: &Line, q2: Point2, d1: f64, d2: f64) -> Result<(Line, Line, Option<Line>), String> {
    let (p, _, _) = line_line(l1.start, l1.end, l2.start, l2.end).ok_or("The lines are parallel.")?;
    let side = |l: &Line, q: Point2| -> Option<(Point2, draftwork_geom::Vec2)> {
        let c = Curve::Segment { a: l.start, b: l.end };
        let foot = l.start.lerp(l.end, c.param_of(q));
        let u = (foot - p).normalize();
        if u.length() == 0.0 {
            return None;
        }
        let far = [l.start, l.end].into_iter().max_by(|a, b| (*a - p).dot(u).partial_cmp(&(*b - p).dot(u)).unwrap())?;
        Some((far, u))
    };
    let (f1, u1) = side(l1, q1).ok_or("Select the line away from the intersection.")?;
    let (f2, u2) = side(l2, q2).ok_or("Select the line away from the intersection.")?;
    if d1 <= 0.0 && d2 <= 0.0 {
        return Ok((Line::new(f1, p), Line::new(f2, p), None));
    }
    let (t1, t2) = (p + u1 * d1, p + u2 * d2);
    if f1.distance(p) < d1 || f2.distance(p) < d2 {
        return Err("Chamfer distance too large.".into());
    }
    Ok((Line::new(f1, t1), Line::new(f2, t2), Some(Line::new(t1, t2))))
}

// ------------------------------------------------------------------ OFFSET

#[derive(Default)]
pub struct OffsetCmd {
    dist: Option<f64>,
    through: bool,
    target: Option<EntityId>,
    stage: u8,
}

impl OffsetCmd {
    fn select_prompt(&self) -> Step {
        Step::Prompt(
            Prompt::entity("Select object to offset")
                .keywords(&[("Exit", "X")])
                .with_default("Exit"),
        )
    }

    fn side_prompt(&self) -> Step {
        let msg = if self.through { "Specify through point" } else { "Specify point on side to offset" };
        Step::Prompt(Prompt::point(msg))
    }

    fn result(&self, doc: &Document, side: Point2) -> Option<Entity> {
        let e = doc.entity(self.target?)?;
        let d = if self.through {
            doc.world_curves(e).iter().map(|c| c.distance_to(side)).fold(f64::INFINITY, f64::min)
        } else {
            self.dist?
        };
        if !d.is_finite() || d <= 0.0 {
            return None;
        }
        offset_kind(&e.kind, d, side).map(|k| {
            let mut ne = e.clone();
            ne.kind = k;
            ne
        })
    }
}

impl Command for OffsetCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.print("Current settings: Erase source=No  Layer=Source  OFFSETGAPTYPE=0");
        let mut p = Prompt::value("Specify offset distance").keywords(&[("Through", "T")]);
        p = match ctx.vars.offset_dist {
            Some(d) => p.with_default(format!("{d}")),
            None => p.with_default("Through"),
        };
        Step::Prompt(p)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match self.stage {
            0 => {
                match input {
                    Input::Value(v) if v > 0.0 => self.dist = Some(v),
                    Input::Point(_) => {
                        ctx.print("Specify a numeric distance.");
                        return self.start(ctx);
                    }
                    Input::Keyword(_) => self.through = true,
                    Input::Enter => match ctx.vars.offset_dist {
                        Some(d) => self.dist = Some(d),
                        None => self.through = true,
                    },
                    _ => {
                        ctx.print("Value must be positive and nonzero.");
                        return self.start(ctx);
                    }
                }
                ctx.vars.offset_dist = self.dist;
                self.stage = 1;
                self.select_prompt()
            }
            1 => match input {
                Input::Entity(id, _) => {
                    let ok = ctx.doc.entity(id).is_some_and(|e| {
                        matches!(e.kind, EntityKind::Line(_) | EntityKind::Circle(_) | EntityKind::Arc(_) | EntityKind::Polyline(_))
                    });
                    if !ok {
                        ctx.print("Cannot offset this object.");
                        return self.select_prompt();
                    }
                    self.target = Some(id);
                    self.stage = 2;
                    self.side_prompt()
                }
                _ => Step::Done,
            },
            _ => match input {
                Input::Point(p) => {
                    match self.result(ctx.doc, p) {
                        Some(e) => {
                            ctx.doc.add(e);
                        }
                        None => ctx.print("Cannot offset with this distance."),
                    }
                    self.target = None;
                    self.stage = 1;
                    self.select_prompt()
                }
                _ => Step::Done,
            },
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        if self.stage == 2 {
            self.result(doc, cursor).into_iter().collect()
        } else {
            vec![]
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.target.into_iter().collect()
    }
}

// ------------------------------------------------------------------ TRIM / EXTEND

pub struct TrimCmd {
    extend: bool,
    /// Fence mode: first point of the fence line once chosen.
    fence: Option<Option<Point2>>,
}

impl Default for TrimCmd {
    fn default() -> Self {
        Self { extend: false, fence: None }
    }
}

impl TrimCmd {
    pub fn extend() -> Self {
        Self { extend: true, fence: None }
    }

    fn prompt(&self) -> Step {
        let msg = if self.extend { "Select object to extend" } else { "Select object to trim" };
        Step::Prompt(Prompt::entity(msg).keywords(&[("Fence", "F"), ("Undo", "U")]))
    }

    /// Trims or extends one object at the pick point; returns true on success.
    fn apply(&self, ctx: &mut Ctx, id: EntityId, p: Point2) -> bool {
        if ctx.doc.is_locked(id) {
            return false;
        }
        if self.extend {
            match extend_entity(ctx.doc, id, p) {
                Ok(k) => ctx.doc.modify(id, |e| e.kind = k),
                Err(_) => false,
            }
        } else {
            match trim_entity(ctx.doc, id, p) {
                Ok(pieces) => {
                    let base = ctx.doc.entity(id).cloned().unwrap();
                    ctx.doc.erase(id);
                    for k in pieces {
                        let mut ne = base.clone();
                        ne.kind = k;
                        ctx.doc.add(ne);
                    }
                    true
                }
                Err(_) => false,
            }
        }
    }

    /// Applies the command to every object crossed by the fence `a-b`.
    fn apply_fence(&self, ctx: &mut Ctx, a: Point2, b: Point2) -> usize {
        let fence = Curve::Segment { a, b };
        let mut done = 0;
        let mut processed: Vec<EntityId> = vec![];
        for _ in 0..1000 {
            let area = BBox::new(a, b).inflate(1e-9);
            let hit = ctx.doc.query(&area).into_iter().filter(|id| !processed.contains(id)).find_map(|id| {
                let e = ctx.doc.entity(id)?;
                let mut pts: Vec<Point2> = ctx.doc.world_curves(e).iter().flat_map(|c| intersect(c, &fence, 1e-9)).collect();
                pts.sort_by(|p, q| p.distance(a).partial_cmp(&q.distance(a)).unwrap());
                pts.first().map(|p| (id, *p))
            });
            let Some((id, p)) = hit else { break };
            processed.push(id);
            if self.apply(ctx, id, p) {
                done += 1;
                // Trimming creates new pieces: forget the history of ids so they can be cut again.
                if !self.extend {
                    processed.clear();
                }
            }
        }
        done
    }
}

impl Command for TrimCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.print("Current settings: Projection=UCS, Edge=None, Mode=Quick");
        self.prompt()
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Some(first) = self.fence {
            return match (first, input) {
                (None, Input::Point(p)) => {
                    self.fence = Some(Some(p));
                    Step::Prompt(Prompt::point("Specify next fence point").with_base(p))
                }
                (Some(a), Input::Point(b)) => {
                    let n = self.apply_fence(ctx, a, b);
                    ctx.print(if self.extend { draftwork_i18n::tf!("{} objects extended.", n) } else { draftwork_i18n::tf!("{} objects trimmed.", n) });
                    self.fence = None;
                    self.prompt()
                }
                _ => {
                    self.fence = None;
                    self.prompt()
                }
            };
        }
        match input {
            Input::Entity(id, p) => {
                if ctx.doc.is_locked(id) {
                    ctx.print("The object is on a locked layer.");
                } else if !self.apply(ctx, id, p) {
                    ctx.print(if self.extend { "No boundary in the extension direction." } else { "Cannot trim the object." });
                }
                self.prompt()
            }
            Input::Keyword(k) if k == "F" => {
                self.fence = Some(None);
                Step::Prompt(Prompt::point("Specify first fence point"))
            }
            Input::Keyword(_) => {
                ctx.print("To undo, use U after the command.");
                self.prompt()
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        match self.fence {
            Some(Some(a)) => vec![Entity::new(Line::new(a, cursor)).with_color(draftwork_core::Color::Aci(1))],
            _ => vec![],
        }
    }
}

// ------------------------------------------------------------------ FILLET

#[derive(Default)]
pub struct FilletCmd {
    first: Option<(EntityId, Point2)>,
    radius_stage: bool,
    /// Option "Polilinea": fillet every corner of a polyline.
    poly_stage: bool,
}

/// Fillet between two lines: returns (line1, line2, optional arc).
pub fn fillet_lines(l1: &Line, q1: Point2, l2: &Line, q2: Point2, r: f64) -> Result<(Line, Line, Option<Arc>), String> {
    let (p, _, _) = line_line(l1.start, l1.end, l2.start, l2.end).ok_or("The lines are parallel.")?;
    let side = |l: &Line, q: Point2| -> Option<(Point2, draftwork_geom::Vec2)> {
        let c = Curve::Segment { a: l.start, b: l.end };
        let foot = l.start.lerp(l.end, c.param_of(q));
        let u = (foot - p).normalize();
        if u.length() == 0.0 {
            return None;
        }
        // End to keep: the one farthest from P on the picked side.
        let far = [l.start, l.end].into_iter().max_by(|a, b| (*a - p).dot(u).partial_cmp(&(*b - p).dot(u)).unwrap())?;
        Some((far, u))
    };
    let (far1, u1) = side(l1, q1).ok_or("Select the line away from the intersection.")?;
    let (far2, u2) = side(l2, q2).ok_or("Select the line away from the intersection.")?;
    if r <= 0.0 {
        return Ok((Line::new(far1, p), Line::new(far2, p), None));
    }
    let cosang = u1.dot(u2).clamp(-1.0, 1.0);
    let alpha = cosang.acos() / 2.0;
    if alpha < 1e-9 || (PI / 2.0 - alpha) < 1e-9 {
        return Err("Cannot fillet collinear lines.".into());
    }
    let t = r / alpha.tan();
    let t1 = p + u1 * t;
    let t2 = p + u2 * t;
    if far1.distance(p) < t || far2.distance(p) < t {
        return Err("Radius too large.".into());
    }
    let bis = (u1 + u2).normalize();
    let c = p + bis * (r / alpha.sin());
    let (s1, s2) = (normalize_angle((t1 - c).angle()), normalize_angle((t2 - c).angle()));
    let (sa, ea) = if ccw_sweep(s1, s2) <= PI { (s1, s2) } else { (s2, s1) };
    Ok((
        Line::new(far1, t1),
        Line::new(far2, t2),
        Some(Arc { center: c, radius: r, start_angle: sa, end_angle: ea }),
    ))
}

impl FilletCmd {
    fn first_prompt(r: f64) -> Step {
        Step::Prompt(
            Prompt::entity(&draftwork_i18n::tf!("Select first object (radius = {})", r))
                .keywords(&[("Radius", "R"), ("Polyline", "P")]),
        )
    }
}

impl Command for FilletCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.print(draftwork_i18n::tf!("Current settings: Mode = TRIM, Radius = {}", ctx.doc.header.fillet_radius));
        Self::first_prompt(ctx.doc.header.fillet_radius)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if self.radius_stage {
            self.radius_stage = false;
            match input {
                Input::Value(v) if v >= 0.0 => ctx.doc.header.fillet_radius = v,
                Input::Enter => {}
                _ => ctx.print("Value must be positive."),
            }
            return Self::first_prompt(ctx.doc.header.fillet_radius);
        }
        if self.poly_stage {
            self.poly_stage = false;
            if let Input::Entity(id, _) = input {
                if let Some(EntityKind::Polyline(pl)) = ctx.doc.entity(id).map(|e| e.kind.clone()) {
                    let (n, count) = crate::more2::polyline_all_corners(&pl, crate::more2::Corner::Fillet(ctx.doc.header.fillet_radius));
                    ctx.doc.modify(id, |e| e.kind = EntityKind::Polyline(n));
                    ctx.print(draftwork_i18n::tf!("{} lines filleted.", count));
                } else {
                    ctx.print("The selected object is not a polyline.");
                }
            }
            return Step::Done;
        }
        match (self.first, input) {
            (None, Input::Keyword(k)) if k == "P" => {
                self.poly_stage = true;
                Step::Prompt(Prompt::entity("Select 2D polyline"))
            }
            (None, Input::Keyword(_)) => {
                self.radius_stage = true;
                Step::Prompt(Prompt::value("Specify fillet radius").with_default(ctx.doc.header.fillet_radius))
            }
            (None, Input::Entity(id, p)) => {
                if !matches!(ctx.doc.entity(id).map(|e| &e.kind), Some(EntityKind::Line(_) | EntityKind::Polyline(_))) {
                    ctx.print("FILLET supports lines and polylines.");
                    return Self::first_prompt(ctx.doc.header.fillet_radius);
                }
                self.first = Some((id, p));
                Step::Prompt(Prompt::entity("Select second object"))
            }
            (Some((id1, q1)), Input::Entity(id2, q2)) if id1 == id2 => {
                // Two segments of the same polyline: fillet the shared corner.
                if let Some(EntityKind::Polyline(pl)) = ctx.doc.entity(id1).map(|e| e.kind.clone()) {
                    let r = ctx.doc.header.fillet_radius;
                    match crate::more2::shared_vertex(&pl, q1, q2).and_then(|k| crate::more2::polyline_corner(&pl, k, crate::more2::Corner::Fillet(r))) {
                        Some(n) => {
                            ctx.doc.modify(id1, |e| e.kind = EntityKind::Polyline(n));
                        }
                        None => ctx.print("Select two adjacent straight segments of the polyline."),
                    }
                    return Step::Done;
                }
                ctx.print("Select two different objects.");
                Step::Prompt(Prompt::entity("Select second object"))
            }
            (Some((id1, q1)), Input::Entity(id2, q2)) => {
                let (Some(EntityKind::Line(l1)), Some(EntityKind::Line(l2))) =
                    (ctx.doc.entity(id1).map(|e| e.kind.clone()), ctx.doc.entity(id2).map(|e| e.kind.clone()))
                else {
                    ctx.print("FILLET currently supports lines only.");
                    return Step::Prompt(Prompt::entity("Select second object"));
                };
                if id1 == id2 {
                    ctx.print("Select two different objects.");
                    return Step::Prompt(Prompt::entity("Select second object"));
                }
                match fillet_lines(&l1, q1, &l2, q2, ctx.doc.header.fillet_radius) {
                    Ok((n1, n2, arc)) => {
                        ctx.doc.modify(id1, |e| e.kind = EntityKind::Line(n1));
                        ctx.doc.modify(id2, |e| e.kind = EntityKind::Line(n2));
                        if let Some(a) = arc {
                            let props = ctx.doc.entity(id1).cloned().unwrap();
                            ctx.doc.add(Entity::new(a).with_props_of(&props));
                        }
                    }
                    Err(m) => ctx.print(m),
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.first.map(|(id, _)| id).into_iter().collect()
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with(kinds: Vec<EntityKind>) -> (Document, Vec<EntityId>) {
        let mut d = Document::new();
        let ids = kinds.into_iter().map(|k| d.add(Entity::new(k))).collect();
        (d, ids)
    }

    fn line(a: (f64, f64), b: (f64, f64)) -> EntityKind {
        EntityKind::Line(Line::new(Point2::new(a.0, a.1), Point2::new(b.0, b.1)))
    }

    #[test]
    fn trim_line_middle() {
        let (d, ids) = doc_with(vec![line((0.0, 0.0), (10.0, 0.0)), line((3.0, -1.0), (3.0, 1.0)), line((7.0, -1.0), (7.0, 1.0))]);
        let pieces = trim_entity(&d, ids[0], Point2::new(5.0, 0.0)).unwrap();
        assert_eq!(pieces.len(), 2);
        match (&pieces[0], &pieces[1]) {
            (EntityKind::Line(a), EntityKind::Line(b)) => {
                assert!(a.end.approx_eq(Point2::new(3.0, 0.0), 1e-9));
                assert!(b.start.approx_eq(Point2::new(7.0, 0.0), 1e-9));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn trim_line_end() {
        let (d, ids) = doc_with(vec![line((0.0, 0.0), (10.0, 0.0)), line((3.0, -1.0), (3.0, 1.0))]);
        let pieces = trim_entity(&d, ids[0], Point2::new(8.0, 0.0)).unwrap();
        assert_eq!(pieces.len(), 1);
        match &pieces[0] {
            EntityKind::Line(a) => assert!(a.end.approx_eq(Point2::new(3.0, 0.0), 1e-9)),
            _ => panic!(),
        }
    }

    #[test]
    fn trim_circle_to_arc() {
        let (d, ids) = doc_with(vec![
            EntityKind::Circle(Circle { center: Point2::ZERO, radius: 5.0 }),
            line((-10.0, 0.0), (10.0, 0.0)),
        ]);
        // Removes the upper half.
        let pieces = trim_entity(&d, ids[0], Point2::new(0.0, 5.0)).unwrap();
        match &pieces[0] {
            EntityKind::Arc(a) => {
                assert!((a.start_angle - PI).abs() < 1e-9);
                assert!(a.end_angle.abs() < 1e-9 || (a.end_angle - TAU).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn trim_rectangle_polyline() {
        let rect = crate::draw::rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        let (d, ids) = doc_with(vec![EntityKind::Polyline(rect), line((5.0, -5.0), (5.0, 15.0))]);
        let pieces = trim_entity(&d, ids[0], Point2::new(10.0, 5.0)).unwrap();
        match &pieces[0] {
            EntityKind::Polyline(p) => {
                assert!(!p.closed);
                assert_eq!(p.vertices.len(), 4);
                assert!(p.vertices[0].pos.approx_eq(Point2::new(5.0, 10.0), 1e-9));
                assert!(p.vertices[3].pos.approx_eq(Point2::new(5.0, 0.0), 1e-9));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn extend_line_to_boundary() {
        let (d, ids) = doc_with(vec![line((0.0, 0.0), (5.0, 0.0)), line((10.0, -1.0), (10.0, 1.0))]);
        match extend_entity(&d, ids[0], Point2::new(4.0, 0.0)).unwrap() {
            EntityKind::Line(l) => assert!(l.end.approx_eq(Point2::new(10.0, 0.0), 1e-9)),
            _ => panic!(),
        }
    }

    #[test]
    fn offset_rectangle_outside() {
        let rect = crate::draw::rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        let off = offset_polyline(&rect, 1.0, Point2::new(-5.0, 5.0)).unwrap();
        let bb = BBox::from_points(off.vertices.iter().map(|v| v.pos));
        assert!(bb.min.approx_eq(Point2::new(-1.0, -1.0), 1e-9));
        assert!(bb.max.approx_eq(Point2::new(11.0, 11.0), 1e-9));
        let inner = offset_polyline(&rect, 1.0, Point2::new(5.0, 5.0)).unwrap();
        let bb = BBox::from_points(inner.vertices.iter().map(|v| v.pos));
        assert!(bb.min.approx_eq(Point2::new(1.0, 1.0), 1e-9));
    }

    #[test]
    fn fillet_right_angle() {
        let l1 = Line::new(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0));
        let l2 = Line::new(Point2::new(12.0, 2.0), Point2::new(12.0, 10.0));
        let (n1, n2, arc) = fillet_lines(&l1, Point2::new(2.0, 0.0), &l2, Point2::new(12.0, 8.0), 2.0).unwrap();
        assert!(n1.end.approx_eq(Point2::new(10.0, 0.0), 1e-9));
        assert!(n2.end.approx_eq(Point2::new(12.0, 2.0), 1e-9));
        let a = arc.unwrap();
        assert!(a.center.approx_eq(Point2::new(10.0, 2.0), 1e-9));
        assert!((ccw_sweep(a.start_angle, a.end_angle) - PI / 2.0).abs() < 1e-9);
    }
}
