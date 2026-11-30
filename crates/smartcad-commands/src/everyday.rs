//! Everyday commands: AREA, MEASURE, DIVIDE, DRAWORDER, OVERKILL, PEDIT, FIND,
//! SELECTSIMILAR and the layer tools LAYISO, LAYUNISO, LAYMRG, LAYDEL.

use crate::draw::ghost;
use crate::engine::{Command, Ctx, Request};
use crate::prompt::{Input, InputMode, Prompt, Step};
use smartcad_core::entity::*;
use smartcad_core::{Document, Entity, EntityId};
use smartcad_geom::{Point2, Vec2};
use smartcad_i18n::tf;
use std::collections::HashSet;
use std::f64::consts::{PI, TAU};

fn n(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

// ------------------------------------------------------------------ AREA

/// Area and perimeter of a ring of points (closed).
fn ring_area(pts: &[Point2]) -> (f64, f64) {
    let (mut a, mut p) = (0.0, 0.0);
    for i in 0..pts.len() {
        let (u, v) = (pts[i], pts[(i + 1) % pts.len()]);
        a += u.x * v.y - v.x * u.y;
        p += u.distance(v);
    }
    (a.abs() / 2.0, p)
}

/// Area and length of an object (an open one is closed by a straight segment for the
/// area, as AutoCAD does; its length is that of the object).
pub fn object_area(k: &EntityKind) -> Option<(f64, f64)> {
    match k {
        EntityKind::Circle(c) => Some((PI * c.radius * c.radius, TAU * c.radius)),
        EntityKind::Polyline(p) if p.vertices.len() >= 2 => {
            // Shoelace of the vertices plus the circular segments of the arcs.
            let pos: Vec<Point2> = p.vertices.iter().map(|v| v.pos).collect();
            let mut twice = 0.0;
            for i in 0..pos.len() {
                let (u, v) = (pos[i], pos[(i + 1) % pos.len()]);
                twice += u.x * v.y - v.x * u.y;
            }
            let (mut area, mut len) = (twice / 2.0, 0.0);
            for i in 0..p.segment_count() {
                let (u, v) = p.segment(i);
                let chord = u.pos.distance(v.pos);
                if u.bulge.abs() < 1e-12 {
                    len += chord;
                } else {
                    let sweep = 4.0 * u.bulge.atan();
                    let r = chord / (2.0 * (sweep / 2.0).sin().abs());
                    len += r * sweep.abs();
                    area += r * r * (sweep - sweep.sin()) / 2.0;
                }
            }
            Some((area.abs(), len))
        }
        EntityKind::Ellipse(e) if e.is_full() => {
            let a = e.major_axis.length();
            let pts = smartcad_core::geometry::ellipse_points(e, a * 1e-6);
            Some((PI * a * a * e.ratio, pts.windows(2).map(|w| w[0].distance(w[1])).sum()))
        }
        EntityKind::Spline(s) => {
            let pts = smartcad_core::geometry::spline_points(s);
            (pts.len() >= 3).then(|| (ring_area(&pts).0, pts.windows(2).map(|w| w[0].distance(w[1])).sum()))
        }
        _ => None,
    }
}

/// AREA: by points or by object, adding and subtracting areas.
#[derive(Default)]
pub struct AreaCmd {
    pts: Vec<Point2>,
    /// 1 adding, -1 subtracting, 0 a single area.
    sign: i8,
    object: bool,
    total: f64,
}

impl AreaCmd {
    fn first(&self) -> Step {
        let kws: &[(&str, &str)] = match self.sign {
            1 => &[("Object", "O"), ("Subtract area", "S")],
            -1 => &[("Object", "O"), ("Add area", "A")],
            _ => &[("Object", "O"), ("Add area", "A"), ("Subtract area", "S")],
        };
        Step::Prompt(Prompt::point("Specify first corner point").keywords(kws))
    }

    fn report(&mut self, ctx: &mut Ctx, area: f64, length: f64) -> bool {
        ctx.print(tf!("Area = {},  Perimeter = {}", n(area), n(length)));
        if self.sign == 0 {
            return false;
        }
        self.total += area * self.sign as f64;
        ctx.print(tf!("Total area = {}", n(self.total)));
        true
    }
}

impl Command for AreaCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        self.first()
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Entity(id, _) if self.object => {
                let Some((a, l)) = ctx.doc.entity(id).and_then(|e| object_area(&e.kind)) else {
                    ctx.print("The object has no area.");
                    return Step::Prompt(Prompt::entity("Select object"));
                };
                if self.report(ctx, a, l) { Step::Prompt(Prompt::entity("Select object")) } else { Step::Done }
            }
            Input::Enter if self.object && self.sign != 0 => {
                self.object = false;
                self.first()
            }
            Input::Point(p) if !self.object => {
                self.pts.push(p);
                Step::Prompt(Prompt::point("Specify next point").with_base(p))
            }
            Input::Enter if self.pts.len() >= 3 => {
                let (a, l) = ring_area(&std::mem::take(&mut self.pts));
                if self.report(ctx, a, l) { self.first() } else { Step::Done }
            }
            Input::Keyword(k) if self.pts.is_empty() => {
                match k.as_str() {
                    "O" => {
                        self.object = true;
                        return Step::Prompt(Prompt::entity("Select object"));
                    }
                    "A" => self.sign = 1,
                    _ => self.sign = -1,
                }
                self.first()
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        if self.pts.is_empty() {
            return vec![];
        }
        let mut pts = self.pts.clone();
        pts.push(cursor);
        vec![ghost(Polyline::from_points(&pts, true))]
    }
}

// ------------------------------------------------------------------ MEASURE / DIVIDE

/// Points along an object at the given distances from its start.
fn points_along(doc: &Document, id: EntityId, at: impl Fn(f64, bool) -> Vec<f64>) -> Vec<Point2> {
    let Some(e) = doc.entity(id) else { return vec![] };
    let mut pts: Vec<Point2> = vec![];
    for c in doc.world_curves(e) {
        let t = c.tessellate(c.length().max(1e-9) / 1e6);
        let skip = usize::from(pts.last().zip(t.first()).is_some_and(|(a, b)| a.approx_eq(*b, 1e-9)));
        pts.extend(t.into_iter().skip(skip));
    }
    if pts.len() < 2 {
        return vec![];
    }
    let closed = pts[0].approx_eq(pts[pts.len() - 1], 1e-9);
    let mut cum = vec![0.0];
    for w in pts.windows(2) {
        cum.push(cum[cum.len() - 1] + w[0].distance(w[1]));
    }
    at(cum[cum.len() - 1], closed)
        .into_iter()
        .map(|d| {
            let k = cum.partition_point(|x| *x < d).clamp(1, pts.len() - 1);
            let seg = cum[k] - cum[k - 1];
            pts[k - 1].lerp(pts[k], if seg > 0.0 { (d - cum[k - 1]) / seg } else { 0.0 })
        })
        .collect()
}

/// MEASURE (points every given length) and DIVIDE (a number of equal parts).
#[derive(Default)]
pub struct MeasureCmd {
    divide: bool,
    id: Option<EntityId>,
}

impl MeasureCmd {
    pub fn divide() -> Self {
        Self { divide: true, id: None }
    }
}

impl Command for MeasureCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::entity(if self.divide { "Select object to divide" } else { "Select object to measure" }))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.id, input) {
            (None, Input::Entity(id, _)) => {
                let ok = ctx.doc.entity(id).is_some_and(|e| {
                    matches!(
                        e.kind,
                        EntityKind::Line(_) | EntityKind::Arc(_) | EntityKind::Circle(_) | EntityKind::Ellipse(_) | EntityKind::Polyline(_) | EntityKind::Spline(_)
                    )
                });
                if !ok {
                    ctx.print("The object cannot be divided.");
                    return Step::Done;
                }
                self.id = Some(id);
                Step::Prompt(Prompt::value(if self.divide { "Enter the number of segments" } else { "Specify length of segment" }))
            }
            (Some(id), Input::Value(v)) => {
                let pts = if self.divide {
                    if !(2.0..=32767.0).contains(&v) || v.fract() != 0.0 {
                        ctx.print("Enter a whole number from 2 to 32767.");
                        return Step::Prompt(Prompt::value("Enter the number of segments"));
                    }
                    let k = v as usize;
                    points_along(ctx.doc, id, |len, closed| (usize::from(!closed)..k).map(|i| len * i as f64 / k as f64).collect())
                } else {
                    if v <= 0.0 {
                        ctx.print("The length must be positive.");
                        return Step::Prompt(Prompt::value("Specify length of segment"));
                    }
                    points_along(ctx.doc, id, |len, _| {
                        let k = ((len / v) * (1.0 + 1e-9)).floor().min(32767.0) as usize;
                        (1..=k).map(|i| v * i as f64).filter(|d| *d <= len * (1.0 + 1e-9)).collect()
                    })
                };
                let count = pts.len();
                for p in pts {
                    let e = ctx.doc.new_entity(EntityKind::Point(PointEnt { pos: p }));
                    ctx.doc.add(e);
                }
                ctx.print(tf!("{} points created.", count));
                Step::Done
            }
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ DRAWORDER

/// DRAWORDER: brings objects to the front or sends them to the back.
#[derive(Default)]
pub struct DrawOrderCmd {
    ids: Vec<EntityId>,
}

impl DrawOrderCmd {
    fn ask(&self) -> Step {
        Step::Prompt(Prompt::new("Enter object ordering option", InputMode::Keyword).keywords(&[("Front", "F"), ("Back", "B")]))
    }
}

impl Command for DrawOrderCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        self.ids = ctx.take_selection();
        if self.ids.is_empty() { Step::Prompt(Prompt::select("Select objects")) } else { self.ask() }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => {
                self.ids = ctx.take_selection();
                if self.ids.is_empty() { Step::Done } else { self.ask() }
            }
            Input::Keyword(k) if !self.ids.is_empty() => {
                ctx.doc.reorder(&self.ids, k == "F");
                Step::Done
            }
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ OVERKILL

/// What identifies duplicates: properties and geometry (a line whichever its direction).
fn same_object(a: &Entity, b: &Entity) -> bool {
    let props = a.layer.eq_ignore_ascii_case(&b.layer)
        && a.color == b.color
        && a.linetype.eq_ignore_ascii_case(&b.linetype)
        && a.linetype_scale == b.linetype_scale
        && a.lineweight == b.lineweight;
    props
        && match (&a.kind, &b.kind) {
            (EntityKind::Line(x), EntityKind::Line(y)) => {
                let eq = |p: Point2, q: Point2| p.approx_eq(q, 1e-6);
                (eq(x.start, y.start) && eq(x.end, y.end)) || (eq(x.start, y.end) && eq(x.end, y.start))
            }
            (x, y) => x == y,
        }
}

/// Duplicates and zero-length lines among `ids` (the first of each is kept).
pub fn duplicates(doc: &Document, ids: &[EntityId]) -> Vec<EntityId> {
    let mut items: Vec<(EntityId, &Entity)> = ids.iter().filter_map(|id| Some((*id, doc.entity(*id)?))).collect();
    items.sort_by_key(|(id, _)| doc.entity_position(*id));
    let mut out = vec![];
    // Sorted by extents, so that only neighbours are compared.
    let mut order: Vec<usize> = (0..items.len()).collect();
    let key = |i: usize| doc.bbox_of(items[i].0).min;
    order.sort_by(|a, b| key(*a).x.total_cmp(&key(*b).x).then(a.cmp(b)));
    let mut removed = HashSet::new();
    for (k, &i) in order.iter().enumerate() {
        if let EntityKind::Line(l) = &items[i].1.kind
            && l.start.distance(l.end) < 1e-9
        {
            removed.insert(i);
        }
        for &j in &order[k + 1..] {
            if key(j).x - key(i).x > 1e-6 {
                break;
            }
            let (first, last) = (i.min(j), i.max(j));
            if !removed.contains(&first) && !removed.contains(&last) && same_object(items[first].1, items[last].1) {
                removed.insert(last);
            }
        }
    }
    out.extend(items.iter().enumerate().filter(|(i, _)| removed.contains(i)).map(|(_, (id, _))| *id));
    out
}

/// OVERKILL: removes duplicate objects and lines without length.
#[derive(Default)]
pub struct OverkillCmd;

impl OverkillCmd {
    fn run(ctx: &mut Ctx, ids: Vec<EntityId>) -> Step {
        let dup = duplicates(ctx.doc, &ids);
        for id in &dup {
            ctx.doc.erase(*id);
        }
        ctx.print(tf!("{} duplicates deleted.", dup.len()));
        Step::Done
    }
}

impl Command for OverkillCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let ids = ctx.take_selection();
        if ids.is_empty() { Step::Prompt(Prompt::select("Select objects")) } else { Self::run(ctx, ids) }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => {
                let ids = ctx.take_selection();
                Self::run(ctx, ids)
            }
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ PEDIT

/// The same polyline from its end to its start.
pub fn reversed(p: &Polyline) -> Polyline {
    let k = p.vertices.len();
    let mut out = Polyline { vertices: Vec::with_capacity(k), closed: p.closed };
    for i in (0..k).rev() {
        // The segment leaving this vertex now is the one that arrived at it.
        let seg = &p.vertices[(i + k - 1) % k];
        out.vertices.push(PolyVertex { pos: p.vertices[i].pos, bulge: -seg.bulge, start_width: seg.end_width, end_width: seg.start_width });
    }
    out
}

/// PEDIT: close, open, join, width, reverse and straighten a polyline (lines and arcs
/// become polylines first).
#[derive(Default)]
pub struct PeditCmd {
    id: Option<EntityId>,
    joining: bool,
    width: bool,
}

impl PeditCmd {
    fn options(&self, ctx: &Ctx) -> Step {
        let closed = self.id.and_then(|id| ctx.doc.entity(id)).is_some_and(|e| matches!(&e.kind, EntityKind::Polyline(p) if p.closed));
        let first = if closed { ("Open", "O") } else { ("Close", "C") };
        Step::Prompt(
            Prompt::new("Enter an option", InputMode::Keyword)
                .keywords(&[first, ("Join", "J"), ("Width", "W"), ("Decurve", "D"), ("Reverse", "R")]),
        )
    }

    fn edit(&self, ctx: &mut Ctx, f: impl FnOnce(&mut Polyline)) {
        let Some(id) = self.id else { return };
        ctx.doc.modify(id, |e| {
            if let EntityKind::Polyline(p) = &mut e.kind {
                f(p);
            }
        });
    }
}

impl Command for PeditCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::entity("Select polyline"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let Some(id) = self.id else {
            let Input::Entity(id, _) = input else { return Step::Done };
            if ctx.doc.is_locked(id) {
                ctx.print("The object is on a locked layer.");
                return Step::Done;
            }
            let kind = ctx.doc.entity(id).map(|e| e.kind.clone());
            match kind {
                Some(EntityKind::Polyline(_)) => {}
                Some(k @ (EntityKind::Line(_) | EntityKind::Arc(_))) => {
                    let Some(p) = as_polyline(&k) else { return Step::Done };
                    ctx.doc.modify(id, |e| e.kind = EntityKind::Polyline(p));
                }
                _ => {
                    ctx.print("The object is not a polyline, a line or an arc.");
                    return Step::Done;
                }
            }
            self.id = Some(id);
            return self.options(ctx);
        };
        match input {
            Input::SelectionDone if self.joining => {
                self.joining = false;
                let others: Vec<EntityId> = ctx.take_selection().into_iter().filter(|o| *o != id).collect();
                let kinds: Vec<EntityKind> = std::iter::once(id).chain(others.iter().copied()).filter_map(|i| Some(ctx.doc.entity(i)?.kind.clone())).collect();
                let joined = crate::more2::join_kinds(&kinds).and_then(|k| as_polyline(&k));
                match joined.filter(|_| !others.is_empty()) {
                    Some(p) => {
                        for o in &others {
                            ctx.doc.erase(*o);
                        }
                        ctx.doc.modify(id, |e| e.kind = EntityKind::Polyline(p));
                        ctx.print(tf!("{} objects joined into 1.", others.len() + 1));
                    }
                    None => ctx.print("Cannot join: the objects must touch at their ends."),
                }
                self.options(ctx)
            }
            Input::Value(w) if self.width => {
                self.width = false;
                let w = w.max(0.0);
                self.edit(ctx, |p| {
                    for v in &mut p.vertices {
                        v.start_width = w;
                        v.end_width = w;
                    }
                });
                self.options(ctx)
            }
            Input::Keyword(k) => {
                match k.as_str() {
                    "C" => self.edit(ctx, |p| p.closed = p.vertices.len() >= 3 || p.vertices.iter().any(|v| v.bulge != 0.0)),
                    "O" => self.edit(ctx, |p| p.closed = false),
                    "D" => self.edit(ctx, |p| p.vertices.iter_mut().for_each(|v| v.bulge = 0.0)),
                    "R" => self.edit(ctx, |p| {
                        let open = !p.closed;
                        *p = reversed(p);
                        // An open polyline has no segment leaving its last vertex.
                        if let Some(v) = p.vertices.last_mut().filter(|_| open) {
                            v.bulge = 0.0;
                        }
                    }),
                    "J" => {
                        self.joining = true;
                        ctx.selection.clear();
                        return Step::Prompt(Prompt::select("Select objects"));
                    }
                    "W" => {
                        self.width = true;
                        return Step::Prompt(Prompt::value("Specify new width for all segments"));
                    }
                    _ => {}
                }
                self.options(ctx)
            }
            _ => Step::Done,
        }
    }
}

/// A line, an arc or a polyline as a polyline.
fn as_polyline(k: &EntityKind) -> Option<Polyline> {
    match k {
        EntityKind::Polyline(p) => Some(p.clone()),
        EntityKind::Line(l) => Some(Polyline::from_points(&[l.start, l.end], false)),
        EntityKind::Arc(a) => {
            let sweep = smartcad_geom::ccw_sweep(a.start_angle, a.end_angle);
            let at = |t: f64| a.center + Vec2::from_angle(t) * a.radius;
            Some(Polyline { vertices: vec![PolyVertex::with_bulge(at(a.start_angle), (sweep / 4.0).tan()), PolyVertex::new(at(a.end_angle))], closed: false })
        }
        _ => None,
    }
}

// ------------------------------------------------------------------ FIND

/// Replaces `find` with `with` ignoring case; the number of replacements.
pub fn replace_text(s: &mut String, find: &str, with: &str) -> usize {
    if find.is_empty() {
        return 0;
    }
    let (chars, pat): (Vec<char>, Vec<char>) = (s.chars().collect(), find.chars().collect());
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let (mut out, mut i, mut count) = (String::with_capacity(s.len()), 0, 0);
    while i < chars.len() {
        if i + pat.len() <= chars.len() && pat.iter().enumerate().all(|(k, p)| same(chars[i + k], *p)) {
            out.push_str(with);
            i += pat.len();
            count += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    *s = out;
    count
}

/// The editable strings of an entity.
fn texts_mut(k: &mut EntityKind) -> Vec<&mut String> {
    match k {
        EntityKind::Text(t) => vec![&mut t.value],
        EntityKind::MText(m) => vec![&mut m.value],
        EntityKind::Leader(l) => l.text.iter_mut().map(|m| &mut m.value).collect(),
        EntityKind::Table(t) => t.cells.iter_mut().collect(),
        EntityKind::Insert(i) => i.attributes.iter_mut().map(|a| &mut a.text.value).collect(),
        _ => vec![],
    }
}

/// FIND: replaces a text in the whole drawing space (texts, leaders, tables and
/// attribute values).
#[derive(Default)]
pub struct FindCmd {
    find: Option<String>,
}

impl Command for FindCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::text("Enter the text to find"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let Input::Text(t) = input else { return Step::Done };
        let Some(find) = self.find.clone() else {
            if t.is_empty() {
                return Step::Done;
            }
            self.find = Some(t);
            return Step::Prompt(Prompt::text("Enter the replacement text"));
        };
        let ids: Vec<EntityId> = ctx.doc.entities().map(|e| e.id).collect();
        let (mut count, mut objects) = (0, 0);
        for id in ids {
            if ctx.doc.is_locked(id) {
                continue;
            }
            let Some(mut e) = ctx.doc.entity(id).cloned() else { continue };
            let k: usize = texts_mut(&mut e.kind).into_iter().map(|s| replace_text(s, &find, &t)).sum();
            if k > 0 {
                ctx.doc.replace(id, e);
                count += k;
                objects += 1;
            }
        }
        ctx.print(tf!("{} occurrences replaced in {} objects.", count, objects));
        Step::Done
    }
}

// ------------------------------------------------------------------ SELECTSIMILAR

/// SELECTSIMILAR: selects the objects of the same type on the same layer (and, for
/// block references, of the same block).
#[derive(Default)]
pub struct SelectSimilarCmd;

impl SelectSimilarCmd {
    fn run(ctx: &mut Ctx, ids: Vec<EntityId>) -> Step {
        let key = |e: &Entity| {
            let block = if let EntityKind::Insert(i) = &e.kind { i.block.to_uppercase() } else { String::new() };
            (e.kind.type_name(), e.layer.to_uppercase(), block)
        };
        let keys: HashSet<_> = ids.iter().filter_map(|id| ctx.doc.entity(*id)).map(key).collect();
        *ctx.selection = ctx.doc.entities().filter(|e| ctx.doc.is_visible(e) && keys.contains(&key(e))).map(|e| e.id).collect();
        let k = ctx.selection.len();
        ctx.print(tf!("{} found", k));
        Step::Done
    }
}

impl Command for SelectSimilarCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let ids = std::mem::take(ctx.selection);
        if ids.is_empty() { Step::Prompt(Prompt::select("Select objects")) } else { Self::run(ctx, ids) }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => {
                let ids = std::mem::take(ctx.selection);
                Self::run(ctx, ids)
            }
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ LAYISO / LAYUNISO

/// LAYISO: turns off every layer but those of the selected objects.
#[derive(Default)]
pub struct LayIsoCmd;

impl LayIsoCmd {
    fn run(ctx: &mut Ctx) -> Step {
        let keep: HashSet<String> = std::mem::take(ctx.selection).iter().filter_map(|id| Some(ctx.doc.entity(*id)?.layer.to_uppercase())).collect();
        if keep.is_empty() {
            return Step::Done;
        }
        let off: Vec<_> = ctx.doc.layers.iter().filter(|l| l.on && !keep.contains(&l.name.to_uppercase())).cloned().collect();
        ctx.vars.isolated = off.iter().map(|l| l.name.clone()).collect();
        for mut l in off {
            l.on = false;
            ctx.doc.set_layer(l);
        }
        // The current layer must stay visible.
        if !keep.contains(&ctx.doc.header.current_layer.to_uppercase())
            && let Some(name) = ctx.doc.layers.iter().find(|l| keep.contains(&l.name.to_uppercase())).map(|l| l.name.clone())
        {
            ctx.doc.header.current_layer = name;
        }
        ctx.requests.push(Request::Regen);
        ctx.print(tf!("{} layers isolated.", keep.len()));
        Step::Done
    }
}

impl Command for LayIsoCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.selection.is_empty() { Step::Prompt(Prompt::select("Select objects on the layers to isolate")) } else { Self::run(ctx) }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => Self::run(ctx),
            _ => Step::Done,
        }
    }
}

/// LAYUNISO: turns on again the layers LAYISO turned off.
#[derive(Default)]
pub struct LayUnisoCmd;

impl Command for LayUnisoCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        for name in std::mem::take(&mut ctx.vars.isolated) {
            if let Some(mut l) = ctx.doc.layers.get(&name).cloned().filter(|l| !l.on) {
                l.on = true;
                ctx.doc.set_layer(l);
            }
        }
        ctx.requests.push(Request::Regen);
        ctx.print("Layers restored.");
        Step::Done
    }

    fn input(&mut self, _ctx: &mut Ctx, _input: Input) -> Step {
        Step::Done
    }
}

// ------------------------------------------------------------------ LAYMRG / LAYDEL

/// LAYMRG (moves the objects of a layer to another one, then deletes it) and LAYDEL
/// (deletes a layer with its objects). Both work in the model space only: in a layout
/// or in the block editor the objects of the rest of the drawing are not at hand.
#[derive(Default)]
pub struct LayDelCmd {
    merge: bool,
    layer: Option<String>,
    target: Option<String>,
}

impl LayDelCmd {
    pub fn merge() -> Self {
        Self { merge: true, ..Default::default() }
    }

    fn confirm(&self, ctx: &mut Ctx) -> Step {
        let name = self.layer.clone().unwrap_or_default();
        match &self.target {
            Some(t) => ctx.print(tf!("Layer \"{}\" will be merged into \"{}\" and deleted.", name, t)),
            None => ctx.print(tf!("Layer \"{}\" and all its objects will be deleted.", name)),
        }
        Step::Prompt(Prompt::new("Do you wish to continue?", InputMode::Keyword).keywords(&[("Yes", "Y"), ("No", "N")]))
    }

    fn run(&self, ctx: &mut Ctx) {
        let Some(name) = &self.layer else { return };
        let ids: Vec<EntityId> = ctx.doc.entities().filter(|e| e.layer.eq_ignore_ascii_case(name)).map(|e| e.id).collect();
        for id in ids {
            match &self.target {
                Some(t) => {
                    ctx.doc.modify(id, |e| e.layer = t.clone());
                }
                None => {
                    ctx.doc.erase(id);
                }
            }
        }
        // The objects in blocks and layouts follow.
        let target = self.target.clone();
        let result = ctx.doc.edit_tables(|d| {
            d.retain_block_entities(|e| {
                if !e.layer.eq_ignore_ascii_case(name) {
                    return true;
                }
                if let Some(t) = &target {
                    e.layer = t.clone();
                }
                target.is_some()
            });
            d.delete_layer(name)
        });
        match result {
            Ok(()) => ctx.print(tf!("Layer \"{}\" deleted.", name)),
            Err(e) => ctx.print(e),
        }
        ctx.requests.push(Request::Regen);
    }
}

impl Command for LayDelCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.vars.paper.is_some() || ctx.vars.block_editor.is_some() {
            ctx.print("This command works in the model space only.");
            return Step::Done;
        }
        Step::Prompt(Prompt::entity(if self.merge { "Select an object on the layer to merge" } else { "Select an object on the layer to delete" }))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Entity(id, _) => {
                let Some(name) = ctx.doc.entity(id).map(|e| e.layer.clone()) else { return Step::Done };
                if self.layer.is_some() {
                    if self.layer.as_ref().is_some_and(|l| l.eq_ignore_ascii_case(&name)) {
                        ctx.print("The target layer is the same.");
                        return Step::Done;
                    }
                    self.target = Some(name);
                    return self.confirm(ctx);
                }
                if name == "0" || name.eq_ignore_ascii_case(&ctx.doc.header.current_layer) {
                    ctx.print("Cannot delete layer 0 or the current layer");
                    return Step::Done;
                }
                self.layer = Some(name);
                if self.merge { Step::Prompt(Prompt::entity("Select an object on the target layer")) } else { self.confirm(ctx) }
            }
            Input::Keyword(k) if k == "Y" => {
                self.run(ctx);
                Step::Done
            }
            _ => Step::Done,
        }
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
        fn click(&mut self, x: f64, y: f64) {
            self.e.point(Point2::new(x, y), &mut self.d, &mut self.s, 0.1);
        }
        fn ids(&self) -> Vec<EntityId> {
            self.d.entities().map(|e| e.id).collect()
        }
        fn said(&self, t: &str) -> bool {
            self.e.history.iter().any(|l| l.contains(t))
        }
    }

    #[test]
    fn areas() {
        // A square with a half-circle side: 100 + pi * 25 / 2.
        let mut p = Polyline::from_points(&[Point2::ZERO, Point2::new(10.0, 0.0), Point2::new(10.0, 10.0), Point2::new(0.0, 10.0)], true);
        p.vertices[1].bulge = 1.0;
        let (a, l) = object_area(&EntityKind::Polyline(p.clone())).unwrap();
        assert!((a - (100.0 + PI * 12.5)).abs() < 1e-9 && (l - (30.0 + PI * 5.0)).abs() < 1e-9, "{a} {l}");
        // The same bulge inwards, and the other direction of travel.
        p.vertices[1].bulge = -1.0;
        assert!((object_area(&EntityKind::Polyline(p.clone())).unwrap().0 - (100.0 - PI * 12.5)).abs() < 1e-9);
        let (ra, rl) = object_area(&EntityKind::Polyline(reversed(&p))).unwrap();
        assert!((ra - (100.0 - PI * 12.5)).abs() < 1e-9 && (rl - (30.0 + PI * 5.0)).abs() < 1e-9);
        let mut h = H::new();
        h.run(&["AREA", "0,0", "10,0", "10,10", "0,10", ""]);
        assert!(h.said("Area = 100,  Perimeter = 40"), "{:?}", h.e.history);
        // Add a square, subtract a smaller one.
        h.run(&["AREA", "A", "0,0", "10,0", "10,10", "0,10", "", "S", "0,0", "2,0", "2,2", "0,2", ""]);
        assert!(h.said("Total area = 96"), "{:?}", h.e.history);
    }

    #[test]
    fn measure_and_divide() {
        let points = |h: &H| -> Vec<Point2> {
            h.d.entities()
                .filter_map(|e| match &e.kind {
                    EntityKind::Point(p) => Some(p.pos),
                    _ => None,
                })
                .collect()
        };
        let mut h = H::new();
        h.run(&["LINE", "0,0", "100,0", "", "DIVIDE"]);
        h.click(50.0, 0.0);
        h.run(&["4"]);
        assert_eq!(points(&h).iter().map(|p| p.x.round() as i32).collect::<Vec<_>>(), [25, 50, 75]);
        h.run(&["U"]);
        assert!(points(&h).is_empty(), "one undo step");
        h.run(&["MEASURE"]);
        h.click(50.0, 0.0);
        h.run(&["30"]);
        assert_eq!(points(&h).iter().map(|p| p.x.round() as i32).collect::<Vec<_>>(), [30, 60, 90]);
        // A closed object gets as many points as parts.
        let mut h = H::new();
        h.run(&["CIRCLE", "0,0", "10", "DIVIDE"]);
        h.click(10.0, 0.0);
        h.run(&["4"]);
        assert_eq!(points(&h).len(), 4);
    }

    #[test]
    fn draw_order_and_undo() {
        let mut h = H::new();
        h.run(&["CIRCLE", "0,0", "1", "CIRCLE", "10,0", "1", "CIRCLE", "20,0", "1"]);
        let ids = h.ids();
        h.s = vec![ids[0]];
        h.run(&["DRAWORDER", "F"]);
        assert_eq!(h.ids(), [ids[1], ids[2], ids[0]]);
        h.run(&["U"]);
        assert_eq!(h.ids(), ids);
        h.s = vec![ids[1], ids[2]];
        h.run(&["DRAWORDER", "B"]);
        assert_eq!(h.ids(), [ids[1], ids[2], ids[0]], "the relative order is kept");
        h.run(&["U"]);
        assert_eq!(h.ids(), ids);
    }

    #[test]
    fn overkill_keeps_one() {
        let mut h = H::new();
        h.run(&["LINE", "0,0", "10,0", "", "LINE", "10,0", "0,0", "", "LINE", "0,0", "10,1", "", "CIRCLE", "5,5", "2", "CIRCLE", "5,5", "2"]);
        let ids = h.ids();
        h.s = ids.clone();
        h.run(&["OVERKILL"]);
        assert_eq!(h.ids(), [ids[0], ids[2], ids[3]]);
    }

    #[test]
    fn pedit_operations() {
        let mut h = H::new();
        h.run(&["PLINE", "0,0", "10,0", "10,10", "", "PEDIT"]);
        h.click(5.0, 0.0);
        h.run(&["C", "W", "2", ""]);
        let pl = |h: &H| match &h.d.entities().next().unwrap().kind {
            EntityKind::Polyline(p) => p.clone(),
            _ => panic!(),
        };
        assert!(pl(&h).closed && pl(&h).vertices.iter().all(|v| v.start_width == 2.0));
        h.run(&["PEDIT"]);
        h.click(5.0, 0.0);
        h.run(&["O", "R", ""]);
        assert!(!pl(&h).closed && pl(&h).vertices[0].pos.approx_eq(Point2::new(10.0, 10.0), 1e-9));
        // A line becomes a polyline and joins another one.
        let mut h = H::new();
        h.run(&["LINE", "0,0", "10,0", "", "LINE", "10,0", "10,10", "", "PEDIT"]);
        h.click(5.0, 0.0);
        h.run(&["J"]);
        // The application collects the selection.
        h.s = vec![h.ids()[1]];
        h.run(&["", ""]);
        assert_eq!(h.d.entity_count(), 1, "{:?}", h.e.history);
        assert_eq!(pl(&h).vertices.len(), 3);
    }

    #[test]
    fn find_and_replace() {
        let mut s = "Vite M8, VITE m10".to_string();
        assert_eq!(replace_text(&mut s, "vite", "Screw"), 2);
        assert_eq!(s, "Screw M8, Screw m10");
        let mut h = H::new();
        h.d.add(Entity::new(Text::new(Point2::ZERO, 2.5, "Foro 8 mm")));
        h.run(&["FIND", "foro", "Hole"]);
        assert!(h.d.entities().any(|e| matches!(&e.kind, EntityKind::Text(t) if t.value == "Hole 8 mm")), "{:?}", h.e.history);
    }

    #[test]
    fn select_similar() {
        let mut h = H::new();
        h.run(&["CIRCLE", "0,0", "1", "LINE", "0,0", "9,0", "", "CIRCLE", "20,0", "3"]);
        let ids = h.ids();
        h.s = vec![ids[0]];
        h.run(&["SELECTSIMILAR"]);
        assert_eq!(h.s, [ids[0], ids[2]]);
    }

    #[test]
    fn layer_tools() {
        let mut h = H::new();
        let on = |h: &H, l: &str| h.d.layers.get(l).unwrap().on;
        for (l, x) in [("A", 0.0), ("B", 50.0)] {
            let mut e = Entity::new(Line::new(Point2::new(x, 0.0), Point2::new(x + 10.0, 0.0)));
            e.layer = l.into();
            h.d.add(e);
        }
        let ids = h.ids();
        h.s = vec![ids[0]];
        h.run(&["LAYISO"]);
        assert!(on(&h, "A") && !on(&h, "B") && !on(&h, "0"));
        h.run(&["LAYUNISO"]);
        assert!(on(&h, "B") && on(&h, "0"));
        h.d.header.current_layer = "0".into();
        h.run(&["LAYMRG"]);
        h.click(5.0, 0.0);
        h.click(55.0, 0.0);
        h.run(&["Y"]);
        assert!(h.d.layers.get("A").is_none() && h.d.entities().all(|e| e.layer == "B"), "{:?}", h.e.history);
        h.run(&["U"]);
        assert!(h.d.layers.get("A").is_some() && h.d.entity(ids[0]).unwrap().layer == "A");
        // LAYDEL answers: No keeps everything.
        h.run(&["LAYDEL"]);
        h.click(55.0, 0.0);
        h.run(&["N"]);
        assert_eq!(h.d.entity_count(), 2);
        h.run(&["LAYDEL"]);
        h.click(55.0, 0.0);
        h.run(&["Y"]);
        assert!(h.d.layers.get("B").is_none() && h.d.entity_count() == 1);
        // The objects in blocks are deleted too, and come back with one undo.
        let mut b = smartcad_core::Block::new("X", Point2::ZERO);
        b.entities.push(h.d.entity(ids[0]).unwrap().clone());
        h.d.insert_block(b);
        h.run(&["LAYDEL"]);
        h.click(5.0, 0.0);
        h.run(&["Y"]);
        assert!(h.d.layers.get("A").is_none() && h.d.entity_count() == 0);
        assert!(h.d.block("X").unwrap().entities.is_empty());
        h.run(&["U"]);
        assert!(h.d.layers.get("A").is_some() && h.d.entity_count() == 1 && h.d.block("X").unwrap().entities.len() == 1);
    }
}
