// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! NURBS curve evaluation (DXF SPLINE) with de Boor's algorithm.

use crate::vec2::{Point2, Vec2};

/// Evaluates a NURBS of degree `degree` at parameter `t`.
/// Empty `weights` means all weights equal to one.
pub fn nurbs_point(degree: usize, ctrl: &[Point2], weights: &[f64], knots: &[f64], t: f64) -> Point2 {
    let n = ctrl.len();
    let p = degree;
    if n == 0 {
        return Point2::ZERO;
    }
    if n <= p || knots.len() < n + p + 1 {
        return ctrl[0];
    }
    // Find the span k such that knots[k] <= t < knots[k+1].
    let lo = knots[p];
    let hi = knots[n];
    let t = t.clamp(lo, hi);
    let mut k = p;
    while k < n - 1 && t >= knots[k + 1] {
        k += 1;
    }
    let w = |i: usize| -> f64 { if weights.len() == n { weights[i] } else { 1.0 } };
    // Homogeneous coordinates.
    let mut d: Vec<(f64, f64, f64)> = (0..=p)
        .map(|j| {
            let i = j + k - p;
            let wi = w(i);
            (ctrl[i].x * wi, ctrl[i].y * wi, wi)
        })
        .collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = j + k - p;
            let denom = knots[i + p + 1 - r] - knots[i];
            let alpha = if denom.abs() < 1e-15 { 0.0 } else { (t - knots[i]) / denom };
            d[j] = (
                (1.0 - alpha) * d[j - 1].0 + alpha * d[j].0,
                (1.0 - alpha) * d[j - 1].1 + alpha * d[j].1,
                (1.0 - alpha) * d[j - 1].2 + alpha * d[j].2,
            );
        }
    }
    let (x, y, wsum) = d[p];
    if wsum.abs() < 1e-15 { Point2::new(x, y) } else { Point2::new(x / wsum, y / wsum) }
}

/// Samples the NURBS with `segments` segments over the whole domain.
pub fn tessellate_nurbs(
    degree: usize,
    ctrl: &[Point2],
    weights: &[f64],
    knots: &[f64],
    segments: usize,
) -> Vec<Point2> {
    let n = ctrl.len();
    if n < 2 || n <= degree || knots.len() < n + degree + 1 {
        return ctrl.to_vec();
    }
    let lo = knots[degree];
    let hi = knots[n];
    let segs = segments.max(2);
    (0..=segs)
        .map(|i| nurbs_point(degree, ctrl, weights, knots, lo + (hi - lo) * i as f64 / segs as f64))
        .collect()
}

/// Uniform "clamped" knot vector for `n` control points.
pub fn clamped_uniform_knots(n: usize, degree: usize) -> Vec<f64> {
    let m = n + degree + 1;
    let inner = n.saturating_sub(degree);
    (0..m)
        .map(|i| {
            if i <= degree {
                0.0
            } else if i >= n {
                1.0
            } else {
                (i - degree) as f64 / inner as f64
            }
        })
        .collect()
}

/// How the parameter runs from a fit point to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FitKnots {
    /// As the distance between them.
    #[default]
    Chord,
    /// As the square root of the distance.
    SquareRoot,
    Uniform,
}

/// The cubic B-spline through the points: control points and knots. The ends have the
/// given tangents (the derivatives there) or no curvature, as in AutoCAD; a closed
/// one goes back to the first point without a corner. `None` with less than two
/// different points.
pub fn fit_nurbs(points: &[Point2], start: Option<Vec2>, end: Option<Vec2>, kind: FitKnots, closed: bool) -> Option<(Vec<Point2>, Vec<f64>)> {
    let mut p: Vec<Point2> = vec![];
    for q in points {
        if p.last().is_none_or(|l| l.distance(*q) > 1e-12) {
            p.push(*q);
        }
    }
    if closed && p.len() >= 3 && p[0].distance(*p.last()?) > 1e-12 {
        p.push(p[0]);
    }
    let closed = closed && p.len() >= 4;
    if p.len() < 2 {
        return None;
    }
    let n = p.len() - 1;
    let h: Vec<f64> = p
        .windows(2)
        .map(|w| match kind {
            FitKnots::Chord => w[0].distance(w[1]),
            FitKnots::SquareRoot => w[0].distance(w[1]).sqrt(),
            FitKnots::Uniform => 1.0,
        })
        .collect();
    let slope: Vec<Vec2> = (0..n).map(|i| (p[i + 1] - p[i]) * (1.0 / h[i])).collect();
    // Second derivatives at the points: a tridiagonal system.
    let zero = Vec2::new(0.0, 0.0);
    let mut s = vec![zero; n + 1];
    if closed {
        // Cyclic, over the points 0..n (the last is the first again).
        let before = |i: usize| (i + n - 1) % n;
        let a: Vec<f64> = (0..n).map(|i| h[before(i)]).collect();
        let b: Vec<f64> = (0..n).map(|i| 2.0 * (h[before(i)] + h[i])).collect();
        let d: Vec<Vec2> = (0..n).map(|i| (slope[i] - slope[before(i)]) * 6.0).collect();
        let g = -b[0];
        let mut bb = b.clone();
        bb[0] -= g;
        bb[n - 1] -= a[0] * h[n - 1] / g;
        let x = tridiagonal(&a, &bb, &h, &d);
        let mut u = vec![zero; n];
        u[0] = Vec2::new(g, 0.0);
        u[n - 1] = Vec2::new(h[n - 1], 0.0);
        let z = tridiagonal(&a, &bb, &h, &u);
        let k = a[0] / g;
        let den = 1.0 + z[0].x + k * z[n - 1].x;
        let f = (x[0] + x[n - 1] * k) * (1.0 / den);
        for i in 0..n {
            s[i] = x[i] - f * z[i].x;
        }
        s[n] = s[0];
    } else {
        let given = |v: Option<Vec2>| v.filter(|v| v.length() > 1e-12);
        let (mut a, mut b, mut c, mut d) = (vec![0.0; n + 1], vec![1.0; n + 1], vec![0.0; n + 1], vec![zero; n + 1]);
        for i in 1..n {
            (a[i], b[i], c[i]) = (h[i - 1], 2.0 * (h[i - 1] + h[i]), h[i]);
            d[i] = (slope[i] - slope[i - 1]) * 6.0;
        }
        if let Some(t) = given(start) {
            (b[0], c[0]) = (2.0 * h[0], h[0]);
            d[0] = (slope[0] - t) * 6.0;
        }
        if let Some(t) = given(end) {
            (a[n], b[n]) = (h[n - 1], 2.0 * h[n - 1]);
            d[n] = (t - slope[n - 1]) * 6.0;
        }
        s = tridiagonal(&a, &b, &c, &d);
    }
    // The control points are the values of the polar form at three consecutive knots.
    let m: Vec<Vec2> = (0..=n)
        .map(|i| if i < n { slope[i] - (s[i] * 2.0 + s[i + 1]) * (h[i] / 6.0) } else { slope[n - 1] + (s[n - 1] + s[n] * 2.0) * (h[n - 1] / 6.0) })
        .collect();
    let mut ctrl = vec![p[0], p[0] + m[0] * (h[0] / 3.0)];
    for i in 1..n {
        let (a, b) = (-h[i - 1], h[i]);
        ctrl.push(p[i] + m[i] * ((a + b) / 3.0) + s[i] * (a * b / 6.0));
    }
    ctrl.push(p[n] - m[n] * (h[n - 1] / 3.0));
    ctrl.push(p[n]);
    let mut knots = vec![0.0; 4];
    let mut t = 0.0;
    for x in &h {
        t += x;
        knots.push(t);
    }
    knots.extend([t; 3]);
    Some((ctrl, knots))
}

/// Solves `a[i] x[i-1] + b[i] x[i] + c[i] x[i+1] = d[i]`.
fn tridiagonal(a: &[f64], b: &[f64], c: &[f64], d: &[Vec2]) -> Vec<Vec2> {
    let n = d.len();
    let (mut cc, mut x) = (vec![0.0; n], d.to_vec());
    for i in 0..n {
        let w = b[i] - if i > 0 { a[i] * cc[i - 1] } else { 0.0 };
        cc[i] = c[i] / w;
        x[i] = (if i > 0 { d[i] - x[i - 1] * a[i] } else { d[i] }) * (1.0 / w);
    }
    for i in (0..n.saturating_sub(1)).rev() {
        x[i] = x[i] - x[i + 1] * cc[i];
    }
    x
}

/// Catmull-Rom interpolation through the fit points.
pub fn catmull_rom(points: &[Point2], per_segment: usize) -> Vec<Point2> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * per_segment);
    for i in 0..points.len() - 1 {
        let p0 = if i == 0 { points[0] } else { points[i - 1] };
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = if i + 2 < points.len() { points[i + 2] } else { points[i + 1] };
        for s in 0..per_segment {
            let t = s as f64 / per_segment as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * (2.0 * p1.x
                    + (-p0.x + p2.x) * t
                    + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
                    + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
            let y = 0.5
                * (2.0 * p1.y
                    + (-p0.y + p2.y) * t
                    + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                    + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            out.push(Point2::new(x, y));
        }
    }
    out.push(*points.last().unwrap());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_nurbs_is_polyline() {
        let ctrl = [Point2::new(0.0, 0.0), Point2::new(10.0, 0.0)];
        let knots = clamped_uniform_knots(2, 1);
        let p = nurbs_point(1, &ctrl, &[], &knots, 0.5);
        assert!(p.approx_eq(Point2::new(5.0, 0.0), 1e-12));
    }

    /// A spline of seven fit points as AutoCAD computes it.
    #[test]
    fn fit_points_as_autocad() {
        let pts: Vec<Point2> = [(4.97994, 7.07227), (5.47994, 8.1372), (4.97994, 10.1223), (3.97994, 9.12227), (4.97994, 7.07227), (5.97994, 4.96658), (4.97994, 4.02227)]
            .iter()
            .map(|p| Point2::new(p.0, p.1))
            .collect();
        let (ctrl, knots) = fit_nurbs(&pts, None, None, FitKnots::Chord, false).unwrap();
        let want = [(4.97994, 7.07227), (5.18299, 7.38192), (5.73936, 8.23035), (5.36077, 10.92), (3.3308, 8.72592), (5.01652, 7.14924), (6.57172, 5.10448), (5.41075, 4.31517), (4.97994, 4.02227)];
        assert_eq!(ctrl.len(), want.len());
        for (c, w) in ctrl.iter().zip(want) {
            assert!(c.approx_eq(Point2::new(w.0, w.1), 2e-4), "{ctrl:?}");
        }
        for (k, w) in knots.iter().zip([0.0, 0.0, 0.0, 0.0, 1.17646, 3.22354, 4.63775, 6.91865, 9.24974, 10.6251, 10.6251, 10.6251, 10.6251]) {
            assert!((k - w).abs() < 2e-4, "{knots:?}");
        }
    }

    #[test]
    fn closed_and_tangent_fits() {
        let pts = [Point2::new(0.0, 0.0), Point2::new(10.0, 2.0), Point2::new(12.0, 9.0), Point2::new(3.0, 7.0)];
        let (c, k) = fit_nurbs(&pts, None, None, FitKnots::Chord, true).unwrap();
        let n = c.len();
        assert!(c[0].approx_eq(c[n - 1], 1e-9));
        // The same tangent and curvature on both sides of the first point.
        let (a, b) = ((c[1] - c[0]) * (3.0 / k[4]), (c[n - 1] - c[n - 2]) * (3.0 / (k[n] - k[n - 1])));
        assert!((a - b).length() < 1e-9, "{a:?} {b:?}");
        let mut t = 0.0;
        for (i, p) in pts.iter().enumerate() {
            assert!(nurbs_point(3, &c, &[], &k, t).approx_eq(*p, 1e-9), "{i}");
            t = k[4 + i];
        }
        let (c, k) = fit_nurbs(&pts, Some(Vec2::new(0.0, 5.0)), Some(Vec2::new(-1.0, 0.0)), FitKnots::SquareRoot, false).unwrap();
        let d = (c[1] - c[0]) * (3.0 / k[4]);
        assert!((d - Vec2::new(0.0, 5.0)).length() < 1e-9);
        let n = c.len();
        let d = (c[n - 1] - c[n - 2]) * (3.0 / (k[n] - k[n - 1]));
        assert!((d - Vec2::new(-1.0, 0.0)).length() < 1e-9);
        assert!(fit_nurbs(&pts[..1], None, None, FitKnots::Chord, false).is_none());
        assert_eq!(fit_nurbs(&pts[..2], None, None, FitKnots::Uniform, true).unwrap().0.len(), 4);
    }

    #[test]
    fn clamped_endpoints() {
        let ctrl = [
            Point2::new(0.0, 0.0),
            Point2::new(1.0, 2.0),
            Point2::new(3.0, 2.0),
            Point2::new(4.0, 0.0),
        ];
        let knots = clamped_uniform_knots(4, 3);
        let pts = tessellate_nurbs(3, &ctrl, &[], &knots, 10);
        assert!(pts[0].approx_eq(ctrl[0], 1e-12));
        assert!(pts.last().unwrap().approx_eq(ctrl[3], 1e-12));
    }
}
