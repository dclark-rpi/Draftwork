// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Extents of texts with an SHX font: measured on the glyphs, not estimated.

use draftwork_core::geom::{BBox, Point2};
use draftwork_core::style::TextStyle;
use draftwork_core::{Document, EntityKind, HAlign, Text};

/// A tiny "shapes 1.0" font: 'A' draws a 4x4 square and advances 8 units (cap
/// height 4), so at height 2 it is 4 wide.
fn tiny_font() -> Vec<u8> {
    let mut d = b"AutoCAD-86 shapes 1.0\r\n\x1a".to_vec();
    let info: &[u8] = b"TINY\0\x04\x00\x00\x00";
    let a: &[u8] = &[b'A', 0, 1, 0x44, 0x40, 0x4C, 0x48, 2, 0x80, 0];
    d.extend_from_slice(&0u16.to_le_bytes());
    d.extend_from_slice(&65u16.to_le_bytes());
    d.extend_from_slice(&2u16.to_le_bytes());
    for (num, def) in [(0u16, info), (65u16, a)] {
        d.extend_from_slice(&num.to_le_bytes());
        d.extend_from_slice(&(def.len() as u16).to_le_bytes());
    }
    d.extend_from_slice(info);
    d.extend_from_slice(a);
    d
}

fn doc_with_font() -> Document {
    let dir = std::env::temp_dir().join(format!("draftwork_shx_extents_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tinyext.shx"), tiny_font()).unwrap();
    draftwork_core::shx::add_search_path(dir);
    let mut doc = Document::new();
    doc.text_styles.insert(TextStyle { name: "Tiny".into(), font: "tinyext.shx".into(), height: 0.0, width_factor: 1.0, oblique: 0.0 });
    doc
}

fn add_text(doc: &mut Document, t: Text) -> BBox {
    let e = doc.new_entity(EntityKind::Text(t));
    let id = doc.add(e);
    doc.bbox_of(id)
}

#[test]
fn text_extents_follow_the_glyphs() {
    let mut doc = doc_with_font();
    // "AAA" at height 2: three advances of 4.
    let t = Text { style: "Tiny".into(), ..Text::new(Point2::new(10.0, 0.0), 2.0, "AAA") };
    let bb = add_text(&mut doc, t.clone());
    assert!((bb.width() - 12.0).abs() < 1e-9, "{bb:?}");
    assert!((bb.min.x - 10.0).abs() < 1e-9);
    // Width factor and right alignment.
    let r = Text { width_factor: 0.5, h_align: HAlign::Right, ..t.clone() };
    let bb = add_text(&mut doc, r);
    assert!((bb.width() - 6.0).abs() < 1e-9 && (bb.max.x - 10.0).abs() < 1e-9, "{bb:?}");
    // A point on the last character picks the text.
    let id = doc.query(&BBox::new(Point2::new(21.0, 1.0), Point2::new(21.0, 1.0)));
    assert!(!id.is_empty());
    // Without the font the estimate stays (Standard style).
    let s = Text::new(Point2::ZERO, 2.0, "AAA");
    let bb = add_text(&mut doc, s);
    assert!((bb.width() - 3.0 * 2.0 * draftwork_core::geometry::TEXT_CHAR_WIDTH).abs() < 1e-9);
}
