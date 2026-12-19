// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Object snaps (OSNAP).

use crate::document::Document;
use crate::geometry::SnapKind;
use draftwork_geom::{Affine2, BBox, Curve, Point2};

/// Active OSNAP modes (bit mask compatible with the OSMODE variable).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OsnapModes(pub u32);

impl OsnapModes {
    pub const ENDPOINT: u32 = 1;
    pub const MIDPOINT: u32 = 2;
    pub const CENTER: u32 = 4;
    pub const NODE: u32 = 8;
    pub const QUADRANT: u32 = 16;
    pub const INTERSECTION: u32 = 32;
    pub const INSERTION: u32 = 64;
    pub const PERPENDICULAR: u32 = 128;
    pub const TANGENT: u32 = 256;
    pub const NEAREST: u32 = 512;

    /// All modes with their (Italian) label, for menus.
    pub const ALL: [(u32, &'static str); 10] = [
        (Self::ENDPOINT, "Endpoint"),
        (Self::MIDPOINT, "Midpoint"),
        (Self::CENTER, "Center"),
        (Self::NODE, "Node"),
        (Self::QUADRANT, "Quadrant"),
        (Self::INTERSECTION, "Intersection"),
        (Self::INSERTION, "Insertion"),
        (Self::PERPENDICULAR, "Perpendicular"),
        (Self::TANGENT, "Tangent"),
        (Self::NEAREST, "Nearest"),
    ];

    /// AutoCAD-like default: endpoint, midpoint, center, intersection.
    pub fn autocad_default() -> Self {
        Self(Self::ENDPOINT | Self::MIDPOINT | Self::CENTER | Self::INTERSECTION)
    }

    pub fn has(self, flag: u32) -> bool {
        self.0 & flag != 0
    }

    pub fn toggle(&mut self, flag: u32) {
        self.0 ^= flag;
    }

    fn allows(self, kind: SnapKind) -> bool {
        let f = match kind {
            SnapKind::Endpoint => Self::ENDPOINT,
            SnapKind::Midpoint => Self::MIDPOINT,
            SnapKind::Center => Self::CENTER,
            SnapKind::Node => Self::NODE,
            SnapKind::Quadrant => Self::QUADRANT,
            SnapKind::Intersection => Self::INTERSECTION,
            SnapKind::Insertion => Self::INSERTION,
            SnapKind::Perpendicular => Self::PERPENDICULAR,
            SnapKind::Tangent => Self::TANGENT,
            SnapKind::Nearest => Self::NEAREST,
            SnapKind::Grid => 0,
        };
        self.has(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapHit {
    pub point: Point2,
    pub kind: SnapKind,
}

const MAX_INTERSECTION_CURVES: usize = 400;

impl Document {
    /// Finds the best snap point within `aperture` (world units) from the cursor.
    /// `base` is the last point (needed for perpendicular and tangent).
    pub fn find_snap(
        &self,
        cursor: Point2,
        aperture: f64,
        modes: OsnapModes,
        base: Option<Point2>,
    ) -> Option<SnapHit> {
        if modes.0 == 0 {
            return None;
        }
        let area = BBox::new(cursor, cursor).inflate(aperture);
        let ids = self.query(&area);
        let mut best: Option<(f64, SnapHit)> = None;
        let consider = |p: Point2, kind: SnapKind, best: &mut Option<(f64, SnapHit)>| {
            if !modes.allows(kind) || !p.is_finite() {
                return;
            }
            let d = p.distance(cursor);
            if d <= aperture && best.is_none_or(|(bd, _)| d < bd) {
                *best = Some((d, SnapHit { point: p, kind }));
            }
        };

        let mut curves: Vec<Curve> = Vec::new();
        for id in &ids {
            let Some(e) = self.entity(*id) else { continue };
            self.visit_world_kinds(e, &Affine2::IDENTITY, 0, &mut |k| {
                for (kind, p) in k.snap_points() {
                    consider(p, kind, &mut best);
                }
                for c in k.curves() {
                    if c.bbox().inflate(aperture).contains_point(cursor) {
                        curves.push(c);
                    }
                }
            });
        }

        if modes.has(OsnapModes::INTERSECTION) {
            let n = curves.len().min(MAX_INTERSECTION_CURVES);
            for i in 0..n {
                for j in (i + 1)..n {
                    for p in draftwork_geom::intersect::intersect(&curves[i], &curves[j], 1e-9) {
                        consider(p, SnapKind::Intersection, &mut best);
                    }
                }
            }
        }
        if let Some(b) = base {
            for c in &curves {
                if modes.has(OsnapModes::PERPENDICULAR) {
                    for p in c.perpendicular_foot(b) {
                        consider(p, SnapKind::Perpendicular, &mut best);
                    }
                }
                if modes.has(OsnapModes::TANGENT) {
                    for p in c.tangent_points(b) {
                        consider(p, SnapKind::Tangent, &mut best);
                    }
                }
            }
        }
        if best.is_none() && modes.has(OsnapModes::NEAREST) {
            let mut nb: Option<(f64, SnapHit)> = None;
            for c in &curves {
                let p = c.nearest_point(cursor);
                consider(p, SnapKind::Nearest, &mut nb);
            }
            best = nb;
        }
        best.map(|(_, h)| h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{Entity, Line};

    #[test]
    fn snaps_to_endpoint_and_intersection() {
        let mut d = Document::new();
        d.add(Entity::new(Line::new(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))));
        d.add(Entity::new(Line::new(Point2::new(0.0, 4.0), Point2::new(10.0, 4.0))));
        let m = OsnapModes::autocad_default();
        let h = d.find_snap(Point2::new(9.8, 9.9), 0.5, m, None).unwrap();
        assert_eq!(h.kind, SnapKind::Endpoint);
        let h = d.find_snap(Point2::new(4.1, 4.1), 0.5, m, None).unwrap();
        assert_eq!(h.kind, SnapKind::Intersection);
        assert!(h.point.approx_eq(Point2::new(4.0, 4.0), 1e-9));
    }

    #[test]
    fn perpendicular_from_base() {
        let mut d = Document::new();
        d.add(Entity::new(Line::new(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))));
        let m = OsnapModes(OsnapModes::PERPENDICULAR);
        let h = d.find_snap(Point2::new(3.2, 0.1), 0.5, m, Some(Point2::new(3.0, 5.0))).unwrap();
        assert!(h.point.approx_eq(Point2::new(3.0, 0.0), 1e-9));
    }
}
