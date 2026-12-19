// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! # draftwork-geom
//!
//! 2D geometric primitives independent of the document model:
//! vectors, affine transforms, bounding boxes, arcs (also from *bulge*),
//! elementary curves with intersections and NURBS evaluation.
//!
//! All angles are in **radians**, measured counter-clockwise
//! from the positive X axis (AutoCAD/DXF convention).

pub mod angle;
pub mod arc;
pub mod bbox;
pub mod curve;
pub mod intersect;
pub mod spline;
pub mod transform;
pub mod triangulate;
pub mod vec2;

pub use angle::*;
pub use arc::*;
pub use bbox::BBox;
pub use curve::Curve;
pub use transform::Affine2;
pub use vec2::{Point2, Vec2};

/// General numeric tolerance.
pub const EPS: f64 = 1e-9;

/// Approximate comparison of two scalars.
#[inline]
pub fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}
