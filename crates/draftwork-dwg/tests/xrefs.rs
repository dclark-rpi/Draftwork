// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! External references: kept by DXF and every DWG version, read from the folder of the
//! drawing, never written with their contents.

use draftwork_core::entity::{Insert, Line};
use draftwork_core::geom::Point2;
use draftwork_core::xref::Xref;
use draftwork_core::{Block, Document, Entity};
use draftwork_dwg::native::Ver;
use draftwork_dwg::native::write::write_version;

fn xref(name: &str, path: &str, overlay: bool) -> Block {
    let mut b = Block::new(name, Point2::ZERO);
    b.xref = Some(Xref { path: path.into(), overlay, unloaded: false, loaded: false });
    b
}

fn part(y: f64, refs: &[(&str, &str)]) -> Document {
    let mut d = Document::new();
    d.add(Entity::new(Line::new(Point2::new(0.0, y), Point2::new(10.0, y))));
    for (n, p) in refs {
        d.insert_block(xref(n, p, false));
        d.add(Entity::new(Insert::new(n, Point2::ZERO)));
    }
    d
}

#[test]
fn references_are_kept_and_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let save = |name: &str, d: &Document| std::fs::write(dir.path().join(name), write_version(d, Ver::R2000).unwrap()).unwrap();
    // a -> b -> a: the circle is not followed. The path of b is of another computer.
    save("a.dwg", &part(1.0, &[("b", "Z:\\elsewhere\\b.dwg")]));
    save("b.dwg", &part(2.0, &[("a", "a.dwg")]));
    let mut host = part(0.0, &[("a", ".\\a.dwg"), ("lost", "lost.dwg")]);
    host.insert_block(xref("over", "b.dwg", true));
    let mut off = xref("off", "a.dwg", false);
    off.xref.as_mut().unwrap().unloaded = true;
    host.insert_block(off);
    let check = |d: &Document, what: &str| {
        let get = |n: &str| d.block(n).and_then(|b| b.xref.clone()).unwrap_or_else(|| panic!("{what}: {n}"));
        assert_eq!((get("a").path.as_str(), get("lost").path.as_str()), (".\\a.dwg", "lost.dwg"), "{what}");
        assert!(get("off").unloaded && !get("a").unloaded && !get("off").loaded, "{what}");
        assert!(d.block("off").unwrap().entities.is_empty(), "{what}");
        assert!(get("over").overlay && !get("a").overlay, "{what}");
        assert!(d.block("a").unwrap().entities.is_empty(), "{what}");
        assert_eq!(d.entity_count(), 3, "{what}");
        assert!(!d.blocks().any(|b| b.name.contains('|')) && !d.layers.iter().any(|l| l.name.contains('|')), "{what}");
    };
    host.file_path = Some(dir.path().join("host.dwg"));
    for round in ["plain", "loaded"] {
        check(&draftwork_dxf::read_bytes(draftwork_dxf::write_string(&host).as_bytes()).unwrap().0, &format!("dxf {round}"));
        for v in [Ver::R2000, Ver::R2004, Ver::R2010, Ver::R2013, Ver::R2018] {
            let back = draftwork_dwg::native::read_document(&write_version(&host, v).unwrap()).unwrap().0;
            check(&back, &format!("{v:?} {round}"));
        }
        let modified = host.modified;
        let (found, missing) = draftwork_dwg::load_xrefs(&mut host);
        assert_eq!((found, missing), (vec!["a".to_string(), "over".to_string()], vec!["lost".to_string()]));
        assert_eq!(host.modified, modified);
        // a: its line and the insert of b; the a inside b stays a placeholder.
        assert_eq!(host.block("a").unwrap().entities.len(), 2);
        assert!((host.extents().max.y - 2.0).abs() < 5.0 && host.block("a|b").is_some());
    }
    assert!(draftwork_dwg::xref_file("lost.dwg", host.file_path.as_deref()).is_none());
}

#[test]
fn relative_paths_follow_the_drawing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for d in ["one/refs", "two"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(root.join("one/refs/a.dwg"), b"x").unwrap();
    std::fs::write(root.join("one/b.dwg"), b"x").unwrap();
    let mut d = part(0.0, &[("a", "refs\\a.dwg"), ("b", "b.dwg"), ("lost", ".\\lost.dwg")]);
    d.file_path = Some(root.join("one/host.dwg"));
    draftwork_dwg::rebase_xrefs(&mut d, &root.join("two/host.dwg"));
    let path = |d: &Document, n: &str| d.block(n).unwrap().xref.clone().unwrap().path;
    assert_eq!((path(&d, "a").as_str(), path(&d, "b").as_str(), path(&d, "lost").as_str()), ("..\\one\\refs\\a.dwg", "..\\one\\b.dwg", ".\\lost.dwg"));
    d.file_path = Some(root.join("two/host.dwg"));
    assert!(draftwork_dwg::xref_file(&path(&d, "a"), d.file_path.as_deref()).is_some());
    draftwork_dwg::rebase_xrefs(&mut d, &root.join("one/host.dwg"));
    assert_eq!((path(&d, "a").as_str(), path(&d, "b").as_str()), (".\\refs\\a.dwg", ".\\b.dwg"));
}
