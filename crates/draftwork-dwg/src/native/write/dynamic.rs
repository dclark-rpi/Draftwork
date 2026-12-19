// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! References to dynamic blocks whose visibility state was changed: what AutoCAD needs to
//! know that their anonymous blocks are states of a dynamic block.

use super::bitw::{BitW, encode_ansi, r2007, r2013};
use draftwork_core::dynamic::{Kind, Record};
use draftwork_core::preserve::{ClassDef, Opaque, Preserved};
use draftwork_core::{Document, Entity, EntityKind};
use std::borrow::Cow;

const CLASS: &str = "ACDB_BLOCKREPRESENTATION_DATA";
/// What marks the value of a visibility parameter.
const MARK: [u32; 2] = [135625452, 184556386];

fn object(typ: u16, owner: u64, body: impl FnOnce(&mut BitW), more: Vec<(u8, u64)>) -> Opaque {
    let mut d = BitW::with_strings();
    d.bl(1); // reactors
    d.b(true); // no extension dictionary
    if r2013() {
        d.b(false);
    }
    body(&mut d);
    d.close_strings();
    let mut handles = vec![(4, owner), (4, owner)];
    handles.extend(more);
    Opaque { typ, entity: false, eed: vec![], bits: d.pos, data: d.buf, place: None, handles }
}

fn dictionary(owner: u64, items: &[(String, u64)]) -> Opaque {
    let body = |d: &mut BitW| {
        d.bl(items.len() as i32);
        d.bs(1);
        d.rc(1);
        items.iter().for_each(|i| d.t(&i.0));
    };
    object(42, owner, body, items.iter().map(|i| (3, i.1)).collect())
}

/// The value of a visibility parameter.
fn state_record(owner: u64, point: [f64; 3], state: &str) -> Opaque {
    let mut x = BitW::new();
    for m in MARK {
        x.rs(1071);
        x.rl(m);
    }
    for v in [25, 104] {
        x.rs(70);
        x.rs(v);
    }
    x.rs(10);
    point.into_iter().for_each(|v| x.rd(v));
    x.rs(1);
    if r2007() {
        let units: Vec<u16> = state.encode_utf16().collect();
        x.rs(units.len() as u16);
        units.into_iter().for_each(|u| x.rs(u));
    } else {
        let text = encode_ansi(state);
        x.rs(text.len() as u16);
        x.rc(30); // ANSI 1252
        x.bytes(&text);
    }
    xrecord(owner, x)
}

/// The value of another parameter.
fn value_record(owner: u64, r: &Record) -> Opaque {
    let mark: [u32; 2] = match r.kind {
        Kind::Linear => [18597260, 25303744],
        Kind::Rotation => [50242585, 68333042],
        _ => [6887019, 9372877],
    };
    let mut x = BitW::new();
    for m in mark {
        x.rs(1071);
        x.rl(m);
    }
    for v in [25, 104] {
        x.rs(70);
        x.rs(v);
    }
    let mut point = |p: [f64; 3]| {
        x.rs(10);
        p.into_iter().for_each(|v| x.rd(v));
    };
    point([r.base.x, r.base.y, 0.0]);
    point([r.end.x, r.end.y, 0.0]);
    point([0.0, 0.0, -1.0]);
    if r.kind == Kind::Rotation {
        point([r.origin.x, r.origin.y, 0.0]);
    }
    if r.kind == Kind::Flip {
        x.rs(70);
        x.rs(r.value as u16);
    }
    xrecord(owner, x)
}

fn xrecord(owner: u64, x: BitW) -> Opaque {
    let body = |d: &mut BitW| {
        d.bl(x.buf.len() as i32);
        d.bytes(&x.buf);
        d.bs(1);
    };
    object(79, owner, body, vec![])
}

/// The number of the class of the representation data, defined if it is not.
fn class(p: &mut Preserved) -> u16 {
    if let Some((n, _)) = p.classes.iter().find(|c| c.1.dxf == CLASS) {
        return *n;
    }
    let n = (1000..).find(|n| !p.classes.contains_key(n)).unwrap_or(1000);
    let c = ClassDef { dxf: CLASS.into(), cpp: "AcDbBlockRepresentationData".into(), app: "ObjectDBX Classes".into(), flags: 1153, zombie: false, entity: false, version: 25, maintenance: 20 };
    p.classes.insert(n, c);
    n
}

/// The tag of a block (`AcDbBlockRepBTag`) or of one of its entities, by its place.
fn tag(index: Option<i32>, handle: u64) -> Vec<u8> {
    let mut v = vec![70, 1, 0];
    if let Some(i) = index {
        v.push(71);
        v.extend(i.to_le_bytes());
    }
    v.push(5);
    v.extend(handle.to_be_bytes());
    v
}

/// The drawing with the states of its references among what is kept of the file.
pub fn with_states(doc: &Document) -> Cow<'_, Document> {
    let stateful = |e: &&Entity| matches!(&e.kind, EntityKind::Insert(i) if i.state.is_some() || !i.records.is_empty());
    let inserts: Vec<Entity> = doc.entities().filter(stateful).cloned().collect();
    let Some(p) = doc.preserved.as_deref().filter(|_| !inserts.is_empty()) else { return Cow::Borrowed(doc) };
    let mut p = p.clone();
    let mut d = doc.clone();
    let kept = p.objects.keys().chain(p.read.keys()).chain(p.tables.keys()).chain(p.eed.keys()).copied();
    let there = doc.blocks().flat_map(|b| b.entities.iter().map(|e| e.source).chain([b.source]));
    let mut next = kept.chain(doc.entities().map(|e| e.source)).chain(there).max().unwrap_or(0) + 0x100000;
    let mut take = || {
        next += 1;
        next
    };
    let typ = class(&mut p);
    for e in inserts {
        let EntityKind::Insert(ins) = &e.kind else { continue };
        let Some(block) = d.block(&ins.block).cloned().filter(|b| b.dynamic != 0) else { continue };
        let v = p.visibility.get(&block.dynamic).cloned();
        let source = if e.source != 0 { e.source } else { take() };
        // The block, once: copies of the reference share it.
        if block.source == 0 {
            let Some(def) = d.blocks().find(|b| b.source == block.dynamic).cloned() else { continue };
            let mut nb = block.clone();
            nb.source = take();
            p.eed.insert(nb.source, vec![("AcDbBlockRepBTag".into(), tag(None, block.dynamic))]);
            for (i, (x, o)) in nb.entities.iter_mut().zip(&def.entities).enumerate() {
                x.source = take();
                let mut eed = p.eed.get(&o.source).cloned().unwrap_or_default();
                eed.retain(|(a, _)| !a.eq_ignore_ascii_case("AcDbBlockRepETag"));
                eed.push(("AcDbBlockRepETag".into(), tag(Some(i as i32), o.source)));
                p.eed.insert(x.source, eed);
            }
            d.insert_block(nb);
        }
        let old = p.representations.get(&source).cloned().unwrap_or_default();
        let (ext, rep, cache, values, info) = (take(), take(), take(), take(), take());
        // The values: the node and what it says.
        let mut news: Vec<(String, u64, Opaque)> = vec![];
        if let (Some(state), Some(v)) = (&ins.state, v) {
            news.push((v.node.to_string(), take(), state_record(values, v.point, state)));
        }
        for r in &ins.records {
            news.push((r.node.to_string(), take(), value_record(values, r)));
        }
        // The other entries, that keep their objects, with one changed.
        let with = |list: &[(String, u64)], new: &[(String, u64)]| {
            let mut v: Vec<(String, u64)> = list.iter().filter(|x| !new.iter().any(|n| n.0 == x.0) && p.objects.contains_key(&x.1)).cloned().collect();
            v.extend(new.iter().cloned());
            v.sort();
            v
        };
        // What AutoCAD remembers of how it got there does not hold any more.
        let dicts = [
            (ext, source, with(&old.extension, &[("AcDbBlockRepresentation".to_string(), rep)])),
            (rep, ext, vec![("AcDbRepData".to_string(), info), ("AppDataCache".to_string(), cache)]),
            (cache, rep, vec![("ACAD_ENHANCEDBLOCKDATA".to_string(), values)]),
            (values, cache, with(&old.values, &news.iter().map(|n| (n.0.clone(), n.1)).collect::<Vec<_>>())),
        ];
        for (h, owner, items) in dicts {
            for (_, x) in &items {
                // They are owned by the new dictionary now.
                if let Some(o) = p.objects.get_mut(x) {
                    let was = o.handles.first().map(|h| h.1);
                    o.handles.iter_mut().take(2).filter(|x| Some(x.1) == was).for_each(|x| x.1 = h);
                }
            }
            p.objects.insert(h, dictionary(owner, &items));
        }
        p.objects.insert(info, object(typ, rep, |d| d.bs(1), vec![(5, block.dynamic)]));
        for (_, h, o) in news {
            p.objects.insert(h, o);
        }
        p.dictionaries.insert(source, ext);
        if e.source == 0 {
            d.modify(e.id, |x| x.source = source);
        }
    }
    d.preserved = Some(std::sync::Arc::new(p));
    Cow::Owned(d)
}
