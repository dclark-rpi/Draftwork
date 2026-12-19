// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! What a DWG file has and the program does not read comes back when the drawing is
//! saved in the same version.

use draftwork_core::geom::{Affine2, Point2};
use draftwork_core::preserve::Preserved;
use draftwork_core::{Document, EntityKind};
use draftwork_dwg::native::{Ver, read_document, write::write_version};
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
    let id = d.add(draftwork_core::Entity::new(draftwork_core::entity::Line { start: Point2::new(0.0, 0.0), end: Point2::new(5.0, 5.0) }));
    d.modify(id, |e| e.invisible = true);
    d.add(draftwork_core::Entity::new(draftwork_core::entity::Line { start: Point2::new(0.0, 0.0), end: Point2::new(9.0, 5.0) }));
    for ver in [Ver::R2000, Ver::R2004, Ver::R2010, Ver::R2013, Ver::R2018] {
        let r = read_document(&write_version(&d, ver).unwrap()).unwrap().0;
        let hidden: Vec<bool> = r.entities().filter(|e| matches!(e.kind, EntityKind::Line(_))).map(|e| e.invisible).collect();
        assert_eq!(hidden, [true, false], "{ver:?}");
    }
}

#[test]
fn autocad_tables() {
    let (d, p) = open(&sample("mleader_table_2018.dwg"));
    assert_eq!(p.tables_read.len(), 1);
    let source = *p.tables_read.keys().next().unwrap();
    let id = d.entities().find(|e| e.source == source).unwrap().id;
    let table = |d: &Document, p: &Preserved| {
        let source = *p.tables_read.keys().next().expect("still a table");
        d.table_of(d.entities().find(|e| e.source == source).unwrap()).unwrap()
    };
    let t = table(&d, &p);
    // As it is, and moved.
    for by in [Point2::ZERO, Point2::new(250.0, -0.5)] {
        let mut d = d.clone();
        d.transform_entities(&[id], &Affine2::translation(by));
        let (r, q) = open(&write_version(&d, Ver::R2018).unwrap());
        let u = table(&r, &q);
        assert_eq!((u.cells.clone(), u.insert), (t.cells.clone(), t.insert + by));
        assert!(q.read.values().find(|o| o.place.is_some()).is_some_and(|o| o.handles.len() == p.read[&source].handles.len()));
    }
    // Other changes, and other versions: drawn by its block.
    let mut e = d.clone();
    e.transform_entities(&[id], &Affine2::rotation(0.3));
    for (d, ver) in [(&e, Ver::R2018), (&d, Ver::R2010), (&d, Ver::R2000)] {
        let r = read_document(&write_version(d, ver).unwrap()).unwrap().0;
        let found: Vec<_> = r.entities().filter_map(|e| r.table_of(e)).collect();
        assert_eq!(found.len(), 1, "{ver:?}");
        assert_eq!(found[0].cells, t.cells, "{ver:?}");
    }
}

#[test]
fn visibility_states() {
    use draftwork_core::dynamic::{Visibility, definition};
    use draftwork_core::{Block, Entity, entity::{Insert, Line}};
    let (mut d, p) = open(&sample("mleader_table_2018.dwg"));
    // A block with two states, as if it had been in the file.
    let mut b = Block::new("DYN", Point2::ZERO);
    b.source = 0x5000;
    for i in 0..2 {
        let mut e = Entity::new(Line { start: Point2::ZERO, end: Point2::new(5.0, i as f64) });
        (e.source, e.invisible) = (0x5001 + i, i == 1);
        b.entities.push(e);
    }
    d.insert_block(b);
    let mut p = (*p).clone();
    let v = Visibility { node: 7, name: "View".into(), point: [1.0, 2.0, 0.0], all: vec![0x5001, 0x5002], states: vec![("Top".into(), vec![0x5001]), ("Side è".into(), vec![0x5002])] };
    p.visibility.insert(0x5000, v);
    d.preserved = Some(Arc::new(p));
    d.begin("INSERT");
    let id = d.add(Entity::new(Insert::new("DYN", Point2::new(3.0, 4.0))));
    d.commit();
    let now = |d: &Document| d.visibility(d.entity(id).unwrap()).unwrap().2;
    assert_eq!(now(&d), Some(0));
    d.begin("PROPERTIES");
    assert!(d.set_visibility(id, "Side è"));
    d.commit();
    assert_eq!(now(&d), Some(1));
    assert!(!d.set_visibility(id, "Nothing"));
    let (r, q) = open(&write_version(&d, Ver::R2018).unwrap());
    let (block, source) = r.entities().find_map(|e| match &e.kind {
        EntityKind::Insert(i) if i.insert == Point2::new(3.0, 4.0) => Some((r.block(&i.block).unwrap().clone(), e.source)),
        _ => None,
    }).unwrap();
    assert_eq!(block.entities.iter().map(|e| e.invisible).collect::<Vec<_>>(), [true, false]);
    // It is a state of the block, and says which.
    assert_eq!(definition(&q, &block), Some(r.block("DYN").unwrap().source));
    let ext = &q.objects[&q.dictionaries[&source]];
    assert!(ext.handles.iter().any(|h| q.objects.contains_key(&h.1)));
    let state: Vec<u8> = "Side è".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let bits = |v: &[u8], n: usize| (0..n).map(|i| if v[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect::<String>();
    let text = bits(&state, state.len() * 8);
    assert!(q.objects.values().any(|o| o.typ == 79 && bits(&o.data, o.bits).contains(&text)));
    d.undo();
    assert_eq!(now(&d), Some(0));
}

#[test]
fn dynamic_parameters() {
    use draftwork_core::dynamic::{Act, Action, Graph, Kind, Param};
    use draftwork_core::entity::{Circle, Insert, Line};
    use draftwork_core::{Block, Entity};
    let (mut d, p) = open(&sample("mleader_table_2018.dwg"));
    // A door: its width stretches the line and moves the circle by half; it flips.
    let mut b = Block::new("DOOR", Point2::ZERO);
    b.source = 0x5000;
    let mut line = Entity::new(Line { start: Point2::ZERO, end: Point2::new(10.0, 0.0) });
    line.source = 0x5001;
    let mut circle = Entity::new(Circle { center: Point2::new(5.0, 2.0), radius: 1.0 });
    circle.source = 0x5002;
    b.entities = vec![line, circle];
    d.insert_block(b);
    let width = Param { node: 1, handle: 0x5010, kind: Kind::Linear, shown: true, name: "Width".into(), end: Point2::new(10.0, 0.0), ..Default::default() };
    let side = Param { node: 2, handle: 0x5011, kind: Kind::Flip, shown: true, name: "Side".into(), base: Point2::new(5.0, 0.0), end: Point2::new(5.0, 1.0), states: ["L".into(), "R".into()], ..Default::default() };
    let action = |node, param, objects: Vec<u64>, act| Action { node, param, objects, act };
    let actions = vec![
        action(3, 1, vec![0x5001], Act::Stretch { points: vec![(0x5001, vec![1])], params: vec![], times: 1.0, turn: 0.0 }),
        action(4, 1, vec![0x5002, 0x5011], Act::Move { times: 0.5, turn: 0.0 }),
        action(5, 2, vec![0x5001, 0x5002, 0x5010], Act::Flip),
    ];
    let mut p = (*p).clone();
    p.graphs.insert(0x5000, Graph { params: vec![width, side], actions });
    d.preserved = Some(Arc::new(p));
    let id = d.add(Entity::new(Insert::new("DOOR", Point2::ZERO)));
    // The grips: the end of the width, the flip between its points.
    {
        use draftwork_core::dynamic::GripKind;
        let e = d.entity(id).unwrap().clone();
        let grips = d.dynamic_grips(&e);
        assert_eq!(grips.len(), 2, "{grips:?}");
        assert!(matches!(grips[0].kind, GripKind::Linear { .. }) && grips[0].at.distance(Point2::new(10.0, 0.0)) < 1e-9);
        assert!(grips[1].kind == GripKind::Flip && grips[1].at.distance(Point2::new(5.0, 0.5)) < 1e-9);
        // Dragged to 14 (off the line too): 14, and its shape.
        assert_eq!(d.grip_value(&e, 1, Point2::new(14.0, 3.0)), Some(14.0));
        let shape = d.parameter_preview(&e, 1, 14.0);
        assert!(shape.iter().any(|x| matches!(&x.kind, EntityKind::Line(l) if l.end.distance(Point2::new(14.0, 0.0)) < 1e-9)));
        // Behind its base, the width would be negative: no value.
        assert_eq!(d.grip_value(&e, 1, Point2::new(-3.0, 0.0)), None);
    }
    let shape = |d: &Document| {
        let EntityKind::Insert(i) = &d.entity(id).unwrap().kind else { panic!() };
        let e = &d.block(&i.block).unwrap().entities;
        let (EntityKind::Line(l), EntityKind::Circle(c)) = (&e[0].kind, &e[1].kind) else { panic!() };
        (l.start, l.end, c.center)
    };
    let near = |a: (Point2, Point2, Point2), b: [(f64, f64); 3]| [a.0, a.1, a.2].iter().zip(b).all(|(p, q)| p.distance(Point2::new(q.0, q.1)) < 1e-9);
    assert!(d.set_parameter(id, 1, 16.0));
    assert!(near(shape(&d), [(0.0, 0.0), (16.0, 0.0), (8.0, 2.0)]), "{:?}", shape(&d));
    // The flip is about the axis, that the width has moved.
    assert!(d.set_parameter(id, 2, 1.0));
    assert!(near(shape(&d), [(16.0, 0.0), (0.0, 0.0), (8.0, 2.0)]), "{:?}", shape(&d));
    let values: Vec<f64> = d.parameters(d.entity(id).unwrap()).iter().map(|p| p.value).collect();
    assert_eq!(values, [16.0, 1.0]);
    assert!(!d.set_parameter(id, 1, 0.0) && !d.set_parameter(id, 9, 1.0));
    assert!(d.set_parameter(id, 2, 0.0) && d.set_parameter(id, 1, 10.0));
    assert!(near(shape(&d), [(0.0, 0.0), (10.0, 0.0), (5.0, 2.0)]), "{:?}", shape(&d));
}

/// Unread entities of AutoCAD 2000 files: a box and a region in the model, a polygon mesh
/// and a polyface mesh with their vertices, a box inside a block; and an insert with an
/// attribute (AutoCAD 2000 inserts name only their first and last attribute).
#[test]
fn autocad_2000_keeps_what_is_not_read() {
    let (d, p) = open(&sample("solids_2000.dwg"));
    let unread = |p: &Preserved| p.entities.values().map(Vec::len).sum::<usize>();
    let attributes = |d: &Document| -> Vec<String> {
        d.entities()
            .filter_map(|e| match &e.kind {
                EntityKind::Insert(i) => Some(i.attributes.iter().map(|a| a.text.value.clone())),
                _ => None,
            })
            .flatten()
            .collect()
    };
    assert_eq!(unread(&p), 5);
    assert_eq!(attributes(&d), ["X1"]);
    let (r, q) = open(&write_version(&d, Ver::R2000).unwrap());
    assert_eq!(unread(&q), 5);
    assert_eq!(root(&q), root(&p));
    assert_eq!(attributes(&r), ["X1"]);
    // And once more from what was written.
    let (_, again) = open(&write_version(&r, Ver::R2000).unwrap());
    assert_eq!(unread(&again), 5);
}

/// 3D faces are read as closed polylines: untouched, they come back as the faces they
/// were, with their Z, in the model and inside blocks (one sloped face in each).
#[test]
fn faces_keep_their_z() {
    for (file, ver) in [("face3d_2000.dwg", Ver::R2000), ("face3d_2004.dwg", Ver::R2004)] {
        let faces = |p: &Preserved| {
            let mut v: Vec<Vec<u8>> = p.read.values().filter(|o| o.typ == 28).map(|o| o.data.clone()).collect();
            v.sort();
            v
        };
        let (d, p) = open(&sample(file));
        assert_eq!(faces(&p).len(), 2, "{file}");
        let (r, q) = open(&write_version(&d, ver).unwrap());
        assert_eq!(faces(&q), faces(&p), "{file}");
        let (_, again) = open(&write_version(&r, ver).unwrap());
        assert_eq!(faces(&again), faces(&p), "{file}");
    }
}
