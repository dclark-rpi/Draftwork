//! Dimension commands: linear, aligned, radius, diameter, angular, continue, baseline.

use crate::engine::{Command, Ctx};
use crate::prompt::{Input, Prompt, Step};
use smartcad_core::dimension::{DimGeom, build};
use smartcad_core::entity::*;
use smartcad_core::{Document, Entity, EntityId};
use smartcad_geom::intersect::line_line;
use smartcad_geom::{Point2, Vec2, ccw_sweep, normalize_angle};
use std::f64::consts::{FRAC_PI_2, PI};

/// Preview entities of a dimension definition.
fn preview_of(doc: &Document, g: &DimGeom) -> Vec<Entity> {
    build(&doc.current_dim_style(), g, None).entities
}

fn fmt_measure(doc: &Document, id: EntityId) -> String {
    fmt_measure_as(doc, id, "Dimension text = {}")
}

fn fmt_measure_as(doc: &Document, id: EntityId, label: &str) -> String {
    match doc.entity(id).map(|e| &e.kind) {
        Some(EntityKind::Dimension(d)) => smartcad_i18n::tf!(label, doc.current_dim_style().format(d.measurement)),
        _ => String::new(),
    }
}

// ------------------------------------------------------------------ DIMLINEAR / DIMALIGNED

#[derive(Default)]
pub struct DimLinearCmd {
    aligned: bool,
    p1: Option<Point2>,
    p2: Option<Point2>,
    /// Forced orientation: Some(0) horizontal, Some(π/2) vertical.
    forced: Option<f64>,
    select_object: bool,
}

impl DimLinearCmd {
    pub fn aligned() -> Self {
        Self { aligned: true, ..Default::default() }
    }

    fn geom(&self, cursor: Point2) -> Option<DimGeom> {
        let (p1, p2) = (self.p1?, self.p2?);
        let angle = if self.aligned {
            p1.angle_to(p2)
        } else if let Some(a) = self.forced {
            a
        } else {
            // AutoCAD rule: cursor above/below the points → horizontal, left/right → vertical.
            let (minx, maxx) = (p1.x.min(p2.x), p1.x.max(p2.x));
            let (miny, maxy) = (p1.y.min(p2.y), p1.y.max(p2.y));
            let out_x = if cursor.x < minx { minx - cursor.x } else if cursor.x > maxx { cursor.x - maxx } else { 0.0 };
            let out_y = if cursor.y < miny { miny - cursor.y } else if cursor.y > maxy { cursor.y - maxy } else { 0.0 };
            if out_x > out_y { FRAC_PI_2 } else { 0.0 }
        };
        Some(DimGeom::Linear { p1, p2, line_point: cursor, angle, aligned: self.aligned })
    }

    fn location_prompt(&self) -> Step {
        let p = Prompt::point("Specify dimension line location");
        Step::Prompt(if self.aligned { p } else { p.keywords(&[("Horizontal", "H"), ("Vertical", "V")]) })
    }
}

impl Command for DimLinearCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::point("Specify first extension line origin").with_default("select object"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Enter if self.p1.is_none() => {
                self.select_object = true;
                Step::Prompt(Prompt::entity("Select object to dimension"))
            }
            Input::Entity(id, _) if self.select_object => {
                let ends = match ctx.doc.entity(id).map(|e| e.kind.clone()) {
                    Some(EntityKind::Line(l)) => Some((l.start, l.end)),
                    Some(EntityKind::Arc(a)) => Some((a.start_point(), a.end_point())),
                    Some(EntityKind::Circle(c)) => Some((c.center.polar(PI, c.radius), c.center.polar(0.0, c.radius))),
                    _ => None,
                };
                match ends {
                    Some((a, b)) => {
                        self.p1 = Some(a);
                        self.p2 = Some(b);
                        self.location_prompt()
                    }
                    None => {
                        ctx.print("Select a line, an arc or a circle.");
                        Step::Prompt(Prompt::entity("Select object to dimension"))
                    }
                }
            }
            Input::Point(p) if self.p1.is_none() => {
                self.p1 = Some(p);
                Step::Prompt(Prompt::point("Specify second extension line origin").with_base(p))
            }
            Input::Point(p) if self.p2.is_none() => {
                self.p2 = Some(p);
                self.location_prompt()
            }
            Input::Keyword(k) => {
                self.forced = Some(if k == "V" { FRAC_PI_2 } else { 0.0 });
                self.location_prompt()
            }
            Input::Point(p) => {
                if let Some(g) = self.geom(p) {
                    let id = ctx.doc.create_dimension(g);
                    ctx.vars.last_dim = Some(id);
                    ctx.print(fmt_measure(ctx.doc, id));
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.geom(cursor).map(|g| preview_of(doc, &g)).unwrap_or_default()
    }
}

// ------------------------------------------------------------------ DIMRADIUS / DIMDIAMETER

#[derive(Default)]
pub struct DimRadiusCmd {
    diameter: bool,
    circle: Option<(Point2, f64)>,
}

impl DimRadiusCmd {
    pub fn diameter() -> Self {
        Self { diameter: true, circle: None }
    }

    fn geom(&self, p: Point2) -> Option<DimGeom> {
        let (center, radius) = self.circle?;
        Some(if self.diameter {
            DimGeom::Diameter { center, radius, text_point: p }
        } else {
            DimGeom::Radius { center, radius, text_point: p }
        })
    }
}

impl Command for DimRadiusCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::entity("Select an arc or a circle"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Entity(id, _) => {
                self.circle = match ctx.doc.entity(id).map(|e| e.kind.clone()) {
                    Some(EntityKind::Circle(c)) => Some((c.center, c.radius)),
                    Some(EntityKind::Arc(a)) => Some((a.center, a.radius)),
                    _ => None,
                };
                if self.circle.is_none() {
                    ctx.print("The selected object is not an arc or a circle.");
                    return Step::Prompt(Prompt::entity("Select an arc or a circle"));
                }
                Step::Prompt(Prompt::point("Specify dimension line location").with_base(self.circle.unwrap().0))
            }
            Input::Point(p) => {
                if let Some(g) = self.geom(p) {
                    let id = ctx.doc.create_dimension(g);
                    ctx.print(fmt_measure(ctx.doc, id));
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.geom(cursor).map(|g| preview_of(doc, &g)).unwrap_or_default()
    }
}

// ------------------------------------------------------------------ DIMANGULAR

#[derive(Default)]
pub struct DimAngularCmd {
    first: Option<(Line, Point2)>,
    second: Option<(Line, Point2)>,
    arc: Option<(Point2, f64, f64)>,
}

impl DimAngularCmd {
    /// Vertex and the pair of rays enclosing the cursor direction.
    fn geom(&self, p: Point2) -> Option<DimGeom> {
        if let Some((c, a1, a2)) = self.arc {
            return Some(DimGeom::Angular { vertex: c, a1, a2, arc_point: p });
        }
        let (l1, _) = self.first?;
        let (l2, _) = self.second?;
        let (v, _, _) = line_line(l1.start, l1.end, l2.start, l2.end)?;
        let d1 = (l1.end - l1.start).angle();
        let d2 = (l2.end - l2.start).angle();
        let t = (p - v).angle();
        let rays1 = [d1, d1 + PI];
        let rays2 = [d2, d2 + PI];
        for r1 in rays1 {
            for r2 in rays2 {
                for (a, b) in [(r1, r2), (r2, r1)] {
                    let sweep = ccw_sweep(a, b);
                    if sweep < PI + 1e-9 && normalize_angle(t - a) <= sweep {
                        return Some(DimGeom::Angular { vertex: v, a1: normalize_angle(a), a2: normalize_angle(b), arc_point: p });
                    }
                }
            }
        }
        None
    }
}

impl Command for DimAngularCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::entity("Select arc or first line"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Entity(id, p) => {
                match ctx.doc.entity(id).map(|e| e.kind.clone()) {
                    Some(EntityKind::Arc(a)) if self.first.is_none() => {
                        self.arc = Some((a.center, a.start_angle, a.end_angle));
                        return Step::Prompt(Prompt::point("Specify dimension arc line location"));
                    }
                    Some(EntityKind::Line(l)) => {
                        if self.first.is_none() {
                            self.first = Some((l, p));
                            return Step::Prompt(Prompt::entity("Select second line"));
                        }
                        self.second = Some((l, p));
                        let a = self.first.unwrap().0;
                        if line_line(a.start, a.end, l.start, l.end).is_none() {
                            ctx.print("The lines are parallel.");
                            return Step::Done;
                        }
                        return Step::Prompt(Prompt::point("Specify dimension arc line location"));
                    }
                    _ => ctx.print("Select a line or an arc."),
                }
                Step::Prompt(Prompt::entity(if self.first.is_none() { "Select arc or first line" } else { "Select second line" }))
            }
            Input::Point(p) => {
                if let Some(g) = self.geom(p) {
                    let id = ctx.doc.create_dimension(g);
                    ctx.print(fmt_measure_as(ctx.doc, id, "Angle = {}"));
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.geom(cursor).map(|g| preview_of(doc, &g)).unwrap_or_default()
    }
}

// ------------------------------------------------------------------ DIMCONTINUE / DIMBASELINE

/// Continued or baseline linear dimensions starting from the last one.
#[derive(Default)]
pub struct DimContinueCmd {
    baseline: bool,
    /// (fixed first point, previous second point, dimension line point, angle, aligned).
    state: Option<(Point2, Point2, Point2, f64, bool)>,
    count: usize,
}

impl DimContinueCmd {
    pub fn baseline() -> Self {
        Self { baseline: true, ..Default::default() }
    }

    fn load(&mut self, doc: &Document, id: EntityId) -> bool {
        if let Some(EntityKind::Dimension(d)) = doc.entity(id).map(|e| &e.kind) {
            if matches!(d.dim_type, DimensionType::Linear | DimensionType::Aligned) {
                let angle = if d.dim_type == DimensionType::Aligned { d.def_point2.angle_to(d.def_point3) } else { d.rotation };
                self.state = Some((d.def_point2, d.def_point3, d.definition_point, angle, d.dim_type == DimensionType::Aligned));
                return true;
            }
        }
        false
    }

    fn geom(&self, doc: &Document, p: Point2) -> Option<DimGeom> {
        let (first, prev, line_pt, angle, aligned) = self.state?;
        if self.baseline {
            // Each baseline dimension is offset by DIMDLI away from the measured points.
            let st = doc.current_dim_style();
            let n = Vec2::from_angle(angle).perp();
            let side = (line_pt - first).dot(n).signum();
            let off = n * side * st.baseline_spacing * st.scale * (self.count as f64 + 1.0);
            Some(DimGeom::Linear { p1: first, p2: p, line_point: line_pt + off, angle, aligned })
        } else {
            Some(DimGeom::Linear { p1: prev, p2: p, line_point: line_pt, angle, aligned })
        }
    }

    fn next_prompt(&self) -> Step {
        Step::Prompt(Prompt::point("Specify second extension line origin").with_default("Done"))
    }
}

impl Command for DimContinueCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if let Some(id) = ctx.vars.last_dim {
            if self.load(ctx.doc, id) {
                return self.next_prompt();
            }
        }
        Step::Prompt(Prompt::entity("Select base linear dimension"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Entity(id, _) => {
                if self.load(ctx.doc, id) {
                    self.next_prompt()
                } else {
                    ctx.print("Select a linear or aligned dimension.");
                    Step::Prompt(Prompt::entity("Select base linear dimension"))
                }
            }
            Input::Point(p) => {
                if let Some(g) = self.geom(ctx.doc, p) {
                    let id = ctx.doc.create_dimension(g);
                    ctx.print(fmt_measure(ctx.doc, id));
                    ctx.vars.last_dim = Some(id);
                    if let Some(s) = self.state.as_mut() {
                        s.1 = p;
                    }
                    self.count += 1;
                }
                self.next_prompt()
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.geom(doc, cursor).map(|g| preview_of(doc, &g)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, default_registry};
    use smartcad_core::{Document, EntityKind};
    use smartcad_geom::Point2;

    #[test]
    fn linear_then_continue() {
        let mut e = Engine::new(default_registry());
        let mut d = Document::new();
        let mut s = vec![];
        let c = Point2::ZERO;
        for t in ["DLI", "0,0", "100,0", "50,-20", "DCO", "150,0", "250,0", ""] {
            e.text(t, c, &mut d, &mut s, 0.1);
        }
        let dims: Vec<f64> = d
            .entities()
            .filter_map(|x| match &x.kind {
                EntityKind::Dimension(dm) => Some(dm.measurement),
                _ => None,
            })
            .collect();
        assert_eq!(dims, vec![100.0, 50.0, 100.0]);
    }
}
