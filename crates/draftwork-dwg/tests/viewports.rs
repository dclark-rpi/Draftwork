// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Clipped viewports and layers frozen in a viewport, read from an AutoCAD 2018 file
//! (a polygonal viewport with the layer MASCHERE frozen, a viewport clipped by a
//! circle), then written and read back in every version.

use draftwork_core::{Document, EntityKind, Viewport};

fn viewports(doc: &Document) -> Vec<Viewport> {
    let mut out: Vec<Viewport> = doc
        .blocks()
        .flat_map(|b| b.entities.iter())
        .chain(doc.entities())
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(v) if v.id > 1 => Some(v.clone()),
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.center.x.total_cmp(&b.center.x));
    out
}

fn check(doc: &Document, what: &str) {
    let v = viewports(doc);
    let clipped: Vec<&Viewport> = v.iter().filter(|v| v.clip.is_some()).collect();
    assert_eq!(clipped.len(), 2, "{what}: {v:?}");
    // The polygon: 5 vertices, MASCHERE frozen in it only.
    let poly = clipped[0].clip.as_ref().unwrap();
    assert_eq!(poly.len(), 5, "{what}");
    assert!(poly.iter().any(|p| (p.x - 80.0).abs() < 1e-6 && (p.y - 160.0).abs() < 1e-6), "{what}: {poly:?}");
    assert_eq!(clipped[0].frozen_layers.iter().map(|s| s.to_uppercase()).collect::<Vec<_>>(), ["MASCHERE"], "{what}");
    // The circle: many vertices, all at 50 from (300, 150).
    let circle = clipped[1].clip.as_ref().unwrap();
    assert!(circle.len() > 16, "{what}");
    assert!(circle.iter().all(|p| ((p.x - 300.0).hypot(p.y - 150.0) - 50.0).abs() < 0.05), "{what}");
    assert!(clipped[1].frozen_layers.is_empty(), "{what}");
}

#[test]
fn clipped_viewports_and_frozen_layers() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/viewport_clip_2018.dwg");
    let (doc, _) = draftwork_dwg::native::read_document(&std::fs::read(path).unwrap()).unwrap();
    check(&doc, "read");
    let (back, _) = draftwork_dxf::read_bytes(draftwork_dxf::write_string(&doc).as_bytes()).unwrap();
    check(&back, "dxf");
    use draftwork_dwg::native::Ver;
    for ver in [Ver::R2000, Ver::R2004, Ver::R2010, Ver::R2013, Ver::R2018] {
        let bytes = draftwork_dwg::native::write::write_version(&doc, ver).unwrap();
        let (back, _) = draftwork_dwg::native::read_document(&bytes).unwrap();
        check(&back, &format!("{ver:?}"));
    }
}
