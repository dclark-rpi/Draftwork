// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Tables rebuilt from the drawing of an AutoCAD table block.

use draftwork_core::Table;
use draftwork_core::geom::Point2;

fn p(x: f64, y: f64) -> Point2 {
    Point2::new(x, y)
}

/// Lines of a grid with its top-left corner at the origin; `title` leaves the
/// inner column lines out of the first row.
fn grid(cols: &[f64], rows: &[f64], title: bool) -> Vec<[Point2; 2]> {
    let (w, h): (f64, f64) = (cols.iter().sum(), rows.iter().sum());
    let mut v = vec![];
    let mut y = 0.0;
    v.push([p(0.0, 0.0), p(w, 0.0)]);
    for r in rows {
        y -= r;
        v.push([p(0.0, y), p(w, y)]);
    }
    let mut x = 0.0;
    v.push([p(0.0, 0.0), p(0.0, -h)]);
    for (i, c) in cols.iter().enumerate() {
        x += c;
        let top = if title && i + 1 < cols.len() { -rows[0] } else { 0.0 };
        v.push([p(x, top), p(x, -h)]);
    }
    v
}

#[test]
fn plain_grid() {
    let lines = grid(&[10.0, 20.0], &[5.0, 5.0, 5.0], false);
    let texts = vec![
        (p(5.0, -2.5), "A".to_string(), 2.0, 0.0),
        (p(20.0, -7.5), "{\\fArial|b1;B}".to_string(), 2.0, 0.0),
        (p(1.0, -14.0), "C".to_string(), 2.0, 0.0),
    ];
    let t = Table::from_grid(&lines, &texts).unwrap();
    assert!(!t.title);
    assert_eq!(t.col_widths, vec![10.0, 20.0]);
    assert_eq!(t.row_heights, vec![5.0, 5.0, 5.0]);
    assert_eq!((t.insert.x, t.insert.y), (0.0, 0.0));
    assert_eq!(t.cell(0, 0), "A");
    assert_eq!(t.cell(1, 1), "B");
    assert_eq!(t.cell(2, 0), "C");
    assert_eq!(t.text_height, 2.0);
}

#[test]
fn title_row_goes_to_the_first_cell() {
    let lines = grid(&[10.0, 10.0, 10.0], &[6.0, 4.0], true);
    let texts = vec![(p(15.0, -3.0), "Title".to_string(), 3.0, 0.0), (p(25.0, -8.0), "x".to_string(), 1.5, 0.0)];
    let t = Table::from_grid(&lines, &texts).unwrap();
    assert!(t.title);
    assert_eq!(t.cell(0, 0), "Title");
    assert_eq!(t.cell(1, 2), "x");
    // The text height is the one of the data cells.
    assert_eq!(t.text_height, 1.5);
}

#[test]
fn rotated_grid_without_texts() {
    let a = 40f64.to_radians();
    let lines: Vec<[Point2; 2]> = grid(&[8.0, 4.0], &[3.0, 3.0], false).iter().map(|[x, y]| [x.rotate(a), y.rotate(a)]).collect();
    let t = Table::from_grid(&lines, &[]).unwrap();
    assert!((t.rotation - a).abs() < 1e-9, "{}", t.rotation);
    assert!(t.insert.length() < 1e-9);
    assert!((t.col_widths[0] - 8.0).abs() < 1e-9 && (t.col_widths[1] - 4.0).abs() < 1e-9);
    assert!(t.row_heights.iter().all(|h| (h - 3.0).abs() < 1e-9));
}

#[test]
fn no_grid() {
    assert!(Table::from_grid(&[[p(0.0, 0.0), p(5.0, 5.0)]], &[]).is_none());
    assert!(Table::from_grid(&[], &[]).is_none());
}
