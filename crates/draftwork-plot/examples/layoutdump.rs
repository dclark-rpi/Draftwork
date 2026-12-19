// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Debug: prints the paper space entities of each layout.

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (doc, _) = draftwork_dxf::read_file(&a[1]).expect("read DXF");
    for l in &doc.layouts {
        println!("{} [{}] {}x{}", l.name, l.block, l.paper_width, l.paper_height);
        if let Some(b) = doc.block(&l.block) {
            for e in &b.entities {
                println!("  {:?}", e.kind);
            }
        }
    }
}
