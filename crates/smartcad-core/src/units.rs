// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Drawing units (UNITS): how lengths, coordinates and angles are shown, and the drawing
//! limits (LIMITS).

use crate::dimension::{AngleUnit, DimStyle, LinearUnit};
use crate::document::Header;
use smartcad_geom::Point2;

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
}
