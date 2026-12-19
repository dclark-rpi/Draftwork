// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! The application icon as pixels: an orange rounded tile with a white "D", a dark "w"
//! and a white crosshair, in unit coordinates 0..1 (y down). The letters are drawn
//! from simple shapes, no font. Used for the window icon, the title bar and, by
//! `build.rs`, for the icon of the executable.

/// Orange of the tile at the top and at the bottom.
const TOP: [u8; 3] = [255, 160, 60];
const BOTTOM: [u8; 3] = [228, 96, 28];
const WHITE: [u8; 3] = [255, 255, 255];
const BROWN: [u8; 3] = [120, 44, 8];

/// Inside a rectangle with sharp left corners and a half ellipse on the right: the
/// straight part goes from `x0` to `xs`, the ellipse reaches `x1`.
fn d_shape(x: f32, y: f32, x0: f32, xs: f32, x1: f32, y0: f32, y1: f32) -> bool {
    if !(y0..=y1).contains(&y) || x < x0 {
        return false;
    }
    if x <= xs {
        return true;
    }
    let (rx, ry, cy) = (x1 - xs, (y1 - y0) / 2.0, (y0 + y1) / 2.0);
    ((x - xs) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.0
}

/// The "D".
fn letter_d(x: f32, y: f32) -> bool {
    d_shape(x, y, 0.161, 0.40, 0.584, 0.264, 0.712) && !d_shape(x, y, 0.296, 0.33, 0.44, 0.376, 0.600)
}

/// The "w": four slanted strokes cut by its top and bottom.
fn letter_w(x: f32, y: f32) -> bool {
    if !(0.508..=0.748).contains(&y) {
        return false;
    }
    let t = 0.258 * (y - 0.628);
    [(0.542 + t, 0.086), (0.645 - t, 0.058), (0.714 + t, 0.075), (0.803 - t, 0.072)].iter().any(|(left, w)| (*left..=left + w).contains(&x))
}

/// The crosshair with its pick box.
fn crosshair(x: f32, y: f32) -> bool {
    let (cx, cy, arm, half, boxr) = (0.78, 0.22, 0.11, 0.009, 0.03);
    let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
    let lines = (dx <= half && dy <= arm) || (dy <= half && dx <= arm);
    let pick = dx.max(dy) <= boxr + 0.0072 && dx.max(dy) >= boxr - 0.0072;
    lines || pick
}

/// Color of the icon at unit coordinates (x, y), or None if transparent.
pub fn sample(x: f32, y: f32) -> Option<[u8; 3]> {
    // Rounded tile.
    let (m, rr) = (0.016, 0.2);
    let (cx, cy) = (x.clamp(m + rr, 1.0 - m - rr), y.clamp(m + rr, 1.0 - m - rr));
    if ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() > rr {
        return None;
    }
    if crosshair(x, y) || letter_d(x, y) {
        return Some(WHITE);
    }
    if letter_w(x, y) {
        return Some(BROWN);
    }
    let t = ((y - m) / (1.0 - 2.0 * m)).clamp(0.0, 1.0);
    Some(std::array::from_fn(|i| (TOP[i] as f32 * (1.0 - t) + BOTTOM[i] as f32 * t).round() as u8))
}

/// The icon at `n`×`n` pixels, RGBA, 4×4 supersampled.
pub fn rgba(n: usize) -> Vec<u8> {
    let ss = 4;
    let mut out = vec![0u8; n * n * 4];
    for py in 0..n {
        for px in 0..n {
            let (mut r, mut g, mut b, mut cnt) = (0u32, 0u32, 0u32, 0u32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let x = (px as f32 + (sx as f32 + 0.5) / ss as f32) / n as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / ss as f32) / n as f32;
                    if let Some(c) = sample(x, y) {
                        r += c[0] as u32;
                        g += c[1] as u32;
                        b += c[2] as u32;
                        cnt += 1;
                    }
                }
            }
            if cnt > 0 {
                let i = (py * n + px) * 4;
                let a = cnt * 255 / (ss * ss) as u32;
                out[i..i + 4].copy_from_slice(&[(r / cnt) as u8, (g / cnt) as u8, (b / cnt) as u8, a as u8]);
            }
        }
    }
    out
}

/// A Windows icon file with the icon at the usual sizes (32-bit images).
#[allow(dead_code)]
pub fn ico() -> Vec<u8> {
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&n| {
            let px = rgba(n);
            let mut d = Vec::new();
            // BITMAPINFOHEADER: the height counts the image and its mask.
            for v in [40u32, n as u32, 2 * n as u32] {
                d.extend(v.to_le_bytes());
            }
            d.extend(1u16.to_le_bytes());
            d.extend(32u16.to_le_bytes());
            for _ in 0..6 {
                d.extend(0u32.to_le_bytes());
            }
            // BGRA, bottom row first.
            for y in (0..n).rev() {
                for x in 0..n {
                    let i = (y * n + x) * 4;
                    d.extend([px[i + 2], px[i + 1], px[i], px[i + 3]]);
                }
            }
            // The mask: every pixel by its alpha, rows of 32 bits.
            let row = n.div_ceil(32) * 4;
            for y in (0..n).rev() {
                let mut bits = vec![0u8; row];
                for x in 0..n {
                    if px[(y * n + x) * 4 + 3] == 0 {
                        bits[x / 8] |= 0x80 >> (x % 8);
                    }
                }
                d.extend(bits);
            }
            d
        })
        .collect();
    let mut out = Vec::new();
    out.extend([0u16, 1, sizes.len() as u16].iter().flat_map(|v| v.to_le_bytes()));
    let mut offset = 6 + 16 * sizes.len();
    for (n, img) in sizes.iter().zip(&images) {
        let side = if *n >= 256 { 0 } else { *n as u8 };
        out.extend([side, side, 0, 0]);
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend((img.len() as u32).to_le_bytes());
        out.extend((offset as u32).to_le_bytes());
        offset += img.len();
    }
    for img in images {
        out.extend(img);
    }
    out
}
