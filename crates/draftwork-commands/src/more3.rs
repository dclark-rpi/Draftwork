// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! More drawing and utility commands: DONUT, REVCLOUD, SPLINE, SCALETEXT, CAL.

use crate::draw::ghost;
use crate::engine::{Command, Ctx};
use crate::prompt::{Input, Prompt, Step};
use draftwork_core::entity::*;
use draftwork_core::{Document, Entity, EntityId};
use draftwork_geom::{BBox, Point2, Vec2};

fn n(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

// ------------------------------------------------------------------ DONUT

/// Filled ring as a closed polyline of two half-circle arcs with width.
pub fn donut(center: Point2, inside: f64, outside: f64) -> Polyline {
    let r = (inside + outside) / 4.0;
    let w = (outside - inside) / 2.0;
    let mut v = vec![PolyVertex::with_bulge(center - Vec2::X * r, 1.0), PolyVertex::with_bulge(center + Vec2::X * r, 1.0)];
    for p in &mut v {
        p.start_width = w;
        p.end_width = w;
    }
    Polyline { vertices: v, closed: true, frame: None }
}

/// DONUT: inside and outside diameters, then any number of centers.
#[derive(Default)]
pub struct DonutCmd {
    stage: u8,
    inside: f64,
    outside: f64,
}

impl Command for DonutCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        self.inside = ctx.vars.donut.0;
        self.outside = ctx.vars.donut.1;
        Step::Prompt(Prompt::value("Specify inside diameter of donut").with_default(n(self.inside)))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.stage, input) {
            (0, Input::Value(v)) if v >= 0.0 => {
                self.inside = v;
                self.stage = 1;
                Step::Prompt(Prompt::value("Specify outside diameter of donut").with_default(n(self.outside)))
            }
            (0, Input::Enter) => {
                self.stage = 1;
                Step::Prompt(Prompt::value("Specify outside diameter of donut").with_default(n(self.outside)))
            }
            (1, Input::Value(v)) if v > self.inside => {
                self.outside = v;
                self.stage = 2;
                ctx.vars.donut = (self.inside, self.outside);
                Step::Prompt(Prompt::point("Specify center of donut or <exit>"))
            }
            (1, Input::Enter) if self.outside > self.inside => {
                self.stage = 2;
                ctx.vars.donut = (self.inside, self.outside);
                Step::Prompt(Prompt::point("Specify center of donut or <exit>"))
            }
            (1, _) => {
                ctx.print("The outside diameter must be greater than the inside diameter.");
                Step::Prompt(Prompt::value("Specify outside diameter of donut").with_default(n(self.outside)))
            }
            (2, Input::Point(c)) => {
                ctx.doc.add(ctx.doc.new_entity(donut(c, self.inside, self.outside)));
                Step::Prompt(Prompt::point("Specify center of donut or <exit>"))
            }
            (0, _) => Step::Prompt(Prompt::value("Specify inside diameter of donut").with_default(n(self.inside))),
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        if self.stage == 2 { vec![ghost(donut(cursor, self.inside, self.outside))] } else { vec![] }
    }
}

// ------------------------------------------------------------------ REVCLOUD

/// Revision cloud along a closed polygon: arcs of about `arc` length bulging outwards.
pub fn revcloud(poly: &[Point2], arc: f64) -> Polyline {
    let n_pts = poly.len();
    // Signed area: counter-clockwise polygons need clockwise arcs to bulge outwards.
    let area: f64 = (0..n_pts)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n_pts]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f64>()
        / 2.0;
    let bulge = if area >= 0.0 { -0.5 } else { 0.5 };
    let mut v = vec![];
    for i in 0..n_pts {
        let (a, b) = (poly[i], poly[(i + 1) % n_pts]);
        let len = a.distance(b);
        let k = ((len / arc.max(1e-9)).round() as usize).max(1);
        for j in 0..k {
            v.push(PolyVertex::with_bulge(a + (b - a) * (j as f64 / k as f64), bulge));
        }
    }
    Polyline { vertices: v, closed: true, frame: None }
}

#[derive(Default, PartialEq)]
enum CloudMode {
    #[default]
    Rectangular,
    Polygonal,
    Object,
}

/// REVCLOUD: rectangular (two corners), polygonal (points, Enter closes) or from an
/// object (closed polyline, circle, rectangle); option Arc length.
#[derive(Default)]
pub struct RevcloudCmd {
    mode: CloudMode,
    pts: Vec<Point2>,
    arc_input: bool,
}

impl RevcloudCmd {
    fn first(&self) -> Step {
        let msg = match self.mode {
            CloudMode::Object => "Select object",
            _ => "Specify first corner point",
        };
        let p = Prompt::point(msg).keywords(&[("Arc length", "A"), ("Object", "O"), ("Rectangular", "R"), ("Polygonal", "P")]);
        Step::Prompt(if self.mode == CloudMode::Object { p.mode(crate::prompt::InputMode::Entity) } else { p })
    }

    fn create(ctx: &mut Ctx, poly: &[Point2]) -> Step {
        if poly.len() >= 3 {
            let cloud = revcloud(poly, ctx.vars.revcloud_arc);
            ctx.doc.add(ctx.doc.new_entity(cloud));
            ctx.print("Revision cloud finished.");
        }
        Step::Done
    }
}

impl Command for RevcloudCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.print(draftwork_i18n::tf!("Minimum arc length: {}", n(ctx.vars.revcloud_arc)));
        self.first()
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if self.arc_input {
            self.arc_input = false;
            if let Input::Value(v) = input {
                if v > 0.0 {
                    ctx.vars.revcloud_arc = v;
                }
            }
            return self.first();
        }
        match input {
            Input::Keyword(k) => {
                match k.as_str() {
                    "A" => {
                        self.arc_input = true;
                        return Step::Prompt(Prompt::value("Specify the arc length").with_default(n(ctx.vars.revcloud_arc)));
                    }
                    "O" => self.mode = CloudMode::Object,
                    "P" => self.mode = CloudMode::Polygonal,
                    _ => self.mode = CloudMode::Rectangular,
                }
                self.pts.clear();
                self.first()
            }
            Input::Entity(id, _) if self.mode == CloudMode::Object => {
                let poly = object_outline(ctx.doc, id);
                match poly {
                    Some(p) => {
                        let e = ctx.doc.entity(id).cloned();
                        let step = Self::create(ctx, &p);
                        // The cloud replaces the object, as in AutoCAD.
                        if e.is_some() {
                            ctx.doc.erase(id);
                        }
                        step
                    }
                    None => {
                        ctx.print("Select a closed polyline, a circle or an ellipse.");
                        self.first()
                    }
                }
            }
            Input::Point(p) => {
                self.pts.push(p);
                match self.mode {
                    CloudMode::Rectangular if self.pts.len() == 2 => {
                        let (a, b) = (self.pts[0], self.pts[1]);
                        Self::create(ctx, &[a, Point2::new(b.x, a.y), b, Point2::new(a.x, b.y)])
                    }
                    CloudMode::Rectangular => Step::Prompt(Prompt::point("Specify opposite corner").with_base(p)),
                    _ => Step::Prompt(Prompt::point("Specify next point or <close>").with_base(p)),
                }
            }
            Input::Enter if self.mode == CloudMode::Polygonal => {
                let pts = std::mem::take(&mut self.pts);
                Self::create(ctx, &pts)
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        let poly: Vec<Point2> = match self.mode {
            CloudMode::Rectangular if self.pts.len() == 1 => {
                let a = self.pts[0];
                vec![a, Point2::new(cursor.x, a.y), cursor, Point2::new(a.x, cursor.y)]
            }
            CloudMode::Polygonal if !self.pts.is_empty() => self.pts.iter().copied().chain(std::iter::once(cursor)).collect(),
            _ => return vec![],
        };
        if poly.len() < 3 || BBox::from_points(poly.iter().copied()).width() < 1e-9 {
            return vec![];
        }
        let arc = (BBox::from_points(poly.iter().copied()).width() / 12.0).max(1e-6);
        vec![ghost(revcloud(&poly, arc))]
    }
}

/// Outline of a closed object as a polygon (polylines, circles, ellipses).
fn object_outline(doc: &Document, id: EntityId) -> Option<Vec<Point2>> {
    let e = doc.entity(id)?;
    match &e.kind {
        EntityKind::Polyline(p) if p.closed && p.vertices.len() >= 3 => Some(p.vertices.iter().map(|v| v.pos).collect()),
        EntityKind::Circle(c) => Some((0..24).map(|i| c.center + Vec2::from_angle(i as f64 / 24.0 * std::f64::consts::TAU) * c.radius).collect()),
        EntityKind::Ellipse(el) => Some((0..24).map(|i| el.point_at(i as f64 / 24.0 * std::f64::consts::TAU)).collect()),
        _ => None,
    }
}

// ------------------------------------------------------------------ SPLINE

/// Clamped uniform B-spline through the control vertices (AutoCAD "CV" method).
pub fn spline_cv(points: &[Point2], closed: bool) -> Spline {
    let mut cps = points.to_vec();
    if closed && cps.len() >= 3 {
        cps.push(cps[0]);
    }
    let degree = 3.min(cps.len().saturating_sub(1)).max(1);
    let n = cps.len();
    let inner = n.saturating_sub(degree + 1);
    let mut knots = vec![0.0; degree + 1];
    for i in 1..=inner {
        knots.push(i as f64 / (inner + 1) as f64);
    }
    knots.extend(std::iter::repeat_n(1.0, degree + 1));
    Spline { degree, weights: vec![1.0; n], control_points: cps, knots, fit_points: vec![], closed }
}

/// Cubic spline through the points (AutoCAD "Fit" method).
pub fn spline_fit(points: &[Point2], closed: bool) -> Spline {
    match draftwork_geom::spline::fit_nurbs(points, None, None, Default::default(), closed) {
        Some((control_points, knots)) => Spline { degree: 3, weights: vec![], control_points, knots, fit_points: vec![], closed },
        None => spline_cv(points, closed),
    }
}

/// SPLINE: fit points or control vertices until Enter; options Method, Close and Undo.
#[derive(Default)]
pub struct SplineCmd {
    pts: Vec<Point2>,
    cv: bool,
    method: bool,
}

impl SplineCmd {
    fn next(&self) -> Step {
        let p = Prompt::point("Enter next point").with_base(*self.pts.last().unwrap());
        Step::Prompt(if self.pts.len() >= 3 { p.keywords(&[("Close", "C"), ("Undo", "U")]) } else { p.keywords(&[("Undo", "U")]) })
    }

    fn first(&self, ctx: &mut Ctx) -> Step {
        ctx.print(if self.cv { "Current settings: Method=CV  Degree=3" } else { "Current settings: Method=Fit" });
        Step::Prompt(Self::first_prompt())
    }

    fn first_prompt() -> Prompt {
        Prompt::point("Specify first point").keywords(&[("Method", "M")])
    }

    fn curve(&self, pts: &[Point2], closed: bool) -> Spline {
        if self.cv { spline_cv(pts, closed) } else { spline_fit(pts, closed) }
    }

    fn finish(&mut self, ctx: &mut Ctx, closed: bool) -> Step {
        if self.pts.len() >= 2 {
            ctx.doc.add(ctx.doc.new_entity(self.curve(&self.pts, closed)));
        }
        Step::Done
    }
}

impl Command for SplineCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        self.first(ctx)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Point(p) => {
                self.pts.push(p);
                self.next()
            }
            Input::Keyword(k) if k == "M" && self.pts.is_empty() => {
                self.method = true;
                Step::Prompt(Prompt::new("Enter spline creation method", crate::prompt::InputMode::Keyword).keywords(&[("Fit", "F"), ("CV", "CV")]))
            }
            Input::Keyword(k) if self.method && matches!(k.as_str(), "F" | "CV") => {
                self.method = false;
                self.cv = k == "CV";
                self.first(ctx)
            }
            Input::Keyword(k) if k == "U" => {
                self.pts.pop();
                if self.pts.is_empty() { Step::Prompt(Self::first_prompt()) } else { self.next() }
            }
            Input::Keyword(k) if k == "C" => self.finish(ctx, true),
            Input::Enter => self.finish(ctx, false),
            _ if self.pts.is_empty() => Step::Prompt(Self::first_prompt()),
            _ => self.next(),
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        if self.pts.is_empty() {
            return vec![];
        }
        let mut pts = self.pts.clone();
        pts.push(cursor);
        let mut v = vec![ghost(self.curve(&pts, false))];
        if self.cv {
            // Control polygon.
            v.push(ghost(Polyline::from_points(&pts, false)));
        }
        v
    }
}

// ------------------------------------------------------------------ SCALETEXT

/// SCALETEXT: new height (or a scale factor) for the selected texts, keeping their
/// insertion point.
#[derive(Default)]
pub struct ScaleTextCmd {
    ids: Vec<EntityId>,
    factor: bool,
}

fn text_height(doc: &Document, id: EntityId) -> Option<f64> {
    match &doc.entity(id)?.kind {
        EntityKind::Text(t) => Some(t.height),
        EntityKind::MText(m) => Some(m.height),
        _ => None,
    }
}

impl ScaleTextCmd {
    fn height_prompt(&self, ctx: &Ctx) -> Step {
        let h = self.ids.iter().find_map(|id| text_height(ctx.doc, *id)).unwrap_or(ctx.doc.header.text_size);
        Step::Prompt(Prompt::value("Specify new model height").keywords(&[("Scale factor", "S")]).with_default(n(h)))
    }

    fn apply(&self, ctx: &mut Ctx, v: f64) -> Step {
        let mut count = 0;
        for id in &self.ids {
            let factor = self.factor;
            if ctx.doc.modify(*id, |e| match &mut e.kind {
                EntityKind::Text(t) => t.height = if factor { t.height * v } else { v },
                EntityKind::MText(m) => m.height = if factor { m.height * v } else { v },
                _ => {}
            }) {
                count += 1;
            }
        }
        ctx.print(draftwork_i18n::tf!("{} texts changed.", count));
        Step::Done
    }
}

impl Command for ScaleTextCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let pre = ctx.take_selection();
        self.ids = pre.into_iter().filter(|id| text_height(ctx.doc, *id).is_some()).collect();
        if self.ids.is_empty() {
            return Step::Prompt(Prompt::select("Select objects"));
        }
        self.height_prompt(ctx)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => {
                let sel = ctx.take_selection();
                self.ids = sel.into_iter().filter(|id| text_height(ctx.doc, *id).is_some()).collect();
                if self.ids.is_empty() {
                    ctx.print("No texts selected.");
                    return Step::Done;
                }
                self.height_prompt(ctx)
            }
            Input::Keyword(_) => {
                self.factor = true;
                Step::Prompt(Prompt::value("Specify scale factor").with_default("1"))
            }
            Input::Value(v) if v > 0.0 => self.apply(ctx, v),
            _ => Step::Done,
        }
    }

    fn highlighted(&self) -> Vec<EntityId> {
        self.ids.clone()
    }
}

// ------------------------------------------------------------------ CAL

/// CAL: command line calculator (+ - * / ^, parentheses, sqrt, abs, sin, cos, tan,
/// asin, acos, atan in degrees, ln, log, exp, pi).
#[derive(Default)]
pub struct CalCmd;

impl Command for CalCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::text("Expression"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::Text(t) = input {
            match crate::coords::eval_expr(&t) {
                Some(v) => ctx.print(n_full(v)),
                None => ctx.print("Invalid expression."),
            }
        }
        Step::Done
    }
}

fn n_full(v: f64) -> String {
    let s = format!("{v:.8}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

// ------------------------------------------------------------------ MLEADER

/// Text height and arrow size of the current dimension style (with its scale).
fn leader_sizes(doc: &Document) -> (f64, f64) {
    let st = doc.current_dim_style();
    let k = if st.annotative { doc.header.annotation_scale } else { st.scale }.max(1e-9);
    (st.text_height * k, st.arrow_size * k)
}

/// Leader from the arrowhead to the landing point, with the horizontal landing and
/// the text placed after it (left or right according to the direction).
pub fn make_leader(doc: &Document, tip: Point2, landing: Point2, text: Option<&str>) -> Leader {
    let (h, arrow) = leader_sizes(doc);
    let dir = if landing.x >= tip.x { 1.0 } else { -1.0 };
    let dogleg = landing + Vec2::X * (dir * h * 2.0);
    let text = text.filter(|t| !t.trim().is_empty()).map(|t| {
        let mut m = MText::new(dogleg + Vec2::X * (dir * h * 0.5), h, t);
        // Middle left after a landing to the right, middle right otherwise.
        m.attachment = if dir > 0.0 { 4 } else { 6 };
        m.style = doc.header.current_text_style.clone();
        m
    });
    Leader { vertices: vec![tip, landing, dogleg], arrow: true, arrow_size: arrow, style: doc.header.current_dim_style.clone(), spline: false, text, text_props: None }
}

/// MLEADER: arrowhead location, landing location, then the text.
#[derive(Default)]
pub struct MLeaderCmd {
    tip: Option<Point2>,
    landing: Option<Point2>,
}

impl Command for MLeaderCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::point("Specify leader arrowhead location"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.tip, self.landing, input) {
            (None, _, Input::Point(p)) => {
                self.tip = Some(p);
                Step::Prompt(Prompt::point("Specify leader landing location").with_base(p))
            }
            (Some(_), None, Input::Point(p)) => {
                self.landing = Some(p);
                Step::Prompt(Prompt::text("Enter the text (\\P for a new line)"))
            }
            (Some(tip), Some(landing), Input::Text(t)) => {
                let l = make_leader(ctx.doc, tip, landing, Some(&t));
                ctx.doc.add(ctx.doc.new_entity(l));
                Step::Done
            }
            (Some(tip), Some(landing), Input::Enter) => {
                let l = make_leader(ctx.doc, tip, landing, None);
                ctx.doc.add(ctx.doc.new_entity(l));
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        match (self.tip, self.landing) {
            (Some(tip), None) => vec![ghost(make_leader(doc, tip, cursor, None))],
            (Some(tip), Some(landing)) => vec![ghost(make_leader(doc, tip, landing, Some("...")))],
            _ => vec![],
        }
    }
}

// ------------------------------------------------------------------ TABLE

/// New table with a title row, a header row and `data_rows` rows; sizes from the
/// current text height (as the AutoCAD Standard table style).
pub fn new_table(doc: &Document, insert: Point2, cols: usize, data_rows: usize) -> Table {
    let h = doc.header.text_size.max(1e-6);
    let mut t = Table::new(insert, data_rows + 2, cols, h * 3.2, h * 25.0, h);
    *t.cell_mut(0, 0).unwrap() = draftwork_i18n::tr("Title").to_string();
    for c in 0..cols {
        *t.cell_mut(1, c).unwrap() = draftwork_i18n::tf!("Header {}", c + 1);
    }
    t
}

/// TABLE: number of columns, number of data rows, insertion point (top-left corner).
#[derive(Default)]
pub struct TableCmd {
    cols: Option<usize>,
    rows: Option<usize>,
}

impl Command for TableCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::value("Enter the number of columns").with_default(ctx.vars.table_size.0))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let count = |input: &Input, default: usize| match input {
            Input::Value(v) if *v >= 1.0 && *v <= 100.0 => Some(*v as usize),
            Input::Enter => Some(default),
            _ => None,
        };
        match (self.cols, self.rows) {
            (None, _) => match count(&input, ctx.vars.table_size.0) {
                Some(c) => {
                    self.cols = Some(c);
                    Step::Prompt(Prompt::value("Enter the number of data rows").with_default(ctx.vars.table_size.1))
                }
                None => {
                    ctx.print("Requires an integer between 1 and 100.");
                    Step::Prompt(Prompt::value("Enter the number of columns").with_default(ctx.vars.table_size.0))
                }
            },
            (Some(_), None) => match count(&input, ctx.vars.table_size.1) {
                Some(r) => {
                    self.rows = Some(r);
                    Step::Prompt(Prompt::point("Specify insertion point"))
                }
                None => {
                    ctx.print("Requires an integer between 1 and 100.");
                    Step::Prompt(Prompt::value("Enter the number of data rows").with_default(ctx.vars.table_size.1))
                }
            },
            (Some(c), Some(r)) => {
                if let Input::Point(p) = input {
                    ctx.vars.table_size = (c, r);
                    let t = new_table(ctx.doc, p, c, r);
                    ctx.doc.add(ctx.doc.new_entity(t));
                    ctx.print("Table created: edit the cells in the Properties palette.");
                }
                Step::Done
            }
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        match (self.cols, self.rows) {
            (Some(c), Some(r)) => vec![ghost(new_table(doc, cursor, c, r))],
            _ => vec![],
        }
    }
}
