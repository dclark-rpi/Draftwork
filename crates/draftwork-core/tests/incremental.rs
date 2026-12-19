// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Change log of the document and the spatial index kept up to date with it.

use draftwork_core::geom::{BBox, Point2};
use draftwork_core::spatial::SpatialIndex;
use draftwork_core::{Document, Line};

fn line(doc: &mut Document, x: f64, y: f64) -> draftwork_core::EntityId {
    let e = doc.new_entity(Line::new(Point2::new(x, y), Point2::new(x + 5.0, y + 3.0)));
    doc.add(e)
}

/// The index updated with the change log answers as one rebuilt from scratch.
fn check(doc: &Document) {
    let fresh = SpatialIndex::build(doc);
    for area in [
        BBox::new(Point2::new(-10.0, -10.0), Point2::new(1000.0, 1000.0)),
        BBox::new(Point2::new(0.0, 0.0), Point2::new(20.0, 20.0)),
        BBox::new(Point2::new(300.0, 100.0), Point2::new(500.0, 400.0)),
        BBox::new(Point2::new(2000.0, 2000.0), Point2::new(2100.0, 2100.0)),
    ] {
        let mut a = doc.query(&area);
        let mut b = fresh.query(&area);
        a.sort();
        b.sort();
        assert_eq!(a, b, "{area:?}");
    }
}

#[test]
fn change_log_names_the_edited_entities() {
    let mut doc = Document::new();
    let a = line(&mut doc, 0.0, 0.0);
    let r0 = doc.revision();
    let b = line(&mut doc, 10.0, 0.0);
    doc.modify(a, |e| e.kind.transform(&draftwork_core::geom::Affine2::translation(draftwork_core::geom::Vec2::new(1.0, 0.0))));
    let mut ids = doc.changes_since(r0).unwrap();
    ids.sort();
    assert_eq!(ids, {
        let mut v = vec![a, b];
        v.sort();
        v
    });
    assert_eq!(doc.changes_since(doc.revision()), Some(vec![]));
    // A layer change is not limited to some entities.
    let r1 = doc.revision();
    doc.set_layer(draftwork_core::Layer::new("WALLS"));
    assert_eq!(doc.changes_since(r1), None);
    // A clone is another document.
    assert_ne!(doc.clone().uid(), doc.uid());
}

#[test]
fn spatial_index_follows_the_edits() {
    let mut doc = Document::new();
    let mut ids = vec![];
    for i in 0..400 {
        ids.push(line(&mut doc, (i % 20) as f64 * 25.0, (i / 20) as f64 * 25.0));
    }
    check(&doc);
    // Modified: moved far away and back.
    doc.begin("move");
    for id in ids.iter().step_by(7) {
        doc.modify(*id, |e| e.kind.transform(&draftwork_core::geom::Affine2::translation(draftwork_core::geom::Vec2::new(2000.0, 2000.0))));
    }
    doc.commit();
    check(&doc);
    // Added at the end.
    for i in 0..30 {
        line(&mut doc, 310.0 + i as f64, 120.0);
    }
    check(&doc);
    // Removed.
    doc.begin("erase");
    for id in ids.iter().step_by(11) {
        doc.erase(*id);
    }
    doc.commit();
    check(&doc);
    // Undo puts them back in the middle of the drawing order; redo removes them.
    doc.undo();
    check(&doc);
    doc.redo();
    check(&doc);
    doc.undo();
    doc.undo();
    check(&doc);
}
