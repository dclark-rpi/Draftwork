// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! The application icon as pixels: a blue rounded tile with a white circle, a yellow
//! diagonal "drafting line" and a crosshair, in unit coordinates 0..1. Used for the
//! window icon and, by `build.rs`, for the icon of the executable.

pub const BG: [u8; 3] = [28, 112, 208];
pub const BG_DARK: [u8; 3] = [16, 70, 140];
pub const LINE: [u8; 3] = [255, 200, 40];
const WHITE: [u8; 3] = [255, 255, 255];

/// Distance from point `p` to segment `a-b`.
fn seg_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

/// Color of the icon at unit coordinates (x, y), or None if transparent.
pub fn sample(x: f32, y: f32) -> Option<[u8; 3]> {
    // Rounded tile.
    let rr = 0.2;
    let (cx, cy) = (x.clamp(rr, 1.0 - rr), y.clamp(rr, 1.0 - rr));
    if ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() > rr {
        return None;
    }
    let inner_r = 0.16;
    let (ix, iy) = (x.clamp(0.06 + inner_r, 0.94 - inner_r), y.clamp(0.06 + inner_r, 0.94 - inner_r));
    let inner = ((x - ix).powi(2) + (y - iy).powi(2)).sqrt() <= inner_r;
    let d_center = ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt();
    if seg_dist((x, y), (0.2, 0.8), (0.8, 0.2)) < 0.045 || ((x - 0.8).powi(2) + (y - 0.2).powi(2)).sqrt() < 0.07 {
        return Some(LINE);
    }
    if (d_center - 0.26).abs() < 0.04 {
        return Some(WHITE);
    }
    if ((x - 0.5).abs() < 0.02 && (0.2..0.8).contains(&y)) || ((y - 0.5).abs() < 0.02 && (0.2..0.8).contains(&x)) {
        return Some(WHITE);
    }
    Some(if inner { BG } else { BG_DARK })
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
