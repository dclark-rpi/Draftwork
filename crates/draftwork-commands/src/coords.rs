// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Parsing of typed coordinates (AutoCAD syntax).
//!
//! - `x,y`      absolute cartesian
//! - `@dx,dy`   relative to the last point
//! - `d<a`      absolute polar (angle in degrees)
//! - `@d<a`     relative polar
//! - `@`        last point
//! - `#x,y`     explicit absolute (dynamic input)
//! - `*x,y`     world coordinates, whatever the current UCS (`@*` relative)
//!
//! With a UCS (`parse_point_in`), coordinates and polar angles are along its axes.

use draftwork_geom::{Point2, deg_to_rad};

/// Parses a number, also accepting simple expressions such as `10+5` or `100/3`.
pub fn parse_number(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(v) = s.parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    // Simple binary expression (a op b), searched from the right to handle leading signs.
    for op in ['+', '-', '*', '/'] {
        if let Some(pos) = s[1..].rfind(op).map(|p| p + 1) {
            let (a, b) = (parse_number(&s[..pos])?, parse_number(&s[pos + 1..])?);
            let r = match op {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                _ => {
                    if b == 0.0 {
                        return None;
                    }
                    a / b
                }
            };
            return Some(r);
        }
    }
    None
}

/// Parses a point. `last` is the last entered point (for `@`).
pub fn parse_point(s: &str, last: Option<Point2>) -> Option<Point2> {
    parse_point_in(s, last, &draftwork_core::Ucs::WORLD)
}

/// Parses a point typed in the current UCS; the result is in world coordinates.
pub fn parse_point_in(s: &str, last: Option<Point2>, ucs: &draftwork_core::Ucs) -> Option<Point2> {
    let s = s.trim().replace(' ', "");
    let (relative, rest) = match s.strip_prefix('@') {
        Some(r) => (true, r.to_string()),
        None => (false, s.strip_prefix('#').unwrap_or(&s).to_string()),
    };
    // "*": world coordinates.
    let (world, body) = match rest.strip_prefix('*') {
        Some(b) => (true, b.to_string()),
        None => (false, rest),
    };
    let ucs = if world { draftwork_core::Ucs::WORLD } else { *ucs };
    let local = parse_plain(&format!("{}{}", if relative { "@" } else { "" }, body), relative.then_some(Point2::ZERO))?;
    Some(if relative {
        let d = ucs.dir_to_world(local - Point2::ZERO);
        last.unwrap_or(Point2::ZERO) + d
    } else {
        ucs.to_world(local)
    })
}

/// A point without UCS: absolute, or relative to `last`.
fn parse_plain(s: &str, last: Option<Point2>) -> Option<Point2> {
    let s = s.trim().replace(' ', "");
    let (relative, body) = if let Some(rest) = s.strip_prefix('@') {
        (true, rest.to_string())
    } else if let Some(rest) = s.strip_prefix('#') {
        (false, rest.to_string())
    } else {
        (false, s.clone())
    };
    let origin = if relative { last.unwrap_or(Point2::ZERO) } else { Point2::ZERO };
    if relative && body.is_empty() {
        return Some(origin);
    }
    if let Some((d, a)) = body.split_once('<') {
        let d = parse_number(d)?;
        let a = deg_to_rad(parse_number(a)?);
        return Some(origin.polar(a, d));
    }
    let parts: Vec<&str> = body.split(',').collect();
    if parts.len() == 2 || parts.len() == 3 {
        let x = parse_number(parts[0])?;
        let y = parse_number(parts[1])?;
        return Some(origin + Point2::new(x, y));
    }
    None
}

/// Evaluates an arithmetic expression (CAL): `+ - * / ^`, parentheses, unary minus,
/// `pi` and the functions sqrt, abs, sin, cos, tan, asin, acos, atan (degrees), ln,
/// log (base 10), exp, round. A comma is accepted as decimal separator.
pub fn eval_expr(s: &str) -> Option<f64> {
    let src: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).map(|c| if c == ',' { '.' } else { c }).collect();
    let mut p = ExprParser { s: &src, i: 0 };
    let v = p.sum()?;
    (p.i == src.len() && v.is_finite()).then_some(v)
}

struct ExprParser<'a> {
    s: &'a [char],
    i: usize,
}

impl ExprParser<'_> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        while let Some(c @ ('+' | '-')) = self.peek() {
            self.i += 1;
            let r = self.product()?;
            v = if c == '+' { v + r } else { v - r };
        }
        Some(v)
    }

    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        while let Some(c @ ('*' | '/')) = self.peek() {
            self.i += 1;
            let r = self.unary()?;
            v = if c == '*' { v * r } else { v / r };
        }
        Some(v)
    }

    /// Sign, then power: `-2^2` is `-(2^2)`; the exponent may be signed (`2^-1`).
    fn unary(&mut self) -> Option<f64> {
        match self.peek()? {
            '-' => {
                self.i += 1;
                Some(-self.unary()?)
            }
            '+' => {
                self.i += 1;
                self.unary()
            }
            _ => {
                let base = self.atom()?;
                if self.peek() == Some('^') {
                    self.i += 1;
                    let e = self.unary()?;
                    return Some(base.powf(e));
                }
                Some(base)
            }
        }
    }

    fn atom(&mut self) -> Option<f64> {
        let c = self.peek()?;
        if c == '(' {
            self.i += 1;
            let v = self.sum()?;
            (self.peek() == Some(')')).then(|| self.i += 1)?;
            return Some(v);
        }
        if c.is_ascii_digit() || c == '.' {
            let start = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                self.i += 1;
            }
            // Exponent (1e-3).
            if matches!(self.peek(), Some('e' | 'E')) && self.s.get(self.i + 1).is_some_and(|c| c.is_ascii_digit() || *c == '-' || *c == '+') {
                self.i += 2;
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.i += 1;
                }
            }
            return self.s[start..self.i].iter().collect::<String>().parse().ok();
        }
        if c.is_ascii_alphabetic() {
            let start = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_alphanumeric()) {
                self.i += 1;
            }
            let name: String = self.s[start..self.i].iter().collect::<String>().to_lowercase();
            if name == "pi" {
                return Some(std::f64::consts::PI);
            }
            (self.peek() == Some('(')).then(|| self.i += 1)?;
            let a = self.sum()?;
            (self.peek() == Some(')')).then(|| self.i += 1)?;
            let d = a.to_radians();
            return Some(match name.as_str() {
                "sqrt" => a.sqrt(),
                "abs" => a.abs(),
                "sin" => d.sin(),
                "cos" => d.cos(),
                "tan" => d.tan(),
                "asin" => a.asin().to_degrees(),
                "acos" => a.acos().to_degrees(),
                "atan" => a.atan().to_degrees(),
                "ln" => a.ln(),
                "log" => a.log10(),
                "exp" => a.exp(),
                "round" => a.round(),
                _ => return None,
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculator_expressions() {
        assert_eq!(eval_expr("2+3*4"), Some(14.0));
        assert_eq!(eval_expr("(2+3)*4"), Some(20.0));
        assert_eq!(eval_expr("2^3^2"), Some(512.0));
        assert_eq!(eval_expr("-2^2"), Some(-4.0));
        assert_eq!(eval_expr("2^-1"), Some(0.5));
        assert!((eval_expr("sin(30)").unwrap() - 0.5).abs() < 1e-12);
        assert!((eval_expr("sqrt(2)*sqrt(2)").unwrap() - 2.0).abs() < 1e-12);
        assert!((eval_expr("2*pi*10").unwrap() - 62.831853071795862).abs() < 1e-9);
        assert_eq!(eval_expr("12,5/5"), Some(2.5));
        assert_eq!(eval_expr("1e-3*1000"), Some(1.0));
        assert_eq!(eval_expr("2+"), None);
        assert_eq!(eval_expr("foo(2)"), None);
    }

    #[test]
    fn absolute_and_relative() {
        assert_eq!(parse_point("10,20", None), Some(Point2::new(10.0, 20.0)));
        assert_eq!(parse_point("@5,-5", Some(Point2::new(10.0, 20.0))), Some(Point2::new(15.0, 15.0)));
        assert_eq!(parse_point("@", Some(Point2::new(1.0, 2.0))), Some(Point2::new(1.0, 2.0)));
        assert_eq!(parse_point("1,2,3", None), Some(Point2::new(1.0, 2.0)));
    }

    #[test]
    fn polar() {
        let p = parse_point("@10<90", Some(Point2::new(1.0, 1.0))).unwrap();
        assert!(p.approx_eq(Point2::new(1.0, 11.0), 1e-9));
        let q = parse_point("10<180", None).unwrap();
        assert!(q.approx_eq(Point2::new(-10.0, 0.0), 1e-9));
    }

    #[test]
    fn numbers_and_expressions() {
        assert_eq!(parse_number("2.5"), Some(2.5));
        assert_eq!(parse_number("-3"), Some(-3.0));
        assert_eq!(parse_number("10+5"), Some(15.0));
        assert_eq!(parse_number("100/4"), Some(25.0));
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_point("abc", None), None);
    }

    #[test]
    fn points_typed_in_a_ucs() {
        let u = draftwork_core::Ucs { origin: Point2::new(100.0, 50.0), angle: std::f64::consts::FRAC_PI_2 };
        let near = |a: Point2, b: Point2| a.distance(b) < 1e-9;
        assert!(near(parse_point_in("10,0", None, &u).unwrap(), Point2::new(100.0, 60.0)));
        assert!(near(parse_point_in("10<90", None, &u).unwrap(), Point2::new(90.0, 50.0)));
        // Relative: along the axes of the UCS, from the last point.
        let last = Some(Point2::new(5.0, 5.0));
        assert!(near(parse_point_in("@10,0", last, &u).unwrap(), Point2::new(5.0, 15.0)));
        assert!(near(parse_point_in("@10<0", last, &u).unwrap(), Point2::new(5.0, 15.0)));
        // "*": world coordinates.
        assert!(near(parse_point_in("*10,0", None, &u).unwrap(), Point2::new(10.0, 0.0)));
        assert!(near(parse_point_in("@*10,0", last, &u).unwrap(), Point2::new(15.0, 5.0)));
    }
}
