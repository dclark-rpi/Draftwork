//! Native dimensions: dimension styles and generation of the dimension geometry.
//!
//! As in AutoCAD, the visible geometry of a dimension (extension lines, dimension
//! line, arrows, text) is stored in an anonymous `*D` block referenced by the
//! DIMENSION entity, so it renders and round-trips through DXF/DWG unchanged.

use crate::document::{Block, Document};
use crate::entity::*;
use crate::style::Named;
use crate::Color;
use smartcad_geom::{Point2, Vec2, ccw_sweep, normalize_angle, rad_to_deg};
use std::f64::consts::{FRAC_PI_2, PI};

/// Arrowhead shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowKind {
    ClosedFilled,
    Open,
    Tick,
    Dot,
}

impl ArrowKind {
    pub const ALL: [ArrowKind; 4] = [ArrowKind::ClosedFilled, ArrowKind::Open, ArrowKind::Tick, ArrowKind::Dot];

    /// Name in the current language.
    pub fn label(self) -> &'static str {
        smartcad_i18n::tr(match self {
            ArrowKind::ClosedFilled => "Closed filled",
            ArrowKind::Open => "Open arrow",
            ArrowKind::Tick => "Oblique (architectural)",
            ArrowKind::Dot => "Dot",
        })
    }
}

/// Dimension style (subset of the AutoCAD DIMSTYLE variables).
#[derive(Clone, Debug, PartialEq)]
pub struct DimStyle {
    pub name: String,
    /// DIMTXT
    pub text_height: f64,
    /// DIMASZ
    pub arrow_size: f64,
    /// DIMEXO: gap between the object and the extension line.
    pub ext_offset: f64,
    /// DIMEXE: extension beyond the dimension line.
    pub ext_extend: f64,
    /// DIMGAP: gap between the dimension line and the text.
    pub text_gap: f64,
    /// DIMDLI: spacing of baseline dimensions.
    pub baseline_spacing: f64,
    /// DIMDEC: number of decimals.
    pub decimals: usize,
    /// DIMDSEP: decimal separator.
    pub decimal_separator: char,
    /// DIMSCALE: overall scale factor.
    pub scale: f64,
    pub arrow: ArrowKind,
    /// Color of dimension and extension lines.
    pub line_color: Color,
    pub text_color: Color,
    /// Suffix appended to the measurement (e.g. " mm").
    pub suffix: String,
    /// Annotative style: the overall scale follows the drawing annotation scale.
    pub annotative: bool,
    /// DIMTXSTY: text style of the dimension text.
    pub text_style: String,
    /// DIMTAD: text above the dimension line (true) or centered in a gap of the line.
    pub text_above: bool,
    /// DIMSE1 / DIMSE2: first / second extension line suppressed.
    pub suppress_ext1: bool,
    pub suppress_ext2: bool,
    /// DIMTOL: tolerances appended to the measurement.
    pub tolerance: bool,
    /// DIMTP / DIMTM: upper and lower tolerance (equal values = symmetric ±).
    pub tol_plus: f64,
    pub tol_minus: f64,
}

impl DimStyle {
    /// ISO-25 like defaults, as in the metric AutoCAD template.
    pub fn iso25(name: &str) -> Self {
        Self {
            name: name.into(),
            text_height: 2.5,
            arrow_size: 2.5,
            ext_offset: 0.625,
            ext_extend: 1.25,
            text_gap: 0.625,
            baseline_spacing: 3.75,
            decimals: 2,
            decimal_separator: ',',
            scale: 1.0,
            arrow: ArrowKind::ClosedFilled,
            line_color: Color::ByBlock,
            text_color: Color::ByBlock,
            suffix: String::new(),
            annotative: false,
            text_style: "Standard".into(),
            text_above: true,
            suppress_ext1: false,
            suppress_ext2: false,
            tolerance: false,
            tol_plus: 0.1,
            tol_minus: 0.1,
        }
    }

    /// Number with the style precision and separator, without suffix.
    pub fn format_plain(&self, v: f64) -> String {
        let s = format!("{:.*}", self.decimals, v);
        let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
        s.replace('.', &self.decimal_separator.to_string())
    }

    /// Formats a measurement with the style precision (trailing zeros suppressed).
    pub fn format(&self, v: f64) -> String {
        let s = format!("{:.*}", self.decimals, v);
        let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
        let s = if s == "-0" { "0".to_string() } else { s };
        format!("{}{}", s.replace('.', &self.decimal_separator.to_string()), self.suffix)
    }
}

impl Named for DimStyle {
    fn name(&self) -> &str {
        &self.name
    }
}

/// Geometric definition of a dimension.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DimGeom {
    /// Linear (rotated) dimension between `p1` and `p2`; `angle` is the dimension line direction.
    Linear { p1: Point2, p2: Point2, line_point: Point2, angle: f64, aligned: bool },
    Radius { center: Point2, radius: f64, text_point: Point2 },
    Diameter { center: Point2, radius: f64, text_point: Point2 },
    /// Angle measured counter-clockwise from `a1` to `a2` around `vertex`.
    Angular { vertex: Point2, a1: f64, a2: f64, arc_point: Point2 },
}

/// Result of the generation.
pub struct DimBuild {
    pub entities: Vec<Entity>,
    pub measurement: f64,
    pub text: String,
    pub text_point: Point2,
}

/// Angle of a text kept readable (never upside down).
fn readable(a: f64) -> f64 {
    let a = normalize_angle(a);
    if a > FRAC_PI_2 + 1e-9 && a <= 3.0 * FRAC_PI_2 + 1e-9 { normalize_angle(a + PI) } else { a }
}

struct Builder<'a> {
    st: &'a DimStyle,
    out: Vec<Entity>,
}

impl Builder<'_> {
    fn s(&self) -> f64 {
        self.st.scale.max(1e-9)
    }

    fn line(&mut self, a: Point2, b: Point2) {
        self.out.push(Entity::new(Line::new(a, b)).with_color(self.st.line_color));
    }

    /// Arrowhead with the tip at `tip`, pointing along `dir`.
    fn arrow(&mut self, tip: Point2, dir: Vec2) {
        let size = self.st.arrow_size * self.s();
        let d = dir.normalize();
        let n = d.perp();
        match self.st.arrow {
            ArrowKind::ClosedFilled => {
                let base = tip - d * size;
                let a = base + n * (size / 6.0);
                let b = base - n * (size / 6.0);
                self.out.push(Entity::new(Solid { points: [tip, a, b, b] }).with_color(self.st.line_color));
            }
            ArrowKind::Open => {
                let base = tip - d * size;
                self.line(tip, base + n * (size / 6.0));
                self.line(tip, base - n * (size / 6.0));
            }
            ArrowKind::Tick => {
                let t = (d + n).normalize() * (size / 2.0);
                self.line(tip - t, tip + t);
            }
            ArrowKind::Dot => {
                self.out.push(
                    Entity::new(Circle { center: tip, radius: size / 4.0 }).with_color(self.st.line_color),
                );
                self.out.push(
                    Entity::new(Hatch {
                        pattern: "SOLID".into(),
                        solid: true,
                        angle: 0.0,
                        scale: 1.0,
                        loops: vec![HatchLoop {
                            vertices: vec![
                                PolyVertex::with_bulge(tip + Vec2::X * (size / 4.0), 1.0),
                                PolyVertex::with_bulge(tip - Vec2::X * (size / 4.0), 1.0),
                            ],
                        }],
                        pattern_lines: vec![],
                    })
                    .with_color(self.st.line_color),
                );
            }
        }
    }

    /// Estimated width of a dimension text (the exact width depends on the font).
    fn text_width(&self, value: &str) -> f64 {
        value.chars().count() as f64 * self.st.text_height * self.s() * 0.72
    }

    /// Text centered on `at`, rotated by `angle`: above the point by the text gap, or
    /// centered on it when the style puts the text inside the dimension line.
    /// Tolerances are added after the measurement.
    fn text(&mut self, at: Point2, angle: f64, value: &str, centered_ok: bool) {
        let h = self.st.text_height * self.s();
        let a = readable(angle);
        let dir = Vec2::from_angle(a);
        let up = dir.perp();
        let centered = centered_ok && !self.st.text_above;
        let (base, v_align) = if centered { (at, VAlign::Middle) } else { (at + up * (self.st.text_gap * self.s()), VAlign::Bottom) };
        let mut t = Text::new(base, h, value);
        t.rotation = a;
        t.h_align = HAlign::Center;
        t.v_align = v_align;
        t.align_point = Some(base);
        t.style = self.st.text_style.clone();
        self.out.push(Entity::new(t).with_color(self.st.text_color));
        if self.st.tolerance && !(self.st.tol_plus == 0.0 && self.st.tol_minus == 0.0) {
            // Tolerances: "±t" when symmetric, otherwise stacked "+tp" / "-tm".
            let half = self.text_width(value) / 2.0 + h * 0.15;
            let mid_y = if centered { 0.0 } else { h / 2.0 };
            let origin = base + dir * half + up * mid_y;
            let push = |out: &mut Vec<Entity>, at: Point2, th: f64, s: String, color: Color| {
                let mut t = Text::new(at, th, &s);
                t.rotation = a;
                t.h_align = HAlign::Left;
                t.v_align = VAlign::Middle;
                t.align_point = Some(at);
                t.style = self.st.text_style.clone();
                out.push(Entity::new(t).with_color(color));
            };
            if (self.st.tol_plus - self.st.tol_minus).abs() < 1e-12 {
                push(&mut self.out, origin, h, format!("±{}", self.st.format_plain(self.st.tol_plus)), self.st.text_color);
            } else {
                let th = h * 0.7;
                push(&mut self.out, origin + up * (th * 0.65), th, format!("+{}", self.st.format_plain(self.st.tol_plus)), self.st.text_color);
                push(&mut self.out, origin - up * (th * 0.65), th, format!("-{}", self.st.format_plain(self.st.tol_minus)), self.st.text_color);
            }
        }
    }
}

/// Builds the geometry of a dimension.
pub fn build(st: &DimStyle, geom: &DimGeom, text_override: Option<&str>) -> DimBuild {
    let mut b = Builder { st, out: vec![] };
    let s = b.s();
    let (measurement, text, text_point) = match *geom {
        DimGeom::Linear { p1, p2, line_point, angle, .. } => {
            let d = Vec2::from_angle(angle);
            let n = d.perp();
            let q1 = p1 + n * (line_point - p1).dot(n);
            let q2 = p2 + n * (line_point - p2).dot(n);
            for (p, q, suppressed) in [(p1, q1, st.suppress_ext1), (p2, q2, st.suppress_ext2)] {
                if suppressed {
                    continue;
                }
                let v = q - p;
                let len = v.length();
                if len > 1e-12 {
                    let u = v / len;
                    b.line(p + u * (st.ext_offset * s).min(len), q + u * (st.ext_extend * s));
                }
            }
            let dir = q2 - q1;
            let m = dir.length();
            let mid = q1.midpoint(q2);
            let value = (p2 - p1).dot(d).abs();
            let txt = text_override.map(str::to_string).unwrap_or_else(|| st.format(value));
            // Centered text: the dimension line is interrupted around it (when it fits).
            let gap = b.text_width(&txt) / 2.0 + st.text_gap * s;
            if !st.text_above && m > 2.0 * gap + 1e-9 {
                let u = dir / m;
                b.line(q1, mid - u * gap);
                b.line(mid + u * gap, q2);
            } else {
                b.line(q1, q2);
            }
            if m > 1e-12 {
                b.arrow(q1, -dir);
                b.arrow(q2, dir);
            }
            b.text(mid, angle, &txt, m > 2.0 * gap);
            (value, txt, mid)
        }
        DimGeom::Radius { center, radius, text_point } | DimGeom::Diameter { center, radius, text_point } => {
            let diameter = matches!(geom, DimGeom::Diameter { .. });
            let dir = (text_point - center).normalize();
            let dir = if dir.length() == 0.0 { Vec2::X } else { dir };
            let on_circle = center + dir * radius;
            let value = if diameter { radius * 2.0 } else { radius };
            let prefix = if diameter { "Ø" } else { "R" };
            let txt = text_override.map(str::to_string).unwrap_or_else(|| format!("{prefix}{}", st.format(value)));
            let outside = text_point.distance(center) > radius;
            let far = if diameter { center - dir * radius } else { center };
            if outside {
                // Leader from the circle to the text, arrow pointing at the circle.
                b.line(far, text_point);
                b.arrow(on_circle, dir);
                if diameter {
                    b.arrow(far, -dir);
                }
            } else {
                b.line(far, on_circle);
                b.arrow(on_circle, dir);
                if diameter {
                    b.arrow(far, -dir);
                }
            }
            b.text(text_point, dir.angle(), &txt, false);
            (value, txt, text_point)
        }
        DimGeom::Angular { vertex, a1, a2, arc_point } => {
            let r = vertex.distance(arc_point).max(1e-9);
            let sweep = ccw_sweep(a1, a2);
            b.out.push(
                Entity::new(Arc { center: vertex, radius: r, start_angle: normalize_angle(a1), end_angle: normalize_angle(a2) })
                    .with_color(st.line_color),
            );
            let p_start = vertex.polar(a1, r);
            let p_end = vertex.polar(a2, r);
            b.arrow(p_start, -Vec2::from_angle(a1 + FRAC_PI_2));
            b.arrow(p_end, Vec2::from_angle(a2 + FRAC_PI_2));
            let deg = rad_to_deg(sweep);
            let txt = text_override.map(str::to_string).unwrap_or_else(|| format!("{}°", st.format(deg).trim_end_matches(&st.suffix)));
            let mid_a = a1 + sweep / 2.0;
            let tp = vertex.polar(mid_a, r);
            b.text(tp, mid_a - FRAC_PI_2, &txt, false);
            (sweep, txt, tp)
        }
    };
    DimBuild { entities: b.out, measurement, text, text_point }
}

/// Vertex of an angular dimension (origin for the other kinds).
fn vertex_of(g: &DimGeom) -> Point2 {
    match *g {
        DimGeom::Angular { vertex, .. } => vertex,
        _ => Point2::ZERO,
    }
}

/// Rebuilds the geometric definition of a stored dimension.
pub fn geom_of(d: &Dimension) -> Option<DimGeom> {
    Some(match d.dim_type {
        DimensionType::Linear | DimensionType::Aligned => {
            let aligned = d.dim_type == DimensionType::Aligned;
            let angle = if aligned { d.def_point2.angle_to(d.def_point3) } else { d.rotation };
            DimGeom::Linear { p1: d.def_point2, p2: d.def_point3, line_point: d.definition_point, angle, aligned }
        }
        DimensionType::Radius => {
            DimGeom::Radius { center: d.definition_point, radius: d.definition_point.distance(d.def_point2), text_point: d.text_mid_point }
        }
        DimensionType::Diameter => {
            let c = d.definition_point.midpoint(d.def_point2);
            DimGeom::Diameter { center: c, radius: c.distance(d.def_point2), text_point: d.text_mid_point }
        }
        DimensionType::Angular3Point => {
            let v = d.def_point4;
            DimGeom::Angular { vertex: v, a1: (d.def_point2 - v).angle(), a2: (d.def_point3 - v).angle(), arc_point: d.definition_point }
        }
        _ => return None,
    })
}

impl Document {
    /// Style used to draw a dimension: its style, the annotation scale for annotative
    /// styles and the per-dimension overrides.
    pub fn effective_dim_style(&self, d: &Dimension) -> DimStyle {
        let mut st = self.dim_styles.get(&d.style).cloned().unwrap_or_else(|| self.current_dim_style());
        if st.annotative {
            st.scale = self.header.annotation_scale.max(1e-9);
        }
        let o = d.overrides;
        if let Some(v) = o.text_height {
            st.text_height = v;
        }
        if let Some(v) = o.arrow_size {
            st.arrow_size = v;
        }
        if let Some(v) = o.scale {
            st.scale = v;
        }
        st
    }

    /// Regenerates every dimension accepted by `filter`; returns how many changed.
    pub fn regenerate_dimensions(&mut self, filter: impl Fn(&Dimension) -> bool) -> usize {
        let ids: Vec<EntityId> = self
            .entities()
            .filter(|e| matches!(&e.kind, EntityKind::Dimension(d) if filter(d)))
            .map(|e| e.id)
            .collect();
        ids.into_iter().filter(|id| self.regenerate_dimension(*id)).count()
    }

    /// Sets the annotation scale and redraws the dimensions of annotative styles.
    pub fn set_annotation_scale(&mut self, scale: f64) -> usize {
        self.header.annotation_scale = scale.max(1e-9);
        let annotative: Vec<String> = self.dim_styles.iter().filter(|s| s.annotative).map(|s| s.name.clone()).collect();
        self.regenerate_dimensions(|d| annotative.contains(&d.style))
    }

    /// Regenerates the block geometry of a dimension from its definition points
    /// (after grip editing or a dimension style change). Returns false if unsupported.
    pub fn regenerate_dimension(&mut self, id: EntityId) -> bool {
        let Some(EntityKind::Dimension(d)) = self.entity(id).map(|e| e.kind.clone()) else { return false };
        let Some(g) = geom_of(&d) else { return false };
        let st = self.effective_dim_style(&d);
        let mut built = build(&st, &g, None);
        if !d.text.is_empty() && d.text != "<>" {
            let txt = d.text.replace("<>", &built.text);
            built = build(&st, &g, Some(&txt));
        }
        let name = if d.block.starts_with("*D") { d.block.clone() } else { self.next_dim_block_name() };
        let mut block = Block::new(&name, Point2::ZERO);
        block.entities = built.entities;
        self.insert_block(block);
        self.modify(id, |e| {
            if let EntityKind::Dimension(x) = &mut e.kind {
                x.block = name.clone();
                x.measurement = built.measurement;
                x.text_mid_point = built.text_point;
                x.block_transform = smartcad_geom::Affine2::IDENTITY;
            }
        })
    }
}

impl Document {
    /// Unique name for a new anonymous dimension block.
    pub fn next_dim_block_name(&self) -> String {
        let mut n = self.blocks().count() + 1;
        loop {
            let name = format!("*D{n}");
            if self.block(&name).is_none() {
                return name;
            }
            n += 1;
        }
    }

    /// Current dimension style (falls back to ISO-25).
    pub fn current_dim_style(&self) -> DimStyle {
        self.dim_styles
            .get(&self.header.current_dim_style)
            .or_else(|| self.dim_styles.iter().next())
            .cloned()
            .unwrap_or_else(|| DimStyle::iso25("ISO-25"))
    }

    /// Creates a dimension entity (and its geometry block) with the current style.
    pub fn create_dimension(&mut self, geom: DimGeom) -> EntityId {
        let mut st = self.current_dim_style();
        if st.annotative {
            st.scale = self.header.annotation_scale.max(1e-9);
        }
        let built = build(&st, &geom, None);
        let name = self.next_dim_block_name();
        let mut block = Block::new(&name, Point2::ZERO);
        block.entities = built.entities;
        self.insert_block(block);
        let (dim_type, def, p2, p3, rotation) = match geom {
            DimGeom::Linear { p1, p2, line_point, angle, aligned } => {
                let n = Vec2::from_angle(angle).perp();
                let q2 = p2 + n * (line_point - p2).dot(n);
                (if aligned { DimensionType::Aligned } else { DimensionType::Linear }, q2, p1, p2, angle)
            }
            DimGeom::Radius { center, radius, text_point } => {
                let on = center + (text_point - center).normalize() * radius;
                (DimensionType::Radius, center, on, on, 0.0)
            }
            DimGeom::Diameter { center, radius, text_point } => {
                let dir = (text_point - center).normalize();
                (DimensionType::Diameter, center - dir * radius, center + dir * radius, center + dir * radius, 0.0)
            }
            DimGeom::Angular { vertex, a1, a2, arc_point } => {
                let r = vertex.distance(arc_point);
                (DimensionType::Angular3Point, arc_point, vertex.polar(a1, r), vertex.polar(a2, r), 0.0)
            }
        };
        let dim = Dimension {
            dim_type,
            block: name,
            style: st.name.clone(),
            definition_point: def,
            text_mid_point: built.text_point,
            def_point2: p2,
            def_point3: p3,
            def_point4: vertex_of(&geom),
            text: String::new(),
            measurement: built.measurement,
            rotation,
            block_transform: smartcad_geom::Affine2::IDENTITY,
            overrides: Default::default(),
        };
        let mut e = self.new_entity(dim);
        e.color = self.header.current_color;
        self.add(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_uses_comma_and_trims() {
        let st = DimStyle::iso25("ISO-25");
        assert_eq!(st.format(25.0), "25");
        assert_eq!(st.format(12.345), "12,35");
    }

    #[test]
    fn horizontal_linear_dimension() {
        let mut d = Document::new();
        let id = d.create_dimension(DimGeom::Linear {
            p1: Point2::new(0.0, 0.0),
            p2: Point2::new(100.0, 20.0),
            line_point: Point2::new(50.0, -15.0),
            angle: 0.0,
            aligned: false,
        });
        match &d.entity(id).unwrap().kind {
            EntityKind::Dimension(dim) => {
                assert!((dim.measurement - 100.0).abs() < 1e-9);
                let b = d.block(&dim.block).unwrap();
                // 2 extension lines + dimension line + 2 arrows + text.
                assert_eq!(b.entities.len(), 6);
            }
            _ => panic!(),
        }
        assert!(d.bbox_of(id).min.y < -14.0);
    }

    /// Height of the dimension text in the generated block.
    fn text_height_of(doc: &Document, id: EntityId) -> f64 {
        let Some(EntityKind::Dimension(d)) = doc.entity(id).map(|e| &e.kind) else { panic!() };
        doc.block(&d.block)
            .unwrap()
            .entities
            .iter()
            .find_map(|e| match &e.kind {
                EntityKind::Text(t) => Some(t.height),
                EntityKind::MText(t) => Some(t.height),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn text_placement_suppression_and_tolerances() {
        let g = DimGeom::Linear { p1: Point2::ZERO, p2: Point2::new(100.0, 0.0), line_point: Point2::new(0.0, 20.0), angle: 0.0, aligned: false };
        let lines = |b: &DimBuild| b.entities.iter().filter(|e| matches!(e.kind, EntityKind::Line(_))).count();
        let texts = |b: &DimBuild| -> Vec<String> {
            b.entities.iter().filter_map(|e| match &e.kind {
                EntityKind::Text(t) => Some(t.value.clone()),
                _ => None,
            }).collect()
        };
        let mut st = DimStyle::iso25("T");
        // Above: 2 extension lines + 1 dimension line.
        assert_eq!(lines(&build(&st, &g, None)), 3);
        // Centered: the dimension line is split in two around the text.
        st.text_above = false;
        assert_eq!(lines(&build(&st, &g, None)), 4);
        // Both extension lines suppressed.
        st.suppress_ext1 = true;
        st.suppress_ext2 = true;
        assert_eq!(lines(&build(&st, &g, None)), 2);
        // Symmetric and stacked tolerances.
        st.tolerance = true;
        st.tol_plus = 0.1;
        st.tol_minus = 0.1;
        assert_eq!(texts(&build(&st, &g, None)), vec!["100".to_string(), "±0,1".to_string()]);
        st.tol_minus = 0.05;
        assert_eq!(texts(&build(&st, &g, None)), vec!["100".to_string(), "+0,1".to_string(), "-0,05".to_string()]);
        // The text style is used by the dimension text.
        st.text_style = "ISO".into();
        assert!(build(&st, &g, None).entities.iter().any(|e| matches!(&e.kind, EntityKind::Text(t) if t.style == "ISO")));
    }

    #[test]
    fn annotation_scale_and_overrides() {
        let mut doc = Document::new();
        let mut st = DimStyle::iso25("Anno");
        st.annotative = true;
        doc.dim_styles.insert(st);
        doc.header.current_dim_style = "Anno".into();
        let g = DimGeom::Linear { p1: Point2::ZERO, p2: Point2::new(100.0, 0.0), line_point: Point2::new(0.0, 20.0), angle: 0.0, aligned: false };
        let id = doc.create_dimension(g);
        assert!((text_height_of(&doc, id) - 2.5).abs() < 1e-9);
        // 1:20: text 2.5 mm on paper = 50 drawing units.
        assert_eq!(doc.set_annotation_scale(20.0), 1);
        assert!((text_height_of(&doc, id) - 50.0).abs() < 1e-9);
        // Override of the text height only for this dimension.
        doc.modify(id, |e| {
            if let EntityKind::Dimension(d) = &mut e.kind {
                d.overrides.text_height = Some(3.5);
            }
        });
        doc.regenerate_dimension(id);
        assert!((text_height_of(&doc, id) - 70.0).abs() < 1e-9);
    }

    #[test]
    fn angular_dimension_measures_degrees() {
        let st = DimStyle::iso25("ISO-25");
        let b = build(&st, &DimGeom::Angular { vertex: Point2::ZERO, a1: 0.0, a2: FRAC_PI_2, arc_point: Point2::new(10.0, 10.0) }, None);
        assert_eq!(b.text, "90°");
    }
}
