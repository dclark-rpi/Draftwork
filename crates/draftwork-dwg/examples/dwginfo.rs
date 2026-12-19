// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! DWG diagnostics: converts, reads and (optionally) saves again.
//!
//! ```sh
//! cargo run -p draftwork-dwg --example dwginfo -- file.dwg [output.dwg]
//! ```

use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let names: Vec<String> =
        draftwork_dwg::available_backends().iter().map(|b| b.name().to_string()).collect();
    println!("available backends: {names:?}");
    let Some(input) = args.first() else {
        eprintln!("usage: dwginfo <file.dwg> [output.dwg]");
        std::process::exit(2);
    };
    let t0 = Instant::now();
    match draftwork_dwg::read_file(input) {
        Ok((doc, rep, backend)) => {
            println!("{input}\n  [{backend}] {} ({:.1} s)", rep.summary(), t0.elapsed().as_secs_f64());
            if let Some(out) = args.get(1) {
                let t1 = Instant::now();
                match draftwork_dwg::write_file(&doc, out, Default::default()) {
                    Ok(b) => println!("  saved {out} with {b} ({:.1} s)", t1.elapsed().as_secs_f64()),
                    Err(e) => println!("  save FAILED: {e}"),
                }
            }
        }
        Err(e) => println!("{input}\n  ERROR: {e}"),
    }
}
