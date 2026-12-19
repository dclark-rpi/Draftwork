// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Closed splines of AutoCAD opened again (SPLINEDIT Open). The files of `tests/data`
//! were saved by AutoCAD 2022: `closed_splines_2018.dwg` has a spline by control
//! vertices 0,0 10,0 12,8 5,12 -3,6 closed by AutoCAD, and one by fit points closed;
//! `closed_spline_resaved_2018.dwg` is a drawing of Draftwork with a spline closed by
//! SPLINEDIT on 0,20 10,20 12,28 5,32 -3,26, opened and saved by AutoCAD.

use draftwork_commands::everyday2::opened_spline;
use draftwork_core::{Document, EntityKind, Spline};

fn splines(name: &str) -> Vec<Spline> {
    let (d, _, _): (Document, _, _) = draftwork_dwg::read_file(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    d.entities()
        .filter_map(|e| match &e.kind {
            EntityKind::Spline(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

fn rounded(s: &Spline) -> Vec<(f64, f64)> {
    s.control_points.iter().map(|p| ((p.x * 1e6).round() / 1e6, (p.y * 1e6).round() / 1e6)).collect()
}

#[test]
fn autocad_closed_splines_open_again() {
    let list = splines("closed_splines_2018.dwg");
    assert_eq!(list.len(), 2);
    let cv = list.iter().find(|s| s.fit_points.is_empty()).unwrap();
    assert_eq!(rounded(&opened_spline(cv).unwrap()), [(0.0, 0.0), (10.0, 0.0), (12.0, 8.0), (5.0, 12.0), (-3.0, 6.0)]);
    // Drawn as a curve: its points are not only the control points.
    assert!(draftwork_core::geometry::spline_points(cv).len() > 20);
    let fit = list.iter().find(|s| !s.fit_points.is_empty()).unwrap();
    let o = opened_spline(fit).unwrap();
    assert!(!o.closed && o.control_points.len() == 5);
}

#[test]
fn draftwork_closed_spline_rewritten_by_autocad_opens_again() {
    let list = splines("closed_spline_resaved_2018.dwg");
    let s = list.iter().find(|s| s.closed).unwrap();
    assert_eq!(rounded(&opened_spline(s).unwrap()), [(0.0, 20.0), (10.0, 20.0), (12.0, 28.0), (5.0, 32.0), (-3.0, 26.0)]);
}
