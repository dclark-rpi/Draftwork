// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Reading of the ASCII DXF written by `draftwork-dxf` (the input of the DWG writer):
//! sections, records and group-code access.

use std::collections::HashMap;

/// One record: its type (group 0) and the pairs that follow.
#[derive(Clone, Debug, Default)]
pub struct Rec {
    pub kind: String,
    pub pairs: Vec<(i32, String)>,
}

impl Rec {
    pub fn get(&self, code: i32) -> Option<&str> {
        self.pairs.iter().find(|(c, _)| *c == code).map(|(_, v)| v.as_str())
    }

    pub fn all(&self, code: i32) -> impl Iterator<Item = &str> {
        self.pairs.iter().filter(move |(c, _)| *c == code).map(|(_, v)| v.as_str())
    }

    pub fn s(&self, code: i32) -> String {
        self.get(code).unwrap_or_default().to_string()
    }

    pub fn f(&self, code: i32, default: f64) -> f64 {
        self.get(code).and_then(|v| v.trim().parse().ok()).unwrap_or(default)
    }

    pub fn i(&self, code: i32, default: i64) -> i64 {
        self.get(code).and_then(|v| v.trim().parse().ok()).unwrap_or(default)
    }

    pub fn has(&self, code: i32) -> bool {
        self.get(code).is_some()
    }

    /// Point from codes x, x+10, x+20.
    pub fn pt(&self, x: i32) -> [f64; 3] {
        [self.f(x, 0.0), self.f(x + 10, 0.0), self.f(x + 20, 0.0)]
    }

    pub fn pt_or(&self, x: i32, default: [f64; 3]) -> [f64; 3] {
        [self.f(x, default[0]), self.f(x + 10, default[1]), self.f(x + 20, default[2])]
    }

    /// Hexadecimal handle of a code.
    pub fn h(&self, code: i32) -> u64 {
        self.get(code).and_then(|v| u64::from_str_radix(v.trim(), 16).ok()).unwrap_or(0)
    }

    /// The record's own handle (code 5, or 105 for DIMSTYLE).
    pub fn handle(&self) -> u64 {
        if self.has(5) { self.h(5) } else { self.h(105) }
    }

    /// The owner (the first 330 outside the `{ACAD_REACTORS` group).
    pub fn owner(&self) -> u64 {
        let mut in_group = false;
        for (c, v) in &self.pairs {
            match *c {
                102 => in_group = v.starts_with('{'),
                330 if !in_group => return u64::from_str_radix(v.trim(), 16).unwrap_or(0),
                _ => {}
            }
        }
        0
    }

    /// Pairs after the first occurrence of `100 = marker`.
    pub fn after(&self, marker: &str) -> Rec {
        let i = self.pairs.iter().position(|(c, v)| *c == 100 && v == marker).map(|i| i + 1).unwrap_or(self.pairs.len());
        Rec { kind: self.kind.clone(), pairs: self.pairs[i..].to_vec() }
    }

    /// Pairs before the first extended data group (1001).
    pub fn without_xdata(&self) -> Rec {
        let i = self.pairs.iter().position(|(c, _)| *c == 1001).unwrap_or(self.pairs.len());
        Rec { kind: self.kind.clone(), pairs: self.pairs[..i].to_vec() }
    }
}

/// A table: its TABLE record and its entries.
#[derive(Clone, Debug, Default)]
pub struct Table {
    pub head: Rec,
    pub entries: Vec<Rec>,
}

#[derive(Clone, Debug, Default)]
pub struct Dxf {
    /// Header variables by name ("$LTSCALE").
    pub header: HashMap<String, Rec>,
    pub classes: Vec<Rec>,
    /// Tables by name ("LAYER").
    pub tables: Vec<(String, Table)>,
    /// BLOCKS section in order (BLOCK, entities, ENDBLK...).
    pub blocks: Vec<Rec>,
    pub entities: Vec<Rec>,
    pub objects: Vec<Rec>,
}

impl Dxf {
    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.iter().find(|(n, _)| n == name).map(|(_, t)| t)
    }
}

/// Parses the DXF text.
pub fn parse(text: &str) -> Result<Dxf, String> {
    let mut lines = text.lines();
    let mut pairs: Vec<(i32, String)> = Vec::new();
    while let Some(c) = lines.next() {
        let Some(v) = lines.next() else { break };
        let code: i32 = c.trim().parse().map_err(|_| format!("invalid group code {c:?}"))?;
        // Text values keep their spaces; numbers are trimmed.
        let v = if matches!(code, 1..=4) { v.to_string() } else { v.trim().to_string() };
        pairs.push((code, v));
    }
    let mut dxf = Dxf::default();
    let mut i = 0;
    while i < pairs.len() {
        if pairs[i] != (0, "SECTION".to_string()) {
            i += 1;
            continue;
        }
        let name = pairs.get(i + 1).map(|p| p.1.clone()).unwrap_or_default();
        let start = i + 2;
        let mut end = start;
        while end < pairs.len() && pairs[end] != (0, "ENDSEC".to_string()) {
            end += 1;
        }
        let body = &pairs[start..end];
        match name.as_str() {
            "HEADER" => {
                let mut cur: Option<(String, Rec)> = None;
                for (c, v) in body {
                    if *c == 9 {
                        if let Some((n, r)) = cur.take() {
                            dxf.header.insert(n, r);
                        }
                        cur = Some((v.clone(), Rec::default()));
                    } else if let Some((_, r)) = cur.as_mut() {
                        r.pairs.push((*c, v.clone()));
                    }
                }
                if let Some((n, r)) = cur {
                    dxf.header.insert(n, r);
                }
            }
            "CLASSES" => dxf.classes = records(body),
            "TABLES" => {
                let mut cur: Option<(String, Table)> = None;
                for r in records(body) {
                    match r.kind.as_str() {
                        "TABLE" => cur = Some((r.s(2), Table { head: r, entries: vec![] })),
                        "ENDTAB" => {
                            if let Some(t) = cur.take() {
                                dxf.tables.push(t);
                            }
                        }
                        _ => {
                            if let Some((_, t)) = cur.as_mut() {
                                t.entries.push(r);
                            }
                        }
                    }
                }
            }
            "BLOCKS" => dxf.blocks = records(body),
            "ENTITIES" => dxf.entities = records(body),
            "OBJECTS" => dxf.objects = records(body),
            _ => {}
        }
        i = end + 1;
    }
    Ok(dxf)
}

fn records(body: &[(i32, String)]) -> Vec<Rec> {
    let mut out: Vec<Rec> = Vec::new();
    for (c, v) in body {
        if *c == 0 {
            out.push(Rec { kind: v.clone(), pairs: vec![] });
        } else if let Some(r) = out.last_mut() {
            r.pairs.push((*c, v.clone()));
        }
    }
    out
}
