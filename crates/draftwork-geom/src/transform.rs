// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
use crate::vec2::{Point2, Vec2};

/// 2D affine transform:
///
/// ```text
/// x' = a*x + c*y + tx
/// y' = b*x + d*y + ty
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine2 {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Default for Affine2 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine2 {
    pub const IDENTITY: Affine2 = Affine2 { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };

    pub fn translation(v: Vec2) -> Self {
        Self { tx: v.x, ty: v.y, ..Self::IDENTITY }
    }

    pub fn rotation(angle: f64) -> Self {
        let (s, c) = angle.sin_cos();
        Self { a: c, b: s, c: -s, d: c, tx: 0.0, ty: 0.0 }
    }

    pub fn scale(sx: f64, sy: f64) -> Self {
        Self { a: sx, b: 0.0, c: 0.0, d: sy, tx: 0.0, ty: 0.0 }
    }

    pub fn rotate_about(center: Point2, angle: f64) -> Self {
        Self::translation(-center).then(&Self::rotation(angle)).then(&Self::translation(center))
    }

    pub fn scale_about(center: Point2, s: f64) -> Self {
        Self::translation(-center).then(&Self::scale(s, s)).then(&Self::translation(center))
    }

    /// Mirror about the line through `p1` and `p2`.
    pub fn mirror(p1: Point2, p2: Point2) -> Self {
        let ang = p1.angle_to(p2);
        let (s, c) = (2.0 * ang).sin_cos();
        let refl = Self { a: c, b: s, c: s, d: -c, tx: 0.0, ty: 0.0 };
        Self::translation(-p1).then(&refl).then(&Self::translation(p1))
    }

    /// Composition: first `self`, then `next`.
    pub fn then(&self, next: &Affine2) -> Affine2 {
        let n = next;
        Affine2 {
            a: n.a * self.a + n.c * self.b,
            b: n.b * self.a + n.d * self.b,
            c: n.a * self.c + n.c * self.d,
            d: n.b * self.c + n.d * self.d,
            tx: n.a * self.tx + n.c * self.ty + n.tx,
            ty: n.b * self.tx + n.d * self.ty + n.ty,
        }
    }

    #[inline]
    pub fn apply(&self, p: Point2) -> Point2 {
        Point2::new(self.a * p.x + self.c * p.y + self.tx, self.b * p.x + self.d * p.y + self.ty)
    }

    /// Applies only the linear part (for vectors/directions).
    #[inline]
    pub fn apply_vec(&self, v: Vec2) -> Vec2 {
        Vec2::new(self.a * v.x + self.c * v.y, self.b * v.x + self.d * v.y)
    }

    pub fn determinant(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    /// True if the transform flips orientation (mirroring).
    pub fn is_mirroring(&self) -> bool {
        self.determinant() < 0.0
    }

    /// Average scale factor (exact for conformal transforms).
    pub fn scale_factor(&self) -> f64 {
        self.determinant().abs().sqrt()
    }

    /// True if the transform preserves shapes (rotation + uniform scale + mirror).
    pub fn is_conformal(&self, tol: f64) -> bool {
        let sx = Vec2::new(self.a, self.b).length();
        let sy = Vec2::new(self.c, self.d).length();
        let dot = self.a * self.c + self.b * self.d;
        (sx - sy).abs() <= tol * sx.max(1.0) && dot.abs() <= tol * sx.max(1.0) * sy.max(1.0)
    }

    /// Rotation angle of the transformed X axis.
    pub fn rotation_angle(&self) -> f64 {
        Vec2::new(self.a, self.b).angle()
    }

    pub fn inverse(&self) -> Option<Affine2> {
        let det = self.determinant();
        if det.abs() < 1e-300 {
            return None;
        }
        let inv = 1.0 / det;
        let a = self.d * inv;
        let b = -self.b * inv;
        let c = -self.c * inv;
        let d = self.a * inv;
        Some(Affine2 {
            a,
            b,
            c,
            d,
            tx: -(a * self.tx + c * self.ty),
            ty: -(b * self.tx + d * self.ty),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn rotate_about_center() {
        let t = Affine2::rotate_about(Point2::new(1.0, 1.0), FRAC_PI_2);
        let p = t.apply(Point2::new(2.0, 1.0));
        assert!(p.approx_eq(Point2::new(1.0, 2.0), 1e-12));
    }

    #[test]
    fn mirror_about_y_axis() {
        let t = Affine2::mirror(Point2::new(0.0, 0.0), Point2::new(0.0, 1.0));
        let p = t.apply(Point2::new(3.0, 2.0));
        assert!(p.approx_eq(Point2::new(-3.0, 2.0), 1e-12));
        assert!(t.is_mirroring());
    }

    #[test]
    fn inverse_roundtrip() {
        let t = Affine2::rotate_about(Point2::new(5.0, -2.0), 0.3).then(&Affine2::scale(2.0, 3.0));
        let p = Point2::new(7.0, 11.0);
        let q = t.inverse().unwrap().apply(t.apply(p));
        assert!(p.approx_eq(q, 1e-9));
    }
}
