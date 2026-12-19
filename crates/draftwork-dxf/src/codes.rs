// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! DXF code/value pairs and ASCII/binary tokenization.

use crate::encoding::decode_text;
use crate::{DxfError, Result};

#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub code: i32,
    pub value: String,
    /// Line in the file (for error messages; 0 for binary DXF).
    pub line: usize,
}

impl Pair {
    pub fn f(&self) -> f64 {
        self.value.trim().parse().unwrap_or(0.0)
    }

    pub fn i(&self) -> i64 {
        let v = self.value.trim();
        v.parse::<i64>().unwrap_or_else(|_| v.parse::<f64>().map(|f| f as i64).unwrap_or(0))
    }

    pub fn is(&self, code: i32, value: &str) -> bool {
        self.code == code && self.value.trim().eq_ignore_ascii_case(value)
    }
}

const BINARY_SENTINEL: &[u8] = b"AutoCAD Binary DXF\r\n\x1a\0";

/// Converts the file content into code/value pairs.
pub fn tokenize(bytes: &[u8]) -> Result<Vec<Pair>> {
    if bytes.starts_with(BINARY_SENTINEL) {
        tokenize_binary(&bytes[BINARY_SENTINEL.len()..])
    } else {
        tokenize_ascii(bytes)
    }
}

fn tokenize_ascii(bytes: &[u8]) -> Result<Vec<Pair>> {
    // Strip the optional UTF-8 BOM.
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = decode_text(bytes);
    let mut pairs = Vec::with_capacity(text.len() / 12);
    let mut lines = text.split('\n').enumerate();
    while let Some((n, code_line)) = lines.next() {
        let code_str = code_line.trim();
        if code_str.is_empty() {
            // Trailing empty lines.
            continue;
        }
        let code: i32 = code_str.parse().map_err(|_| DxfError::Parse {
            line: n + 1,
            msg: format!("invalid group code: {code_str:?}"),
        })?;
        let value = match lines.next() {
            Some((_, v)) => v.strip_suffix('\r').unwrap_or(v).to_string(),
            None => String::new(),
        };
        let is_eof = code == 0 && value.trim() == "EOF";
        pairs.push(Pair { code, value, line: n + 1 });
        if is_eof {
            break;
        }
    }
    Ok(pairs)
}

enum BinKind {
    Str,
    F64,
    I16,
    I32,
    I64,
    Bool,
    Bin,
}

fn binary_kind(code: i32) -> BinKind {
    match code {
        0..=9 | 100..=109 | 300..=309 | 320..=369 | 390..=399 | 410..=419 | 430..=439
        | 470..=481 | 999 | 1000..=1003 | 1005..=1009 => BinKind::Str,
        10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059 => BinKind::F64,
        60..=79 | 170..=179 | 270..=289 | 370..=389 | 400..=409 | 1060..=1070 => BinKind::I16,
        90..=99 | 420..=429 | 440..=459 | 1071 => BinKind::I32,
        160..=169 => BinKind::I64,
        290..=299 => BinKind::Bool,
        310..=319 | 1004 => BinKind::Bin,
        _ => BinKind::Str,
    }
}

fn tokenize_binary(data: &[u8]) -> Result<Vec<Pair>> {
    let mut pairs = Vec::new();
    let mut i = 0usize;
    let err = |msg: &str| DxfError::Format(format!("binary DXF: {msg}"));
    let take = |i: &mut usize, n: usize| -> Result<&[u8]> {
        if *i + n > data.len() {
            return Err(err("unexpected end of file"));
        }
        let s = &data[*i..*i + n];
        *i += n;
        Ok(s)
    };
    while i < data.len() {
        let c = take(&mut i, 2)?;
        let code = i16::from_le_bytes([c[0], c[1]]) as i32;
        let value = match binary_kind(code) {
            BinKind::Str => {
                let start = i;
                while i < data.len() && data[i] != 0 {
                    i += 1;
                }
                let s = decode_text(&data[start..i]);
                i += 1;
                s
            }
            BinKind::F64 => {
                let b = take(&mut i, 8)?;
                f64::from_le_bytes(b.try_into().unwrap()).to_string()
            }
            BinKind::I16 => {
                let b = take(&mut i, 2)?;
                i16::from_le_bytes([b[0], b[1]]).to_string()
            }
            BinKind::I32 => {
                let b = take(&mut i, 4)?;
                i32::from_le_bytes(b.try_into().unwrap()).to_string()
            }
            BinKind::I64 => {
                let b = take(&mut i, 8)?;
                i64::from_le_bytes(b.try_into().unwrap()).to_string()
            }
            BinKind::Bool => {
                let b = take(&mut i, 1)?;
                (b[0] as i32).to_string()
            }
            BinKind::Bin => {
                let len = take(&mut i, 1)?[0] as usize;
                let b = take(&mut i, len)?;
                b.iter().map(|x| format!("{x:02X}")).collect()
            }
        };
        let is_eof = code == 0 && value == "EOF";
        pairs.push(Pair { code, value, line: 0 });
        if is_eof {
            break;
        }
    }
    Ok(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_pairs_crlf() {
        let p = tokenize(b"  0\r\nSECTION\r\n  2\r\nHEADER\r\n  0\r\nEOF\r\n").unwrap();
        assert_eq!(p.len(), 3);
        assert!(p[0].is(0, "SECTION"));
        assert_eq!(p[1].value, "HEADER");
    }

    #[test]
    fn binary_pairs() {
        let mut v = BINARY_SENTINEL.to_vec();
        v.extend_from_slice(&0i16.to_le_bytes());
        v.extend_from_slice(b"LINE\0");
        v.extend_from_slice(&10i16.to_le_bytes());
        v.extend_from_slice(&1.5f64.to_le_bytes());
        v.extend_from_slice(&0i16.to_le_bytes());
        v.extend_from_slice(b"EOF\0");
        let p = tokenize(&v).unwrap();
        assert_eq!(p.len(), 3);
        assert_eq!(p[1].f(), 1.5);
    }
}
