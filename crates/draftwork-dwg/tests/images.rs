// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! IMAGE and WIPEOUT in the native reader. The files of `tests/data` were made with
//! AutoCAD in every version from 2000 to 2018: a wipeout 0,0 - 10,10 on layer
//! MASCHERE, a 64 x 32 pixel image ".\test.png" at 20,0 scaled 16 on layer IMMAGINI,
//! and a line.

use draftwork_core::entity::Image;
use draftwork_core::{Document, EntityKind};
use draftwork_core::geom::{Point2, Vec2};

fn read(name: &str) -> Document {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name);
    let data = std::fs::read(&path).unwrap();
    let (_, stats) = draftwork_dwg::native::to_dxf(&data).unwrap();
    assert_eq!(stats.failed, 0, "{name}: {stats:?}");
    assert!(stats.skipped_entities.is_empty(), "{name}: {stats:?}");
    draftwork_dwg::native::read_document(&data).unwrap().0
}

#[test]
fn images_and_wipeouts_of_every_version() {
    for v in ["2000", "2004", "2007", "2010", "2013", "2018"] {
        let doc = read(&format!("image_{v}.dwg"));
        let image: Vec<(&str, &Image)> = doc.entities().filter_map(|e| if let EntityKind::Image(i) = &e.kind { Some((e.layer.as_str(), i)) } else { None }).collect();
        assert_eq!(image.len(), 1, "{v}");
        let (layer, im) = image[0];
        assert_eq!(layer, "IMMAGINI", "{v}");
        assert_eq!(im.path, ".\\test.png", "{v}");
        assert_eq!((im.width, im.height), (64.0, 32.0), "{v}");
        assert!(im.insert.approx_eq(Point2::new(20.0, 0.0), 1e-9), "{v}");
        assert!((im.u - Vec2::new(0.25, 0.0)).length() < 1e-9 && (im.v - Vec2::new(0.0, 0.25)).length() < 1e-9, "{v}");
        assert!(!im.clipping, "{v}");
        assert_eq!((im.brightness, im.contrast, im.fade), (50, 50, 0), "{v}");
        // The wipeout is a mask polygon.
        let masks: Vec<(&str, &draftwork_core::entity::Hatch)> =
            doc.entities().filter_map(|e| if let EntityKind::Hatch(h) = &e.kind { Some((e.layer.as_str(), h)) } else { None }).collect();
        assert_eq!(masks.len(), 1, "{v}");
        let (layer, h) = masks[0];
        assert_eq!(layer, "MASCHERE", "{v}");
        assert_eq!(h.pattern, draftwork_core::render::WIPEOUT_PATTERN, "{v}");
        let mut pts: Vec<(i64, i64)> = h.loops[0].vertices.iter().map(|p| (p.pos.x.round() as i64, p.pos.y.round() as i64)).collect();
        pts.sort();
        assert_eq!(pts, vec![(0, 0), (0, 10), (10, 0), (10, 10)], "{v}");
    }
}
