// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Diagnostics: an R2004 file made of the sections of `base`, some of them taken from
//! `other` instead (to find which section of a native file AutoCAD rejects).
//!
//! ```sh
//! cargo run --release -p draftwork-dwg --example dwg04mix -- base.dwg other.dwg out.dwg Header Classes
//! ```

use draftwork_dwg::native::write::r2004::{FileInfo, Section, container};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = std::fs::read(&a[1]).unwrap();
    let other = std::fs::read(&a[2]).unwrap();
    let sb = draftwork_dwg::native::container::read_sections(&base).unwrap();
    let so = draftwork_dwg::native::container::read_sections(&other).unwrap();
    let layout: [(&'static str, u32, bool); 8] = [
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
        .filter_map(|(name, id, compressed)| {
            // "Name=path": the section data from a raw file.
            let raw = a[4..].iter().find_map(|x| x.split_once('=').filter(|(n, _)| name.ends_with(*n)).map(|(_, p)| p.to_string()));
            if let Some(p) = raw {
                return Some(Section { name, id: *id, data: std::fs::read(p).unwrap(), compressed: *compressed });
            }
            let from_other = a[4..].iter().any(|x| name.ends_with(x.as_str()));
            let src = if from_other { &so } else { &sb };
            src.get(*name).map(|d| Section {
                name,
                id: *id,
                data: d.clone(),
                compressed: *compressed,
            })
        })
        .collect();
    let info = FileInfo {
        magic: base[..6].try_into().unwrap(),
        maintenance: base[0x0B],
        app_version: base[0x11],
        app_maintenance: base[0x12],
        codepage: 30,
    };
    std::fs::write(&a[3], container(&info, &sections)).unwrap();
}
