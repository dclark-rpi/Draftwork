//! Parsing of typed coordinates (AutoCAD syntax).
//!
//! - `x,y`      absolute cartesian
//! - `@dx,dy`   relative to the last point
//! - `d<a`      absolute polar (angle in degrees)
//! - `@d<a`     relative polar
//! - `@`        last point
//! - `#x,y`     explicit absolute (dynamic input)

use smartcad_geom::{Point2, deg_to_rad};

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
