// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! MLINE (with its MLINESTYLE) and TOLERANCE in the native reader and writer. The
//! files of `tests/data` were made with AutoCAD 2000 to 2018: an open multiline
//! 0,0 40,0 40,20 and a closed one at scale 4 on layer MULTI, two tolerances on
//! layer TOLL; `mline_tol_2018.dxf` is AutoCAD's DXF export of the same drawing.

use draftwork_core::entity::{MLine, Tolerance};
use draftwork_core::{Document, EntityKind};

fn data(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

fn read(name: &str) -> Document {
    let bytes = std::fs::read(data(name)).unwrap();
    let (_, stats) = draftwork_dwg::native::to_dxf(&bytes).unwrap();
    assert_eq!(stats.failed, 0, "{name}: {stats:?}");
    assert!(stats.skipped_entities.is_empty(), "{name}: {stats:?}");
    draftwork_dwg::native::read_document(&bytes).unwrap().0
}

/// Multilines and tolerances with their layers.
type Parts = (Vec<(String, MLine)>, Vec<(String, Tolerance)>);

fn parts(doc: &Document) -> Parts {
    let mut m = vec![];
    let mut t = vec![];
    for e in doc.entities() {
        match &e.kind {
            EntityKind::MLine(x) => m.push((e.layer.clone(), x.clone())),
            EntityKind::Tolerance(x) => t.push((e.layer.clone(), x.clone())),
            _ => {}
        }
    }
    (m, t)
}

fn same_mline(a: &MLine, b: &MLine, what: &str) {
    assert_eq!((a.closed, a.justification, a.vertices.len()), (b.closed, b.justification, b.vertices.len()), "{what}");
    assert!((a.scale - b.scale).abs() < 1e-9, "{what}");
    assert_eq!(a.style.name, b.style.name, "{what}");
    assert_eq!(a.style.elements.len(), b.style.elements.len(), "{what}");
    for (x, y) in a.style.elements.iter().zip(&b.style.elements) {
        assert!((x.offset - y.offset).abs() < 1e-9 && x.color == y.color, "{what}");
    }
    for (x, y) in a.vertices.iter().zip(&b.vertices) {
        assert!(x.pos.approx_eq(y.pos, 1e-9), "{what}");
        assert!((x.dir - y.dir).length() < 1e-9 && (x.miter - y.miter).length() < 1e-9, "{what}");
        assert_eq!(x.params.len(), y.params.len(), "{what}");
        for (p, q) in x.params.iter().zip(&y.params) {
            assert!(p.len() == q.len() && p.iter().zip(q).all(|(u, v)| (u - v).abs() < 1e-9), "{what}");
        }
    }
}

fn same(a: &Document, b: &Document, what: &str) {
    let (ma, ta) = parts(a);
    let (mb, tb) = parts(b);
    assert_eq!((ma.len(), ta.len()), (2, 2), "{what}");
    assert_eq!((mb.len(), tb.len()), (2, 2), "{what}");
    for ((la, x), (lb, y)) in ma.iter().zip(&mb) {
        assert_eq!(la, lb, "{what}");
        same_mline(x, y, what);
    }
    for ((la, x), (lb, y)) in ta.iter().zip(&tb) {
        assert_eq!(la, lb, "{what}");
        assert_eq!((&x.text, &x.style), (&y.text, &y.style), "{what}");
        assert!(x.insert.approx_eq(y.insert, 1e-9) && (x.direction - y.direction).length() < 1e-9, "{what}");
    }
}

#[test]
fn every_version_reads_as_the_dxf_export() {
    let (reference, _) = draftwork_dxf::read_file(data("mline_tol_2018.dxf")).unwrap();
    let (m, t) = parts(&reference);
    assert_eq!(m[1].1.scale, 4.0);
    assert!(m[1].1.closed && !m[0].1.closed);
    assert_eq!(t[0].1.text, "{\\Fgdt;j}%%v{\\Fgdt;n}0.05{\\Fgdt;m}%%vA%%vB");
    for v in ["2000", "2004", "2007", "2010", "2013", "2018"] {
        same(&read(&format!("mline_tol_{v}.dwg")), &reference, v);
    }
}

#[test]
fn native_writer_keeps_them() {
    let doc = read("mline_tol_2018.dwg");
    use draftwork_dwg::native::Ver;
    for ver in [Ver::R2000, Ver::R2004, Ver::R2010, Ver::R2013, Ver::R2018] {
        let bytes = draftwork_dwg::native::write::write_version(&doc, ver);
        let (back, _) = draftwork_dwg::native::read_document(&bytes.unwrap()).unwrap();
        same(&back, &doc, "written");
    }
    // And through DXF.
    let (back, _) = draftwork_dxf::read_bytes(draftwork_dxf::write_string(&doc).as_bytes()).unwrap();
    same(&back, &doc, "dxf");
}
