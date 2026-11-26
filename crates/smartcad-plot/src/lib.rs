//! # smartcad-plot
//!
//! Vector plotting of a SmartCAD document to PDF, without external dependencies.
//! The GUI-independent display list of `smartcad-core` is converted into PDF
//! path operators: strokes (with native PDF dash patterns for linetypes),
//! even-odd fills (holes supported) and Helvetica texts with real metrics.

use smartcad_core::render::{DrawItem, Prim, TextVPos};
use smartcad_core::{Document, Rgb};
use smartcad_geom::{BBox, Point2, Vec2};
use std::fmt::Write as _;

/// Points per millimeter.
const PT_PER_MM: f64 = 72.0 / 25.4;

/// Paper format.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub name: &'static str,
    /// Width and height in millimeters (portrait).
    pub w: f64,
    pub h: f64,
}

pub const PAPERS: [Paper; 16] = [
    Paper { name: "ISO A4", w: 210.0, h: 297.0 },
    Paper { name: "ISO A3", w: 297.0, h: 420.0 },
    Paper { name: "ISO A2", w: 420.0, h: 594.0 },
    Paper { name: "ISO A1", w: 594.0, h: 841.0 },
    Paper { name: "ISO A0", w: 841.0, h: 1189.0 },
    Paper { name: "ISO B4", w: 250.0, h: 353.0 },
    Paper { name: "ISO B3", w: 353.0, h: 500.0 },
    Paper { name: "ANSI A (Letter)", w: 215.9, h: 279.4 },
    Paper { name: "ANSI B (Tabloid)", w: 279.4, h: 431.8 },
    Paper { name: "ANSI C", w: 431.8, h: 558.8 },
    Paper { name: "ANSI D", w: 558.8, h: 863.6 },
    Paper { name: "ANSI E", w: 863.6, h: 1117.6 },
    Paper { name: "Legal", w: 215.9, h: 355.6 },
    Paper { name: "ARCH C", w: 457.2, h: 609.6 },
    Paper { name: "ARCH D", w: 609.6, h: 914.4 },
    Paper { name: "ARCH E", w: 914.4, h: 1219.2 },
];

/// Standard plot scales (paper mm, drawing units, label) as listed by AutoCAD.
pub const STANDARD_SCALES: [(f64, f64, &str); 20] = [
    (1.0, 1.0, "1:1"),
    (1.0, 2.0, "1:2"),
    (1.0, 4.0, "1:4"),
    (1.0, 5.0, "1:5"),
    (1.0, 8.0, "1:8"),
    (1.0, 10.0, "1:10"),
    (1.0, 16.0, "1:16"),
    (1.0, 20.0, "1:20"),
    (1.0, 25.0, "1:25"),
    (1.0, 30.0, "1:30"),
    (1.0, 40.0, "1:40"),
    (1.0, 50.0, "1:50"),
    (1.0, 100.0, "1:100"),
    (1.0, 200.0, "1:200"),
    (1.0, 500.0, "1:500"),
    (1.0, 1000.0, "1:1000"),
    (2.0, 1.0, "2:1"),
    (4.0, 1.0, "4:1"),
    (8.0, 1.0, "8:1"),
    (10.0, 1.0, "10:1"),
];

/// Pen assignments, like the AutoCAD plot style tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotStyle {
    /// Object colors (white plots black).
    None,
    /// `monochrome.ctb`: everything black.
    Monochrome,
    /// `Grayscale.ctb`: colors converted to gray levels.
    Grayscale,
}

impl PlotStyle {
    pub const ALL: [PlotStyle; 3] = [PlotStyle::None, PlotStyle::Monochrome, PlotStyle::Grayscale];

    pub fn file_name(self) -> &'static str {
        match self {
            PlotStyle::None => "None",
            PlotStyle::Monochrome => "monochrome.ctb",
            PlotStyle::Grayscale => "Grayscale.ctb",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            PlotStyle::None => "none",
            PlotStyle::Monochrome => "monochrome",
            PlotStyle::Grayscale => "grayscale",
        }
    }

    pub fn from_code(s: &str) -> PlotStyle {
        PlotStyle::ALL.into_iter().find(|p| p.code() == s).unwrap_or(PlotStyle::None)
    }
}

/// Plot scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlotScale {
    /// Fit the area to the printable region.
    Fit,
    /// `paper_mm` millimeters on paper = `units` drawing units (e.g. 1 = 10 for 1:10).
    Ratio { paper_mm: f64, units: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlotSettings {
    /// Drawing area to plot (world coordinates).
    pub area: BBox,
    pub paper: Paper,
    pub landscape: bool,
    pub scale: PlotScale,
    /// Unprintable border of the device (mm).
    pub margin_mm: f64,
    /// Pen assignments.
    pub style: PlotStyle,
    pub lineweights: bool,
    /// Scale the lineweights with the plot scale (1 unit = 1 mm at 1:1).
    pub scale_lineweights: bool,
    /// Line width used when lineweights are disabled (mm).
    pub default_width_mm: f64,
    /// Center the plot on the printable area; otherwise `offset_mm` is used.
    pub center: bool,
    /// Offset of the area's lower-left corner from the printable area origin (mm).
    pub offset_mm: (f64, f64),
    /// Rotate the plot by 180 degrees.
    pub upside_down: bool,
    /// Text plotted along the lower margin (plot stamp).
    pub stamp: Option<String>,
}

impl PlotSettings {
    pub fn new(area: BBox) -> Self {
        Self {
            area,
            paper: PAPERS[1],
            landscape: true,
            scale: PlotScale::Fit,
            margin_mm: 5.0,
            style: PlotStyle::None,
            lineweights: true,
            scale_lineweights: false,
            default_width_mm: 0.18,
            center: true,
            offset_mm: (0.0, 0.0),
            upside_down: false,
            stamp: None,
        }
    }

    /// Size of the printable area in millimeters.
    pub fn printable_size(&self) -> (f64, f64) {
        let (pw, ph) = self.paper_size();
        ((pw - 2.0 * self.margin_mm).max(1.0), (ph - 2.0 * self.margin_mm).max(1.0))
    }

    /// Offset that centers the area on the printable region (mm).
    pub fn centered_offset(&self) -> (f64, f64) {
        let (aw, ah) = self.printable_size();
        let k = self.mm_per_unit();
        ((aw - self.area.width() * k) / 2.0, (ah - self.area.height() * k) / 2.0)
    }

    /// Paper size in millimeters honoring the orientation.
    pub fn paper_size(&self) -> (f64, f64) {
        let (w, h) = (self.paper.w, self.paper.h);
        if self.landscape { (w.max(h), w.min(h)) } else { (w.min(h), w.max(h)) }
    }

    /// Drawing units → paper millimeters factor.
    pub fn mm_per_unit(&self) -> f64 {
        let (aw, ah) = self.printable_size();
        match self.scale {
            PlotScale::Fit => {
                let w = self.area.width().max(1e-9);
                let h = self.area.height().max(1e-9);
                (aw / w).min(ah / h)
            }
            PlotScale::Ratio { paper_mm, units } => paper_mm / units.max(1e-12),
        }
    }

    /// Maps a world point to paper millimeters (origin bottom-left of the sheet).
    pub fn to_paper(&self, p: Point2) -> Point2 {
        let (pw, ph) = self.paper_size();
        let k = self.mm_per_unit();
        let (ox, oy) = if self.center { self.centered_offset() } else { self.offset_mm };
        let q = Point2::new(
            self.margin_mm + ox + (p.x - self.area.min.x) * k,
            self.margin_mm + oy + (p.y - self.area.min.y) * k,
        );
        if self.upside_down { Point2::new(pw - q.x, ph - q.y) } else { q }
    }

    /// Rotation added to texts (radians).
    fn text_rotation(&self) -> f64 {
        if self.upside_down { std::f64::consts::PI } else { 0.0 }
    }

    /// Human readable scale, e.g. "1:12,5".
    pub fn scale_label(&self) -> String {
        let k = self.mm_per_unit();
        if k >= 1.0 {
            format!("{}:1", fmt_num(k))
        } else {
            format!("1:{}", fmt_num(1.0 / k))
        }
    }
}

fn fmt_num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').replace('.', &smartcad_i18n::decimal_separator().to_string())
}

/// Helvetica advance widths (1/1000 em) for ASCII 32..=126.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833,
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556,
    556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334,
    260, 334, 584,
];

fn text_width(s: &str, size: f64) -> f64 {
    s.chars()
        .map(|c| {
            let i = c as u32;
            if (32..=126).contains(&i) { HELVETICA[(i - 32) as usize] as f64 } else { 556.0 }
        })
        .sum::<f64>()
        / 1000.0
        * size
}

/// Encodes a string as a PDF literal in WinAnsi encoding.
fn pdf_string(s: &str) -> String {
    let mut out = String::from("(");
    for c in s.chars() {
        let b: u32 = match c {
            '€' => 0x80,
            '…' => 0x85,
            '–' => 0x96,
            '—' => 0x97,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            c if (c as u32) < 256 => c as u32,
            _ => '?' as u32,
        };
        match b {
            0x28 | 0x29 | 0x5C => {
                out.push('\\');
                out.push(b as u8 as char);
            }
            32..=126 => out.push(b as u8 as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out.push(')');
    out
}

struct Content<'a> {
    s: String,
    st: &'a PlotSettings,
    /// Transform applied before the plot mapping (model → paper for viewports).
    pre: smartcad_geom::Affine2,
    k: f64,
    last_color: Option<Rgb>,
    last_width: f64,
}

impl Content<'_> {
    fn pt(&self, p: Point2) -> (f64, f64) {
        let q = self.st.to_paper(self.pre.apply(p));
        (q.x * PT_PER_MM, q.y * PT_PER_MM)
    }

    fn color(&mut self, c: Rgb) -> Rgb {
        if c == smartcad_core::render::MASK_RGB {
            // WIPEOUT masks plot as white paper.
            self.s.push_str("1 1 1 RG 1 1 1 rg\n");
            self.last_color = None;
            return c;
        }
        // White (color 7) plots black on paper, as in AutoCAD.
        let c = match self.st.style {
            PlotStyle::Monochrome => Rgb::BLACK,
            _ if c == Rgb::WHITE => Rgb::BLACK,
            PlotStyle::Grayscale => {
                // Luminance, darkened so that light colors stay visible on paper.
                let l = (0.299 * c.0 as f64 + 0.587 * c.1 as f64 + 0.114 * c.2 as f64) * 0.8;
                let g = l.round().clamp(0.0, 255.0) as u8;
                Rgb(g, g, g)
            }
            PlotStyle::None => c,
        };
        if self.last_color != Some(c) {
            let f = |v: u8| v as f64 / 255.0;
            let _ = writeln!(self.s, "{:.3} {:.3} {:.3} RG {:.3} {:.3} {:.3} rg", f(c.0), f(c.1), f(c.2), f(c.0), f(c.1), f(c.2));
            self.last_color = Some(c);
        }
        c
    }

    fn width(&mut self, mm: f64) {
        let w = (mm * PT_PER_MM).max(0.1);
        if (w - self.last_width).abs() > 1e-6 {
            let _ = writeln!(self.s, "{w:.3} w");
            self.last_width = w;
        }
    }

    fn path(&mut self, pts: &[Point2], closed: bool) {
        for (i, p) in pts.iter().enumerate() {
            let (x, y) = self.pt(*p);
            let _ = writeln!(self.s, "{x:.3} {y:.3} {}", if i == 0 { "m" } else { "l" });
        }
        if closed {
            self.s.push_str("h\n");
        }
    }

    fn item(&mut self, it: &DrawItem) {
        self.color(it.color);
        let lw = if self.st.lineweights { it.lineweight_mm } else { self.st.default_width_mm };
        let lw = if self.st.scale_lineweights { lw * self.st.mm_per_unit() } else { lw };
        match &it.prim {
            Prim::Path { pts, closed, width } => {
                if pts.len() < 2 {
                    return;
                }
                self.width((*width * self.k).max(lw));
                let dashed = it.pattern.as_ref().filter(|p| p.iter().map(|v| v.abs()).sum::<f64>() * self.k > 0.5);
                if let Some(pat) = dashed {
                    let arr: Vec<String> = pat
                        .iter()
                        .map(|v| format!("{:.3}", (v.abs() * self.k * PT_PER_MM).max(0.01)))
                        .collect();
                    let _ = writeln!(self.s, "[{}] 0 d", arr.join(" "));
                }
                self.path(pts, *closed);
                self.s.push_str("S\n");
                if dashed.is_some() {
                    self.s.push_str("[] 0 d\n");
                }
            }
            Prim::Fill { loops } => {
                for l in loops.iter().filter(|l| l.len() >= 3) {
                    self.path(l, true);
                }
                self.s.push_str("f*\n");
            }
            Prim::Dot { pos } => {
                let (x, y) = self.pt(*pos);
                let r = 0.15 * PT_PER_MM;
                let _ = writeln!(self.s, "{:.3} {:.3} {:.3} {:.3} re f", x - r, y - r, 2.0 * r, 2.0 * r);
            }
            Prim::Infinite { base, dir, ray } => {
                let reach = self.st.area.width().max(self.st.area.height()) * 4.0 + base.distance(self.st.area.center());
                let a = if *ray { *base } else { *base - *dir * reach };
                self.width(lw);
                self.path(&[a, *base + *dir * reach], false);
                self.s.push_str("S\n");
            }
            Prim::Text { anchor, angle, height, width_factor, h_frac, v_pos, fit_width, text } => {
                let h_mm = height * self.k;
                if h_mm < 0.3 || text.is_empty() {
                    return;
                }
                // AutoCAD height = cap height; Helvetica cap height is 0.718 em.
                let mut size = h_mm * PT_PER_MM / 0.718;
                let mut wf = width_factor.max(0.01);
                let natural = text_width(text, size) * wf;
                if let Some(fw) = fit_width {
                    let target = fw * self.k * PT_PER_MM;
                    if natural > 0.0 {
                        size *= target / natural;
                        wf = 1.0;
                    }
                }
                let w_world = text_width(text, size) * wf / PT_PER_MM / self.k;
                let dir = Vec2::from_angle(*angle);
                let up = dir.perp();
                let base = match v_pos {
                    TextVPos::Baseline => *anchor,
                    TextVPos::Bottom => *anchor + up * (height * 0.3),
                    TextVPos::Middle => *anchor - up * (height / 2.0),
                    TextVPos::Top => *anchor - up * *height,
                };
                let origin = base - dir * (h_frac * w_world);
                let (x, y) = self.pt(origin);
                let (c, s) = ((angle + self.st.text_rotation()).cos(), (angle + self.st.text_rotation()).sin());
                let _ = writeln!(
                    self.s,
                    "BT /F1 {size:.3} Tf {:.4} {:.4} {:.4} {:.4} {x:.3} {y:.3} Tm {} Tj ET",
                    c * wf,
                    s * wf,
                    -s,
                    c,
                    pdf_string(text)
                );
            }
        }
    }
}

/// Renders the document to a single-page PDF.
pub fn plot_pdf(doc: &Document, st: &PlotSettings) -> Vec<u8> {
    let k = st.mm_per_unit();
    let (pw, ph) = st.paper_size();
    // Chord tolerance of 0.05 mm on paper.
    let tol = 0.05 / k.max(1e-12);
    let mut c = Content { s: String::new(), st, pre: smartcad_geom::Affine2::IDENTITY, k, last_color: None, last_width: -1.0 };
    c.s.push_str("1 J 1 j\n");
    // Clip to the printable region.
    let m = st.margin_mm * PT_PER_MM;
    let _ = writeln!(c.s, "{m:.3} {m:.3} {:.3} {:.3} re W n", pw * PT_PER_MM - 2.0 * m, ph * PT_PER_MM - 2.0 * m);
    let mut items = Vec::new();
    for e in doc.entities() {
        if !doc.is_visible(e) || !doc.layer_or_default(&e.layer).plot {
            continue;
        }
        let bb = doc.bbox_of(e.id);
        if !bb.is_empty() && !bb.intersects(&st.area.inflate(st.area.width().max(st.area.height()) * 0.5)) {
            continue;
        }
        items.clear();
        doc.draw_items(e, tol, &mut items);
        for it in &items {
            c.item(it);
        }
    }
    plot_stamp(&mut c);
    write_pdf(pw * PT_PER_MM, ph * PT_PER_MM, &c.s, &doc.title())
}

/// Writes the plot stamp along the lower margin, unaffected by the plot transform.
fn plot_stamp(c: &mut Content) {
    let Some(text) = c.st.stamp.as_deref().filter(|t| !t.is_empty()) else { return };
    let (pw, ph) = c.st.paper_size();
    let size = 2.2 / 0.718 * PT_PER_MM;
    let m = (c.st.margin_mm + 1.5) * PT_PER_MM;
    let _ = writeln!(c.s, "0 0 0 rg BT /F1 {size:.3} Tf 1 0 0 1 {m:.3} {m:.3} Tm {} Tj ET", pdf_string(text));
    let _ = (pw, ph);
    c.last_color = None;
}

/// Renders a paper space layout to PDF at 1:1: paper entities plus the model seen
/// through each viewport (clipped to the viewport frame). Style options (pen
/// assignments, lineweights, orientation, stamp) are taken from `opts`.
pub fn plot_layout_pdf(doc: &Document, layout: &smartcad_core::entity::Layout, opts: &PlotSettings) -> Vec<u8> {
    use smartcad_core::EntityKind;
    let area = BBox::new(Point2::ZERO, Point2::new(layout.paper_width, layout.paper_height));
    let mut st = opts.clone();
    st.area = area;
    st.paper = Paper { name: "Layout", w: layout.paper_width, h: layout.paper_height };
    st.landscape = layout.paper_width >= layout.paper_height;
    st.scale = PlotScale::Ratio { paper_mm: 1.0, units: 1.0 };
    st.margin_mm = 0.0;
    st.center = false;
    st.offset_mm = (0.0, 0.0);
    let (pw, ph) = st.paper_size();
    let mut c = Content { s: String::new(), st: &st, pre: smartcad_geom::Affine2::IDENTITY, k: 1.0, last_color: None, last_width: -1.0 };
    c.s.push_str("1 J 1 j\n");
    let Some(block) = doc.block(&layout.block) else { return write_pdf(pw * PT_PER_MM, ph * PT_PER_MM, &c.s, &doc.title()) };
    let mut items = Vec::new();
    for e in &block.entities {
        if !doc.is_visible(e) {
            continue;
        }
        if let EntityKind::Viewport(vp) = &e.kind {
            if vp.id <= 1 || vp.width <= 0.0 || vp.height <= 0.0 {
                continue;
            }
            // Model seen through the viewport, clipped to its frame.
            let corners = vp.corners();
            let (x0, y0) = c.pt(corners[0]);
            let (x1, y1) = c.pt(corners[2]);
            let _ = writeln!(c.s, "q {x0:.3} {y0:.3} {:.3} {:.3} re W n", x1 - x0, y1 - y0);
            c.pre = vp.model_to_paper();
            c.k = vp.scale();
            c.last_color = None;
            c.last_width = -1.0;
            let model_area = BBox::new(
                vp.view_center - smartcad_geom::Vec2::new(vp.width, vp.height) / (2.0 * vp.scale()),
                vp.view_center + smartcad_geom::Vec2::new(vp.width, vp.height) / (2.0 * vp.scale()),
            );
            let tol = 0.05 / vp.scale().max(1e-12);
            for id in doc.query(&model_area) {
                let Some(me) = doc.entity(id) else { continue };
                if !doc.layer_or_default(&me.layer).plot {
                    continue;
                }
                items.clear();
                doc.draw_items(me, tol, &mut items);
                for it in &items {
                    c.item(it);
                }
            }
            c.s.push_str("Q\n");
            c.pre = smartcad_geom::Affine2::IDENTITY;
            c.k = 1.0;
            c.last_color = None;
            c.last_width = -1.0;
            continue;
        }
        items.clear();
        doc.draw_items(e, 0.05, &mut items);
        for it in &items {
            c.item(it);
        }
    }
    plot_stamp(&mut c);
    write_pdf(pw * PT_PER_MM, ph * PT_PER_MM, &c.s, &doc.title())
}

/// Assembles the PDF file: catalog, pages, page, content stream, Helvetica font, info.
fn write_pdf(w: f64, h: f64, content: &str, title: &str) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut offsets = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.3} {h:.3}] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"),
        format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        format!("<< /Title {} /Producer (SmartCAD) /Creator (SmartCAD) >>", pdf_string(title)),
    ];
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).as_bytes());
    }
    let xref = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in &offsets {
        let _ = writeln!(x, "{o:010} 00000 n ");
    }
    let _ = write!(x, "trailer\n<< /Size {} /Root 1 0 R /Info 6 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1);
    out.extend_from_slice(x.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use smartcad_core::entity::{Circle, Line, Text};
    use smartcad_core::Entity;

    fn sample() -> Document {
        let mut d = Document::new();
        d.add(Entity::new(Line::new(Point2::new(0.0, 0.0), Point2::new(100.0, 50.0))));
        d.add(Entity::new(Circle { center: Point2::new(50.0, 25.0), radius: 10.0 }));
        d.add(Entity::new(Text::new(Point2::new(5.0, 5.0), 3.5, "Dimension (A) Ø50 °")));
        d
    }

    #[test]
    fn fit_scale_and_mapping() {
        let mut st = PlotSettings::new(BBox::new(Point2::new(0.0, 0.0), Point2::new(400.0, 277.0)));
        st.margin_mm = 10.0;
        // A3 landscape 420x297, 10 mm margins → 400x277 printable: scale 1:1.
        assert!((st.mm_per_unit() - 1.0).abs() < 1e-9);
        assert_eq!(st.scale_label(), "1:1");
        let p = st.to_paper(Point2::new(0.0, 0.0));
        assert!(p.approx_eq(Point2::new(10.0, 10.0), 1e-9));
    }

    #[test]
    fn offset_and_upside_down() {
        let mut st = PlotSettings::new(BBox::new(Point2::new(100.0, 100.0), Point2::new(200.0, 150.0)));
        st.margin_mm = 5.0;
        st.scale = PlotScale::Ratio { paper_mm: 1.0, units: 1.0 };
        st.center = false;
        st.offset_mm = (20.0, 30.0);
        // Lower-left corner of the area at printable origin + offset.
        assert!(st.to_paper(Point2::new(100.0, 100.0)).approx_eq(Point2::new(25.0, 35.0), 1e-9));
        st.center = true;
        // Centered: the area center lands on the sheet center (420x297).
        assert!(st.to_paper(Point2::new(150.0, 125.0)).approx_eq(Point2::new(210.0, 148.5), 1e-9));
        st.upside_down = true;
        assert!(st.to_paper(Point2::new(100.0, 100.0)).approx_eq(Point2::new(420.0 - 160.0, 297.0 - 123.5), 1e-9));
    }

    #[test]
    fn grayscale_and_stamp() {
        let d = sample();
        let mut st = PlotSettings::new(d.extents());
        st.style = PlotStyle::Grayscale;
        st.stamp = Some("Drawing1.dwg - Model".into());
        let s = String::from_utf8_lossy(&plot_pdf(&d, &st)).into_owned();
        assert!(s.contains("(Drawing1.dwg - Model) Tj"));
        // Every stroke color is a gray level (r = g = b).
        for l in s.lines().filter(|l| l.ends_with(" rg") && l.contains(" RG ")) {
            let v: Vec<&str> = l.split_whitespace().collect();
            assert!(v[0] == v[1] && v[1] == v[2], "{l}");
        }
    }

    #[test]
    fn pdf_is_well_formed() {
        let d = sample();
        let st = PlotSettings::new(d.extents());
        let pdf = plot_pdf(&d, &st);
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.starts_with("%PDF-1.4"));
        assert!(s.contains("/BaseFont /Helvetica"));
        assert!(s.contains(" Tj ET"));
        assert!(s.contains("\\(A\\)"));
        assert!(s.trim_end().ends_with("%%EOF"));
        // The xref offset must point to the "xref" keyword.
        let start = s.rfind("startxref\n").unwrap() + 10;
        let off: usize = s[start..].lines().next().unwrap().trim().parse().unwrap();
        assert_eq!(&pdf[off..off + 4], b"xref");
    }

    #[test]
    fn winansi_escape() {
        assert_eq!(pdf_string("Ø"), "(\\330)");
        assert_eq!(pdf_string("a(b)"), "(a\\(b\\))");
    }
}
