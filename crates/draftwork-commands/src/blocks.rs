// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Block commands: BLOCK, INSERT, WBLOCK, PURGE.

use crate::engine::{Command, Ctx, Request};
use crate::prompt::{Input, Prompt, Step};
use draftwork_core::entity::*;
use draftwork_core::{Block, Document, Entity, EntityId};
use draftwork_geom::{Affine2, Point2, Vec2};

// ------------------------------------------------------------------ BLOCK

#[derive(Default)]
pub struct BlockCmd {
    name: String,
    base: Option<Point2>,
}

impl Command for BlockCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::text("Enter block name"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Text(t) if self.name.is_empty() => {
                let name = t.trim().to_string();
                if name.is_empty() || name.starts_with('*') || name.contains(['<', '>', '/', '\\', '"', ':', '?', '|', '=']) {
                    ctx.print("Invalid block name.");
                    return Step::Prompt(Prompt::text("Enter block name"));
                }
                if ctx.doc.block(&name).is_some() {
                    ctx.print(draftwork_i18n::tf!("Block \"{}\" already exists and will be redefined.", name));
                }
                self.name = name;
                Step::Prompt(Prompt::point("Specify insertion base point"))
            }
            Input::Point(p) if self.base.is_none() => {
                self.base = Some(p);
                Step::Prompt(Prompt::select("Select objects"))
            }
            Input::SelectionDone => {
                let ids = ctx.take_selection();
                if ids.is_empty() {
                    ctx.print("No objects selected: block not created.");
                    return Step::Done;
                }
                let base = self.base.unwrap();
                let mut block = Block::new(&self.name, base);
                block.entities = ids.iter().filter_map(|id| ctx.doc.entity(*id).cloned()).collect();
                let mut ins = Insert::new(&self.name, base);
                ins.attributes = block.attributes_for(&ins, &[]);
                ctx.doc.insert_block(block);
                // As AutoCAD "Convert to block": the objects are replaced by an insert.
                for id in &ids {
                    ctx.doc.erase(*id);
                }
                ctx.doc.add(ctx.doc.new_entity(ins));
                ctx.print(draftwork_i18n::tf!("Block \"{}\" created with {} objects.", self.name, ids.len()));
                Step::Done
            }
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ INSERT

#[derive(Default)]
pub struct InsertCmd {
    name: Option<String>,
    scale: f64,
    rotation_deg: f64,
    /// Pending sub-prompt: 'S' scale, 'R' rotation.
    sub: Option<char>,
    /// Insert waiting for its attribute values.
    pending: Option<Entity>,
    /// Attributes still to ask: (tag, prompt, default).
    asks: Vec<(String, String, String)>,
    values: Vec<(String, String)>,
}

impl InsertCmd {
    fn point_prompt(&self) -> Step {
        Step::Prompt(Prompt::point("Specify insertion point").keywords(&[("Scale", "S"), ("Rotate", "R")]))
    }

    /// Prompt for the next attribute value.
    fn value_prompt(&self) -> Step {
        let (tag, prompt, default) = &self.asks[self.values.len()];
        let msg = if prompt.trim().is_empty() { tag.as_str() } else { prompt.as_str() };
        let mut p = Prompt::text(msg);
        p.default = Some(default.clone());
        Step::Prompt(p)
    }

    /// Adds the insert with the attributes collected so far (defaults for the rest).
    fn finish(&mut self, ctx: &mut Ctx) -> Step {
        if let Some(mut e) = self.pending.take() {
            if let (EntityKind::Insert(ins), Some(block)) = (&mut e.kind, ctx.doc.block(self.name.as_deref().unwrap_or_default())) {
                ins.attributes = block.attributes_for(ins, &self.values);
            }
            ctx.doc.add(e);
        }
        Step::Done
    }

    fn entity_at(&self, p: Point2) -> Option<Entity> {
        let mut ins = Insert::new(self.name.as_deref()?, p);
        ins.scale = Vec2::new(self.scale, self.scale);
        ins.rotation = draftwork_geom::deg_to_rad(self.rotation_deg);
        Some(Entity::new(ins))
    }
}

impl Command for InsertCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        self.scale = ctx.vars.insert_scale;
        self.rotation_deg = ctx.vars.insert_rotation;
        let mut p = Prompt::text("Enter block name");
        if let Some(d) = ctx.vars.last_block.clone() {
            p = p.with_default(d);
        }
        Step::Prompt(p)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if self.pending.is_some() {
            let default = self.asks[self.values.len()].2.clone();
            let value = match input {
                Input::Text(t) => t,
                Input::Enter => default,
                _ => return self.finish(ctx),
            };
            let tag = self.asks[self.values.len()].0.clone();
            self.values.push((tag, value));
            return if self.values.len() < self.asks.len() { self.value_prompt() } else { self.finish(ctx) };
        }
        if let Some(which) = self.sub.take() {
            if let Input::Value(v) = input {
                if which == 'S' && v > 0.0 {
                    self.scale = v;
                    ctx.vars.insert_scale = v;
                } else if which == 'R' {
                    self.rotation_deg = v;
                    ctx.vars.insert_rotation = v;
                }
            }
            return self.point_prompt();
        }
        match input {
            Input::Text(t) if self.name.is_none() => {
                let name = t.trim();
                match ctx.doc.block(name) {
                    Some(b) => {
                        self.name = Some(b.name.clone());
                        ctx.vars.last_block = Some(b.name.clone());
                        self.point_prompt()
                    }
                    None => {
                        ctx.print(draftwork_i18n::tf!("Block \"{}\" not found.", name));
                        Step::Prompt(Prompt::text("Enter block name"))
                    }
                }
            }
            Input::Enter if self.name.is_none() => match ctx.vars.last_block.clone() {
                Some(n) if ctx.doc.block(&n).is_some() => {
                    self.name = Some(n);
                    self.point_prompt()
                }
                _ => Step::Done,
            },
            Input::Keyword(k) => {
                let s = k == "S";
                self.sub = Some(if s { 'S' } else { 'R' });
                Step::Prompt(if s {
                    Prompt::value("Specify scale factor").with_default(self.scale)
                } else {
                    Prompt::value("Specify rotation angle (degrees)").with_default(self.rotation_deg)
                })
            }
            Input::Point(p) => {
                let Some(mut e) = self.entity_at(p) else { return Step::Done };
                let props = ctx.doc.new_entity(PointEnt { pos: p });
                e = e.with_props_of(&props);
                self.pending = Some(e);
                // Values asked for every non-preset attribute definition, in order.
                self.asks = ctx
                    .doc
                    .block(self.name.as_deref().unwrap_or_default())
                    .map(|b| b.attdefs().filter(|a| !a.preset).map(|a| (a.tag.clone(), a.prompt.clone(), a.default.clone())).collect())
                    .unwrap_or_default();
                if self.asks.is_empty() { self.finish(ctx) } else { self.value_prompt() }
            }
            _ => Step::Done,
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        match &self.pending {
            Some(e) => vec![e.clone()],
            None => self.entity_at(cursor).into_iter().collect(),
        }
    }
}

// ------------------------------------------------------------------ WBLOCK

#[derive(Default)]
pub struct WBlockCmd {
    ids: Vec<EntityId>,
}

impl Command for WBlockCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let pre = ctx.take_selection();
        if pre.is_empty() {
            return Step::Prompt(Prompt::select("Select objects to write to file"));
        }
        self.ids = pre;
        Step::Prompt(Prompt::point("Specify base point"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => {
                self.ids = ctx.take_selection();
                if self.ids.is_empty() {
                    return Step::Done;
                }
                Step::Prompt(Prompt::point("Specify base point"))
            }
            Input::Point(p) => {
                ctx.requests.push(Request::WriteBlock { ids: self.ids.clone(), base: p });
                Step::Done
            }
            _ => Step::Done,
        }
    }
}

/// Builds a new document containing copies of `ids` moved so that `base` is the origin,
/// with the layers, linetypes and blocks they need (WBLOCK).
pub fn extract_document(doc: &Document, ids: &[EntityId], base: Point2) -> Document {
    let mut out = Document::new();
    let t = Affine2::translation(-base);
    let mut needed_blocks: Vec<String> = vec![];
    for id in ids {
        let Some(e) = doc.entity(*id) else { continue };
        collect_blocks(doc, e, &mut needed_blocks);
        if let Some(l) = doc.layers.get(&e.layer) {
            out.layers.insert(l.clone());
        }
        out.add(e.transformed(&t));
    }
    for name in needed_blocks {
        if let Some(b) = doc.block(&name) {
            for e in &b.entities {
                if let Some(l) = doc.layers.get(&e.layer) {
                    out.layers.insert(l.clone());
                }
            }
            let mut b = b.clone();
            b.source = 0;
            b.entities.iter_mut().for_each(|e| e.source = 0);
            out.insert_block(b);
        }
    }
    for lt in doc.linetypes.iter() {
        out.linetypes.insert(lt.clone());
    }
    for d in doc.dim_styles.iter() {
        out.dim_styles.insert(d.clone());
    }
    out.clear_history();
    out
}

/// Copies a block of another drawing, with the blocks, layers, linetypes and styles it
/// needs; what `dst` already has stays as it is. False when it has the block.
pub fn import_block(dst: &mut Document, src: &Document, name: &str) -> bool {
    use draftwork_core::xref::{NameKind, entity_names};
    if dst.block(name).is_some() {
        return false;
    }
    let mut names = vec![];
    collect_blocks(src, &Entity::new(Insert::new(name, Point2::ZERO)), &mut names);
    dst.edit_tables(|d| {
        let mut new = vec![];
        for n in names {
            let Some(b) = src.block(&n).filter(|_| d.block(&n).is_none()) else { continue };
            for (kind, used) in b.entities.iter().flat_map(entity_names) {
                match kind {
                    NameKind::Layer => {
                        if let Some(l) = src.layers.get(&used).filter(|_| !d.layers.contains(&used)).cloned() {
                            if let Some(lt) = src.linetypes.get(&l.linetype).filter(|_| !d.linetypes.contains(&l.linetype)) {
                                d.linetypes.insert(lt.clone());
                            }
                            d.layers.insert(l);
                        }
                    }
                    NameKind::Linetype => {
                        if let Some(l) = src.linetypes.get(&used).filter(|_| !d.linetypes.contains(&used)) {
                            d.linetypes.insert(l.clone());
                        }
                    }
                    NameKind::TextStyle => {
                        if let Some(s) = src.text_styles.get(&used).filter(|_| !d.text_styles.contains(&used)) {
                            d.text_styles.insert(s.clone());
                        }
                    }
                    NameKind::DimStyle => {
                        if let Some(s) = src.dim_styles.get(&used).filter(|_| !d.dim_styles.contains(&used)).cloned() {
                            if let Some(t) = src.text_styles.get(&s.text_style).filter(|_| !d.text_styles.contains(&s.text_style)) {
                                d.text_styles.insert(t.clone());
                            }
                            d.dim_styles.insert(s);
                        }
                    }
                    NameKind::Block => {}
                }
            }
            let mut b = b.clone();
            b.source = 0;
            b.entities.iter_mut().for_each(|e| e.source = 0);
            new.push(b);
        }
        d.insert_blocks(new);
    });
    true
}

fn collect_blocks(doc: &Document, e: &Entity, out: &mut Vec<String>) {
    let name = match &e.kind {
        EntityKind::Insert(i) => i.block.clone(),
        EntityKind::Dimension(d) => d.block.clone(),
        _ => return,
    };
    if out.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
        return;
    }
    out.push(name.clone());
    if let Some(b) = doc.block(&name) {
        for be in &b.entities {
            collect_blocks(doc, be, out);
        }
    }
}

// ------------------------------------------------------------------ PURGE

pub struct PurgeCmd;

impl Command for PurgeCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let (b, l) = ctx.doc.purge();
        ctx.print(draftwork_i18n::tf!("Purged {} unused blocks and {} layers.", b, l));
        Step::Done
    }

    fn input(&mut self, _ctx: &mut Ctx, _input: Input) -> Step {
        Step::Done
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, default_registry};
    use draftwork_core::{Document, EntityKind};
    use draftwork_geom::Point2;

    #[test]
    fn block_then_insert() {
        let mut e = Engine::new(default_registry());
        let mut d = Document::new();
        let mut s = vec![];
        let c = Point2::ZERO;
        for t in ["C", "0,0", "5", "L", "-5,0", "5,0", ""] {
            e.text(t, c, &mut d, &mut s, 0.1);
        }
        s = d.entities().map(|x| x.id).collect();
        for t in ["BLOCK", "SCREW", "0,0"] {
            e.text(t, c, &mut d, &mut s, 0.1);
        }
        e.enter(&mut d, &mut s, 0.1);
        assert!(d.block("SCREW").is_some());
        assert_eq!(d.entity_count(), 1);
        for t in ["INSERTCMD", "SCREW", "100,0"] {
            e.text(t, c, &mut d, &mut s, 0.1);
        }
        assert_eq!(d.entity_count(), 2);
        assert!(d.entities().all(|x| matches!(x.kind, EntityKind::Insert(_))));
        let bb = d.extents();
        assert!((bb.max.x - 105.0).abs() < 1e-9);
    }

    #[test]
    fn blocks_come_with_what_they_need() {
        use draftwork_core::Entity;
        use draftwork_core::entity::{Insert, Line};
        let mut src = Document::new();
        src.layers.insert(draftwork_core::Layer::new("Steel"));
        let mut inner = draftwork_core::Block::new("BOLT", Point2::ZERO);
        let mut l = Entity::new(Line::new(Point2::ZERO, Point2::new(1.0, 0.0)));
        l.layer = "Steel".into();
        inner.entities.push(l);
        let mut outer = draftwork_core::Block::new("PLATE", Point2::ZERO);
        outer.entities.push(Entity::new(Insert::new("BOLT", Point2::ZERO)));
        src.insert_block(inner);
        src.insert_block(outer);
        src.insert_block(draftwork_core::Block::new("OTHER", Point2::ZERO));
        let mut d = Document::new();
        d.begin("INSERT");
        assert!(super::import_block(&mut d, &src, "PLATE"));
        d.commit();
        assert!(d.block("BOLT").is_some() && d.layers.contains("Steel") && d.block("OTHER").is_none());
        assert!(!super::import_block(&mut d, &src, "plate"));
        d.undo();
        assert!(d.block("PLATE").is_none() && d.block("BOLT").is_none() && !d.layers.contains("Steel"));
    }
}
