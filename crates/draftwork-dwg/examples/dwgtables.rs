// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Lists the tables of a DWG (or DXF) file as Draftwork reads them.
//!
//! ```sh
//! cargo run -p draftwork-dwg --example dwgtables -- drawing.dwg
//! ```

fn main() {
    let path = std::env::args().nth(1).expect("path");
    let doc = if path.to_lowercase().ends_with(".dwg") {
        draftwork_dwg::read_file(&path).expect("read").0
    } else {
        draftwork_dxf::read_file(&path).expect("read").0
    };
    let all = doc.entities().chain(doc.blocks().flat_map(|b| b.entities.iter()));
    for e in all {
        let table = match &e.kind {
            draftwork_core::EntityKind::Table(t) => Some(t.clone()),
            _ => doc.table_of(e),
        };
        if let Some(t) = table {
            println!(
                "table at ({:.3}, {:.3}) rot {:.3} title {} text {:.3}\n  rows {:?}\n  cols {:?}",
                t.insert.x, t.insert.y, t.rotation, t.title, t.text_height, t.row_heights, t.col_widths
            );
            for r in 0..t.rows() {
                println!("  {:?}", (0..t.cols()).map(|c| t.cell(r, c)).collect::<Vec<_>>());
            }
        }
    }
}
