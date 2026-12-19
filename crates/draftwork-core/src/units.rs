// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Drawing units (UNITS): how lengths, coordinates and angles are shown, and the drawing
//! limits (LIMITS).

use crate::dimension::{AngleUnit, DimStyle, LinearUnit};
use crate::document::Header;
use draftwork_geom::{Point2, Vec2};

/// A user coordinate system in the plane of the drawing (UCS): its origin and the
/// direction of its X axis, in world coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Ucs {
    pub origin: Point2,
    /// Angle of the X axis from the world X axis (radians, counterclockwise).
    pub angle: f64,
}

impl Ucs {
    pub const WORLD: Ucs = Ucs { origin: Point2::ZERO, angle: 0.0 };

    pub fn is_world(&self) -> bool {
        self.origin == Point2::ZERO && self.angle == 0.0
    }

    /// A point given in this UCS, in world coordinates.
    pub fn to_world(&self, p: Point2) -> Point2 {
        self.origin + Vec2::new(p.x, p.y).rotate(self.angle)
    }

    /// A world point in this UCS.
    pub fn to_ucs(&self, p: Point2) -> Point2 {
        let v = (p - self.origin).rotate(-self.angle);
        Point2::new(v.x, v.y)
    }

    /// A displacement given along the axes of this UCS, in world directions.
    pub fn dir_to_world(&self, v: Vec2) -> Vec2 {
        v.rotate(self.angle)
    }

    /// The X and Y directions (world) of the axes.
    pub fn axes(&self) -> (Vec2, Vec2) {
        (Vec2::from_angle(self.angle), Vec2::from_angle(self.angle + std::f64::consts::FRAC_PI_2))
    }

    /// From the UCSORG, UCSXDIR and UCSYDIR of a file: only one in the plane of the
    /// drawing and not mirrored is kept, others are the world.
    pub fn from_axes(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Ucs {
        let (lx, ly) = (x[0].hypot(x[1]), y[0].hypot(y[1]));
        let planar = x[2].abs() < 1e-9 && y[2].abs() < 1e-9 && origin[2].abs() < 1e-9 && lx > 1e-12 && ly > 1e-12;
        // Y must be X turned counterclockwise by 90 degrees.
        if !planar || ((x[0] * y[1] - x[1] * y[0]) / (lx * ly) - 1.0).abs() > 1e-6 {
            return Ucs::WORLD;
        }
        let angle = x[1].atan2(x[0]);
        Ucs { origin: Point2::new(origin[0], origin[1]), angle: if angle.abs() < 1e-12 { 0.0 } else { angle } }
    }
}

/// Insertion units (INSUNITS): code and name.
pub const INSERTION_UNITS: [(i16, &str); 21] = [
    (0, "Unitless"),
    (1, "Inches"),
    (2, "Feet"),
    (3, "Miles"),
    (4, "Millimeters"),
    (5, "Centimeters"),
    (6, "Meters"),
    (7, "Kilometers"),
    (8, "Microinches"),
    (9, "Mils"),
    (10, "Yards"),
    (11, "Angstroms"),
    (12, "Nanometers"),
    (13, "Microns"),
    (14, "Decimeters"),
    (15, "Decameters"),
    (16, "Hectometers"),
    (17, "Gigameters"),
    (18, "Astronomical units"),
    (19, "Light years"),
    (20, "Parsecs"),
];

/// The formats of the lengths (LUNITS 1 to 5) and of the angles (AUNITS 0 to 3).
pub const LENGTH_TYPES: [LinearUnit; 5] = [LinearUnit::Architectural, LinearUnit::Decimal, LinearUnit::Engineering, LinearUnit::Fractional, LinearUnit::Scientific];
pub const ANGLE_TYPES: [AngleUnit; 4] = [AngleUnit::Degrees, AngleUnit::DegMinSec, AngleUnit::Gradians, AngleUnit::Radians];

/// A formatter with what dimensions use, set to the units of the drawing.
fn style(h: &Header) -> DimStyle {
    let mut s = DimStyle::iso25("units");
    s.decimal_separator = '.';
    s.zero_suppression = 0;
    s.angle_unit = AngleUnit::from_code(h.aunits as i64);
    s.angle_decimals = Some(h.auprec.clamp(0, 8) as usize);
    s.decimals = h.luprec.clamp(0, 8) as usize;
    s
}

impl Header {
    /// The unit of the lengths.
    pub fn length_unit(&self) -> LinearUnit {
        LinearUnit::from_code(self.lunits as i64)
    }

    /// A length in the units of the drawing.
    pub fn format_length(&self, v: f64) -> String {
        let s = style(self);
        // Architectural and engineering lengths are in inches; negative ones keep their sign.
        let text = s.format_number(v.abs(), self.length_unit(), s.decimals, 0, 0.0);
        if v < 0.0 && text.chars().any(|c| c != '0' && c.is_ascii_digit()) { format!("-{text}") } else { text }
    }

    /// An area: in decimal numbers (square units), with the precision of the lengths.
    pub fn format_area(&self, v: f64) -> String {
        format!("{:.*}", self.luprec.clamp(0, 8) as usize, v)
    }

    /// An angle (radians) in the units of the drawing, with the zeros of its precision, as
    /// AutoCAD shows it: 45.0, 45d0'0", 50.0g, 0.79r.
    pub fn format_angle(&self, rad: f64) -> String {
        let p = self.auprec.clamp(0, 8) as usize;
        match AngleUnit::from_code(self.aunits as i64) {
            AngleUnit::Degrees => format!("{:.*}", p, rad.to_degrees()),
            AngleUnit::Gradians => format!("{:.*}g", p, rad.to_degrees() * 400.0 / 360.0),
            AngleUnit::Radians => format!("{:.*}r", p, rad),
            AngleUnit::DegMinSec => style(self).format_angle(rad.to_degrees()).replace('°', "d"),
        }
    }

    /// A point in the units of the drawing.
    pub fn format_point(&self, p: Point2) -> String {
        format!("{}, {}", self.format_length(p.x), self.format_length(p.y))
    }

    /// A world point as it is shown: in the current UCS, in the units of the drawing.
    pub fn format_ucs_point(&self, p: Point2) -> String {
        self.format_point(self.ucs.to_ucs(p))
    }

    /// The name of the insertion units.
    pub fn insertion_units_name(&self) -> &'static str {
        INSERTION_UNITS.iter().find(|u| u.0 == self.insunits).map_or("Unitless", |u| u.1)
    }

    /// False when the limits are checked and the point is outside them (LIMCHECK).
    pub fn within_limits(&self, p: Point2) -> bool {
        let eps = 1e-9 * (1.0 + self.limmax.x.abs().max(self.limmax.y.abs()));
        !self.limcheck || (p.x >= self.limmin.x - eps && p.x <= self.limmax.x + eps && p.y >= self.limmin.y - eps && p.y <= self.limmax.y + eps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_angles() {
        let mut h = Header::default();
        assert_eq!(h.format_length(12.5), "12.5000");
        h.luprec = 2;
        assert_eq!(h.format_point(Point2::new(-3.0, 7.256)), "-3.00, 7.26");
        h.lunits = 4;
        h.luprec = 3;
        assert_eq!(h.format_length(18.5), "1'-6 1/2\"");
        h.lunits = 1;
        h.luprec = 2;
        assert_eq!(h.format_length(1250.0), "1.25E+03");
        h.auprec = 1;
        assert_eq!(h.format_angle(std::f64::consts::FRAC_PI_4), "45.0");
        h.aunits = 2;
        assert_eq!(h.format_angle(std::f64::consts::FRAC_PI_2), "100.0g");
    }

    #[test]
    fn limits() {
        let mut h = Header::default();
        assert!(h.within_limits(Point2::new(1e9, -5.0)));
        h.limcheck = true;
        assert!(h.within_limits(Point2::new(10.0, 10.0)));
        assert!(!h.within_limits(Point2::new(-1.0, 10.0)));
        assert!(!h.within_limits(Point2::new(10.0, 500.0)));
    }

    #[test]
    fn ucs_turned_and_moved() {
        let u = Ucs { origin: Point2::new(100.0, 50.0), angle: std::f64::consts::FRAC_PI_2 };
        // X of the UCS is the world Y.
        assert!(u.to_world(Point2::new(10.0, 0.0)).distance(Point2::new(100.0, 60.0)) < 1e-9);
        assert!(u.to_world(Point2::new(0.0, 10.0)).distance(Point2::new(90.0, 50.0)) < 1e-9);
        assert!(u.to_ucs(Point2::new(90.0, 50.0)).distance(Point2::new(0.0, 10.0)) < 1e-9);
        let mut h = Header::default();
        h.ucs = u;
        assert_eq!(h.format_ucs_point(Point2::new(100.0, 60.0)), "10.0000, 0.0000");
        // From a file: in the plane, mirrored, out of the plane.
        let f = Ucs::from_axes([100.0, 50.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]);
        assert!(f.origin == u.origin && (f.angle - u.angle).abs() < 1e-12);
        assert!(Ucs::from_axes([0.0; 3], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]).is_world());
        assert!(Ucs::from_axes([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]).is_world());
    }
}
