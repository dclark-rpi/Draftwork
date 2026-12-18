// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
use crate::angle::{ccw_sweep, normalize_angle};
use crate::vec2::Point2;
use std::f64::consts::TAU;

/// Parameters of a counter-clockwise circular arc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcParams {
    pub center: Point2,
    pub radius: f64,
    pub start_angle: f64,
    pub end_angle: f64,
}

/// Number of segments approximating an arc of radius `r` and sweep `sweep`
/// with a maximum chordal error `tol`.
pub fn arc_segments(r: f64, sweep: f64, tol: f64) -> usize {
    if r <= 0.0 || !r.is_finite() {
        return 1;
    }
    let tol = tol.max(r * 1e-6);
    let step = if tol >= r { std::f64::consts::FRAC_PI_2 } else { 2.0 * (1.0 - tol / r).acos() };
    let step = step.clamp(TAU / 1024.0, std::f64::consts::FRAC_PI_4);
    ((sweep.abs() / step).ceil() as usize).clamp(2, 1024)
}

/// Points of a counter-clockwise arc from `start` to `end`.
pub fn tessellate_arc(center: Point2, r: f64, start: f64, end: f64, tol: f64) -> Vec<Point2> {
    let sweep = ccw_sweep(start, end);
    tessellate_sweep(center, r, start, sweep, tol)
}

/// Points of an arc with a signed sweep (positive = counter-clockwise).
pub fn tessellate_sweep(center: Point2, r: f64, start: f64, sweep: f64, tol: f64) -> Vec<Point2> {
    let n = arc_segments(r, sweep, tol);
    (0..=n)
        .map(|i| center.polar(start + sweep * (i as f64) / (n as f64), r))
        .collect()
}

/// Arc defined by a polyline segment with a *bulge* (tan(θ/4)).
/// Returns center, radius, start angle (at `p1`) and signed sweep.
pub fn bulge_to_arc(p1: Point2, p2: Point2, bulge: f64) -> Option<(Point2, f64, f64, f64)> {
    let chord = p1.distance(p2);
    if bulge.abs() < 1e-12 || chord < 1e-12 {
        return None;
    }
    let b = bulge.abs();
    let r = chord * (1.0 + b * b) / (4.0 * b);
    let sagitta = b * chord / 2.0;
    let dir = (p2 - p1) / chord;
    let left = dir.perp();
    let center = p1.midpoint(p2) + left * ((r - sagitta) * bulge.signum());
    let start = (p1 - center).angle();
    let sweep = 4.0 * bulge.atan();
    Some((center, r, start, sweep))
}

/// Bulge of an arc with signed sweep `sweep`.
pub fn sweep_to_bulge(sweep: f64) -> f64 {
    (sweep / 4.0).tan()
}

/// Circle through three points (None if collinear).
pub fn circle_from_3_points(a: Point2, b: Point2, c: Point2) -> Option<(Point2, f64)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-12 {
        return None;
    }
    let a2 = a.length_sq();
    let b2 = b.length_sq();
    let c2 = c.length_sq();
    let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let center = Point2::new(ux, uy);
    Some((center, center.distance(a)))
}

/// Arc through three points (start, intermediate, end), returned counter-clockwise.
pub fn arc_from_3_points(p1: Point2, p2: Point2, p3: Point2) -> Option<ArcParams> {
    let (center, radius) = circle_from_3_points(p1, p2, p3)?;
    let a1 = normalize_angle((p1 - center).angle());
    let a3 = normalize_angle((p3 - center).angle());
    // If the middle point lies to the left of chord p1->p3 the arc is clockwise.
    let ccw = (p3 - p1).cross(p2 - p1) < 0.0;
    let (start_angle, end_angle) = if ccw { (a1, a3) } else { (a3, a1) };
    Some(ArcParams { center, radius, start_angle, end_angle })
}

/// Midpoint of a counter-clockwise arc.
pub fn arc_midpoint(center: Point2, r: f64, start: f64, end: f64) -> Point2 {
    center.polar(start + ccw_sweep(start, end) / 2.0, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn semicircle_bulge() {
        let (c, r, start, sweep) =
            bulge_to_arc(Point2::new(0.0, 0.0), Point2::new(2.0, 0.0), 1.0).unwrap();
        assert!(c.approx_eq(Point2::new(1.0, 0.0), 1e-12));
        assert!((r - 1.0).abs() < 1e-12);
        assert!((sweep - PI).abs() < 1e-12);
        let end = c.polar(start + sweep, r);
        assert!(end.approx_eq(Point2::new(2.0, 0.0), 1e-12));
    }

    #[test]
    fn negative_bulge_ends_on_p2() {
        let p1 = Point2::new(3.0, 1.0);
        let p2 = Point2::new(-1.0, 4.0);
        let (c, r, start, sweep) = bulge_to_arc(p1, p2, -0.4).unwrap();
        assert!(c.polar(start, r).approx_eq(p1, 1e-9));
        assert!(c.polar(start + sweep, r).approx_eq(p2, 1e-9));
    }

    #[test]
    fn three_point_arc_direction() {
        // Upper arc from (1,0) to (-1,0) through (0,1): counter-clockwise 0..π.
        let a = arc_from_3_points(
            Point2::new(1.0, 0.0),
            Point2::new(0.0, 1.0),
            Point2::new(-1.0, 0.0),
        )
        .unwrap();
        assert!((a.start_angle - 0.0).abs() < 1e-9);
        assert!((a.end_angle - PI).abs() < 1e-9);
        // Same ends but passing below: the counter-clockwise arc goes from π to 2π.
        let b = arc_from_3_points(
            Point2::new(1.0, 0.0),
            Point2::new(0.0, -1.0),
            Point2::new(-1.0, 0.0),
        )
        .unwrap();
        assert!((b.start_angle - PI).abs() < 1e-9);
        assert!(b.end_angle.abs() < 1e-9);
    }
}
