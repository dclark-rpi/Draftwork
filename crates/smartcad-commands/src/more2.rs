//! JOIN, LENGTHEN, ALIGN, ARRAYPATH and polyline corner editing (fillet/chamfer).

use crate::draw::ghost;
use crate::edit::{Path, Seg, chamfer_lines, fillet_lines};
use crate::engine::{Command, Ctx};
use crate::prompt::{Input, InputMode, Prompt, Step};
use smartcad_core::entity::*;
use smartcad_core::geometry::polyline_curves;
use smartcad_core::{Document, Entity, EntityId};
use smartcad_geom::{Affine2, BBox, Curve, Point2, ccw_sweep, normalize_angle};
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
    Some(EntityKind::Polyline(Polyline { vertices, closed }))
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
                ctx.print(smartcad_i18n::tf!("{} objects joined into 1.", self.ids.len()));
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

/// MVIEW: creates a layout viewport showing the model extents (paper space only).
#[derive(Default)]
pub struct MviewCmd {
    first: Option<Point2>,
}

impl MviewCmd {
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
        let vp = Viewport { center: r.center(), width: r.width(), height: r.height(), view_center: ext.center(), view_height: r.height() / scale, id };
        ctx.doc.add(ctx.doc.new_entity(vp));
        ctx.print(smartcad_i18n::tf!("Viewport created (scale 1:{}).", format!("{:.4}", 1.0 / scale).trim_end_matches('0').trim_end_matches('.')));
        Step::Done
    }
}

impl Command for MviewCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.vars.paper.is_none() {
            ctx.print("MVIEW works in a layout: select a layout tab first.");
            return Step::Done;
        }
        Step::Prompt(Prompt::point("Specify corner of viewport").keywords(&[("Fit", "F")]))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.first, input) {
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
        self.first.map(|a| vec![crate::draw::ghost(crate::draw::rectangle(a, cursor))]).unwrap_or_default()
    }
}
