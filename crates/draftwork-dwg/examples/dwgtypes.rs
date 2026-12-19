// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Diagnostics: decoding results per object type.
//!
//! ```sh
//! cargo run -p draftwork-dwg --example dwgtypes -- drawing.dwg
//! ```

use draftwork_dwg::native::{Ver, objects};
use std::collections::BTreeMap;

fn main() {
    let path = std::env::args().nth(1).expect("DWG path");
    let data = std::fs::read(&path).expect("read");
    let ver = Ver::from_magic(&data).unwrap();
    let s = draftwork_dwg::native::read_sections(
        &data,
        draftwork_dwg::native::Ver::from_magic(&data).unwrap(),
    )
    .unwrap();
    let map = objects::object_map(&s["AcDb:Handles"], ver);
    let classes = objects::classes(&s["AcDb:Classes"], ver, data[0x0B]);
    println!(
        "{} classes: {:?}",
        classes.len(),
        classes.iter().take(8).collect::<Vec<_>>()
    );
    let dec = objects::Decoder {
        ver,
        data: &s["AcDb:AcDbObjects"],
        classes,
    };
    let mut res: BTreeMap<u16, (usize, usize, usize)> = BTreeMap::new();
    for (h, off) in &map {
        let t = dec.type_at(*off).map(|t| t.0).unwrap_or(9999);
        let e = res.entry(t).or_default();
        match dec.decode(*off) {
            Ok(Some(_)) => e.0 += 1,
            Ok(None) => e.1 += 1,
            Err(_) => {
                if e.2 == 0 {
                    println!("first failure type {t} handle {h:X} offset {off}");
                }
                e.2 += 1
            }
        }
    }
    for (t, (ok, un, fail)) in res {
        println!("type {t:4}: ok {ok:5} unsupported {un:5} failed {fail:5}");
    }
}
