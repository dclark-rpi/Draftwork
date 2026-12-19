// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Diagnostics: reads one or more DXF files, prints a summary and checks the round-trip.
//!
//! ```sh
//! cargo run --release -p draftwork-dxf --example dxfinfo -- file1.dxf file2.dxf
//! ```

use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: dxfinfo <file.dxf>...");
        std::process::exit(2);
    }
    for path in args {
        let t0 = Instant::now();
        match draftwork_dxf::read_file(&path) {
            Ok((doc, rep)) => {
                let ext = doc.extents();
                println!("{path}\n  {} ({:.0} ms)", rep.summary(), t0.elapsed().as_secs_f64() * 1000.0);
                for l in &doc.layouts {
                    let n = doc.block(&l.block).map(|b| b.entities.len()).unwrap_or(0);
                    println!("  layout \"{}\" [{}] {}x{} mm, {} objects", l.name, l.block, l.paper_width, l.paper_height, n);
                }
                println!(
                    "  extents: ({:.2}, {:.2}) - ({:.2}, {:.2})",
                    ext.min.x, ext.min.y, ext.max.x, ext.max.y
                );
                let t1 = Instant::now();
                let s = draftwork_dxf::write_string(&doc);
                match draftwork_dxf::read_bytes(s.as_bytes()) {
                    Ok((d2, _)) => println!(
                        "  round-trip: {} -> {} objects ({:.0} ms)",
                        doc.entity_count(),
                        d2.entity_count(),
                        t1.elapsed().as_secs_f64() * 1000.0
                    ),
                    Err(e) => println!("  round-trip FAILED: {e}"),
                }
            }
            Err(e) => println!("{path}\n  ERROR: {e}"),
        }
    }
}
