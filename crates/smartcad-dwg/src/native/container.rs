// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! R2004-style file container (AC1018, AC1024, AC1027, AC1032): encrypted file
//! header, section page map, section map, masked page headers and LZ77
//! decompression (ODA specification, chapter 4).

use std::collections::HashMap;

/// Error of the native reader (converted to `DwgError` by the caller).
pub type Res<T> = std::result::Result<T, String>;

fn u32_at(d: &[u8], o: usize) -> Res<u32> {
    d.get(o..o + 4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .ok_or_else(|| format!("truncated data at 0x{o:X}"))
}

fn u64_at(d: &[u8], o: usize) -> Res<u64> {
    d.get(o..o + 8)
        .map(|b| u64::from_le_bytes(b.try_into().unwrap()))
        .ok_or_else(|| format!("truncated data at 0x{o:X}"))
}

/// The 0x6C-byte XOR sequence of the file header (LCG with seed 1).
fn header_magic() -> [u8; 0x6C] {
    let mut out = [0u8; 0x6C];
    let mut seed: u32 = 1;
    for b in out.iter_mut() {
        seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
        *b = (seed >> 16) as u8;
    }
    out
}

/// LZ77 variant used by R2004+ sections (chapter 4.7).
pub fn decompress(src: &[u8], size_hint: usize) -> Res<Vec<u8>> {
    let mut dst: Vec<u8> = Vec::with_capacity(size_hint);
    let mut i = 0usize;
    let next = |i: &mut usize| -> Res<u8> {
        let b = *src.get(*i).ok_or("compressed stream truncated")?;
        *i += 1;
        Ok(b)
    };
    // Literal length; returns (length, opcode) where the opcode is non-zero when the
    // byte read was actually the next opcode.
    let literal_length = |i: &mut usize| -> Res<(usize, u8)> {
        let b = next(i)?;
        if b == 0 {
            let mut total = 0x0Fusize;
            loop {
                let b = next(i)?;
                if b == 0 {
                    total += 0xFF;
                } else {
                    total += b as usize;
                    break;
                }
            }
            Ok((total + 3, 0))
        } else if b & 0xF0 != 0 {
            Ok((0, b))
        } else {
            Ok((b as usize + 3, 0))
        }
    };
    let long_offset = |i: &mut usize| -> Res<usize> {
        let b = next(i)?;
        if b != 0 {
            return Ok(b as usize);
        }
        let mut total = 0xFFusize;
        loop {
            let b = next(i)?;
            if b == 0 {
                total += 0xFF;
            } else {
                return Ok(total + b as usize);
            }
        }
    };
    let two_byte = |i: &mut usize| -> Res<(usize, usize)> {
        let b1 = next(i)? as usize;
        let b2 = next(i)? as usize;
        Ok(((b1 >> 2) | (b2 << 6), b1 & 3))
    };
    let copy_lit = |dst: &mut Vec<u8>, i: &mut usize, n: usize| -> Res<()> {
        let s = src.get(*i..*i + n).ok_or("literal run past the end")?;
        dst.extend_from_slice(s);
        *i += n;
        Ok(())
    };
    let (lit, mut op1) = literal_length(&mut i)?;
    copy_lit(&mut dst, &mut i, lit)?;
    while i < src.len() {
        if op1 == 0 {
            op1 = next(&mut i)?;
        }
        let (comp_bytes, comp_offset, mut lit);
        match op1 {
            0x40..=0xFF => {
                comp_bytes = (op1 as usize >> 4) - 1;
                let op2 = next(&mut i)? as usize;
                comp_offset = (op2 << 2) | ((op1 as usize & 0x0C) >> 2);
                lit = op1 as usize & 3;
            }
            0x21..=0x3F => {
                comp_bytes = op1 as usize - 0x1E;
                (comp_offset, lit) = two_byte(&mut i)?;
            }
            0x20 => {
                comp_bytes = long_offset(&mut i)? + 0x21;
                (comp_offset, lit) = two_byte(&mut i)?;
            }
            0x12..=0x1F => {
                comp_bytes = (op1 as usize & 0x0F) + 2;
                let (o, l) = two_byte(&mut i)?;
                comp_offset = o + 0x3FFF;
                lit = l;
            }
            0x10 => {
                comp_bytes = long_offset(&mut i)? + 9;
                let (o, l) = two_byte(&mut i)?;
                comp_offset = o + 0x3FFF;
                lit = l;
            }
            0x11 => break,
            _ => return Err(format!("invalid compression opcode 0x{op1:02X}")),
        }
        op1 = 0;
        if lit == 0 {
            (lit, op1) = literal_length(&mut i)?;
        }
        let start = dst
            .len()
            .checked_sub(comp_offset + 1)
            .ok_or("back reference before the start")?;
        for k in 0..comp_bytes {
            let b = dst[start + k];
            dst.push(b);
        }
        copy_lit(&mut dst, &mut i, lit)?;
    }
    Ok(dst)
}

/// Reads a system section page (page map or section map) at `addr`.
fn system_page(data: &[u8], addr: usize, expect: u32) -> Res<Vec<u8>> {
    let kind = u32_at(data, addr)?;
    if kind != expect {
        return Err(format!(
            "unexpected system page type 0x{kind:08X} at 0x{addr:X}"
        ));
    }
    let size = u32_at(data, addr + 4)? as usize;
    let comp = u32_at(data, addr + 8)? as usize;
    let ctype = u32_at(data, addr + 12)?;
    let body = data
        .get(addr + 20..addr + 20 + comp)
        .ok_or("system page past the end of the file")?;
    let mut out = if ctype == 2 {
        decompress(body, size)?
    } else {
        body.to_vec()
    };
    out.resize(size, 0);
    Ok(out)
}

/// Section description of the section map.
#[derive(Debug)]
struct SectionDesc {
    name: String,
    size: u64,
    max_size: usize,
    compressed: bool,
    pages: Vec<(u32, u64)>,
}

/// Reads every data section of a R2004-style file, keyed by name ("AcDb:Header"...).
pub fn read_sections(data: &[u8]) -> Res<HashMap<String, Vec<u8>>> {
    let raw = data.get(0x80..0x80 + 0x6C).ok_or("file too short")?;
    let hdr: Vec<u8> = raw.iter().zip(header_magic()).map(|(a, b)| a ^ b).collect();
    if &hdr[..11] != b"AcFssFcAJMB" {
        return Err("invalid R2004 file header".into());
    }
    let page_map_addr = u64_at(&hdr, 0x54)? as usize + 0x100;
    let section_map_id = u32_at(&hdr, 0x5C)?;
    // Section page map: page number → file address.
    let pm = system_page(data, page_map_addr, 0x4163_0E3B)?;
    let mut pages: HashMap<u32, usize> = HashMap::new();
    let mut addr = 0x100usize;
    let mut o = 0;
    while o + 8 <= pm.len() {
        let num = u32_at(&pm, o)? as i32;
        let size = u32_at(&pm, o + 4)? as usize;
        o += 8;
        if num < 0 {
            o += 16;
        } else {
            pages.insert(num as u32, addr);
        }
        addr += size;
    }
    let sm_addr = *pages
        .get(&section_map_id)
        .ok_or("section map page not found")?;
    let sm = system_page(data, sm_addr, 0x4163_003B)?;
    let count = u32_at(&sm, 0)? as usize;
    let mut o = 20;
    let mut descs = vec![];
    for _ in 0..count {
        let size = u64_at(&sm, o)?;
        let page_count = u32_at(&sm, o + 8)? as usize;
        let max_size = u32_at(&sm, o + 12)? as usize;
        let compressed = u32_at(&sm, o + 20)? == 2;
        let name_raw = sm.get(o + 32..o + 96).ok_or("section map truncated")?;
        let name = String::from_utf8_lossy(
            &name_raw[..name_raw.iter().position(|&b| b == 0).unwrap_or(64)],
        )
        .into_owned();
        o += 96;
        let mut list = vec![];
        for _ in 0..page_count {
            list.push((u32_at(&sm, o)?, u64_at(&sm, o + 8)?));
            o += 16;
        }
        descs.push(SectionDesc {
            name,
            size,
            max_size,
            compressed,
            pages: list,
        });
    }
    let mut out = HashMap::new();
    for d in descs {
        if d.name.is_empty() || d.size == 0 {
            continue;
        }
        let mut buf = vec![0u8; d.size as usize];
        for &(num, start) in &d.pages {
            let Some(&addr) = pages.get(&num) else {
                continue;
            };
            let raw = data
                .get(addr..addr + 32)
                .ok_or("page header past the end of the file")?;
            let mask = 0x4164_536Bu32 ^ addr as u32;
            let h: Vec<u32> = raw
                .chunks(4)
                .map(|c| u32::from_le_bytes(c.try_into().unwrap()) ^ mask)
                .collect();
            let comp_size = h[2] as usize;
            let body = data
                .get(addr + 32..addr + 32 + comp_size)
                .ok_or("page data past the end of the file")?;
            let page = if d.compressed {
                decompress(body, d.max_size)?
            } else {
                body.to_vec()
            };
            let start = start as usize;
            if start >= buf.len() {
                continue;
            }
            let n = page.len().min(buf.len() - start).min(d.max_size);
            buf[start..start + n].copy_from_slice(&page[..n]);
        }
        out.insert(d.name, buf);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_magic_matches_the_specification() {
        let m = header_magic();
        assert_eq!(&m[..8], &[0x29, 0x23, 0xBE, 0x84, 0xE1, 0x6C, 0xD6, 0xAE]);
        assert_eq!(&m[0x58..0x5C], &[0x6B, 0xC4, 0x30, 0xB7]);
    }

    #[test]
    fn decompress_literal_and_back_reference() {
        // Literal run "abcd" (length 4 = 0x01 + 3), then opcode 0x42: copy 3 bytes from
        // offset 3 (= 4 back) with one literal 'e', then terminate.
        let src = [0x01, b'a', b'b', b'c', b'd', 0x4D, 0x00, b'e', 0x11];
        // 0x4D: comp_bytes = 4-1 = 3, offset = (0 << 2) | ((0x4D & 0x0C) >> 2) = 3, lit = 1.
        assert_eq!(decompress(&src, 0).unwrap(), b"abcdabce");
    }
}
