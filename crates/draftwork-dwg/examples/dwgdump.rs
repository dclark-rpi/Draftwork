// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Converts a DWG file to DXF with the native reader and prints statistics.
//!
//! ```sh
//! cargo run -p draftwork-dwg --example dwgdump -- drawing.dwg [out.dxf]
//! ```

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("DWG path");
    let data = std::fs::read(&path).expect("read");
    let (dxf, stats) = draftwork_dwg::native::to_dxf(&data).expect("native reader");
    println!("{stats:?}");
    if let Some(out) = args.next() {
        std::fs::write(&out, &dxf).expect("write");
    }
    match draftwork_dxf::read_bytes(dxf.as_bytes()) {
        Ok((_, report)) => println!("{}", report.summary()),
        Err(e) => println!("DXF error: {e}"),
    }
}
