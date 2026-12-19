// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Diagnostics: opens a drawing, loads its external references and saves it again as
//! AutoCAD 2018 (the contents of the references must not be written).
//!
//! ```sh
//! cargo run --release -p draftwork-dwg --example xrefload -- in.dwg out.dwg
//! ```

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut d, _, _) = draftwork_dwg::read_file(&a[1]).expect("read");
    let before = d.blocks().count();
    let t = std::time::Instant::now();
    println!("found, missing: {:?} in {:.2?}", draftwork_dwg::load_xrefs(&mut d), t.elapsed());
    for n in d.xrefs() {
        println!("{n}: {} entities", d.block(&n).map_or(0, |b| b.entities.len()));
    }
    println!("blocks {before} -> {}, modified {}", d.blocks().count(), d.modified);
    draftwork_dwg::write_native(&d, &a[2], draftwork_dwg::DwgVersion::R2018).expect("write");
}
