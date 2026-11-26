//! NURBS curve evaluation (DXF SPLINE) with de Boor's algorithm.

use crate::vec2::Point2;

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
