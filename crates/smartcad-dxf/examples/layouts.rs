//! Writes a sample drawing with two paper space layouts (used to validate the
//! LAYOUT objects with AutoCAD).
//!
//! ```sh
//! cargo run -p smartcad-dxf --example layouts -- output.dxf
//! ```

use smartcad_core::entity::{Circle, Layout, Line, Text, Viewport};
use smartcad_core::{Block, Document, Entity};
use smartcad_geom::Point2;

fn main() {
    let out = std::env::args().nth(1).expect("output path");
    let mut d = Document::new();
    d.add(Entity::new(Line::new(Point2::new(0.0, 0.0), Point2::new(100.0, 50.0))));
    d.add(Entity::new(Circle { center: Point2::new(50.0, 25.0), radius: 10.0 }));
    for (block, text, vp_w, vp_h) in [("*Paper_Space", "Sheet A", 380.0, 250.0), ("*Paper_Space0", "Sheet B", 180.0, 250.0)] {
        let mut b = Block::new(block, Point2::ZERO);
        b.entities.push(Entity::new(Viewport { center: Point2::new(20.0 + vp_w / 2.0, 20.0 + vp_h / 2.0), width: vp_w, height: vp_h, view_center: Point2::new(50.0, 25.0), view_height: 80.0, id: 2 }));
        b.entities.push(Entity::new(Text::new(Point2::new(20.0, 10.0), 3.5, text)));
        d.insert_block(b);
    }
    d.layouts = vec![
        Layout { name: "Sheet A".into(), block: "*Paper_Space".into(), paper_width: 420.0, paper_height: 297.0, tab_order: 1 },
        Layout { name: "Sheet B".into(), block: "*Paper_Space0".into(), paper_width: 210.0, paper_height: 297.0, tab_order: 2 },
    ];
    smartcad_dxf::write_file(&d, &out).expect("write");
}
