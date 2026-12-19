// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Diagnostics: rewrites the sections of an AutoCAD 2004 file with the native R2004
//! container (to check the container apart from the section contents).
//!
//! ```sh
//! cargo run --release -p draftwork-dwg --example dwg04rewrap -- in.dwg out.dwg
//! ```

use draftwork_dwg::native::write::r2004::{FileInfo, Section, container};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    let secs = draftwork_dwg::native::container::read_sections(&data).unwrap();
    // Stream order, ids and compression as AutoCAD writes them.
    let layout: [(&'static str, u32, bool); 12] = [
        ("AcDb:SummaryInfo", 9, false),
        ("AcDb:Preview", 10, false),
        ("AcDb:AppInfo", 11, false),
        ("AcDb:AppInfoHistory", 12, false),
        ("AcDb:RevHistory", 8, true),
        ("AcDb:AcDbObjects", 7, true),
        ("AcDb:ObjFreeSpace", 6, true),
        ("AcDb:Template", 5, true),
        ("AcDb:Handles", 4, true),
        ("AcDb:Classes", 3, true),
        ("AcDb:AuxHeader", 2, true),
        ("AcDb:Header", 1, true),
    ];
    let sections: Vec<Section> = layout
        .iter()
        // Sections named after the output path are left out.
        .filter(|(name, _, _)| !a[3..].iter().any(|x| name.ends_with(x.as_str())))
        .filter_map(|(name, id, compressed)| secs.get(*name).map(|d| Section { name, id: *id, data: d.clone(), compressed: *compressed }))
        .collect();
    let info = FileInfo { magic: data[..6].try_into().unwrap(), maintenance: data[0x0B], app_version: data[0x11], app_maintenance: data[0x12], codepage: u16::from_le_bytes([data[0x13], data[0x14]]) };
    let out = container(&info, &sections);
    std::fs::write(&a[2], &out).unwrap();
    println!("{} sections, {} bytes", sections.len(), out.len());
}
