// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
use crate::angle::{angle_in_arc, ccw_sweep, normalize_angle};
use crate::arc::{arc_midpoint, tessellate_arc};
use crate::bbox::BBox;
use crate::vec2::Point2;
use std::f64::consts::{FRAC_PI_2, TAU};

/// Elementary curve: base for snaps, intersections, TRIM/EXTEND.
/// Every complex entity is decomposed into these curves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    Segment { a: Point2, b: Point2 },
    /// Counter-clockwise arc from `start` to `end`.
    Arc { center: Point2, radius: f64, start: f64, end: f64 },
    Circle { center: Point2, radius: f64 },
}

/// Infinite geometric carrier of a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Carrier {
    Line { p: Point2, q: Point2 },
    Circle { center: Point2, radius: f64 },
}

impl Curve {
    pub fn carrier(&self) -> Carrier {
        match *self {
            Curve::Segment { a, b } => Carrier::Line { p: a, q: b },
            Curve::Arc { center, radius, .. } | Curve::Circle { center, radius } => {
                Carrier::Circle { center, radius }
            }
        }
    }

    pub fn start_point(&self) -> Option<Point2> {
        match *self {
            Curve::Segment { a, .. } => Some(a),
            Curve::Arc { center, radius, start, .. } => Some(center.polar(start, radius)),
            Curve::Circle { .. } => None,
        }
    }

    pub fn end_point(&self) -> Option<Point2> {
        match *self {
            Curve::Segment { b, .. } => Some(b),
            Curve::Arc { center, radius, end, .. } => Some(center.polar(end, radius)),
            Curve::Circle { .. } => None,
        }
    }

    pub fn midpoint(&self) -> Option<Point2> {
        match *self {
            Curve::Segment { a, b } => Some(a.midpoint(b)),
            Curve::Arc { center, radius, start, end } => {
                Some(arc_midpoint(center, radius, start, end))
            }
            Curve::Circle { .. } => None,
        }
    }

    pub fn center(&self) -> Option<Point2> {
        match *self {
            Curve::Segment { .. } => None,
            Curve::Arc { center, .. } | Curve::Circle { center, .. } => Some(center),
        }
    }

    /// Quadrant points (0°, 90°, 180°, 270°) lying on the curve.
    pub fn quadrants(&self) -> Vec<Point2> {
        match *self {
            Curve::Segment { .. } => vec![],
            Curve::Circle { center, radius } => {
                (0..4).map(|i| center.polar(i as f64 * FRAC_PI_2, radius)).collect()
            }
            Curve::Arc { center, radius, start, end } => (0..4)
                .map(|i| i as f64 * FRAC_PI_2)
                .filter(|a| angle_in_arc(*a, start, end, 1e-12))
                .map(|a| center.polar(a, radius))
                .collect(),
        }
    }

    pub fn length(&self) -> f64 {
        match *self {
            Curve::Segment { a, b } => a.distance(b),
            Curve::Arc { radius, start, end, .. } => radius * ccw_sweep(start, end),
            Curve::Circle { radius, .. } => radius * TAU,
        }
    }

    pub fn bbox(&self) -> BBox {
        match *self {
            Curve::Segment { a, b } => BBox::new(a, b),
            Curve::Circle { center, radius } => BBox::new(
                Point2::new(center.x - radius, center.y - radius),
                Point2::new(center.x + radius, center.y + radius),
            ),
            Curve::Arc { .. } => {
                let mut bb = BBox::EMPTY;
                bb.add_point(self.start_point().unwrap());
                bb.add_point(self.end_point().unwrap());
                for q in self.quadrants() {
                    bb.add_point(q);
                }
                bb
            }
        }
    }

    /// Curve parameter: segment `t∈[0,1]`, arc/circle angle relative to the start.
    pub fn param_of(&self, p: Point2) -> f64 {
        match *self {
            Curve::Segment { a, b } => {
                let d = b - a;
                let l2 = d.length_sq();
                if l2 == 0.0 { 0.0 } else { (p - a).dot(d) / l2 }
            }
            Curve::Arc { center, start, .. } => normalize_angle((p - center).angle() - start),
            Curve::Circle { center, .. } => normalize_angle((p - center).angle()),
        }
    }

    pub fn point_at(&self, t: f64) -> Point2 {
        match *self {
            Curve::Segment { a, b } => a.lerp(b, t),
            Curve::Arc { center, radius, start, .. } => center.polar(start + t, radius),
            Curve::Circle { center, radius } => center.polar(t, radius),
        }
    }

    /// Range of valid parameters.
    pub fn param_range(&self) -> (f64, f64) {
        match *self {
            Curve::Segment { .. } => (0.0, 1.0),
            Curve::Arc { start, end, .. } => (0.0, ccw_sweep(start, end)),
            Curve::Circle { .. } => (0.0, TAU),
        }
    }

    /// True if point `p` (already on the carrier) lies within the bounded curve.
    pub fn contains_on_carrier(&self, p: Point2, tol: f64) -> bool {
        match *self {
            Curve::Segment { a, b } => {
                let l = a.distance(b);
                if l == 0.0 {
                    return p.distance(a) <= tol;
                }
                let t = self.param_of(p);
                let tt = tol / l;
                t >= -tt && t <= 1.0 + tt
            }
            Curve::Arc { center, radius, start, end } => {
                let at = if radius > 0.0 { tol / radius } else { 0.0 };
                angle_in_arc((p - center).angle(), start, end, at)
            }
            Curve::Circle { .. } => true,
        }
    }

    /// Point of the curve closest to `p`.
    pub fn nearest_point(&self, p: Point2) -> Point2 {
        match *self {
            Curve::Segment { a, b } => {
                let t = self.param_of(p).clamp(0.0, 1.0);
                a.lerp(b, t)
            }
            Curve::Circle { center, radius } => {
                let d = p - center;
                if d.length_sq() == 0.0 { center.polar(0.0, radius) } else { center + d.normalize() * radius }
            }
            Curve::Arc { center, radius, start, end } => {
                let ang = (p - center).angle();
                if angle_in_arc(ang, start, end, 0.0) {
                    center.polar(ang, radius)
                } else {
                    let s = center.polar(start, radius);
                    let e = center.polar(end, radius);
                    if p.distance_sq(s) <= p.distance_sq(e) { s } else { e }
                }
            }
        }
    }

    pub fn distance_to(&self, p: Point2) -> f64 {
        self.nearest_point(p).distance(p)
    }

    /// Foot of the perpendicular from `p` onto the carrier, if it lies on the curve.
    pub fn perpendicular_foot(&self, p: Point2) -> Vec<Point2> {
        match *self {
            Curve::Segment { a, b } => {
                let t = self.param_of(p);
                if (0.0..=1.0).contains(&t) { vec![a.lerp(b, t)] } else { vec![] }
            }
            Curve::Circle { center, radius } | Curve::Arc { center, radius, .. } => {
                let d = p - center;
                if d.length_sq() == 0.0 {
                    return vec![];
                }
                let n = d.normalize();
                [center + n * radius, center - n * radius]
                    .into_iter()
                    .filter(|q| self.contains_on_carrier(*q, 1e-9))
                    .collect()
            }
        }
    }

    /// Tangent points from `p` (circles/arcs only).
    pub fn tangent_points(&self, p: Point2) -> Vec<Point2> {
        match *self {
            Curve::Segment { .. } => vec![],
            Curve::Circle { center, radius } | Curve::Arc { center, radius, .. } => {
                let d = p.distance(center);
                if d <= radius {
                    return vec![];
                }
                let base = (p - center).angle();
                let alpha = (radius / d).acos();
                [base + alpha, base - alpha]
                    .into_iter()
                    .map(|a| center.polar(a, radius))
                    .filter(|q| self.contains_on_carrier(*q, 1e-9))
                    .collect()
            }
        }
    }

    pub fn tessellate(&self, tol: f64) -> Vec<Point2> {
        match *self {
            Curve::Segment { a, b } => vec![a, b],
            Curve::Arc { center, radius, start, end } => {
                tessellate_arc(center, radius, start, end, tol)
            }
            Curve::Circle { center, radius } => tessellate_arc(center, radius, 0.0, TAU, tol),
        }
    }

    /// Sub-curve between two parameters (`t0 < t1`).
    pub fn sub_curve(&self, t0: f64, t1: f64) -> Curve {
        match *self {
            Curve::Segment { a, b } => Curve::Segment { a: a.lerp(b, t0), b: a.lerp(b, t1) },
            Curve::Arc { center, radius, start, .. } => Curve::Arc {
                center,
                radius,
                start: normalize_angle(start + t0),
                end: normalize_angle(start + t1),
            },
            Curve::Circle { center, radius } => Curve::Arc {
                center,
                radius,
                start: normalize_angle(t0),
                end: normalize_angle(t1),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_bbox_includes_quadrant() {
        let c = Curve::Arc { center: Point2::ZERO, radius: 1.0, start: 0.0, end: std::f64::consts::PI };
        let bb = c.bbox();
        assert!((bb.max.y - 1.0).abs() < 1e-12);
        assert!((bb.min.y - 0.0).abs() < 1e-12);
    }

    #[test]
    fn nearest_on_segment_clamps() {
        let s = Curve::Segment { a: Point2::new(0.0, 0.0), b: Point2::new(10.0, 0.0) };
        assert!(s.nearest_point(Point2::new(15.0, 3.0)).approx_eq(Point2::new(10.0, 0.0), 1e-12));
    }
}
