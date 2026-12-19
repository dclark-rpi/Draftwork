// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Writes a sample drawing with two paper space layouts, a table, a leader and a
//! block with an attribute (used
//! to validate the written DXF with AutoCAD).
//!
//! ```sh
//! cargo run -p draftwork-dxf --example layouts -- output.dxf
//! ```

use draftwork_core::entity::{AttDef, Circle, Insert, Layout, Leader, Line, MText, Table, Text, Viewport};
use draftwork_core::{Block, Document, Entity};
use draftwork_geom::Point2;

fn main() {
    let out = std::env::args().nth(1).expect("output path");
    let mut d = Document::new();
    d.add(Entity::new(Line::new(Point2::new(0.0, 0.0), Point2::new(100.0, 50.0))));
    d.add(Entity::new(Circle { center: Point2::new(50.0, 25.0), radius: 10.0 }));
    let mut t = Table::new(Point2::new(120.0, 60.0), 3, 2, 8.0, 30.0, 3.0);
    *t.cell_mut(0, 0).unwrap() = "Parts".into();
    *t.cell_mut(1, 0).unwrap() = "Item".into();
    *t.cell_mut(1, 1).unwrap() = "Qty".into();
    d.add(Entity::new(t));
    let text = MText::new(Point2::new(82.0, 40.0), 3.0, "Hole");
    d.add(Entity::new(Leader { vertices: vec![Point2::new(60.0, 25.0), Point2::new(75.0, 40.0), Point2::new(81.0, 40.0)], arrow: true, arrow_size: 2.5, style: "Standard".into(), spline: false, text: Some(text), text_props: None }));
    let mut part = Block::new("PART", Point2::ZERO);
    part.entities.push(Entity::new(Circle { center: Point2::ZERO, radius: 5.0 }));
    part.entities.push(Entity::new(AttDef::new(Point2::new(6.0, 0.0), 2.5, "CODE", "Part code", "A1")));
    let mut ins = Insert::new("PART", Point2::new(150.0, 20.0));
    ins.attributes = part.attributes_for(&ins, &[("CODE".into(), "B7".into())]);
    d.insert_block(part);
    d.add(Entity::new(ins));
    for (block, text, vp_w, vp_h) in [("*Paper_Space", "Sheet A", 380.0, 250.0), ("*Paper_Space0", "Sheet B", 180.0, 250.0)] {
        let mut b = Block::new(block, Point2::ZERO);
        b.entities.push(Entity::new(Viewport { center: Point2::new(20.0 + vp_w / 2.0, 20.0 + vp_h / 2.0), width: vp_w, height: vp_h, view_center: Point2::new(50.0, 25.0), view_height: 80.0, id: 2, ..Default::default() }));
        b.entities.push(Entity::new(Text::new(Point2::new(20.0, 10.0), 3.5, text)));
        d.insert_block(b);
    }
    d.layouts = vec![
        Layout { name: "Sheet A".into(), block: "*Paper_Space".into(), paper_width: 420.0, paper_height: 297.0, tab_order: 1 },
        Layout { name: "Sheet B".into(), block: "*Paper_Space0".into(), paper_width: 210.0, paper_height: 297.0, tab_order: 2 },
    ];
    draftwork_dxf::write_file(&d, &out).expect("write");
}
