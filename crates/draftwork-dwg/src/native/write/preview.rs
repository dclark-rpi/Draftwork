// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Preview image of a written DWG (the thumbnail AutoCAD and Windows Explorer show
//! when a file is chosen): the model space drawn on a black background, stored as
//! a 8-bit BMP (up to AutoCAD 2010) or a PNG (2013 on) in the preview section.

use draftwork_core::geom::Point2;
use draftwork_core::render::{DrawItem, MASK_RGB, Prim};
use draftwork_core::{Document, Rgb};

/// Size of the BMP preview (as AutoCAD writes it).
pub const BMP_SIZE: (usize, usize) = (184, 102);
/// Size of the PNG preview.
pub const PNG_SIZE: (usize, usize) = (256, 145);

/// An image being drawn.
pub struct Raster {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Rgb>,
}

impl Raster {
    fn put(&mut self, x: i64, y: i64, c: Rgb) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize] = c;
        }
    }

    /// A segment in pixel coordinates (clipped to the image).
    fn line(&mut self, a: (f64, f64), b: (f64, f64), c: Rgb) {
        let Some((a, b)) = clip(a, b, self.w as f64, self.h as f64) else { return };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            self.put((a.0 + dx * t).floor() as i64, (a.1 + dy * t).floor() as i64, c);
        }
    }

    /// Rings filled with the even-odd rule (pixel coordinates).
    fn fill(&mut self, rings: &[Vec<(f64, f64)>], c: Rgb) {
        let (mut y0, mut y1) = (f64::MAX, f64::MIN);
        for p in rings.iter().flatten() {
            y0 = y0.min(p.1);
            y1 = y1.max(p.1);
        }
        let (y0, y1) = (y0.floor().max(0.0) as i64, y1.ceil().min(self.h as f64 - 1.0) as i64);
        let mut xs: Vec<f64> = vec![];
        for y in y0..=y1 {
            let sy = y as f64 + 0.5;
            xs.clear();
            for ring in rings {
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    if (a.1 <= sy) != (b.1 <= sy) {
                        xs.push(a.0 + (sy - a.1) / (b.1 - a.1) * (b.0 - a.0));
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for pair in xs.chunks(2) {
                if let [x0, x1] = pair {
                    let (x0, x1) = (x0.round().max(0.0) as i64, x1.round().min(self.w as f64) as i64);
                    for x in x0..x1 {
                        self.put(x, y, c);
                    }
                }
            }
        }
    }
}

/// Liang-Barsky clipping of a segment to [0, w] x [0, h].
fn clip(a: (f64, f64), b: (f64, f64), w: f64, h: f64) -> Option<((f64, f64), (f64, f64))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-dx, a.0), (dx, w - a.0), (-dy, a.1), (dy, h - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    (t0 <= t1 && a.0.is_finite() && a.1.is_finite() && b.0.is_finite() && b.1.is_finite())
        .then_some(((a.0 + dx * t0, a.1 + dy * t0), (a.0 + dx * t1, a.1 + dy * t1)))
}

/// Draws the visible model space entities, fitted with a small margin.
pub fn render(doc: &Document, w: usize, h: usize) -> Raster {
    let mut r = Raster { w, h, px: vec![Rgb(0, 0, 0); w * h] };
    let ext = doc.extents();
    if ext.is_empty() {
        return r;
    }
    let (ew, eh) = ((ext.max.x - ext.min.x).max(1e-9), (ext.max.y - ext.min.y).max(1e-9));
    let margin = 3.0;
    let scale = ((w as f64 - 2.0 * margin) / ew).min((h as f64 - 2.0 * margin) / eh);
    if !scale.is_finite() || scale <= 0.0 {
        return r;
    }
    let (ox, oy) = ((w as f64 - ew * scale) / 2.0, (h as f64 - eh * scale) / 2.0);
    let to_px = |p: Point2| (ox + (p.x - ext.min.x) * scale, h as f64 - (oy + (p.y - ext.min.y) * scale));
    let tol = 0.5 / scale;
    let mut items: Vec<DrawItem> = vec![];
    for e in doc.entities().filter(|e| doc.is_visible(e)) {
        items.clear();
        doc.draw_items(e, tol, &mut items);
        for it in &items {
            let c = if it.color == MASK_RGB { Rgb(0, 0, 0) } else { it.color };
            match &it.prim {
                Prim::Path { pts, closed, .. } => {
                    let px: Vec<(f64, f64)> = pts.iter().map(|p| to_px(*p)).collect();
                    for s in px.windows(2) {
                        r.line(s[0], s[1], c);
                    }
                    if *closed && px.len() > 2 {
                        r.line(px[px.len() - 1], px[0], c);
                    }
                }
                Prim::Fill { loops } => {
                    let rings: Vec<Vec<(f64, f64)>> = loops.iter().map(|l| l.iter().map(|p| to_px(*p)).collect()).collect();
                    r.fill(&rings, c);
                }
                Prim::Shx(t) => {
                    for path in t.paths() {
                        let px: Vec<(f64, f64)> = path.iter().map(|p| to_px(*p)).collect();
                        for s in px.windows(2) {
                            r.line(s[0], s[1], c);
                        }
                    }
                }
                // TrueType texts: a line where the text is, as AutoCAD previews tiny
                // texts.
                Prim::Text { anchor, angle, height, width_factor, h_frac, text, .. } => {
                    let len = text.chars().count() as f64 * height * 0.8 * width_factor;
                    let (s, co) = angle.sin_cos();
                    let start = Point2::new(anchor.x - co * len * h_frac, anchor.y - s * len * h_frac);
                    let mid = Point2::new(start.x - s * height * 0.4, start.y + co * height * 0.4);
                    r.line(to_px(mid), to_px(Point2::new(mid.x + co * len, mid.y + s * len)), c);
                }
                Prim::Image(img) => {
                    let px: Vec<(f64, f64)> = img.corners.iter().map(|p| to_px(*p)).collect();
                    for i in 0..4 {
                        r.line(px[i], px[(i + 1) % 4], Rgb(128, 128, 128));
                    }
                }
                Prim::Dot { pos } => {
                    let p = to_px(*pos);
                    r.put(p.0.floor() as i64, p.1.floor() as i64, c);
                }
                Prim::Infinite { .. } => {}
            }
        }
    }
    r
}

/// The image as a 8-bit BMP without file header (info header, 216-colour palette,
/// bottom-up rows), as the DWG preview holds it.
pub fn bmp(r: &Raster) -> Vec<u8> {
    let stride = (r.w + 3) & !3;
    let mut out = Vec::with_capacity(40 + 1024 + stride * r.h);
    for v in [40u32, r.w as u32, r.h as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes());
    for v in [0u32, (stride * r.h) as u32, 0, 0, 256, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    // Palette: the 6 x 6 x 6 colour cube, then black.
    for i in 0..256u32 {
        let (rr, g, b) = if i < 216 { (i / 36 * 51, i / 6 % 6 * 51, i % 6 * 51) } else { (0, 0, 0) };
        out.extend_from_slice(&[b as u8, g as u8, rr as u8, 0]);
    }
    let q = |v: u8| (v as u32 + 25) / 51;
    for y in (0..r.h).rev() {
        for x in 0..r.w {
            let c = r.px[y * r.w + x];
            out.push((q(c.0) * 36 + q(c.1) * 6 + q(c.2)) as u8);
        }
        out.resize(out.len() + stride - r.w, 0);
    }
    out
}

/// The image as a PNG (RGB).
pub fn png(r: &Raster) -> Vec<u8> {
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, r.w as u32, r.h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let data: Vec<u8> = r.px.iter().flat_map(|c| [c.0, c.1, c.2]).collect();
        if let Ok(mut w) = enc.write_header() {
            let _ = w.write_image_data(&data);
        }
    }
    out
}

/// The preview section: begin sentinel, size, the image list (an empty 80-byte
/// header and the image: code 2 BMP, 6 PNG) with addresses counted from `base` (the
/// position of the sentinel in the file), the data, end sentinel.
pub fn section(image: &[u8], is_png: bool, base: u32) -> Vec<u8> {
    let begin = super::THUMB_BEGIN;
    let mut out = begin.to_vec();
    out.extend_from_slice(&((1 + 18 + 80 + image.len()) as u32).to_le_bytes());
    out.push(2);
    out.push(1);
    out.extend_from_slice(&(base + 39).to_le_bytes());
    out.extend_from_slice(&80u32.to_le_bytes());
    out.push(if is_png { 6 } else { 2 });
    out.extend_from_slice(&(base + 119).to_le_bytes());
    out.extend_from_slice(&(image.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 80]);
    out.extend_from_slice(image);
    out.extend_from_slice(&super::not(&begin));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_and_encodes() {
        let mut r = Raster { w: 20, h: 10, px: vec![Rgb(0, 0, 0); 200] };
        r.line((0.5, 0.5), (19.5, 0.5), Rgb(255, 255, 255));
        r.fill(&[vec![(2.0, 2.0), (8.0, 2.0), (8.0, 8.0), (2.0, 8.0)]], Rgb(255, 0, 0));
        assert_eq!(r.px[5], Rgb(255, 255, 255));
        assert_eq!(r.px[5 * 20 + 5], Rgb(255, 0, 0));
        assert_eq!(r.px[5 * 20 + 9], Rgb(0, 0, 0));
        let b = bmp(&r);
        assert_eq!(b.len(), 40 + 1024 + 20 * 10);
        // Bottom-up: the white top row is the last one; white is cube index 215.
        assert_eq!(b[40 + 1024 + 9 * 20 + 5], 215);
        assert_eq!(&png(&r)[1..4], b"PNG");
        let s = section(&b, false, 100);
        assert_eq!(s.len(), 16 + 4 + 1 + 18 + 80 + b.len() + 16);
    }
}
