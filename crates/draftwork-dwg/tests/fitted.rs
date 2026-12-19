// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Fitted and splined polylines keep the vertices they were made from (their frame),
//! read and written in DXF and DWG. `tests/data/fitted_2018.dwg` was made with AutoCAD:
//! PEDIT Fit on 0,0 10,5 20,0 30,8 40,0; PEDIT Spline on 0,20 10,30 20,20 30,28 40,20
//! and on the closed 50,0 60,10 70,0 60,-10.

use draftwork_core::entity::{Polyline, PolyVertex};
use draftwork_core::geom::Point2;
use draftwork_core::{Document, Entity, EntityKind};
use draftwork_dwg::native::{Ver, read_document, write::write_version};

type Frames = Vec<(bool, bool, Vec<(f64, f64)>)>;

/// Closed, splined and the frame of every polyline with one.
fn frames(d: &Document) -> Frames {
    let mut v: Frames = d
        .entities()
        .filter_map(|e| match &e.kind {
            EntityKind::Polyline(p) => p.frame().map(|f| (p.closed, f.spline, f.vertices.iter().map(|v| (v.pos.x, v.pos.y)).collect())),
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.2[0].1.total_cmp(&b.2[0].1).then(a.2[0].0.total_cmp(&b.2[0].0)));
    v
}

fn pts(p: &[(f64, f64)]) -> Vec<(f64, f64)> {
    p.to_vec()
}

#[test]
fn autocad_frames_come_back() {
    let data = std::fs::read(format!("{}/tests/data/fitted_2018.dwg", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let d = read_document(&data).unwrap().0;
    let want: Frames = vec![
        (false, false, pts(&[(0.0, 0.0), (10.0, 5.0), (20.0, 0.0), (30.0, 8.0), (40.0, 0.0)])),
        (true, true, pts(&[(50.0, 0.0), (60.0, 10.0), (70.0, 0.0), (60.0, -10.0)])),
        (false, true, pts(&[(0.0, 20.0), (10.0, 30.0), (20.0, 20.0), (30.0, 28.0), (40.0, 20.0)])),
    ];
    assert_eq!(frames(&d), want);
    for ver in [Ver::R2000, Ver::R2004, Ver::R2018] {
        let r = read_document(&write_version(&d, ver).unwrap()).unwrap().0;
        assert_eq!(frames(&r), want, "{ver:?}");
    }
    let r = draftwork_dxf::read_bytes(draftwork_dxf::write_string(&d).as_bytes()).unwrap().0;
    assert_eq!(frames(&r), want);
}

#[test]
fn draftwork_frames_come_back() {
    let mut d = Document::new();
    for (spline, y) in [(false, 0.0), (true, 50.0)] {
        let mut p = Polyline::from_points(&[Point2::new(0.0, y), Point2::new(10.0, y + 10.0), Point2::new(20.0, y), Point2::new(30.0, y + 5.0)], false);
        p.vertices.iter_mut().for_each(|v: &mut PolyVertex| (v.start_width, v.end_width) = (0.5, 0.5));
        draftwork_commands::everyday::refit(&mut p, spline);
        d.add(Entity::new(p));
    }
    let want = frames(&d);
    assert_eq!(want.len(), 2);
    for ver in [Ver::R2000, Ver::R2018] {
        let r = read_document(&write_version(&d, ver).unwrap()).unwrap().0;
        assert_eq!(frames(&r), want, "{ver:?}");
    }
    let r = draftwork_dxf::read_bytes(draftwork_dxf::write_string(&d).as_bytes()).unwrap().0;
    assert_eq!(frames(&r), want);
}
