//! Lists the tables of a DWG (or DXF) file as SmartCAD reads them.
//!
//! ```sh
//! cargo run -p smartcad-dwg --example dwgtables -- drawing.dwg
//! ```

fn main() {
    let path = std::env::args().nth(1).expect("path");
    let doc = if path.to_lowercase().ends_with(".dwg") {
        smartcad_dwg::read_file(&path).expect("read").0
    } else {
        smartcad_dxf::read_file(&path).expect("read").0
    };
    let all = doc.entities().chain(doc.blocks().flat_map(|b| b.entities.iter()));
    for e in all {
        if let smartcad_core::EntityKind::Table(t) = &e.kind {
            println!(
                "table at ({:.3}, {:.3}) rot {:.3} title {} text {:.3}\n  rows {:?}\n  cols {:?}",
                t.insert.x, t.insert.y, t.rotation, t.title, t.text_height, t.row_heights, t.col_widths
            );
            for r in 0..t.rows() {
                println!("  {:?}", (0..t.cols()).map(|c| t.cell(r, c)).collect::<Vec<_>>());
            }
        }
    }
    let leftover: Vec<_> = doc.blocks().filter(|b| b.name.to_uppercase().starts_with("*T")).map(|b| b.name.clone()).collect();
    println!("*T blocks left: {leftover:?}");
}
