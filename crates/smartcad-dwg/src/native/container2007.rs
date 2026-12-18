// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! R2007 (AC1021) file container (ODA specification, chapter 5): Reed-Solomon
//! interleaved pages, a dedicated LZ77 variant, 64-bit page and section maps.
//!
//! Pages are only de-interleaved: the Reed-Solomon parity is not used to correct
//! errors, which is enough for undamaged files.

use super::container::Res;
use std::collections::HashMap;

fn u64_at(d: &[u8], o: usize) -> Res<u64> {
    d.get(o..o + 8)
        .map(|b| u64::from_le_bytes(b.try_into().unwrap()))
        .ok_or_else(|| format!("truncated data at 0x{o:X}"))
}

/// Reed-Solomon de-interleave: byte `j` of block `i` is at `i + j * blocks`.
fn deinterleave(src: &[u8], blocks: usize, data_size: usize) -> Res<Vec<u8>> {
    if blocks * data_size > src.len() {
        return Err("Reed-Solomon page too short".into());
    }
    let mut out = Vec::with_capacity(blocks * data_size);
    for i in 0..blocks {
        for j in 0..data_size {
            out.push(src[i + j * blocks]);
        }
    }
    Ok(out)
}

/// Copies a literal run with the byte shuffling of the R2007 compressor.
fn copy_literal(dst: &mut Vec<u8>, src: &[u8]) {
    let c1 = |d: &mut Vec<u8>, s: &[u8], o: usize| d.push(s[o]);
    let c2 = |d: &mut Vec<u8>, s: &[u8], o: usize| d.extend_from_slice(&[s[o + 1], s[o]]);
    let c3 = |d: &mut Vec<u8>, s: &[u8], o: usize| d.extend_from_slice(&[s[o + 2], s[o + 1], s[o]]);
    let c4 = |d: &mut Vec<u8>, s: &[u8], o: usize| d.extend_from_slice(&s[o..o + 4]);
    let c8 = |d: &mut Vec<u8>, s: &[u8], o: usize| d.extend_from_slice(&s[o..o + 8]);
    let c16 = |d: &mut Vec<u8>, s: &[u8], o: usize| {
        d.extend_from_slice(&s[o + 8..o + 16]);
        d.extend_from_slice(&s[o..o + 8]);
    };
    let mut s = src;
    while s.len() >= 32 {
        c16(dst, s, 16);
        c16(dst, s, 0);
        s = &s[32..];
    }
    let d = dst;
    match s.len() {
        0 => {}
        1 => c1(d, s, 0),
        2 => c2(d, s, 0),
        3 => c3(d, s, 0),
        4 => c4(d, s, 0),
        5 => {
            c1(d, s, 4);
            c4(d, s, 0);
        }
        6 => {
            c1(d, s, 5);
            c4(d, s, 1);
            c1(d, s, 0);
        }
        7 => {
            c2(d, s, 5);
            c4(d, s, 1);
            c1(d, s, 0);
        }
        8 => c8(d, s, 0),
        9 => {
            c1(d, s, 8);
            c8(d, s, 0);
        }
        10 => {
            c1(d, s, 9);
            c8(d, s, 1);
            c1(d, s, 0);
        }
        11 => {
            c2(d, s, 9);
            c8(d, s, 1);
            c1(d, s, 0);
        }
        12 => {
            c4(d, s, 8);
            c8(d, s, 0);
        }
        13 => {
            c1(d, s, 12);
            c4(d, s, 8);
            c8(d, s, 0);
        }
        14 => {
            c1(d, s, 13);
            c4(d, s, 9);
            c8(d, s, 1);
            c1(d, s, 0);
        }
        15 => {
            c2(d, s, 13);
            c4(d, s, 9);
            c8(d, s, 1);
            c1(d, s, 0);
        }
        16 => c16(d, s, 0),
        17 => {
            c8(d, s, 9);
            c1(d, s, 8);
            c8(d, s, 0);
        }
        18 => {
            c1(d, s, 17);
            c16(d, s, 1);
            c1(d, s, 0);
        }
        19 => {
            c3(d, s, 16);
            c16(d, s, 0);
        }
        20 => {
            c4(d, s, 16);
            c16(d, s, 0);
        }
        21 => {
            c1(d, s, 20);
            c4(d, s, 16);
            c16(d, s, 0);
        }
        22 => {
            c2(d, s, 20);
            c4(d, s, 16);
            c16(d, s, 0);
        }
        23 => {
            c3(d, s, 20);
            c4(d, s, 16);
            c16(d, s, 0);
        }
        24 => {
            c8(d, s, 16);
            c16(d, s, 0);
        }
        25 => {
            c8(d, s, 17);
            c1(d, s, 16);
            c16(d, s, 0);
        }
        26 => {
            c1(d, s, 25);
            c8(d, s, 17);
            c1(d, s, 16);
            c16(d, s, 0);
        }
        27 => {
            c2(d, s, 25);
            c8(d, s, 17);
            c1(d, s, 16);
            c16(d, s, 0);
        }
        28 => {
            c4(d, s, 24);
            c8(d, s, 16);
            c16(d, s, 0);
        }
        29 => {
            c1(d, s, 28);
            c4(d, s, 24);
            c8(d, s, 16);
            c16(d, s, 0);
        }
        30 => {
            c2(d, s, 28);
            c4(d, s, 24);
            c8(d, s, 16);
            c16(d, s, 0);
        }
        _ => {
            c1(d, s, 30);
            c4(d, s, 26);
            c8(d, s, 18);
            c16(d, s, 2);
            c2(d, s, 0);
        }
    }
}

/// R2007 LZ77 decompression.
pub fn decompress(src: &[u8], size_hint: usize) -> Res<Vec<u8>> {
    let mut dst: Vec<u8> = Vec::with_capacity(size_hint);
    let err = || "R2007 compressed stream truncated".to_string();
    let mut i = 0usize;
    let next = |i: &mut usize| -> Res<u32> {
        let b = *src.get(*i).ok_or_else(err)?;
        *i += 1;
        Ok(b as u32)
    };
    let literal_length = |i: &mut usize, opcode: u32| -> Res<usize> {
        let mut length = opcode + 8;
        if length == 0x17 {
            let n = next(i)?;
            length += n;
            if n == 0xFF {
                loop {
                    let n = next(i)? | next(i)? << 8;
                    length += n;
                    if n != 0xFFFF {
                        break;
                    }
                }
            }
        }
        Ok(length as usize)
    };
    // Returns (offset, length) and updates the opcode.
    let instructions = |i: &mut usize, op: &mut u32| -> Res<(usize, usize)> {
        let (offset, length);
        match *op >> 4 {
            0 => {
                let mut l = (*op & 0xF) + 0x13;
                let o = next(i)?;
                *op = next(i)?;
                l += (*op >> 3) & 0x10;
                offset = ((*op & 0x78) << 5) + 1 + o;
                length = l;
            }
            1 => {
                length = (*op & 0xF) + 3;
                let o = next(i)?;
                *op = next(i)?;
                offset = ((*op & 0xF8) << 5) + 1 + o;
            }
            2 => {
                let mut o = next(i)?;
                o |= (next(i)? << 8) & 0xFF00;
                let mut l = *op & 7;
                if *op & 8 == 0 {
                    *op = next(i)?;
                    l += *op & 0xF8;
                } else {
                    o += 1;
                    l += next(i)? << 3;
                    *op = next(i)?;
                    l += ((*op & 0xF8) << 8) + 0x100;
                }
                offset = o;
                length = l;
            }
            _ => {
                length = *op >> 4;
                let o = *op & 15;
                *op = next(i)?;
                offset = ((*op & 0xF8) << 1) + o + 1;
            }
        }
        Ok((offset as usize, length as usize))
    };
    let back_copy = |dst: &mut Vec<u8>, offset: usize, length: usize| -> Res<()> {
        if offset > dst.len() || offset == 0 {
            return Err("R2007 back reference before the start".into());
        }
        for _ in 0..length {
            let b = dst[dst.len() - offset];
            dst.push(b);
        }
        Ok(())
    };
    let mut opcode = next(&mut i)?;
    let mut length = 0usize;
    if opcode & 0xF0 == 0x20 {
        i += 2;
        length = (next(&mut i)? & 7) as usize;
        if length == 0 {
            return Err("invalid R2007 compressed stream".into());
        }
    }
    while i < src.len() {
        if length == 0 {
            length = literal_length(&mut i, opcode)?;
        }
        let lit = src.get(i..i + length).ok_or_else(err)?;
        copy_literal(&mut dst, lit);
        i += length;
        if i >= src.len() {
            break;
        }
        opcode = next(&mut i)?;
        let (mut offset, mut len) = instructions(&mut i, &mut opcode)?;
        loop {
            back_copy(&mut dst, offset, len)?;
            length = (opcode & 7) as usize;
            if length != 0 || i >= src.len() {
                break;
            }
            opcode = next(&mut i)?;
            if opcode >> 4 == 0 {
                break;
            }
            if opcode >> 4 == 0x0F {
                opcode &= 0xF;
            }
            (offset, len) = instructions(&mut i, &mut opcode)?;
        }
    }
    Ok(dst)
}

/// System page (page map, section map): RS (255,239) interleaved, optionally compressed.
fn system_page(
    data: &[u8],
    offset: usize,
    comp: usize,
    uncomp: usize,
    repeat: usize,
) -> Res<Vec<u8>> {
    let pesize = ((comp + 7) & !7) * repeat.max(1);
    let blocks = pesize.div_ceil(239);
    let page_size = (blocks * 255 + 7) & !7;
    let raw = data
        .get(offset..offset + page_size)
        .ok_or("system page past the end of the file")?;
    let pe = deinterleave(raw, blocks, 239)?;
    let mut out = if comp < uncomp {
        decompress(&pe[..comp.min(pe.len())], uncomp)?
    } else {
        pe[..uncomp.min(pe.len())].to_vec()
    };
    out.resize(uncomp, 0);
    Ok(out)
}

/// On-disk size of an RS (255,251) coded page holding `comp` bytes.
fn rs_page_size(comp: usize) -> usize {
    let blocks = ((comp + 7) & !7).div_ceil(251);
    (blocks * 255 + 31) & !31
}

/// Reads every data section of an AC1021 file, keyed by name.
pub fn read_sections(data: &[u8]) -> Res<HashMap<String, Vec<u8>>> {
    let raw = data.get(0x80..0x80 + 0x3D8).ok_or("file too short")?;
    let pe = deinterleave(raw, 3, 239)?;
    let comp_len = i32::from_le_bytes(pe[24..28].try_into().unwrap());
    let hdr = if comp_len > 0 {
        decompress(&pe[32..(32 + comp_len as usize).min(pe.len())], 0x110)?
    } else {
        pe[32..].to_vec()
    };
    let f = |o: usize| u64_at(&hdr, o).map(|v| v as usize);
    let pages_map_correction = f(0x18)?;
    let pages_map_offset = f(0x38)?;
    let pages_map_comp = f(0x50)?;
    let pages_map_uncomp = f(0x58)?;
    let sections_map_comp = f(0xB0)?;
    let sections_map_id = u64_at(&hdr, 0xC0)? as i64;
    let sections_map_uncomp = f(0xC8)?;
    let sections_map_correction = f(0xD8)?;

    // Page map: (size, id) pairs; pages follow each other from 0x480.
    let pm = system_page(
        data,
        0x480 + pages_map_offset,
        pages_map_comp,
        pages_map_uncomp,
        pages_map_correction,
    )?;
    let mut pages: HashMap<i64, (usize, usize)> = HashMap::new();
    let mut offset = 0x480usize;
    let mut o = 0;
    while o + 16 <= pm.len() {
        let size = u64_at(&pm, o)? as usize;
        let id = u64_at(&pm, o + 8)? as i64;
        o += 16;
        pages.entry(id).or_insert((offset, size));
        offset += size;
    }
    let &(sm_off, _) = pages
        .get(&sections_map_id)
        .ok_or("section map page not found")?;
    let sm = system_page(
        data,
        sm_off,
        sections_map_comp,
        sections_map_uncomp,
        sections_map_correction,
    )?;

    let mut out = HashMap::new();
    let mut o = 0;
    while o + 64 <= sm.len() {
        let g = |k: usize| u64_at(&sm, o + 8 * k);
        let data_size = g(0)? as usize;
        let name_len = g(4)? as usize;
        let num_pages = g(7)? as i64;
        o += 64;
        if name_len > 512 || data_size > 0x2F00_0000 {
            return Err("invalid R2007 section map".into());
        }
        let name_raw = sm.get(o..o + name_len).ok_or("section map truncated")?;
        o += name_len;
        let units: Vec<u16> = name_raw
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        let name = String::from_utf16_lossy(&units);
        let mut buf = vec![0u8; data_size];
        for _ in 0..num_pages.max(0) {
            let p = |k: usize| u64_at(&sm, o + 8 * k).map(|v| v as usize);
            let (start, id, uncomp, comp) = (p(0)?, p(2)? as i64, p(3)?, p(4)?);
            o += 56;
            let Some(&(addr, size)) = pages.get(&id) else {
                continue;
            };
            if start >= buf.len() {
                continue;
            }
            let page = if comp != uncomp || size == rs_page_size(comp) {
                let blocks = ((comp + 7) & !7).div_ceil(251);
                let raw = data
                    .get(addr..addr + size)
                    .ok_or("data page past the end of the file")?;
                let pe = deinterleave(raw, blocks, 251)?;
                if comp < uncomp {
                    decompress(&pe[..comp.min(pe.len())], uncomp)?
                } else {
                    pe[..uncomp.min(pe.len())].to_vec()
                }
            } else {
                data.get(addr..addr + uncomp)
                    .ok_or("data page past the end of the file")?
                    .to_vec()
            };
            let n = page.len().min(uncomp).min(buf.len() - start);
            buf[start..start + n].copy_from_slice(&page[..n]);
        }
        if !name.is_empty() {
            out.insert(name, buf);
        }
    }
    Ok(out)
}
