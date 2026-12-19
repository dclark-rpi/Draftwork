// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Triangulation of polygons with holes (even-odd rule), used for solid fills.
//!
//! Holes are merged into their outer ring with "bridge" edges, then the
//! resulting simple polygon is triangulated by ear clipping.

use crate::vec2::Point2;

fn area(p: &[Point2]) -> f64 {
    let n = p.len();
    (0..n).map(|i| p[i].cross(p[(i + 1) % n])).sum::<f64>() / 2.0
}

fn point_in(p: Point2, poly: &[Point2]) -> bool {
    let n = poly.len();
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// True if segments a-b and c-d cross in their interiors.
fn crosses(a: Point2, b: Point2, c: Point2, d: Point2) -> bool {
    let o = |p: Point2, q: Point2, r: Point2| (q - p).cross(r - p);
    let (d1, d2, d3, d4) = (o(a, b, c), o(a, b, d), o(c, d, a), o(c, d, b));
    d1 * d2 < -1e-18 && d3 * d4 < -1e-18
}

fn segment_free(a: Point2, b: Point2, rings: &[&[Point2]]) -> bool {
    rings.iter().all(|r| {
        let n = r.len();
        (0..n).all(|i| !crosses(a, b, r[i], r[(i + 1) % n]))
    })
}

/// Merges `holes` into `outer` with bridges; `outer` must be CCW and holes CW.
fn merge_holes(mut outer: Vec<Point2>, mut holes: Vec<Vec<Point2>>) -> Vec<Point2> {
    // Process holes from the rightmost one.
    holes.sort_by(|a, b| {
        let ma = a.iter().map(|p| p.x).fold(f64::MIN, f64::max);
        let mb = b.iter().map(|p| p.x).fold(f64::MIN, f64::max);
        mb.partial_cmp(&ma).unwrap()
    });
    for k in 0..holes.len() {
        let hole = holes[k].clone();
        let (im, m) = hole
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.x.partial_cmp(&b.1.x).unwrap())
            .unwrap();
        let mut cand: Vec<usize> = (0..outer.len()).collect();
        cand.sort_by(|a, b| outer[*a].distance_sq(m).partial_cmp(&outer[*b].distance_sq(m)).unwrap());
        let others: Vec<&[Point2]> = holes[k + 1..].iter().map(|h| h.as_slice()).collect();
        let iv = cand
            .iter()
            .copied()
            .find(|&i| {
                let mut rings: Vec<&[Point2]> = vec![&outer, &hole];
                rings.extend(others.iter().copied());
                segment_free(m, outer[i], &rings)
            })
            .unwrap_or(cand[0]);
        let mut merged = Vec::with_capacity(outer.len() + hole.len() + 2);
        merged.extend_from_slice(&outer[..=iv]);
        merged.extend(hole[im..].iter().copied());
        merged.extend(hole[..=im].iter().copied());
        merged.push(outer[iv]);
        merged.extend_from_slice(&outer[iv + 1..]);
        outer = merged;
    }
    outer
}

/// Ear clipping of a simple CCW polygon; returns index triples.
fn ear_clip(pts: &[Point2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return vec![];
    }
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n);
    let cross = |a: Point2, b: Point2, c: Point2| (b - a).cross(c - a);
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n + 16 {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            if cross(a, b, c) <= 0.0 {
                continue;
            }
            let blocked = idx.iter().any(|&j| {
                let p = pts[j];
                if j == ia || j == ib || j == ic || p == a || p == b || p == c {
                    return false;
                }
                cross(a, b, p) > 0.0 && cross(b, c, p) > 0.0 && cross(c, a, p) > 0.0
            });
            if blocked {
                continue;
            }
            out.push([ia, ib, ic]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            // Degenerate input: close with a fan.
            for k in 1..idx.len() - 1 {
                out.push([idx[0], idx[k], idx[k + 1]]);
            }
            return out;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// Triangulates rings with the even-odd rule. Returns vertices and triangles.
pub fn triangulate(rings: &[Vec<Point2>]) -> (Vec<Point2>, Vec<[u32; 3]>) {
    let rings: Vec<Vec<Point2>> = rings.iter().filter(|r| r.len() >= 3).cloned().collect();
    // Nesting depth of each ring: even = filled ring, odd = hole.
    let depth: Vec<usize> = rings
        .iter()
        .enumerate()
        .map(|(i, r)| rings.iter().enumerate().filter(|(j, o)| *j != i && point_in(r[0], o)).count())
        .collect();
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    for (i, r) in rings.iter().enumerate() {
        if depth[i] % 2 == 1 {
            continue;
        }
        let mut outer = r.clone();
        if area(&outer) < 0.0 {
            outer.reverse();
        }
        // Direct holes: odd depth rings inside this one with depth + 1.
        let holes: Vec<Vec<Point2>> = rings
            .iter()
            .enumerate()
            .filter(|(j, h)| depth[*j] == depth[i] + 1 && point_in(h[0], r))
            .map(|(_, h)| {
                let mut h = h.clone();
                if area(&h) > 0.0 {
                    h.reverse();
                }
                h
            })
            .collect();
        let poly = if holes.is_empty() { outer } else { merge_holes(outer, holes) };
        let base = verts.len() as u32;
        for t in ear_clip(&poly) {
            tris.push([base + t[0] as u32, base + t[1] as u32, base + t[2] as u32]);
        }
        verts.extend(poly);
    }
    (verts, tris)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(c: Point2, h: f64) -> Vec<Point2> {
        vec![
            Point2::new(c.x - h, c.y - h),
            Point2::new(c.x + h, c.y - h),
            Point2::new(c.x + h, c.y + h),
            Point2::new(c.x - h, c.y + h),
        ]
    }

    fn tri_area(v: &[Point2], t: &[[u32; 3]]) -> f64 {
        t.iter().map(|t| area(&[v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]])).sum()
    }

    #[test]
    fn square_with_hole_area() {
        let (v, t) = triangulate(&[square(Point2::ZERO, 10.0), square(Point2::ZERO, 5.0)]);
        // 20x20 - 10x10 = 300
        assert!((tri_area(&v, &t) - 300.0).abs() < 1e-6);
    }

    #[test]
    fn two_holes_and_island() {
        let rings = vec![
            square(Point2::ZERO, 20.0),
            square(Point2::new(-10.0, 0.0), 5.0),
            square(Point2::new(10.0, 0.0), 5.0),
            square(Point2::new(10.0, 0.0), 2.0),
        ];
        let (v, t) = triangulate(&rings);
        // 1600 - 100 - 100 + 16
        assert!((tri_area(&v, &t) - 1416.0).abs() < 1e-6);
    }
}
