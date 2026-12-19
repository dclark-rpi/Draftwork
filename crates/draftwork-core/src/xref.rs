// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! External references: blocks whose contents are the model space of another drawing.
//!
//! The contents are copied into the block when the drawing is opened, with the names
//! of layers, blocks and styles prefixed ("xref|name"), and are never written: a saved
//! file keeps the block, its path and its inserts only.

use crate::document::{Block, Document};
use crate::entity::{Entity, EntityKind};
use crate::style::Named;
use draftwork_geom::Point2;
use std::borrow::Cow;

/// A block that refers to another drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Xref {
    /// Path as stored in the file.
    pub path: String,
    /// Overlay: not shown when this drawing is itself referenced.
    pub overlay: bool,
    /// Unloaded by the user: kept, but neither read nor shown.
    pub unloaded: bool,
    /// Its drawing was found and read.
    pub loaded: bool,
}

/// Every name of an entity (layer, linetype, block, styles).
fn names_mut(e: &mut Entity, f: &mut dyn FnMut(NameKind, &mut String)) {
    use NameKind::*;
    f(Layer, &mut e.layer);
    f(Linetype, &mut e.linetype);
    match &mut e.kind {
        EntityKind::Insert(i) => {
            f(Block, &mut i.block);
            for a in &mut i.attributes {
                f(TextStyle, &mut a.text.style);
                if let Some(p) = &mut a.props {
                    f(Layer, &mut p.layer);
                    f(Linetype, &mut p.linetype);
                }
            }
        }
        EntityKind::Dimension(d) => {
            f(Block, &mut d.block);
            f(DimStyle, &mut d.style);
        }
        EntityKind::Text(t) => f(TextStyle, &mut t.style),
        EntityKind::MText(m) => f(TextStyle, &mut m.style),
        EntityKind::AttDef(a) => f(TextStyle, &mut a.text.style),
        EntityKind::Leader(l) => {
            f(DimStyle, &mut l.style);
            for m in l.text.iter_mut() {
                f(TextStyle, &mut m.style);
            }
            if let Some(p) = &mut l.text_props {
                f(Layer, &mut p.layer);
                f(Linetype, &mut p.linetype);
            }
        }
        EntityKind::Tolerance(t) => f(DimStyle, &mut t.style),
        EntityKind::Viewport(v) => v.frozen_layers.iter_mut().for_each(|l| f(Layer, l)),
        _ => {}
    }
}

/// The names an entity uses (layer, linetype, block, styles).
pub fn entity_names(e: &Entity) -> Vec<(NameKind, String)> {
    let mut out = vec![];
    names_mut(&mut e.clone(), &mut |k, n| out.push((k, n.clone())));
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NameKind {
    Layer,
    Linetype,
    Block,
    TextStyle,
    DimStyle,
}

/// Names that mean the same in every drawing.
fn common(kind: NameKind, n: &str) -> bool {
    match kind {
        NameKind::Layer => n == "0",
        NameKind::Linetype => n.is_empty() || ["BYLAYER", "BYBLOCK", "CONTINUOUS"].iter().any(|c| n.eq_ignore_ascii_case(c)),
        _ => n.is_empty(),
    }
}

/// Depends on the reference `xref` ("xref|name").
fn depends(name: &str, xref: &str) -> bool {
    name.split_once('|').is_some_and(|(x, _)| x.eq_ignore_ascii_case(xref))
}

fn retain<T: Named + Clone>(t: &mut crate::style::Table<T>, xref: &str) {
    let names: Vec<String> = t.iter().map(|x| x.name().to_string()).filter(|n| depends(n, xref)).collect();
    for n in names {
        t.remove(&n);
    }
}

impl Document {
    /// Names of the external references.
    pub fn xrefs(&self) -> Vec<String> {
        self.blocks().filter(|b| b.xref.is_some()).map(|b| b.name.clone()).collect()
    }

    /// Removes the contents of a reference and everything that came with it.
    pub fn clear_xref(&mut self, name: &str) {
        let blocks: Vec<String> = self.blocks().map(|b| b.name.clone()).filter(|n| depends(n, name)).collect();
        for b in blocks {
            self.remove_block(&b);
        }
        retain(&mut self.layers, name);
        retain(&mut self.linetypes, name);
        retain(&mut self.text_styles, name);
        retain(&mut self.dim_styles, name);
        if let Some(mut b) = self.block(name).cloned() {
            b.entities.clear();
            if let Some(x) = &mut b.xref {
                x.loaded = false;
            }
            self.insert_block(b);
        }
    }

    /// Changes the data of a reference (not what it shows).
    pub fn edit_xref(&mut self, name: &str, f: impl FnOnce(&mut Xref)) {
        if let Some(mut b) = self.block(name).cloned()
            && let Some(x) = &mut b.xref
        {
            f(x);
            self.insert_block(b);
        }
    }

    /// The document as it is written: references without contents.
    pub fn without_xref_contents(&self) -> Cow<'_, Document> {
        let names = self.xrefs();
        // Names of references of references, left by the program that wrote the file.
        let orphan = |n: &str| n.contains('|');
        let dependent = self.layers.iter().any(|l| orphan(&l.name))
            || self.linetypes.iter().any(|t| orphan(&t.name))
            || self.text_styles.iter().any(|t| orphan(&t.name))
            || self.dim_styles.iter().any(|t| orphan(&t.name));
        if names.is_empty() && !dependent {
            return Cow::Borrowed(self);
        }
        let mut d = self.clone();
        for n in names {
            d.clear_xref(&n);
        }
        // Nothing of this drawing may name them.
        fn rest<T: Named + Clone>(t: &mut crate::style::Table<T>) {
            let names: Vec<String> = t.iter().map(|x| x.name().to_string()).filter(|n| n.contains('|')).collect();
            for n in names {
                t.remove(&n);
            }
        }
        if !d.entities().chain(d.blocks().flat_map(|b| b.entities.iter())).any(|e| entity_names(e).iter().any(|(_, n)| orphan(n))) {
            rest(&mut d.layers);
            rest(&mut d.linetypes);
            rest(&mut d.text_styles);
            rest(&mut d.dim_styles);
        }
        Cow::Owned(d)
    }

    /// Fills the reference `name` with the model space of `source`. Its own overlays
    /// are left out, as AutoCAD does. The layers already known keep their state.
    pub fn fill_xref(&mut self, name: &str, source: &Document) {
        let Some(mut block) = self.block(name).cloned() else { return };
        // The names take the one of the block, however it was typed.
        let name = &*block.name.clone();
        let known: Vec<crate::style::Layer> = self.layers.iter().filter(|l| depends(&l.name, name)).cloned().collect();
        self.clear_xref(name);
        let prefixed = |kind: NameKind, n: &str| if common(kind, n) { n.to_string() } else { format!("{name}|{}", n.replace('|', "$0$")) };
        let hidden: Vec<String> = source.blocks().filter(|b| b.xref.as_ref().is_some_and(|x| x.overlay)).map(|b| b.name.to_uppercase()).collect();
        let take = |e: &Entity| -> Option<Entity> {
            match &e.kind {
                EntityKind::Insert(i) if hidden.contains(&i.block.to_uppercase()) => return None,
                EntityKind::Viewport(_) => return None,
                _ => {}
            }
            let mut e = e.clone();
            e.source = 0;
            names_mut(&mut e, &mut |k, n| *n = prefixed(k, n));
            Some(e)
        };
        for l in source.layers.iter().filter(|l| l.name != "0") {
            let mut l = l.clone();
            l.name = prefixed(NameKind::Layer, &l.name);
            l.linetype = prefixed(NameKind::Linetype, &l.linetype);
            if let Some(k) = known.iter().find(|k| k.name.eq_ignore_ascii_case(&l.name)) {
                (l.on, l.frozen, l.locked, l.color) = (k.on, k.frozen, k.locked, k.color);
            }
            self.layers.insert(l);
        }
        for t in source.linetypes.iter().filter(|t| !common(NameKind::Linetype, &t.name)) {
            let mut t = t.clone();
            t.name = prefixed(NameKind::Linetype, &t.name);
            self.linetypes.insert(t);
        }
        for t in source.text_styles.iter() {
            let mut t = t.clone();
            t.name = prefixed(NameKind::TextStyle, &t.name);
            self.text_styles.insert(t);
        }
        for t in source.dim_styles.iter() {
            let mut t = t.clone();
            t.name = prefixed(NameKind::DimStyle, &t.name);
            t.text_style = prefixed(NameKind::TextStyle, &t.text_style);
            self.dim_styles.insert(t);
        }
        let is_space = |n: &str| n.to_uppercase().starts_with("*PAPER_SPACE") || n.to_uppercase().starts_with("*MODEL_SPACE");
        let nested: Vec<Block> = source
            .blocks()
            .filter(|b| !is_space(&b.name) && !hidden.contains(&b.name.to_uppercase()))
            .map(|b| Block { name: prefixed(NameKind::Block, &b.name), entities: b.entities.iter().filter_map(take).collect(), xref: None, source: 0, ..b.clone() })
            .collect();
        block.entities = source.entities().filter_map(take).collect();
        if let Some(x) = &mut block.xref {
            x.loaded = true;
        }
        self.insert_blocks(nested.into_iter().chain([block]));
    }

    /// The drawing of a reference was not found: its inserts show its name, as AutoCAD
    /// does (nothing of this is written).
    pub fn xref_missing(&mut self, name: &str) {
        let Some(mut b) = self.block(name).cloned() else { return };
        let Some(x) = &b.xref else { return };
        let h = if self.header.text_size > 0.0 { self.header.text_size } else { 2.5 };
        b.entities = vec![Entity::new(crate::entity::Text::new(Point2::ZERO, h, &format!("Xref {}", x.path)))];
        self.insert_block(b);
    }

    /// Makes a reference part of the drawing: "xref|name" becomes "xref$0$name".
    pub fn bind_xref(&mut self, name: &str) {
        let bound = |n: &mut String| {
            if depends(n, name) {
                *n = n.replacen('|', "$0$", 1);
            }
        };
        fn rename<T: Named + Clone>(t: &mut crate::style::Table<T>, xref: &str, set: impl Fn(&mut T)) {
            let names: Vec<String> = t.iter().map(|x| x.name().to_string()).filter(|n| depends(n, xref)).collect();
            for n in names {
                t.rename(&n, &n.replacen('|', "$0$", 1), &set);
            }
        }
        rename(&mut self.layers, name, |l| {
            bound(&mut l.name);
            bound(&mut l.linetype);
        });
        rename(&mut self.linetypes, name, |t| bound(&mut t.name));
        rename(&mut self.text_styles, name, |t| bound(&mut t.name));
        rename(&mut self.dim_styles, name, |t| {
            bound(&mut t.name);
            bound(&mut t.text_style);
        });
        let blocks: Vec<String> = self.blocks().map(|b| b.name.clone()).filter(|n| depends(n, name)).collect();
        for b in blocks {
            self.rename_block(&b, &b.replacen('|', "$0$", 1));
        }
        self.retain_block_entities(|e| {
            names_mut(e, &mut |_, n| bound(n));
            true
        });
        if let Some(mut b) = self.block(name).cloned() {
            b.xref = None;
            self.insert_block(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{Insert, Line};

    fn source() -> Document {
        let mut s = Document::new();
        let mut l = Entity::new(Line::new(Point2::ZERO, Point2::new(10.0, 0.0)));
        l.layer = "Walls".into();
        s.add(l.clone());
        let mut b = Block::new("DOOR", Point2::ZERO);
        b.entities.push(l);
        s.insert_block(b);
        s.add(Entity::new(Insert::new("DOOR", Point2::new(0.0, 5.0))));
        // An overlay of the referenced drawing is not shown.
        let mut o = Block::new("OVER", Point2::ZERO);
        o.xref = Some(Xref { path: "over.dwg".into(), overlay: true, unloaded: false, loaded: false });
        s.insert_block(o);
        s.add(Entity::new(Insert::new("OVER", Point2::ZERO)));
        s
    }

    fn host() -> Document {
        let mut d = Document::new();
        let mut b = Block::new("Plan", Point2::ZERO);
        b.xref = Some(Xref { path: "plan.dwg".into(), overlay: false, unloaded: false, loaded: false });
        d.insert_block(b);
        d.add(Entity::new(Insert::new("Plan", Point2::new(100.0, 0.0))));
        d
    }

    #[test]
    fn fill_write_and_bind() {
        let mut d = host();
        let layers = d.layers.len();
        d.fill_xref("Plan", &source());
        assert!(d.layers.contains("Plan|Walls") && d.block("Plan|DOOR").is_some() && d.block("Plan|OVER").is_none());
        let b = d.block("Plan").unwrap();
        assert!(b.entities.len() == 2 && b.entities[0].layer == "Plan|Walls" && b.xref.as_ref().unwrap().loaded);
        assert!(d.extents().max.approx_eq(Point2::new(110.0, 5.0), 1e-9), "{:?}", d.extents());
        // Written without its contents.
        let w = d.without_xref_contents();
        assert!(w.block("Plan").unwrap().entities.is_empty() && w.block("Plan|DOOR").is_none() && w.layers.len() == layers);
        // The state of the layers survives a reload.
        let mut l = d.layers.get("Plan|Walls").unwrap().clone();
        l.on = false;
        d.layers.insert(l);
        d.fill_xref("plan", &source());
        assert!(!d.layers.get("Plan|Walls").unwrap().on);
        d.bind_xref("Plan");
        assert!(d.block("Plan").unwrap().xref.is_none() && d.block("Plan$0$DOOR").is_some() && d.layers.contains("Plan$0$Walls"));
        assert!(d.block("Plan").unwrap().entities.iter().any(|e| matches!(&e.kind, EntityKind::Insert(i) if i.block == "Plan$0$DOOR")));
        assert!(d.xrefs().is_empty() && !d.layers.iter().any(|l| l.name.contains('|')));
    }
}
