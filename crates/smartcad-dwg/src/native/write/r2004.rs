// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! R2004 file container (AC1018) for the native writer: encrypted file header,
//! data section pages (masked headers, checksums, LZ77 compression), section map
//! and section page map, as described in chapter 4 of the ODA specification and
//! as AutoCAD lays them out.

/// A data section to write.
pub struct Section {
    pub name: &'static str,
    /// Section id: the section map lists the sections by descending id.
    pub id: u32,
    pub data: Vec<u8>,
    /// Compressed sections are split into 0x7400 byte pages; the others are
    /// written in one page as large as the data rounded up to 0x80.
    pub compressed: bool,
}

/// Values of the first 0x80 bytes of the file.
pub struct FileInfo {
    /// Version string: AC1018 (2004), AC1024 (2010), AC1027 (2013), AC1032 (2018).
    pub magic: [u8; 6],
    pub maintenance: u8,
    pub app_version: u8,
    pub app_maintenance: u8,
    pub codepage: u16,
}

const PAGE: usize = 0x7400;
const DATA_PAGE: u32 = 0x4163_043B;
const SECTION_MAP: u32 = 0x4163_003B;
const PAGE_MAP: u32 = 0x4163_0E3B;

/// The magic byte sequence (LCG with seed 1) used to encrypt the file header and
/// to fill the gaps between pages.
pub fn magic(n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n);
    let mut seed: u32 = 1;
    for _ in 0..n {
        seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
        out.push((seed >> 16) as u8);
    }
    out
}

/// Section page checksum (chapter 4.2).
pub fn checksum(seed: u32, data: &[u8]) -> u32 {
    let (mut s1, mut s2) = (seed & 0xFFFF, seed >> 16);
    for chunk in data.chunks(0x15B0) {
        for &b in chunk {
            s1 += b as u32;
            s2 += s1;
        }
        s1 %= 0xFFF1;
        s2 %= 0xFFF1;
    }
    (s2 << 16) | (s1 & 0xFFFF)
}

/// CRC-32 (the usual polynomial, as zlib computes it).
pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

// ------------------------------------------------------------------ LZ77

/// A run length after the first byte: 0 bytes add 0xFF each, then the rest.
fn long_value(out: &mut Vec<u8>, mut v: usize) {
    debug_assert!(v >= 1);
    while v > 0xFF {
        out.push(0);
        v -= 0xFF;
    }
    out.push(v as u8);
}

/// Literal length of 4 or more bytes (the shorter runs go into the opcodes).
fn literal_length(out: &mut Vec<u8>, n: usize) {
    if n <= 0x12 {
        out.push((n - 3) as u8);
    } else {
        out.push(0);
        long_value(out, n - 0x12);
    }
}

/// Compresses with the R2004 LZ77 variant (chapter 4.7): greedy matches found
/// with a hash chain.
pub fn compress(src: &[u8]) -> Vec<u8> {
    let n = src.len();
    let mut out = Vec::with_capacity(n / 2 + 16);
    // Literal bytes waiting to be written, and where they start.
    let mut lit_start = 0usize;
    // Position in `out` of the last opcode, whose low 2 bits can carry 1-3 literals.
    let mut last_op: Option<usize> = None;
    let mut head = vec![usize::MAX; 1 << 15];
    let mut prev = vec![usize::MAX; n];
    let hash = |i: usize| ((src[i] as usize) << 10 ^ (src[i + 1] as usize) << 5 ^ src[i + 2] as usize) & 0x7FFF;
    let mut i = 0usize;
    // The stream must start with at least 4 literals (or an opcode): matches are
    // searched from position 4 on.
    let flush = |out: &mut Vec<u8>, last_op: Option<usize>, from: usize, to: usize| {
        let count = to - from;
        if count == 0 {
            return;
        }
        match last_op {
            Some(op) if count <= 3 => out[op] |= count as u8,
            _ => literal_length(out, count),
        }
        out.extend_from_slice(&src[from..to]);
    };
    while i + 3 <= n {
        let h = hash(i);
        let mut best = (0usize, 0usize);
        if i >= 4 {
            let mut cand = head[h];
            let mut tries = 0;
            while cand != usize::MAX && tries < 32 {
                let dist = i - cand;
                if dist > 0x7FFE {
                    break;
                }
                let mut l = 0;
                while i + l < n && src[cand + l] == src[i + l] && l < 0x4000 {
                    l += 1;
                }
                // AutoCAD rejects 3 byte matches (it reads them otherwise).
                if l >= 4 && l > best.0 {
                    best = (l, dist);
                }
                cand = prev[cand];
                tries += 1;
            }
        }
        prev[i] = head[h];
        head[h] = i;
        let (len, dist) = best;
        if len == 0 || (last_op.is_none() && i - lit_start < 4 && i - lit_start != 0) {
            i += 1;
            continue;
        }
        // Literals before the match.
        if last_op.is_none() && i == lit_start {
            // The stream starts with a match: a zero literal length is an opcode.
        }
        flush(&mut out, last_op, lit_start, i);
        let co = dist - 1;
        let op = out.len();
        if co <= 0x3FF && len <= 14 {
            out.push((((len + 1) << 4) | ((co & 3) << 2)) as u8);
            out.push((co >> 2) as u8);
        } else if co <= 0x3FFF {
            if len <= 33 {
                out.push((len + 0x1E) as u8);
            } else {
                out.push(0x20);
                long_value(&mut out, len - 0x21);
            }
            out.push(((co & 0x3F) << 2) as u8);
            out.push((co >> 6) as u8);
        } else {
            let o = co - 0x3FFF;
            // As AutoCAD: the one byte form for 4 to 9 bytes only.
            if len <= 9 {
                out.push((0x10 | (len - 2)) as u8);
            } else {
                out.push(0x10);
                long_value(&mut out, len - 9);
            }
            out.push(((o & 0x3F) << 2) as u8);
            out.push((o >> 6) as u8);
        }
        // The literal count of the opcode: in its first byte for the short form,
        // in the first offset byte otherwise.
        let lit_pos = if co <= 0x3FF && len <= 14 { op } else { out.len() - 2 };
        // Index hashes inside the match (a few, to keep it fast on long runs).
        let end = i + len;
        let mut k = i + 1;
        while k < end && k + 3 <= n {
            if len < 64 || k < i + 16 {
                let h = hash(k);
                prev[k] = head[h];
                head[h] = k;
            }
            k += 1;
        }
        i = end;
        lit_start = i;
        last_op = Some(lit_pos);
    }
    flush(&mut out, last_op, lit_start, n);
    // End of the stream, followed by two zero bytes as AutoCAD writes it.
    out.extend_from_slice(&[0x11, 0, 0]);
    out
}

// ------------------------------------------------------------------ pages

fn align(v: usize, a: usize) -> usize {
    v.div_ceil(a) * a
}

/// Fills `out` with the magic sequence up to `to`.
fn pad(out: &mut Vec<u8>, to: usize) {
    let n = to - out.len();
    out.extend_from_slice(&magic(n));
}

/// A data page: masked header, payload; returns its size in the page map.
fn data_page(out: &mut Vec<u8>, section: u32, payload: &[u8], start: u64) -> usize {
    let addr = out.len();
    let size = align(32 + payload.len(), 0x20);
    let dcs = checksum(0, payload);
    let mut h = [DATA_PAGE, section, payload.len() as u32, size as u32, start as u32, (start >> 32) as u32, 0, dcs];
    let bytes: Vec<u8> = h.iter().flat_map(|v| v.to_le_bytes()).collect();
    h[6] = checksum(dcs, &bytes);
    let mask = 0x4164_536B ^ addr as u32;
    for v in h {
        out.extend_from_slice(&(v ^ mask).to_le_bytes());
    }
    out.extend_from_slice(payload);
    pad(out, addr + size);
    size
}

/// A system page (section map or page map) without its padding; returns the
/// bytes and the size of the page with its trailing header copy.
fn system_page(kind: u32, data: &[u8]) -> Vec<u8> {
    let comp = compress(data);
    let mut head = [kind, data.len() as u32, comp.len() as u32, 2, 0];
    let hb: Vec<u8> = head.iter().flat_map(|v| v.to_le_bytes()).collect();
    head[4] = checksum(checksum(0, &hb), &comp);
    let mut out: Vec<u8> = head.iter().flat_map(|v| v.to_le_bytes()).collect();
    out.extend_from_slice(&comp);
    for v in [kind, 0, 0, 2, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Writes the file: `sections` in stream order.
pub fn container(info: &FileInfo, sections: &[Section]) -> Vec<u8> {
    let mut out = vec![0u8; 0x100];
    // (page number, page size) of every page, in file order.
    let mut page_map: Vec<(u32, usize)> = vec![];
    // Per section: its pages (number, data size, start).
    let mut pages_of: Vec<Vec<(u32, u32, u64)>> = vec![];
    let mut first_page_addr: Vec<usize> = vec![];
    for s in sections {
        let mut list = vec![];
        first_page_addr.push(out.len());
        if s.compressed {
            let starts: Vec<usize> = (0..s.data.len().max(1)).step_by(PAGE).collect();
            let payloads = super::parallel(&starts, || {}, |&start| {
                let mut page = s.data[start.min(s.data.len())..(start + PAGE).min(s.data.len())].to_vec();
                page.resize(PAGE, 0);
                compress(&page)
            });
            for (start, payload) in starts.into_iter().zip(payloads) {
                let num = page_map.len() as u32 + 1;
                let size = data_page(&mut out, s.id, &payload, start as u64);
                page_map.push((num, size));
                list.push((num, payload.len() as u32, start as u64));
            }
        } else {
            let mut payload = s.data.clone();
            payload.resize(align(s.data.len().max(1), 0x80), 0);
            let num = page_map.len() as u32 + 1;
            let size = data_page(&mut out, s.id, &payload, 0);
            page_map.push((num, size));
            list.push((num, payload.len() as u32, 0));
        }
        pages_of.push(list);
    }
    let last_data = page_map.len() as u32;
    // Section map: the sections by descending id, after the empty section.
    let mut order: Vec<usize> = (0..sections.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(sections[i].id));
    let count = sections.len() as u32 + 1;
    let mut sm: Vec<u8> = vec![];
    for v in [count, 2, PAGE as u32, 0, count] {
        sm.extend_from_slice(&v.to_le_bytes());
    }
    let desc = |sm: &mut Vec<u8>, size: u64, pages: &[(u32, u32, u64)], max: u32, compressed: bool, id: u32, name: &str| {
        sm.extend_from_slice(&size.to_le_bytes());
        for v in [pages.len() as u32, max, 1, if compressed { 2 } else { 1 }, id, 0] {
            sm.extend_from_slice(&v.to_le_bytes());
        }
        let mut n = [0u8; 64];
        n[..name.len()].copy_from_slice(name.as_bytes());
        sm.extend_from_slice(&n);
        for &(num, dsize, start) in pages {
            sm.extend_from_slice(&num.to_le_bytes());
            sm.extend_from_slice(&dsize.to_le_bytes());
            sm.extend_from_slice(&start.to_le_bytes());
        }
    };
    desc(&mut sm, 0, &[], PAGE as u32, true, 0, "");
    for &i in &order {
        let s = &sections[i];
        let max = if s.compressed { PAGE as u32 } else { pages_of[i][0].1 };
        desc(&mut sm, s.data.len() as u64, &pages_of[i], max, s.compressed, s.id, s.name);
    }
    // System pages: the section map and the page map, numbered after a gap.
    let sm_id = last_data + 3;
    let pm_id = sm_id + 1;
    let sm_addr = out.len();
    let sm_page = system_page(SECTION_MAP, &sm);
    let sm_size = align(sm_page.len(), 0x20);
    out.extend_from_slice(&sm_page);
    pad(&mut out, sm_addr + sm_size);
    page_map.push((sm_id, sm_size));
    let pm_addr = out.len();
    // The page map lists its own page: its size depends on its compressed length.
    let mut pm_size = 0x100usize;
    let pm_page = loop {
        let mut pm: Vec<u8> = vec![];
        for &(num, size) in page_map.iter().chain(std::iter::once(&(pm_id, pm_size))) {
            pm.extend_from_slice(&num.to_le_bytes());
            pm.extend_from_slice(&(size as u32).to_le_bytes());
        }
        let page = system_page(PAGE_MAP, &pm);
        let need = align(page.len() + 0x6C, 0x20);
        if need <= pm_size {
            break page;
        }
        pm_size = need;
    };
    out.extend_from_slice(&pm_page);
    let second = out.len();
    let total_pages = page_map.len() as u32 + 1;
    // File header data.
    let mut h = vec![];
    h.extend_from_slice(b"AcFssFcAJMB\0");
    let q = |h: &mut Vec<u8>, v: u64| h.extend_from_slice(&v.to_le_bytes());
    for v in [0u32, 0x6C, 4, 0, 0, 0, 1, pm_id] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    q(&mut h, (pm_addr + pm_size - 0x100) as u64);
    q(&mut h, second as u64);
    for v in [0u32, total_pages, 0x20, 0x80, 0x40, pm_id] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    q(&mut h, (pm_addr - 0x100) as u64);
    for v in [sm_id, pm_id, 0, 0] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    debug_assert_eq!(h.len(), 0x6C);
    let crc = crc32(&h);
    h[0x68..0x6C].copy_from_slice(&crc.to_le_bytes());
    let m = magic(0x100);
    let enc: Vec<u8> = h.iter().zip(&m).map(|(a, b)| a ^ b).collect();
    out.extend_from_slice(&enc);
    // First 0x100 bytes.
    let find = |name: &str| sections.iter().position(|s| s.name == name).map(|i| first_page_addr[i] + 0x20).unwrap_or(0) as u32;
    out[..6].copy_from_slice(&info.magic);
    out[0x0B] = info.maintenance;
    out[0x0C] = 3;
    out[0x0D..0x11].copy_from_slice(&find("AcDb:Preview").to_le_bytes());
    out[0x11] = info.app_version;
    out[0x12] = info.app_maintenance;
    out[0x13..0x15].copy_from_slice(&info.codepage.to_le_bytes());
    // As AutoCAD writes them (the ODA specification lists zeros here).
    out[0x16] = info.app_version;
    out[0x17] = info.app_maintenance;
    out[0x20..0x24].copy_from_slice(&find("AcDb:SummaryInfo").to_le_bytes());
    out[0x28..0x2C].copy_from_slice(&0x80u32.to_le_bytes());
    out[0x2C..0x30].copy_from_slice(&find("AcDb:AppInfo").to_le_bytes());
    out[0x30..0x34].copy_from_slice(&find("AcDb:AppInfoHistory").to_le_bytes());
    out[0x34..0x38].copy_from_slice(&0x202u32.to_le_bytes());
    out[0x38..0x3C].copy_from_slice(&0xF7u32.to_le_bytes());
    out[0x80..0xEC].copy_from_slice(&enc);
    out[0xEC..0x100].copy_from_slice(&m[0xEC..0x100]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compression_round_trips() {
        let mut data: Vec<u8> = (0..20000u32).map(|i| ((i * 7) % 251) as u8).collect();
        data.extend(std::iter::repeat_n(0u8, 9000));
        data.extend(b"AcDbEntity AcDbEntity AcDbEntity hello world".iter());
        data.extend((0..5000u32).map(|i| (i % 3) as u8));
        for d in [&data[..], &data[..4], &data[..17], &data[..PAGE.min(data.len())], &[][..]] {
            let c = compress(d);
            assert_eq!(crate::native::container::decompress(&c, d.len()).unwrap(), d, "len {}", d.len());
        }
        let zeros = vec![0u8; PAGE];
        assert!(compress(&zeros).len() < 200);
    }

    #[test]
    fn container_reads_back() {
        let sections = vec![
            Section { name: "AcDb:SummaryInfo", id: 3, data: b"summary".to_vec(), compressed: false },
            Section { name: "AcDb:AcDbObjects", id: 2, data: (0..70000u32).map(|i| (i % 97) as u8).collect(), compressed: true },
            Section { name: "AcDb:Header", id: 1, data: vec![1, 2, 3, 4, 5], compressed: true },
        ];
        let info = FileInfo { magic: *b"AC1018", maintenance: 104, app_version: 33, app_maintenance: 197, codepage: 30 };
        let file = container(&info, &sections);
        let read = crate::native::container::read_sections(&file).unwrap();
        for s in &sections {
            assert_eq!(read[s.name], s.data, "{}", s.name);
        }
    }

    #[test]
    fn crc_is_the_usual_one() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
