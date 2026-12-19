// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Diagnostics: an AutoCAD 2004 file with one page recompressed by the native
//! compressor (everything else unchanged), to test the compressor alone.
//!
//! ```sh
//! cargo run --release -p draftwork-dwg --example dwg04probe -- in.dwg out.dwg [section map|page N]
//! ```

use draftwork_dwg::native::write::r2004::{checksum, compress, magic};

fn u32_at(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut d = std::fs::read(&a[1]).unwrap();
    let what = a.get(3).map(String::as_str).unwrap_or("sm");
    let m = magic(0x6C);
    let h: Vec<u8> = d[0x80..0xEC].iter().zip(&m).map(|(x, y)| x ^ y).collect();
    let pm_addr = u64::from_le_bytes(h[0x54..0x5C].try_into().unwrap()) as usize + 0x100;
    let sm_id = u32_at(&h, 0x5C);
    let pm = draftwork_dwg::native::container::decompress(&d[pm_addr + 20..pm_addr + 20 + u32_at(&d, pm_addr + 8) as usize], 0).unwrap();
    let mut addr = 0x100usize;
    let mut pages = vec![];
    for k in (0..pm.len()).step_by(8) {
        let (num, size) = (u32_at(&pm, k) as i32, u32_at(&pm, k + 4) as usize);
        pages.push((num, addr, size));
        addr += size;
    }
    if what == "sm" {
        let &(_, at, size) = pages.iter().find(|p| p.0 == sm_id as i32).unwrap();
        let comp_len = u32_at(&d, at + 8) as usize;
        let raw = draftwork_dwg::native::container::decompress(&d[at + 20..at + 20 + comp_len], 0).unwrap();
        let comp = compress(&raw);
        println!("section map: {} bytes, AutoCAD {} -> ours {}", raw.len(), comp_len, comp.len());
        let mut head = [0x4163_003Bu32, raw.len() as u32, comp.len() as u32, 2, 0];
        let hb: Vec<u8> = head.iter().flat_map(|v| v.to_le_bytes()).collect();
        head[4] = checksum(checksum(0, &hb), &comp);
        let mut page: Vec<u8> = head.iter().flat_map(|v| v.to_le_bytes()).collect();
        page.extend_from_slice(&comp);
        for v in [0x4163_003Bu32, 0, 0, 2, 0] {
            page.extend_from_slice(&v.to_le_bytes());
        }
        assert!(page.len() <= size, "does not fit");
        page.extend_from_slice(&magic(size - page.len()));
        d[at..at + size].copy_from_slice(&page);
    } else {
        // A data page: recompress its payload, keep its allocation.
        let n: i32 = what.parse().unwrap();
        let &(_, at, size) = pages.iter().find(|p| p.0 == n).unwrap();
        let mask = 0x4164_536Bu32 ^ at as u32;
        let mut ph: Vec<u32> = (0..8).map(|j| u32_at(&d, at + 4 * j) ^ mask).collect();
        let body = d[at + 32..at + 32 + ph[2] as usize].to_vec();
        let raw = draftwork_dwg::native::container::decompress(&body, 0x7400).unwrap();
        let comp = compress(&raw);
        println!("page {n}: {} bytes, AutoCAD {} -> ours {}", raw.len(), body.len(), comp.len());
        ph[2] = comp.len() as u32;
        ph[7] = checksum(0, &comp);
        ph[6] = 0;
        let hb: Vec<u8> = ph.iter().flat_map(|v| v.to_le_bytes()).collect();
        ph[6] = checksum(ph[7], &hb);
        let mut page: Vec<u8> = ph.iter().flat_map(|v| (v ^ mask).to_le_bytes()).collect();
        page.extend_from_slice(&comp);
        assert!(page.len() <= size, "does not fit");
        page.extend_from_slice(&magic(size - page.len()));
        d[at..at + size].copy_from_slice(&page);
        println!("(the section map still lists the AutoCAD data size of the page)");
    }
    std::fs::write(&a[2], &d).unwrap();
}
