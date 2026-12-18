// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Intersections between elementary curves.

use crate::curve::{Carrier, Curve};
use crate::vec2::Point2;

/// Intersection of two infinite lines `p1-p2` and `q1-q2`.
/// Returns the point and the parameters `t` (on p) and `u` (on q).
pub fn line_line(p1: Point2, p2: Point2, q1: Point2, q2: Point2) -> Option<(Point2, f64, f64)> {
    let r = p2 - p1;
    let s = q2 - q1;
    let denom = r.cross(s);
    if denom.abs() < 1e-14 * r.length().max(1.0) * s.length().max(1.0) {
        return None;
    }
    let qp = q1 - p1;
    let t = qp.cross(s) / denom;
    let u = qp.cross(r) / denom;
    Some((p1 + r * t, t, u))
}

/// Intersections between the infinite line `p1-p2` and a circle.
pub fn line_circle(p1: Point2, p2: Point2, c: Point2, r: f64) -> Vec<Point2> {
    let d = p2 - p1;
    let a = d.length_sq();
    if a == 0.0 {
        return vec![];
    }
    let f = p1 - c;
    let b = 2.0 * f.dot(d);
    let cc = f.length_sq() - r * r;
    let disc = b * b - 4.0 * a * cc;
    let eps = 1e-12 * (b * b).max(1.0);
    if disc < -eps {
        vec![]
    } else if disc.abs() <= eps {
        vec![p1 + d * (-b / (2.0 * a))]
    } else {
        let sq = disc.sqrt();
        vec![p1 + d * ((-b - sq) / (2.0 * a)), p1 + d * ((-b + sq) / (2.0 * a))]
    }
}

/// Intersections between two circles.
pub fn circle_circle(c1: Point2, r1: f64, c2: Point2, r2: f64) -> Vec<Point2> {
    let d = c1.distance(c2);
    if d < 1e-12 || d > r1 + r2 + 1e-9 || d < (r1 - r2).abs() - 1e-9 {
        return vec![];
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h2 = r1 * r1 - a * a;
    let dir = (c2 - c1) / d;
    let base = c1 + dir * a;
    if h2 <= 1e-12 * r1.max(1.0) {
        return vec![base];
    }
    let h = h2.sqrt();
    vec![base + dir.perp() * h, base - dir.perp() * h]
}

/// Intersections between the infinite carriers of two curves.
pub fn carrier_intersections(a: &Carrier, b: &Carrier) -> Vec<Point2> {
    match (*a, *b) {
        (Carrier::Line { p, q }, Carrier::Line { p: p2, q: q2 }) => {
            line_line(p, q, p2, q2).map(|(pt, _, _)| vec![pt]).unwrap_or_default()
        }
        (Carrier::Line { p, q }, Carrier::Circle { center, radius })
        | (Carrier::Circle { center, radius }, Carrier::Line { p, q }) => {
            line_circle(p, q, center, radius)
        }
        (Carrier::Circle { center: c1, radius: r1 }, Carrier::Circle { center: c2, radius: r2 }) => {
            circle_circle(c1, r1, c2, r2)
        }
    }
}

/// Real intersections between two bounded curves.
pub fn intersect(a: &Curve, b: &Curve, tol: f64) -> Vec<Point2> {
    if !a.bbox().inflate(tol).intersects(&b.bbox().inflate(tol)) {
        return vec![];
    }
    carrier_intersections(&a.carrier(), &b.carrier())
        .into_iter()
        .filter(|p| a.contains_on_carrier(*p, tol) && b.contains_on_carrier(*p, tol))
        .collect()
}

/// Intersections between the infinite carrier of `a` and the bounded curve `b`
/// (used by EXTEND and for apparent intersections).
pub fn intersect_extended(a: &Curve, b: &Curve, tol: f64) -> Vec<Point2> {
    carrier_intersections(&a.carrier(), &b.carrier())
        .into_iter()
        .filter(|p| b.contains_on_carrier(*p, tol))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_segments() {
        let a = Curve::Segment { a: Point2::new(0.0, 0.0), b: Point2::new(10.0, 10.0) };
        let b = Curve::Segment { a: Point2::new(0.0, 10.0), b: Point2::new(10.0, 0.0) };
        let r = intersect(&a, &b, 1e-9);
        assert_eq!(r.len(), 1);
        assert!(r[0].approx_eq(Point2::new(5.0, 5.0), 1e-9));
    }

    #[test]
    fn non_crossing_segments() {
        let a = Curve::Segment { a: Point2::new(0.0, 0.0), b: Point2::new(1.0, 1.0) };
        let b = Curve::Segment { a: Point2::new(0.0, 10.0), b: Point2::new(10.0, 0.0) };
        assert!(intersect(&a, &b, 1e-9).is_empty());
    }

    #[test]
    fn segment_circle() {
        let a = Curve::Segment { a: Point2::new(-5.0, 0.0), b: Point2::new(5.0, 0.0) };
        let c = Curve::Circle { center: Point2::ZERO, radius: 2.0 };
        assert_eq!(intersect(&a, &c, 1e-9).len(), 2);
    }

    #[test]
    fn segment_arc_filters_by_angle() {
        let a = Curve::Segment { a: Point2::new(-5.0, 0.5), b: Point2::new(5.0, 0.5) };
        let arc = Curve::Arc { center: Point2::ZERO, radius: 2.0, start: 0.0, end: 1.0 };
        let r = intersect(&a, &arc, 1e-9);
        assert_eq!(r.len(), 1);
        assert!(r[0].x > 0.0);
    }

    #[test]
    fn two_circles() {
        let r = circle_circle(Point2::ZERO, 5.0, Point2::new(8.0, 0.0), 5.0);
        assert_eq!(r.len(), 2);
        assert!((r[0].x - 4.0).abs() < 1e-9);
    }
}
