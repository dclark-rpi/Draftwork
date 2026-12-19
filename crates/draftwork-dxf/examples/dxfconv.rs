// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Converts/rewrites a DXF with Draftwork (read + write R2000).
//!
//! ```sh
//! cargo run --release -p draftwork-dxf --example dxfconv -- input.dxf output.dxf
//! ```

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("usage: dxfconv <input.dxf> <output.dxf>");
        std::process::exit(2);
    }
    let (d, rep) = draftwork_dxf::read_file(&a[1]).expect("read DXF");
    eprintln!("{}", rep.summary());
    draftwork_dxf::write_file(&d, &a[2]).expect("write DXF");
}
