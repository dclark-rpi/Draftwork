//! What a DWG file has and the program does not read comes back when the drawing is
//! saved in the same version.

use smartcad_core::geom::{Affine2, Point2};
use smartcad_core::preserve::Preserved;
use smartcad_core::{Document, EntityKind};
use smartcad_dwg::native::{Ver, read_document, write::write_version};
use std::sync::Arc;

fn open(bytes: &[u8]) -> (Document, Arc<Preserved>) {
    let d = read_document(bytes).unwrap().0;
    let p = d.preserved.clone().expect("preserved");
    (d, p)
}

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// Root entries, with the size of what they name.
fn root(p: &Preserved) -> Vec<(String, usize)> {
    let mut v: Vec<_> = p.root.iter().filter_map(|(n, h)| Some((n.to_uppercase(), p.objects.get(h)?.handles.len()))).collect();
    v.sort();
    v
}

const FILES: [(&str, Ver); 4] = [
    ("image_2004.dwg", Ver::R2004),
    ("mline_tol_2013.dwg", Ver::R2013),
    ("mleader_table_2018.dwg", Ver::R2018),
    ("viewport_clip_2018.dwg", Ver::R2018),
];

#[test]
fn same_version() {
    for (file, ver) in FILES {
        let (d, p) = open(&sample(file));
        assert!(!p.root.is_empty(), "{file}");
        let (r, q) = open(&write_version(&d, ver).unwrap());
        assert_eq!(root(&q), root(&p), "{file}");
        assert_eq!(r.entities().count(), d.entities().count(), "{file}");
        // And once more from what was written.
        let (_, again) = open(&write_version(&r, ver).unwrap());
        assert_eq!(root(&again), root(&p), "{file}");
    }
}

#[test]
fn another_version_takes_nothing_along() {
    let (d, _) = open(&sample("mleader_table_2018.dwg"));
    let (r, _) = open(&write_version(&d, Ver::R2010).unwrap());
    assert_eq!(r.entities().count(), d.entities().count());
}

#[test]
fn edits_win_over_the_copies() {
    let (mut d, _) = open(&sample("mleader_table_2018.dwg"));
    let ids: Vec<_> = d.entities().map(|e| e.id).collect();
    d.transform_entities(&ids, &Affine2::translation(Point2::new(1000.0, 0.0)));
    let want = d.extents();
    let (r, _) = open(&write_version(&d, Ver::R2018).unwrap());
    let got = r.extents();
    assert!((got.min.x - want.min.x).abs() < 1e-6 && (got.max.x - want.max.x).abs() < 1e-6);
}

#[test]
fn invisible_objects() {
    let mut d = Document::new();
    let id = d.add(smartcad_core::Entity::new(smartcad_core::entity::Line { start: Point2::new(0.0, 0.0), end: Point2::new(5.0, 5.0) }));
    d.modify(id, |e| e.invisible = true);
    d.add(smartcad_core::Entity::new(smartcad_core::entity::Line { start: Point2::new(0.0, 0.0), end: Point2::new(9.0, 5.0) }));
    for ver in [Ver::R2000, Ver::R2004, Ver::R2010, Ver::R2013, Ver::R2018] {
        let r = read_document(&write_version(&d, ver).unwrap()).unwrap().0;
        let hidden: Vec<bool> = r.entities().filter(|e| matches!(e.kind, EntityKind::Line(_))).map(|e| e.invisible).collect();
        assert_eq!(hidden, [true, false], "{ver:?}");
    }
}
