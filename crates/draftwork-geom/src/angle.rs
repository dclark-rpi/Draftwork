// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
use std::f64::consts::{PI, TAU};

/// Normalizes an angle into `[0, 2π)`.
pub fn normalize_angle(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU { 0.0 } else { r }
}

/// Counter-clockwise sweep from `start` to `end`, in `(0, 2π]`.
pub fn ccw_sweep(start: f64, end: f64) -> f64 {
    let s = normalize_angle(end - start);
    if s <= 1e-12 { TAU } else { s }
}

/// True if `a` lies on the counter-clockwise arc `start -> end` (ends included, with tolerance).
pub fn angle_in_arc(a: f64, start: f64, end: f64, tol: f64) -> bool {
    let sweep = ccw_sweep(start, end);
    let rel = normalize_angle(a - start);
    rel <= sweep + tol || rel >= TAU - tol
}

#[inline]
pub fn deg_to_rad(d: f64) -> f64 {
    d * PI / 180.0
}

#[inline]
pub fn rad_to_deg(r: f64) -> f64 {
    r * 180.0 / PI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_wraps() {
        let s = ccw_sweep(deg_to_rad(350.0), deg_to_rad(10.0));
        assert!((rad_to_deg(s) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn in_arc_wrapping() {
        assert!(angle_in_arc(0.0, deg_to_rad(350.0), deg_to_rad(10.0), 0.0));
        assert!(!angle_in_arc(PI, deg_to_rad(350.0), deg_to_rad(10.0), 0.0));
    }
}
