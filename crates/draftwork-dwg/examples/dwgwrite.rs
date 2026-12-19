// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Converts a DXF (or DWG) file to an AutoCAD 2000 DWG with the native writer
//! (another version with `DRAFTWORK_DWG_VERSION` = 2004, 2010, 2013 or 2018).
//!
//! ```sh
//! cargo run -p draftwork-dwg --example dwgwrite -- drawing.dxf out.dwg [internal.dxf]
//! ```

fn main() {
    let mut args = std::env::args().skip(1);
    let input = args.next().expect("input path");
    let out = args.next().expect("output DWG path");
    let doc = if input.to_lowercase().ends_with(".dwg") {
        draftwork_dwg::read_file(&input).expect("read DWG").0
    } else {
        draftwork_dxf::read_file(&input).expect("read DXF").0
    };
    use draftwork_dwg::native::Ver;
    let ver = match std::env::var("DRAFTWORK_DWG_VERSION").as_deref() {
        Ok("2004") => Ver::R2004,
        Ok("2010") => Ver::R2010,
        Ok("2013") => Ver::R2013,
        Ok("2018") => Ver::R2018,
        _ if std::env::var_os("DRAFTWORK_DWG_2004").is_some() => Ver::R2004,
        _ => Ver::R2000,
    };
    let bytes = draftwork_dwg::native::write::write_version(&doc, ver).expect("native writer");
    std::fs::write(&out, &bytes).expect("write");
    println!("{out}: {} bytes", bytes.len());
    if let Some(dxf) = args.next() {
        std::fs::write(dxf, draftwork_dxf::write_string(&doc)).expect("write DXF");
    }
}
