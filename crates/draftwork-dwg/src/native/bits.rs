// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Bit-level reader for the DWG compressed data types (ODA specification, chapter 2).

use super::Ver;

/// Error raised when a read goes past the end of the data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Eof;

pub type R<T> = std::result::Result<T, Eof>;

/// A handle reference: code (4 bits) and value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Href {
    pub code: u8,
    pub value: u64,
}

impl Href {
    /// Absolute handle, resolving relative codes (6, 8, A, C) against `base`.
    pub fn absolute(self, base: u64) -> u64 {
        match self.code {
            0x6 => base.wrapping_add(1),
            0x8 => base.wrapping_sub(1),
            0xA => base.wrapping_add(self.value),
            0xC => base.wrapping_sub(self.value),
            _ => self.value,
        }
    }
}

/// Entity color (ENC) or table color (CMC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DwgColor {
    /// ACI index (256 = by layer, 0 = by block).
    pub index: i16,
    /// True color as 0xRRGGBB, when present.
    pub rgb: Option<u32>,
    /// True when an AcDbColor handle follows in the handle stream.
    pub has_book: bool,
}

/// Reader over a byte slice at bit granularity (most significant bit first).
#[derive(Clone)]
pub struct Bits<'a> {
    pub data: &'a [u8],
    /// Current position in bits.
    pub pos: usize,
    /// Position (in bits) beyond which reads fail.
    pub end: usize,
    pub ver: Ver,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8], ver: Ver) -> Self {
        Bits {
            data,
            pos: 0,
            end: data.len() * 8,
            ver,
        }
    }

    pub fn at(data: &'a [u8], ver: Ver, pos: usize, end: usize) -> Self {
        Bits {
            data,
            pos,
            end: end.min(data.len() * 8),
            ver,
        }
    }

    pub fn b(&mut self) -> R<bool> {
        if self.pos >= self.end {
            return Err(Eof);
        }
        let v = self.data[self.pos >> 3] >> (7 - (self.pos & 7)) & 1;
        self.pos += 1;
        Ok(v == 1)
    }

    /// Reads `n` (≤ 8) bits as an unsigned value.
    fn bits(&mut self, n: usize) -> R<u8> {
        if self.pos + n > self.end {
            return Err(Eof);
        }
        let mut v = 0u8;
        for _ in 0..n {
            v = (v << 1) | self.data[self.pos >> 3] >> (7 - (self.pos & 7)) & 1;
            self.pos += 1;
        }
        Ok(v)
    }

    pub fn bb(&mut self) -> R<u8> {
        self.bits(2)
    }

    /// 3B: up to three bits, stopping at the first zero.
    pub fn b3(&mut self) -> R<u8> {
        let mut v = 0;
        for _ in 0..3 {
            let bit = self.b()?;
            v = (v << 1) | bit as u8;
            if !bit {
                break;
            }
        }
        Ok(v)
    }

    pub fn rc(&mut self) -> R<u8> {
        if self.pos & 7 == 0 {
            if self.pos + 8 > self.end {
                return Err(Eof);
            }
            let v = self.data[self.pos >> 3];
            self.pos += 8;
            Ok(v)
        } else {
            if self.pos + 8 > self.end {
                return Err(Eof);
            }
            let (i, s) = (self.pos >> 3, self.pos & 7);
            self.pos += 8;
            Ok(self.data[i] << s | self.data[i + 1] >> (8 - s))
        }
    }

    fn bytes<const N: usize>(&mut self) -> R<[u8; N]> {
        let mut out = [0u8; N];
        for b in out.iter_mut() {
            *b = self.rc()?;
        }
        Ok(out)
    }

    pub fn rs(&mut self) -> R<u16> {
        Ok(u16::from_le_bytes(self.bytes()?))
    }

    pub fn rl(&mut self) -> R<u32> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }

    pub fn rd(&mut self) -> R<f64> {
        Ok(f64::from_le_bytes(self.bytes()?))
    }

    pub fn bs(&mut self) -> R<i16> {
        Ok(match self.bb()? {
            0 => self.rs()? as i16,
            1 => self.rc()? as i16,
            2 => 0,
            _ => 256,
        })
    }

    pub fn bl(&mut self) -> R<i32> {
        Ok(match self.bb()? {
            0 => self.rl()? as i32,
            1 => self.rc()? as i32,
            _ => 0,
        })
    }

    pub fn bll(&mut self) -> R<u64> {
        let n = self.bits(3)?;
        let mut v = 0u64;
        for i in 0..n {
            v |= (self.rc()? as u64) << (8 * i);
        }
        Ok(v)
    }

    pub fn bd(&mut self) -> R<f64> {
        Ok(match self.bb()? {
            0 => self.rd()?,
            1 => 1.0,
            _ => 0.0,
        })
    }

    /// DD: bit double with a default value.
    pub fn dd(&mut self, default: f64) -> R<f64> {
        let mut b = default.to_le_bytes();
        match self.bb()? {
            0 => {}
            1 => {
                for x in b.iter_mut().take(4) {
                    *x = self.rc()?;
                }
            }
            2 => {
                b[4] = self.rc()?;
                b[5] = self.rc()?;
                for x in b.iter_mut().take(4) {
                    *x = self.rc()?;
                }
            }
            _ => return self.rd(),
        }
        Ok(f64::from_le_bytes(b))
    }

    pub fn rd2(&mut self) -> R<[f64; 2]> {
        Ok([self.rd()?, self.rd()?])
    }

    pub fn bd2(&mut self) -> R<[f64; 2]> {
        Ok([self.bd()?, self.bd()?])
    }

    pub fn bd3(&mut self) -> R<[f64; 3]> {
        Ok([self.bd()?, self.bd()?, self.bd()?])
    }

    /// BT: thickness (R2000+: one bit for 0.0).
    pub fn bt(&mut self) -> R<f64> {
        if self.b()? { Ok(0.0) } else { self.bd() }
    }

    /// BE: extrusion (R2000+: one bit for 0,0,1).
    pub fn be(&mut self) -> R<[f64; 3]> {
        if self.b()? {
            Ok([0.0, 0.0, 1.0])
        } else {
            self.bd3()
        }
    }

    /// MC read from the bit stream.
    pub fn mc(&mut self) -> R<i64> {
        let mut v: i64 = 0;
        let mut shift = 0;
        loop {
            let b = self.rc()?;
            if b & 0x80 == 0 {
                let neg = b & 0x40 != 0;
                v |= ((b & 0x3F) as i64) << shift;
                return Ok(if neg { -v } else { v });
            }
            v |= ((b & 0x7F) as i64) << shift;
            shift += 7;
            if shift > 63 {
                return Err(Eof);
            }
        }
    }

    /// Unsigned MC (no sign bit in the last byte).
    pub fn umc(&mut self) -> R<u64> {
        let mut v: u64 = 0;
        let mut shift = 0;
        loop {
            let b = self.rc()?;
            v |= ((b & 0x7F) as u64) << shift;
            if b & 0x80 == 0 {
                return Ok(v);
            }
            shift += 7;
            if shift > 63 {
                return Err(Eof);
            }
        }
    }

    /// MS: modular short (16-bit words, high bit = continuation).
    pub fn ms(&mut self) -> R<u32> {
        let mut v: u32 = 0;
        let mut shift = 0;
        loop {
            let w = self.rs()?;
            v |= ((w & 0x7FFF) as u32) << shift;
            if w & 0x8000 == 0 {
                return Ok(v);
            }
            shift += 15;
            if shift > 30 {
                return Err(Eof);
            }
        }
    }

    pub fn h(&mut self) -> R<Href> {
        let b = self.rc()?;
        let mut value = 0u64;
        for _ in 0..(b & 0x0F) {
            value = (value << 8) | self.rc()? as u64;
        }
        Ok(Href {
            code: b >> 4,
            value,
        })
    }

    /// OT: object type (bit short before R2010).
    pub fn ot(&mut self) -> R<u16> {
        if self.ver < Ver::R2010 {
            return Ok(self.bs()? as u16);
        }
        Ok(match self.bb()? {
            0 => self.rc()? as u16,
            1 => self.rc()? as u16 + 0x1F0,
            _ => self.rs()?,
        })
    }

    /// T: 8-bit text (BS length, then bytes in the drawing code page).
    pub fn t8(&mut self) -> R<String> {
        let n = self.bs()?.max(0) as usize;
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            v.push(self.rc()?);
        }
        while v.last() == Some(&0) {
            v.pop();
        }
        Ok(decode_ansi(&v))
    }

    /// TU: UTF-16 text (BS length in characters).
    pub fn tu(&mut self) -> R<String> {
        let n = self.bs()?.max(0) as usize;
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            v.push(self.rs()?);
        }
        while v.last() == Some(&0) {
            v.pop();
        }
        Ok(String::from_utf16_lossy(&v))
    }

    /// Text in the version's native form (TU for R2007+, T before).
    pub fn tv(&mut self) -> R<String> {
        if self.ver >= Ver::R2007 {
            self.tu()
        } else {
            self.t8()
        }
    }

    /// CMC: table color (R2004+: index, RGB and optional names).
    pub fn cmc(&mut self) -> R<DwgColor> {
        let idx = self.bs()?;
        if self.ver < Ver::R2004 {
            return Ok(DwgColor {
                index: idx,
                ..Default::default()
            });
        }
        let rgb = self.bl()? as u32;
        let flags = self.rc()?;
        if flags & 1 != 0 {
            self.tv()?;
        }
        if flags & 2 != 0 {
            self.tv()?;
        }
        Ok(color_from_rgb(rgb, idx))
    }

    /// ENC: entity color with optional true color and transparency.
    pub fn enc(&mut self) -> R<DwgColor> {
        if self.ver < Ver::R2004 {
            return Ok(DwgColor {
                index: self.bs()?,
                ..Default::default()
            });
        }
        let v = self.bs()? as u16;
        let flags = v & 0xFF00;
        let mut c = DwgColor {
            index: (v & 0x1FF) as i16,
            ..Default::default()
        };
        if flags & 0x8000 != 0 {
            let rgb = self.bl()? as u32;
            c = color_from_rgb(rgb, c.index);
        }
        if flags & 0x4000 != 0 {
            c.has_book = true;
        }
        if flags & 0x2000 != 0 {
            self.bl()?;
        }
        Ok(c)
    }

    /// Moves to the next byte boundary.
    pub fn align(&mut self) {
        self.pos = (self.pos + 7) & !7;
    }
}

/// Decodes a CMC/ENC RGB long: the high byte tells by-layer (0xC0), by-block (0xC1),
/// true color (0xC2) or ACI (0xC3).
fn color_from_rgb(rgb: u32, index: i16) -> DwgColor {
    match rgb >> 24 {
        0xC0 => DwgColor {
            index: 256,
            ..Default::default()
        },
        0xC1 => DwgColor {
            index: 0,
            ..Default::default()
        },
        0xC2 => DwgColor {
            index,
            rgb: Some(rgb & 0xFF_FFFF),
            has_book: false,
        },
        0xC3 => DwgColor {
            index: (rgb & 0xFF) as i16,
            ..Default::default()
        },
        _ => DwgColor {
            index,
            ..Default::default()
        },
    }
}

/// Windows-1252 decoding (code page of the files written in western locales).
pub fn decode_ansi(v: &[u8]) -> String {
    match std::str::from_utf8(v) {
        Ok(s) if v.iter().any(|b| *b >= 0x80) => s.to_string(),
        _ => v.iter().map(|&b| cp1252(b)).collect(),
    }
}

fn cp1252(b: u8) -> char {
    const HI: [u16; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160,
        0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013,
        0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    if (0x80..0xA0).contains(&b) {
        char::from_u32(HI[(b - 0x80) as usize] as u32).unwrap_or('?')
    } else {
        b as char
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_codes() {
        // BS: 10 (=0), 11 (=256), 01 + byte 0x05.
        let data = [0b1011_0100, 0b0001_0100, 0];
        let mut r = Bits::new(&data, Ver::R2004);
        assert_eq!((r.bs(), r.bs(), r.bs()), (Ok(0), Ok(256), Ok(5)));
        // BD 01 = 1.0, 10 = 0.0.
        let data = [0b0110_0000];
        let mut r = Bits::new(&data, Ver::R2004);
        assert_eq!((r.bd(), r.bd()), (Ok(1.0), Ok(0.0)));
        // Modular char examples from the specification.
        let mut r = Bits::new(&[0x82, 0x24], Ver::R2004);
        assert_eq!(r.mc(), Ok(4610));
        let mut r = Bits::new(&[0x85, 0x4B], Ver::R2004);
        assert_eq!(r.mc(), Ok(-1413));
        // Handle 5.1.0F.
        let mut r = Bits::new(&[0x51, 0x0F], Ver::R2004);
        assert_eq!(
            r.h(),
            Ok(Href {
                code: 5,
                value: 0x0F
            })
        );
        // DD with default 1.0 and code 00.
        let mut r = Bits::new(&[0], Ver::R2004);
        assert_eq!(r.dd(1.0), Ok(1.0));
    }
}
