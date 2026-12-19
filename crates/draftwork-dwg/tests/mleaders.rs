// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Multileaders stay multileaders in every DWG version and in DXF, also when moved.

use draftwork_core::geom::{Affine2, Point2};
use draftwork_core::mleader::MLeaderData;
use draftwork_core::{Document, EntityKind};
use draftwork_dwg::native::{Ver, read_document, write::write_version};

fn leaders(d: &Document) -> Vec<MLeaderData> {
    d.entities()
        .filter_map(|e| match &e.kind {
            EntityKind::Insert(i) => i.mleader.as_ref().map(|m| (**m).clone()),
            _ => None,
        })
        .collect()
}

/// The groups written by every version, with numbers rounded.
fn plain(m: &MLeaderData) -> Vec<(i32, String)> {
    m.placed()
        .into_iter()
        // Values only newer files have (an empty size in every line, code 40).
        .filter(|(c, v)| !(*c == 40 && v.trim().parse() == Ok(0.0)))
        .filter(|(c, _)| ![270, 272, 273, 271, 295, 170, 171, 92, 93, 340, 341, 94, 345].contains(c))
        .map(|(c, v)| match v.trim().parse::<f64>() {
            Ok(f) => (c, format!("{:.6}", f + 0.0).replace("-0.000000", "0.000000")),
            Err(_) => (c, v),
        })
        .collect()
}

#[test]
fn kept_and_moved() {
    for file in ["mleader_table_2000.dwg", "mleader_table_2007.dwg", "mleader_table_2018.dwg"] {
        let bytes = std::fs::read(format!("{}/tests/data/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut d = read_document(&bytes).unwrap().0;
        let first = leaders(&d);
        assert!(!first.is_empty(), "{file}");
        assert!(!d.mleader_styles.is_empty() && !d.dropped.keys().any(|k| k.contains("leader")), "{file} {:?}", d.dropped);
        let ids: Vec<_> = d.entities().filter(|e| matches!(&e.kind, EntityKind::Insert(i) if i.mleader.is_some())).map(|e| e.id).collect();
        d.transform_entities(&ids, &Affine2::translation(Point2::new(100.0, -50.0)));
        let moved = leaders(&d);
        assert_ne!(plain(&moved[0]), plain(&first[0]));
        let check = |r: &Document, what: &str| {
            let got = leaders(r);
            assert_eq!(got.len(), moved.len(), "{file} {what}");
            for (a, b) in got.iter().zip(&moved) {
                assert_eq!(plain(a), plain(b), "{file} {what}");
            }
            assert_eq!(r.mleader_styles.len(), d.mleader_styles.len(), "{file} {what}");
        };
        for v in [Ver::R2000, Ver::R2004, Ver::R2010, Ver::R2013, Ver::R2018] {
            if let Some(dir) = std::env::var_os("DRAFTWORK_OUT") {
                std::fs::write(std::path::Path::new(&dir).join(format!("moved_{v:?}_{file}")), write_version(&d, v).unwrap()).unwrap();
            }
            check(&read_document(&write_version(&d, v).unwrap()).unwrap().0, &format!("{v:?}"));
        }
        check(&draftwork_dxf::read_bytes(draftwork_dxf::write_string(&d).as_bytes()).unwrap().0, "dxf");
    }
}
