// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Utility commands: zoom, inquiry, files, settings.

use crate::draw::{ghost, rectangle};
use crate::engine::{Command, Ctx, Request};
use crate::prompt::{Input, Prompt, Step};
use draftwork_core::entity::*;
use draftwork_core::{Document, Entity, EntityId};
use draftwork_geom::{BBox, Point2};

fn n(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Command that immediately sends a request to the application.
pub struct RequestCmd(pub Request);

impl Command for RequestCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.requests.push(self.0.clone());
        Step::Done
    }
    fn input(&mut self, _ctx: &mut Ctx, _input: Input) -> Step {
        Step::Done
    }
}

// ------------------------------------------------------------------ ZOOM

#[derive(Default)]
pub struct ZoomCmd {
    corner: Option<Point2>,
}

impl Command for ZoomCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(
            Prompt::point("Specify corner of window, enter a scale factor (nX)")
                .keywords(&[("All", "A"), ("Center", "C"), ("Extents", "E"), ("Previous", "P"), ("Window", "W")])
                .with_default("real time")
                .accept_text(),
        )
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Some(a) = self.corner {
            if let Input::Point(b) = input {
                ctx.requests.push(Request::ZoomWindow(BBox::new(a, b)));
            }
            return Step::Done;
        }
        match input {
            Input::Keyword(k) => match k.as_str() {
                "A" | "E" => {
                    ctx.requests.push(Request::ZoomExtents);
                    Step::Done
                }
                "P" => {
                    ctx.requests.push(Request::ZoomPrevious);
                    Step::Done
                }
                "C" => Step::Prompt(Prompt::point("Specify center point")),
                _ => Step::Prompt(Prompt::point("Specify first corner")),
            },
            Input::Point(p) => {
                self.corner = Some(p);
                Step::Prompt(Prompt::point("Specify opposite corner").with_base(p))
            }
            Input::Text(t) => {
                let t = t.trim().to_uppercase();
                let num = t.trim_end_matches("XP").trim_end_matches('X');
                match crate::coords::parse_number(num) {
                    Some(f) if f > 0.0 => ctx.requests.push(Request::ZoomScale(f)),
                    _ => ctx.print("Invalid option."),
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.corner.map(|a| vec![ghost(rectangle(a, cursor))]).unwrap_or_default()
    }
}

/// ZOOM Extents shortcut command.
#[derive(Default)]
pub struct ZoomExtentsCmd;

impl Command for ZoomExtentsCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.requests.push(Request::ZoomExtents);
        Step::Done
    }
    fn input(&mut self, _ctx: &mut Ctx, _input: Input) -> Step {
        Step::Done
    }
}

// ------------------------------------------------------------------ DIST / ID

#[derive(Default)]
pub struct DistCmd {
    first: Option<Point2>,
}

impl Command for DistCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::point("Specify first point"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.first, input) {
            (None, Input::Point(p)) => {
                self.first = Some(p);
                Step::Prompt(Prompt::point("Specify second point").with_base(p))
            }
            (Some(a), Input::Point(b)) => {
                let h = &ctx.doc.header;
                // Along the axes of the current UCS.
                let d = (b - a).rotate(-h.ucs.angle);
                let text = draftwork_i18n::tf!("Distance = {},  Angle in XY Plane = {},  Angle from XY Plane = 0", h.format_length(d.length()), h.format_angle(draftwork_geom::normalize_angle(d.angle())));
                let delta = format!("Delta X = {},  Delta Y = {},  Delta Z = 0", h.format_length(d.x), h.format_length(d.y));
                ctx.print(text);
                ctx.print(delta);
                Step::Done
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.first.map(|a| vec![ghost(Line::new(a, cursor))]).unwrap_or_default()
    }
}

#[derive(Default)]
pub struct IdCmd;

impl Command for IdCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::point("Specify point"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::Point(p) = input {
            let h = &ctx.doc.header;
            let p = h.ucs.to_ucs(p);
            let text = format!("X = {}     Y = {}     Z = {}", h.format_length(p.x), h.format_length(p.y), h.format_length(0.0));
            ctx.print(text);
        }
        Step::Done
    }
}

// ------------------------------------------------------------------ LIST

#[derive(Default)]
pub struct ListCmd {
    ids: Vec<EntityId>,
}

/// Text description of an entity (as the LIST command).
pub fn describe(doc: &Document, e: &Entity) -> Vec<String> {
    let n = |v: f64| doc.header.format_length(v);
    let deg = |a: f64| doc.header.format_angle(a);
    let mut v = vec![draftwork_i18n::tf!(
        "{}  Layer: \"{}\"  Color: {}  Linetype: {}",
        e.type_name(),
        e.layer,
        e.color.display_name(),
        e.linetype
    )];
    let p = |q: Point2| format!("X={} Y={}", n(q.x), n(q.y));
    match &e.kind {
        EntityKind::Line(l) => {
            v.push(draftwork_i18n::tf!("  from point {}  to point {}", p(l.start), p(l.end)));
            v.push(draftwork_i18n::tf!(
                "  Length = {},  Angle = {}",
                n(l.start.distance(l.end)),
                deg(draftwork_geom::normalize_angle(l.start.angle_to(l.end)))
            ));
        }
        EntityKind::Circle(c) => {
            v.push(draftwork_i18n::tf!("  center {}  radius {}", p(c.center), n(c.radius)));
            v.push(draftwork_i18n::tf!(
                "  circumference {}  area {}",
                n(std::f64::consts::TAU * c.radius),
                n(std::f64::consts::PI * c.radius * c.radius)
            ));
        }
        EntityKind::Arc(a) => {
            v.push(draftwork_i18n::tf!("  center {}  radius {}", p(a.center), n(a.radius)));
            v.push(draftwork_i18n::tf!("  start angle {}  end angle {}", deg(a.start_angle), deg(a.end_angle)));
        }
        EntityKind::Polyline(pl) => {
            v.push(draftwork_i18n::tf!("  {} vertices, {}", pl.vertices.len(), draftwork_i18n::tr(if pl.closed { "closed" } else { "open" })));
            let len: f64 = draftwork_core::geometry::polyline_curves(pl).iter().map(|c| c.length()).sum();
            v.push(draftwork_i18n::tf!("  length {}", n(len)));
            for vx in &pl.vertices {
                v.push(draftwork_i18n::tf!("  at point {}", p(vx.pos)));
            }
        }
        EntityKind::Text(t) => v.push(draftwork_i18n::tf!("  text \"{}\"  height {}  point {}", t.value, n(t.height), p(t.insert))),
        EntityKind::MText(m) => v.push(draftwork_i18n::tf!("  text \"{}\"  height {}", m.value, n(m.height))),
        EntityKind::Insert(i) => v.push(draftwork_i18n::tf!(
            "  block \"{}\"  point {}  scale {}/{}  rotation {}",
            i.block,
            p(i.insert),
            n(i.scale.x),
            n(i.scale.y),
            deg(i.rotation)
        )),
        _ => {
            let bb = doc.bbox_of(e.id);
            if !bb.is_empty() {
                v.push(draftwork_i18n::tf!("  extents {} - {}", p(bb.min), p(bb.max)));
            }
        }
    }
    v
}

impl ListCmd {
    fn run(&self, ctx: &mut Ctx) -> Step {
        for id in &self.ids {
            if let Some(e) = ctx.doc.entity(*id).cloned() {
                for l in describe(ctx.doc, &e) {
                    ctx.print(l);
                }
            }
        }
        Step::Done
    }
}

impl Command for ListCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let pre = std::mem::take(ctx.selection);
        if pre.is_empty() {
            Step::Prompt(Prompt::select("Select objects"))
        } else {
            self.ids = pre;
            self.run(ctx)
        }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::SelectionDone = input {
            self.ids = std::mem::take(ctx.selection);
            return self.run(ctx);
        }
        Step::Done
    }
}

// ------------------------------------------------------------------ LTSCALE

#[derive(Default)]
pub struct LtScaleCmd;

/// MEASUREGEOM: distance, radius, angle or area, as one command.
#[derive(Default)]
pub struct MeasureGeomCmd {
    /// Distance and area are those of DIST and AREA.
    inner: Option<Box<dyn Command>>,
    /// Radius: waiting for the object; angle: the first line, or the points of a vertex.
    radius: bool,
    angle: bool,
    line: Option<(Point2, Point2)>,
    vertex: Vec<Point2>,
}

impl MeasureGeomCmd {
    fn options() -> Step {
        Step::Prompt(
            Prompt::new("Enter an option", crate::prompt::InputMode::Keyword)
                .keywords(&[("Distance", "D"), ("Radius", "R"), ("Angle", "A"), ("ARea", "AR")])
                .with_default("Distance"),
        )
    }

    fn report_angle(ctx: &mut Ctx, a: f64) -> Step {
        let text = draftwork_i18n::tf!("Angle = {}", ctx.doc.header.format_angle(a));
        ctx.print(text);
        Step::Done
    }
}

impl Command for MeasureGeomCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Self::options()
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Some(inner) = self.inner.as_mut() {
            return inner.input(ctx, input);
        }
        if self.radius {
            let Input::Entity(id, _) = input else { return Step::Done };
            let r = match ctx.doc.entity(id).map(|e| &e.kind) {
                Some(EntityKind::Circle(c)) => c.radius,
                Some(EntityKind::Arc(a)) => a.radius,
                _ => {
                    ctx.print("Select an arc or a circle.");
                    return Step::Prompt(Prompt::entity("Select arc or circle"));
                }
            };
            let h = &ctx.doc.header;
            let text = draftwork_i18n::tf!("Radius = {}\nDiameter = {}", h.format_length(r), h.format_length(2.0 * r));
            for l in text.lines().map(str::to_string).collect::<Vec<_>>() {
                ctx.print(l);
            }
            return Step::Done;
        }
        if self.angle {
            match (self.line, input) {
                // A vertex and two points.
                (None, Input::Enter) if self.vertex.is_empty() => return Step::Prompt(Prompt::point("Specify angle vertex")),
                (None, Input::Point(p)) => {
                    self.vertex.push(p);
                    return match self.vertex.as_slice() {
                        [v] => Step::Prompt(Prompt::point("Specify first angle endpoint").with_base(*v)),
                        [v, _] => Step::Prompt(Prompt::point("Specify second angle endpoint").with_base(*v)),
                        [v, a, b] => Self::report_angle(ctx, draftwork_geom::ccw_sweep(v.angle_to(*a), v.angle_to(*b))),
                        _ => Step::Done,
                    };
                }
                (None, Input::Entity(id, _)) => match ctx.doc.entity(id).map(|e| e.kind.clone()) {
                    Some(EntityKind::Arc(a)) => return Self::report_angle(ctx, draftwork_geom::ccw_sweep(a.start_angle, a.end_angle)),
                    Some(EntityKind::Line(l)) => {
                        self.line = Some((l.start, l.end));
                        return Step::Prompt(Prompt::entity("Select second line"));
                    }
                    _ => {
                        ctx.print("Select an arc or a line.");
                        return Step::Prompt(Prompt::entity("Select arc, circle, line, or <specify vertex>").with_default("specify vertex"));
                    }
                },
                (Some((a1, a2)), Input::Entity(id, _)) => {
                    let Some(EntityKind::Line(l)) = ctx.doc.entity(id).map(|e| e.kind.clone()) else {
                        return Step::Prompt(Prompt::entity("Select second line"));
                    };
                    // The angle between the two directions, not more than a right angle and a half.
                    let mut a = (a1.angle_to(a2) - l.start.angle_to(l.end)).rem_euclid(std::f64::consts::PI);
                    if a > std::f64::consts::FRAC_PI_2 {
                        a = std::f64::consts::PI - a;
                    }
                    return Self::report_angle(ctx, a);
                }
                _ => return Step::Done,
            }
        }
        match input {
            Input::Keyword(k) if k == "R" => {
                self.radius = true;
                Step::Prompt(Prompt::entity("Select arc or circle"))
            }
            Input::Keyword(k) if k == "A" => {
                self.angle = true;
                Step::Prompt(Prompt::entity("Select arc, circle, line, or <specify vertex>").with_default("specify vertex"))
            }
            Input::Keyword(k) if k == "AR" => {
                let mut c: Box<dyn Command> = Box::new(crate::everyday::AreaCmd::default());
                let step = c.start(ctx);
                self.inner = Some(c);
                step
            }
            Input::Keyword(_) | Input::Enter => {
                let mut c: Box<dyn Command> = Box::new(DistCmd::default());
                let step = c.start(ctx);
                self.inner = Some(c);
                step
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.inner.as_ref().map_or_else(Vec::new, |c| c.preview(doc, cursor))
    }
}

/// LIMITS: the corners of the drawing limits; ON / OFF turns their check on and off.
#[derive(Default)]
pub struct LimitsCmd {
    lower: Option<Point2>,
}

impl Command for LimitsCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.print("Reset Model space limits:");
        let p = ctx.doc.header.limmin;
        Step::Prompt(Prompt::point("Specify lower left corner").keywords(&[("ON", "ON"), ("OFF", "OFF")]).with_default(format!("{},{}", n(p.x), n(p.y))))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let h = &mut ctx.doc.header;
        match (self.lower, input) {
            (None, Input::Keyword(k)) => {
                h.limcheck = k == "ON";
                ctx.doc.modified = true;
                Step::Done
            }
            (None, Input::Point(p)) => {
                self.lower = Some(p);
                let q = h.limmax;
                Step::Prompt(Prompt::point("Specify upper right corner").with_default(format!("{},{}", n(q.x), n(q.y))))
            }
            (None, Input::Enter) => {
                self.lower = Some(h.limmin);
                let q = h.limmax;
                Step::Prompt(Prompt::point("Specify upper right corner").with_default(format!("{},{}", n(q.x), n(q.y))))
            }
            (Some(a), Input::Point(b)) => {
                if b.x <= a.x || b.y <= a.y {
                    ctx.print("The upper right corner must be above and to the right of the lower left one.");
                    return Step::Prompt(Prompt::point("Specify upper right corner"));
                }
                (h.limmin, h.limmax) = (a, b);
                ctx.doc.modified = true;
                Step::Done
            }
            (Some(a), Input::Enter) => {
                h.limmin = a;
                ctx.doc.modified = true;
                Step::Done
            }
            _ => Step::Done,
        }
    }
}

/// PDMODE and PDSIZE: the symbol points are drawn with, and its size (negative: percent of
/// the height of the screen).
pub struct PointVarCmd(pub bool);

impl Command for PointVarCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let h = &ctx.doc.header;
        Step::Prompt(if self.0 {
            Prompt::value("Enter new value for PDSIZE").with_default(n(h.pdsize))
        } else {
            Prompt::value("Enter new value for PDMODE").with_default(h.pdmode)
        })
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let Input::Value(v) = input else { return Step::Done };
        if self.0 {
            ctx.doc.header.pdsize = v;
        } else {
            let m = v as i32;
            if v.fract() != 0.0 || !matches!(m & !96, 0..=4) || m < 0 {
                ctx.print("Requires 0-4, plus 32 (circle) and/or 64 (square).");
                return self.start(ctx);
            }
            ctx.doc.header.pdmode = m;
        }
        ctx.doc.modified = true;
        ctx.requests.push(Request::Regen);
        Step::Done
    }
}

impl Command for LtScaleCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        Step::Prompt(
            Prompt::value("Enter new linetype scale factor").with_default(n(ctx.doc.header.ltscale)),
        )
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::Value(v) = input {
            if v > 0.0 {
                ctx.doc.header.ltscale = v;
                ctx.requests.push(Request::Regen);
                ctx.print("Regenerating model.");
            }
        }
        Step::Done
    }
}

// ------------------------------------------------------------------ PLOT

/// PLOT: chooses the area, then the application opens the plot dialog.
#[derive(Default)]
pub struct PlotCmd {
    corner: Option<Point2>,
    window: bool,
}

impl Command for PlotCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(
            Prompt::new("Specify plot area", crate::prompt::InputMode::Keyword)
                .keywords(&[("Extents", "E"), ("Display", "D"), ("Window", "W")])
                .with_default("Extents"),
        )
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        use crate::engine::PlotArea;
        if self.window {
            return match (self.corner, input) {
                (None, Input::Point(p)) => {
                    self.corner = Some(p);
                    Step::Prompt(Prompt::point("Specify opposite corner").with_base(p))
                }
                (Some(a), Input::Point(b)) => {
                    ctx.requests.push(Request::Plot(PlotArea::Window(BBox::new(a, b))));
                    Step::Done
                }
                _ => Step::Done,
            };
        }
        match input {
            Input::Keyword(k) if k == "W" => {
                self.window = true;
                Step::Prompt(Prompt::point("Specify first corner"))
            }
            Input::Keyword(k) if k == "D" => {
                ctx.requests.push(Request::Plot(PlotArea::Display));
                Step::Done
            }
            _ => {
                ctx.requests.push(Request::Plot(PlotArea::Extents));
                Step::Done
            }
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.corner.map(|a| vec![ghost(rectangle(a, cursor))]).unwrap_or_default()
    }
}

// ------------------------------------------------------------------ DIMENSION SIZES

/// Dimension size variable changed by DIMSCALE, DIMTXT and DIMASZ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimVar {
    Scale,
    TextHeight,
    ArrowSize,
}

/// DIMSCALE / DIMTXT / DIMASZ: changes the value in the current dimension style and
/// updates the dimensions that use it.
pub struct DimVarCmd(pub DimVar);

impl DimVarCmd {
    fn get(&self, st: &draftwork_core::DimStyle) -> f64 {
        match self.0 {
            DimVar::Scale => st.scale,
            DimVar::TextHeight => st.text_height,
            DimVar::ArrowSize => st.arrow_size,
        }
    }

    fn name(&self) -> &'static str {
        match self.0 {
            DimVar::Scale => "DIMSCALE",
            DimVar::TextHeight => "DIMTXT",
            DimVar::ArrowSize => "DIMASZ",
        }
    }
}

impl Command for DimVarCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let st = ctx.doc.current_dim_style();
        if self.0 == DimVar::Scale && st.annotative {
            ctx.print(draftwork_i18n::tf!("The dimension style \"{}\" is annotative: use CANNOSCALE to change its scale.", st.name));
        }
        Step::Prompt(Prompt::value(&draftwork_i18n::tf!("Enter new value for {}", self.name())).with_default(n(self.get(&st))))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let Input::Value(v) = input else { return Step::Done };
        if v <= 0.0 {
            ctx.print("Value must be positive and nonzero.");
            return Step::Done;
        }
        let mut st = ctx.doc.current_dim_style();
        match self.0 {
            DimVar::Scale => st.scale = v,
            DimVar::TextHeight => st.text_height = v,
            DimVar::ArrowSize => st.arrow_size = v,
        }
        let name = st.name.clone();
        ctx.doc.dim_styles.insert(st);
        let n = ctx.doc.regenerate_dimensions(|d| d.style == name);
        ctx.print(draftwork_i18n::tf!("{} dimensions updated.", n));
        Step::Done
    }
}

/// Parses an annotation scale: "1:50", "2:1" or a plain number of drawing units.
pub fn parse_annotation_scale(text: &str) -> Option<f64> {
    let t = text.trim();
    let v = match t.split_once(':') {
        Some((a, b)) => b.trim().replace(',', ".").parse::<f64>().ok()? / a.trim().replace(',', ".").parse::<f64>().ok()?,
        None => t.replace(',', ".").parse::<f64>().ok()?,
    };
    (v.is_finite() && v > 0.0).then_some(v)
}

/// Label of an annotation scale: 50 -> "1:50", 0.5 -> "2:1".
pub fn annotation_scale_label(s: f64) -> String {
    let fmt = |v: f64| {
        let t = format!("{v:.3}");
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if s >= 1.0 { format!("1:{}", fmt(s)) } else { format!("{}:1", fmt(1.0 / s)) }
}

/// CANNOSCALE: annotation scale of the drawing (annotative dimension styles follow it).
pub struct AnnoScaleCmd;

impl Command for AnnoScaleCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        Step::Prompt(
            Prompt::text("Enter the annotation scale (e.g. 1:50)").with_default(annotation_scale_label(ctx.doc.header.annotation_scale)),
        )
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let Input::Text(t) = input else { return Step::Done };
        match parse_annotation_scale(&t) {
            Some(s) => {
                let n = ctx.doc.set_annotation_scale(s);
                ctx.print(draftwork_i18n::tf!("Annotation scale {}: {} annotative dimensions updated.", annotation_scale_label(s), n));
            }
            None => ctx.print("Invalid scale."),
        }
        Step::Done
    }
}

// ------------------------------------------------------------------ UCS

/// UCS: the user coordinate system, in the plane of the drawing: a new origin, an X
/// axis through a point, turned about Z, aligned to an object, the previous one or the
/// world.
#[derive(Default)]
pub struct UcsCmd {
    stage: u8,
    origin: Option<Point2>,
}

impl UcsCmd {
    fn set(ctx: &mut Ctx, ucs: draftwork_core::Ucs) {
        let old = ctx.doc.header.ucs;
        if old != ucs {
            ctx.vars.ucs_previous.push(old);
            if ctx.vars.ucs_previous.len() > 10 {
                ctx.vars.ucs_previous.remove(0);
            }
            ctx.doc.header.ucs = ucs;
            ctx.doc.modified = true;
        }
    }

    /// Origin and X direction of an object: where it starts and along its first segment
    /// or its rotation.
    fn of_object(e: &Entity) -> Option<draftwork_core::Ucs> {
        let (origin, angle) = match &e.kind {
            EntityKind::Line(l) => (l.start, (l.end - l.start).angle()),
            EntityKind::Polyline(p) if p.vertices.len() >= 2 => (p.vertices[0].pos, (p.vertices[1].pos - p.vertices[0].pos).angle()),
            EntityKind::Arc(a) => (a.center, a.start_angle),
            EntityKind::Circle(c) => (c.center, 0.0),
            EntityKind::Text(t) => (t.insert, t.rotation),
            EntityKind::MText(m) => (m.insert, m.rotation),
            EntityKind::Insert(i) => (i.insert, i.rotation),
            EntityKind::Point(p) => (p.pos, 0.0),
            _ => return None,
        };
        Some(draftwork_core::Ucs { origin, angle: draftwork_geom::normalize_angle(angle) })
    }

    fn main() -> Step {
        Step::Prompt(
            Prompt::point("Specify origin of UCS")
                .keywords(&[("World", "W"), ("Previous", "P"), ("Object", "OB"), ("Z", "Z"), ("3point", "3")])
                .with_default("World"),
        )
    }

    fn x_axis(&mut self, ctx: &Ctx) -> Step {
        let o = self.origin.unwrap_or(ctx.doc.header.ucs.origin);
        Step::Prompt(Prompt::point("Specify point on X-axis or <accept>").with_base(o))
    }
}

impl Command for UcsCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let u = ctx.doc.header.ucs;
        ctx.print(if u.is_world() {
            "Current ucs: *WORLD*".to_string()
        } else {
            draftwork_i18n::tf!("Current ucs: origin {}, X axis at {}", ctx.doc.header.format_point(u.origin), ctx.doc.header.format_angle(u.angle))
        });
        Self::main()
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.stage, input) {
            (0, Input::Enter) => {
                Self::set(ctx, draftwork_core::Ucs::WORLD);
                Step::Done
            }
            (0, Input::Keyword(k)) => match k.as_str() {
                "W" => {
                    Self::set(ctx, draftwork_core::Ucs::WORLD);
                    Step::Done
                }
                "P" => {
                    match ctx.vars.ucs_previous.pop() {
                        Some(u) => {
                            ctx.doc.header.ucs = u;
                            ctx.doc.modified = true;
                        }
                        None => ctx.print("No previous UCS."),
                    }
                    Step::Done
                }
                "OB" => {
                    self.stage = 3;
                    Step::Prompt(Prompt::entity("Select object to align UCS"))
                }
                "Z" => {
                    self.stage = 4;
                    Step::Prompt(Prompt::new("Specify rotation angle about Z axis", crate::prompt::InputMode::Angle).with_default("90").with_base(ctx.doc.header.ucs.origin))
                }
                _ => {
                    self.stage = 5;
                    Step::Prompt(Prompt::point("Specify new origin point").with_default("0,0,0"))
                }
            },
            // A new origin, then a point on the X axis.
            (0 | 5, Input::Point(p)) => {
                self.origin = Some(p);
                self.stage = 1;
                self.x_axis(ctx)
            }
            (5, Input::Enter) => {
                self.origin = Some(ctx.doc.header.ucs.origin);
                self.stage = 1;
                self.x_axis(ctx)
            }
            (1, input) => {
                let o = self.origin.unwrap_or(ctx.doc.header.ucs.origin);
                let angle = match input {
                    Input::Point(p) if p.distance(o) > 1e-12 => (p - o).angle(),
                    _ => ctx.doc.header.ucs.angle,
                };
                Self::set(ctx, draftwork_core::Ucs { origin: o, angle: draftwork_geom::normalize_angle(angle) });
                Step::Done
            }
            (3, Input::Entity(id, _)) => {
                match ctx.doc.entity(id).and_then(Self::of_object) {
                    Some(u) => Self::set(ctx, u),
                    None => ctx.print("The UCS cannot be aligned to this object."),
                }
                Step::Done
            }
            (4, input) => {
                let a = match input {
                    Input::Value(a) => a,
                    Input::Point(p) => (p - ctx.doc.header.ucs.origin).angle(),
                    _ => std::f64::consts::FRAC_PI_2,
                };
                let u = ctx.doc.header.ucs;
                Self::set(ctx, draftwork_core::Ucs { origin: u.origin, angle: draftwork_geom::normalize_angle(u.angle + a) });
                Step::Done
            }
            (_, Input::Enter) => Step::Done,
            _ => Step::Done,
        }
    }
}
