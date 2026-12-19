// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Bit-level writer for the DWG data types (inverse of `native::bits`) and the 8-bit
//! table CRC of the R13-R2000 format (ODA specification, chapters 2 and 2.14.1).

/// Writer of bits, most significant bit first.
#[derive(Default, Clone)]
pub struct BitW {
    pub buf: Vec<u8>,
    /// Position in bits.
    pub pos: usize,
    /// R2007+: the string stream the texts of this stream go to.
    pub strs: Option<Box<BitW>>,
}

impl BitW {
    pub fn new() -> Self {
        Self::default()
    }

    /// A data stream whose texts go to a string stream from R2007 (objects, header
    /// variables and classes).
    pub fn with_strings() -> Self {
        Self { strs: r2007().then(|| Box::new(BitW::new())), ..Self::default() }
    }

    /// Appends the bits of `other`.
    pub fn append(&mut self, other: &BitW) {
        let whole = other.pos / 8;
        self.bytes(&other.buf[..whole]);
        for i in whole * 8..other.pos {
            self.b(other.buf[i / 8] >> (7 - (i % 8)) & 1 == 1);
        }
    }

    /// R2007+: appends the string stream, its size and the "has strings" bit
    /// (read backwards from the end of the data).
    pub fn close_strings(&mut self) {
        let Some(s) = self.strs.take() else { return };
        if s.pos == 0 {
            self.b(false);
            return;
        }
        self.append(&s);
        let n = s.pos;
        if n >= 0x8000 {
            self.rs((n >> 15) as u16);
            self.rs((n & 0x7FFF) as u16 | 0x8000);
        } else {
            self.rs(n as u16);
        }
        self.b(true);
    }

    /// OT: object type (R2010+), BS before.
    pub fn ot(&mut self, v: u16) {
        if !r2010() {
            self.bs(v as i16);
        } else if v < 256 {
            self.bb(0);
            self.rc(v as u8);
        } else if (0x1F0..0x1F0 + 256).contains(&v) {
            self.bb(1);
            self.rc((v - 0x1F0) as u8);
        } else {
            self.bb(2);
            self.rs(v);
        }
    }

    /// BLL: bit long long (3-bit byte count, then the bytes).
    pub fn bll(&mut self, v: u64) {
        let n = (8 - v.leading_zeros() as usize / 8).min(7);
        self.bits(n as u64, 3);
        for i in 0..n {
            self.rc((v >> (8 * i)) as u8);
        }
    }

    /// TU: BS length in characters, then UTF-16 (R2007+). `\U+XXXX` escapes (how
    /// the DXF of R2000 writes characters outside its code page) become the
    /// characters.
    pub fn tu(&mut self, s: &str) {
        let s = unescape_unicode(s);
        let units: Vec<u16> = s.encode_utf16().take(32767).collect();
        self.bs(units.len() as i16);
        for u in units {
            self.rs(u);
        }
    }

    pub fn b(&mut self, v: bool) {
        if self.pos / 8 >= self.buf.len() {
            self.buf.push(0);
        }
        if v {
            self.buf[self.pos / 8] |= 0x80 >> (self.pos % 8);
        }
        self.pos += 1;
    }

    pub fn bits(&mut self, v: u64, n: usize) {
        for i in (0..n).rev() {
            self.b((v >> i) & 1 == 1);
        }
    }

    pub fn bb(&mut self, v: u8) {
        self.bits(v as u64, 2);
    }

    pub fn rc(&mut self, v: u8) {
        if self.pos.is_multiple_of(8) {
            self.buf.push(v);
        } else {
            let s = self.pos % 8;
            self.buf[self.pos / 8] |= v >> s;
            self.buf.push(v << (8 - s));
        }
        self.pos += 8;
    }

    pub fn bytes(&mut self, v: &[u8]) {
        for &b in v {
            self.rc(b);
        }
    }

    pub fn rs(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }

    pub fn rl(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    pub fn rd(&mut self, v: f64) {
        self.bytes(&(if v.is_finite() { v } else { 0.0 }).to_le_bytes());
    }

    pub fn rd2(&mut self, x: f64, y: f64) {
        self.rd(x);
        self.rd(y);
    }

    pub fn bs(&mut self, v: i16) {
        match v {
            0 => self.bb(2),
            256 => self.bb(3),
            1..=255 => {
                self.bb(1);
                self.rc(v as u8);
            }
            _ => {
                self.bb(0);
                self.rs(v as u16);
            }
        }
    }

    pub fn bl(&mut self, v: i32) {
        match v {
            0 => self.bb(2),
            1..=255 => {
                self.bb(1);
                self.rc(v as u8);
            }
            _ => {
                self.bb(0);
                self.rl(v as u32);
            }
        }
    }

    pub fn bd(&mut self, v: f64) {
        if v == 1.0 {
            self.bb(1);
        } else if v == 0.0 && v.is_sign_positive() {
            self.bb(2);
        } else {
            self.bb(0);
            self.rd(v);
        }
    }

    pub fn bd2(&mut self, x: f64, y: f64) {
        self.bd(x);
        self.bd(y);
    }

    pub fn bd3(&mut self, p: [f64; 3]) {
        self.bd(p[0]);
        self.bd(p[1]);
        self.bd(p[2]);
    }

    /// DD: double with a default: only the bytes that differ (none, 4, 6 or all).
    pub fn dd(&mut self, v: f64, default: f64) {
        if v.to_bits() == default.to_bits() {
            self.bb(0);
            return;
        }
        let (b, d) = (v.to_le_bytes(), default.to_le_bytes());
        if !v.is_finite() || b[6..] != d[6..] {
            self.bb(3);
            self.rd(v);
        } else if b[4..6] != d[4..6] {
            self.bb(2);
            self.bytes(&b[4..6]);
            self.bytes(&b[..4]);
        } else {
            self.bb(1);
            self.bytes(&b[..4]);
        }
    }

    /// BT: thickness.
    pub fn bt(&mut self, v: f64) {
        if v == 0.0 {
            self.b(true);
        } else {
            self.b(false);
            self.bd(v);
        }
    }

    /// BE: extrusion.
    pub fn be(&mut self, e: [f64; 3]) {
        if e == [0.0, 0.0, 1.0] {
            self.b(true);
        } else {
            self.b(false);
            self.bd3(e);
        }
    }

    /// MC: modular char, signed.
    pub fn mc(&mut self, v: i64) {
        let neg = v < 0;
        let mut u = v.unsigned_abs();
        while u > 0x3F {
            self.rc(((u & 0x7F) as u8) | 0x80);
            u >>= 7;
        }
        self.rc(u as u8 | if neg { 0x40 } else { 0 });
    }

    /// Unsigned modular char.
    pub fn umc(&mut self, mut u: u64) {
        while u > 0x7F {
            self.rc(((u & 0x7F) as u8) | 0x80);
            u >>= 7;
        }
        self.rc(u as u8);
    }

    /// MS: modular short.
    pub fn ms(&mut self, mut v: u32) {
        while v > 0x7FFF {
            self.rs(((v & 0x7FFF) as u16) | 0x8000);
            v >>= 15;
        }
        self.rs(v as u16);
    }

    /// Handle reference: code, then the value in as few big-endian bytes as needed.
    pub fn h(&mut self, code: u8, value: u64) {
        let bytes: Vec<u8> = value.to_be_bytes().iter().copied().skip_while(|b| *b == 0).collect();
        self.rc((code << 4) | bytes.len() as u8);
        self.bytes(&bytes);
    }

    /// T: 8-bit text (R2000). As AutoCAD writes it, the BS length counts a
    /// terminating zero, which follows the characters; an empty string is length 0.
    pub fn t(&mut self, s: &str) {
        if r2007() {
            match self.strs.as_mut() {
                Some(st) => st.tu(s),
                None => self.tu(s),
            }
            return;
        }
        let mut enc = encode_ansi(s);
        if enc.is_empty() {
            self.bs(0);
            return;
        }
        enc.truncate(32766);
        self.bs((enc.len() + 1) as i16);
        self.bytes(&enc);
        self.rc(0);
    }

    /// CMC: colour index (R2000), or index 0, the colour as RGB with its kind in
    /// the high byte, and no names (R2004).
    /// A color given as the long integer of the multileaders.
    pub fn cmc_raw(&mut self, v: i64) {
        let v = v as i32 as u32;
        if r2004() {
            self.bs(0);
            self.bl(v as i32);
            self.rc(0);
            return;
        }
        self.bs(match v >> 24 {
            0xC0 => 256,
            0xC1 => 0,
            0xC2 => 7,
            _ => (v & 0xFF) as i16,
        });
    }

    pub fn cmc_rgb(&mut self, rgb: u32) {
        self.bs(0);
        self.bl((0xC200_0000 | (rgb & 0xFF_FFFF)) as i32);
        self.rc(0);
    }

    pub fn cmc(&mut self, index: i16) {
        if !r2004() {
            self.bs(index);
            return;
        }
        self.bs(0);
        let rgb: u32 = match index {
            256 => 0xC000_0000,
            0 => 0xC100_0000,
            i => 0xC300_0000 | (i.clamp(1, 255) as u32),
        };
        self.bl(rgb as i32);
        self.rc(0);
    }

    /// ENC: entity colour; R2004 adds the true colour (`rgb`) after the flags.
    pub fn enc(&mut self, index: i16, rgb: Option<u32>) {
        match rgb.filter(|_| r2004()) {
            Some(rgb) => {
                self.bs((0x8000u16 | (index.clamp(0, 256) as u16)) as i16);
                self.bl((0xC200_0000 | (rgb & 0xFF_FFFF)) as i32);
            }
            None => self.bs(index),
        }
    }

    /// Pads to the next byte boundary.
    pub fn align(&mut self) {
        while !self.pos.is_multiple_of(8) {
            self.b(false);
        }
    }

    pub fn byte_len(&self) -> usize {
        self.pos.div_ceil(8)
    }
}

use crate::native::Ver;

thread_local! {
    /// The version the objects are encoded for.
    static VERSION: std::cell::Cell<Ver> = const { std::cell::Cell::new(Ver::R2000) };
}

/// Encodes the following objects for the given version.
pub fn set_version(v: Ver) {
    VERSION.with(|c| c.set(v));
}

/// The version the objects are encoded for.
pub fn version() -> Ver {
    VERSION.with(|c| c.get())
}

/// AutoCAD 2004 or later.
pub fn r2004() -> bool {
    version() >= Ver::R2004
}

/// AutoCAD 2007 or later: texts in UTF-16, in a string stream.
pub fn r2007() -> bool {
    version() >= Ver::R2007
}

/// AutoCAD 2010 or later: object types as OT, handle stream size before the type.
pub fn r2010() -> bool {
    version() >= Ver::R2010
}

/// AutoCAD 2013 or later.
pub fn r2013() -> bool {
    version() >= Ver::R2013
}

/// AutoCAD 2018 or later.
pub fn r2018() -> bool {
    version() >= Ver::R2018
}

/// Replaces the `\U+XXXX` escapes with their characters.
pub fn unescape_unicode(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains("\\U+") {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("\\U+") {
        out.push_str(&rest[..i]);
        let hex = rest.get(i + 3..i + 7).unwrap_or("");
        match u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 4).and_then(char::from_u32) {
            Some(c) => {
                out.push(c);
                rest = &rest[i + 7..];
            }
            None => {
                out.push('\\');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// Text in the Windows-1252 code page of R2000 files; characters outside it are
/// written as `\U+XXXX`, as AutoCAD does.
pub fn encode_ansi(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for ch in s.chars() {
        match cp1252_byte(ch) {
            Some(b) => out.push(b),
            None => out.extend_from_slice(format!("\\U+{:04X}", ch as u32).as_bytes()),
        }
    }
    out
}

fn cp1252_byte(ch: char) -> Option<u8> {
    const HI: [u16; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022,
        0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    let c = ch as u32;
    if c < 0x80 || (0xA0..=0xFF).contains(&c) {
        return Some(c as u8);
    }
    HI.iter().position(|&h| h as u32 == c).map(|i| 0x80 + i as u8)
}

const CRC_TABLE: [u16; 256] = [
    0x0000, 0xC0C1, 0xC181, 0x0140, 0xC301, 0x03C0, 0x0280, 0xC241, 0xC601, 0x06C0, 0x0780, 0xC741, 0x0500, 0xC5C1, 0xC481, 0x0440, 0xCC01, 0x0CC0, 0x0D80, 0xCD41, 0x0F00, 0xCFC1,
    0xCE81, 0x0E40, 0x0A00, 0xCAC1, 0xCB81, 0x0B40, 0xC901, 0x09C0, 0x0880, 0xC841, 0xD801, 0x18C0, 0x1980, 0xD941, 0x1B00, 0xDBC1, 0xDA81, 0x1A40, 0x1E00, 0xDEC1, 0xDF81, 0x1F40,
    0xDD01, 0x1DC0, 0x1C80, 0xDC41, 0x1400, 0xD4C1, 0xD581, 0x1540, 0xD701, 0x17C0, 0x1680, 0xD641, 0xD201, 0x12C0, 0x1380, 0xD341, 0x1100, 0xD1C1, 0xD081, 0x1040, 0xF001, 0x30C0,
    0x3180, 0xF141, 0x3300, 0xF3C1, 0xF281, 0x3240, 0x3600, 0xF6C1, 0xF781, 0x3740, 0xF501, 0x35C0, 0x3480, 0xF441, 0x3C00, 0xFCC1, 0xFD81, 0x3D40, 0xFF01, 0x3FC0, 0x3E80, 0xFE41,
    0xFA01, 0x3AC0, 0x3B80, 0xFB41, 0x3900, 0xF9C1, 0xF881, 0x3840, 0x2800, 0xE8C1, 0xE981, 0x2940, 0xEB01, 0x2BC0, 0x2A80, 0xEA41, 0xEE01, 0x2EC0, 0x2F80, 0xEF41, 0x2D00, 0xEDC1,
    0xEC81, 0x2C40, 0xE401, 0x24C0, 0x2580, 0xE541, 0x2700, 0xE7C1, 0xE681, 0x2640, 0x2200, 0xE2C1, 0xE381, 0x2340, 0xE101, 0x21C0, 0x2080, 0xE041, 0xA001, 0x60C0, 0x6180, 0xA141,
    0x6300, 0xA3C1, 0xA281, 0x6240, 0x6600, 0xA6C1, 0xA781, 0x6740, 0xA501, 0x65C0, 0x6480, 0xA441, 0x6C00, 0xACC1, 0xAD81, 0x6D40, 0xAF01, 0x6FC0, 0x6E80, 0xAE41, 0xAA01, 0x6AC0,
    0x6B80, 0xAB41, 0x6900, 0xA9C1, 0xA881, 0x6840, 0x7800, 0xB8C1, 0xB981, 0x7940, 0xBB01, 0x7BC0, 0x7A80, 0xBA41, 0xBE01, 0x7EC0, 0x7F80, 0xBF41, 0x7D00, 0xBDC1, 0xBC81, 0x7C40,
    0xB401, 0x74C0, 0x7580, 0xB541, 0x7700, 0xB7C1, 0xB681, 0x7640, 0x7200, 0xB2C1, 0xB381, 0x7340, 0xB101, 0x71C0, 0x7080, 0xB041, 0x5000, 0x90C1, 0x9181, 0x5140, 0x9301, 0x53C0,
    0x5280, 0x9241, 0x9601, 0x56C0, 0x5780, 0x9741, 0x5500, 0x95C1, 0x9481, 0x5440, 0x9C01, 0x5CC0, 0x5D80, 0x9D41, 0x5F00, 0x9FC1, 0x9E81, 0x5E40, 0x5A00, 0x9AC1, 0x9B81, 0x5B40,
    0x9901, 0x59C0, 0x5880, 0x9841, 0x8801, 0x48C0, 0x4980, 0x8941, 0x4B00, 0x8BC1, 0x8A81, 0x4A40, 0x4E00, 0x8EC1, 0x8F81, 0x4F40, 0x8D01, 0x4DC0, 0x4C80, 0x8C41, 0x4400, 0x84C1,
    0x8581, 0x4540, 0x8701, 0x47C0, 0x4680, 0x8641, 0x8201, 0x42C0, 0x4380, 0x8341, 0x4100, 0x81C1, 0x8081, 0x4040,
];

/// 8-bit table CRC used by objects and sections.
pub fn crc8(seed: u16, data: &[u8]) -> u16 {
    let mut dx = seed;
    for &b in data {
        let al = b ^ (dx & 0xFF) as u8;
        dx = (dx >> 8) ^ CRC_TABLE[al as usize];
    }
    dx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::Ver;
    use crate::native::bits::Bits;

    #[test]
    fn written_values_read_back() {
        let mut w = BitW::new();
        w.bs(0);
        w.bs(256);
        w.bs(7);
        w.bs(-3);
        w.bl(100_000);
        w.bd(1.0);
        w.bd(2.5);
        w.dd(4.0, 4.0);
        w.dd(5.0, 4.0);
        w.dd(610043.5495204538, 610042.4576697992);
        w.dd(610043.5, 600000.25);
        w.h(5, 0x2A);
        w.h(4, 0);
        w.mc(-1413);
        w.umc(300);
        w.t("Città");
        let mut r = Bits::new(&w.buf, Ver::R2000);
        assert_eq!((r.bs(), r.bs(), r.bs(), r.bs(), r.bl()), (Ok(0), Ok(256), Ok(7), Ok(-3), Ok(100_000)));
        assert_eq!((r.bd(), r.bd(), r.dd(4.0), r.dd(4.0)), (Ok(1.0), Ok(2.5), Ok(4.0), Ok(5.0)));
        assert_eq!((r.dd(610042.4576697992), r.dd(600000.25)), (Ok(610043.5495204538), Ok(610043.5)));
        assert_eq!(r.h().map(|h| (h.code, h.value)), Ok((5, 0x2A)));
        assert_eq!(r.h().map(|h| (h.code, h.value)), Ok((4, 0)));
        assert_eq!((r.mc(), r.umc()), (Ok(-1413), Ok(300)));
        assert_eq!(r.t8().as_deref(), Ok("Città"));
    }

    #[test]
    fn unicode_escapes() {
        assert_eq!(unescape_unicode("Rugosit\\U+00E0 \\U+03A9"), "Rugosità Ω");
        assert_eq!(unescape_unicode("a\\U+zz b\\"), "a\\U+zz b\\");
    }
}
