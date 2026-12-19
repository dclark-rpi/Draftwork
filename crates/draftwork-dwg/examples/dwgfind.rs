// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Diagnostics: where a text appears in a DWG (raw bytes and decompressed sections,
//! 8-bit, UTF-16 and shifted by any number of bits).
//!
//! ```sh
//! cargo run --release -p draftwork-dwg --example dwgfind -- text file.dwg...
//! ```

use draftwork_dwg::native::{Ver, read_sections};

fn shifted(d: &[u8], s: usize) -> Vec<u8> {
    if s == 0 { d.to_vec() } else { d.windows(2).map(|w| w[0] << s | w[1] >> (8 - s)).collect() }
}

fn find(d: &[u8], text: &str, what: &str) {
    for (enc, pat) in [("8-bit", text.as_bytes().to_vec()), ("UTF-16", text.encode_utf16().flat_map(u16::to_le_bytes).collect())] {
        for s in 0..8 {
            let v = shifted(d, s);
            for (i, _) in v.windows(pat.len()).enumerate().filter(|(_, w)| w.eq_ignore_ascii_case(&pat)) {
                let around: String = v[i.saturating_sub(40)..(i + 60).min(v.len())].iter().filter(|b| (32..127).contains(*b)).map(|b| *b as char).collect();
                println!("  {what} {enc} at {i}+{s}: {around}");
            }
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for f in &a[1..] {
        println!("{f}");
        let d = std::fs::read(f).expect("read");
        find(&d, &a[0], "file");
        let Some(ver) = Ver::from_magic(&d).filter(|v| *v != Ver::R2000) else { continue };
        for (n, s) in read_sections(&d, ver).expect("sections") {
            find(&s, &a[0], &n);
        }
    }
}
