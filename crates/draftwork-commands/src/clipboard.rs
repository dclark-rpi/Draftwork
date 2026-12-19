// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Clipboard commands: COPYCLIP, CUTCLIP, PASTECLIP (also across open drawings).

use crate::engine::{Command, Ctx};
use crate::prompt::{Input, Prompt, Step};
use draftwork_core::{Block, Document, Entity, EntityId};
use draftwork_geom::{Affine2, BBox, Point2};

/// Clipboard content: entities relative to the base point, plus the blocks they use.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    pub entities: Vec<Entity>,
    pub blocks: Vec<Block>,
    /// Where the base point was in the drawing (PASTEORIG).
    pub origin: Point2,
    /// The groups copied whole (description, selectable, places in `entities`): pasted
    /// as unnamed groups, as AutoCAD does.
    pub groups: Vec<(String, bool, Vec<usize>)>,
}

/// Copies the selection to a clip (base point = lower-left corner, as AutoCAD).
pub fn make_clip(doc: &Document, ids: &[EntityId]) -> Option<Clip> {
    let bb = ids.iter().fold(BBox::EMPTY, |b, id| b.union(&doc.bbox_of(*id)));
    if bb.is_empty() {
        return None;
    }
    Some(make_clip_at(doc, ids, bb.min))
}

/// Copies the selection to a clip with the given base point.
pub fn make_clip_at(doc: &Document, ids: &[EntityId], base: Point2) -> Clip {
    let sub = crate::blocks::extract_document(doc, ids, base);
    // The copies are in the order of `ids`, without those that are not there.
    let place: std::collections::HashMap<EntityId, usize> = ids.iter().filter(|id| doc.entity(**id).is_some()).enumerate().map(|(i, id)| (*id, i)).collect();
    let groups = doc
        .groups()
        .iter()
        .filter_map(|g| {
            let live: Option<Vec<usize>> = g.members.iter().filter(|m| doc.entity(**m).is_some()).map(|m| place.get(m).copied()).collect();
            live.filter(|l| !l.is_empty()).map(|l| (g.description.clone(), g.selectable, l))
        })
        .collect();
    Clip { entities: sub.entities().cloned().collect(), blocks: sub.blocks().cloned().collect(), origin: base, groups }
}

/// Adds the objects of a clip moved by `t`, with their layers and groups; the new ones.
pub fn paste(doc: &mut Document, c: &Clip, t: &Affine2) -> Vec<EntityId> {
    let mut ids = vec![];
    for e in &c.entities {
        doc.ensure_layer(&e.layer);
        ids.push(doc.add(e.transformed(t)));
    }
    for (description, selectable, members) in &c.groups {
        let members: Vec<EntityId> = members.iter().filter_map(|i| ids.get(*i).copied()).collect();
        let name = doc.free_group_name();
        doc.edit_groups(|list| list.push(draftwork_core::group::Group { name, description: description.clone(), selectable: *selectable, members }));
    }
    ids
}

#[derive(Default)]
pub struct CopyClipCmd {
    cut: bool,
}

impl CopyClipCmd {
    pub fn cut() -> Self {
        Self { cut: true }
    }

    fn run(&self, ctx: &mut Ctx, ids: Vec<EntityId>) -> Step {
        if let Some(c) = make_clip(ctx.doc, &ids) {
            ctx.print(if self.cut { draftwork_i18n::tf!("{} objects cut to the clipboard.", c.entities.len()) } else { draftwork_i18n::tf!("{} objects copied to the clipboard.", c.entities.len()) });
            ctx.vars.clipboard = Some(c);
            ctx.vars.clipboard_new = true;
            if self.cut {
                for id in ids {
                    ctx.doc.erase(id);
                }
            }
        }
        Step::Done
    }
}

impl Command for CopyClipCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let pre = ctx.take_selection();
        if pre.is_empty() {
            return Step::Prompt(Prompt::select("Select objects"));
        }
        self.run(ctx, pre)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::SelectionDone = input {
            let ids = ctx.take_selection();
            return self.run(ctx, ids);
        }
        Step::Done
    }
}

#[derive(Default)]
pub struct PasteClipCmd {
    clip: Option<Clip>,
}

impl Command for PasteClipCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        self.clip = ctx.vars.clipboard.clone();
        if self.clip.is_none() {
            ctx.print("The clipboard is empty.");
            return Step::Done;
        }
        // Blocks are needed for the preview too.
        for b in &self.clip.as_ref().unwrap().blocks {
            if ctx.doc.block(&b.name).is_none() {
                ctx.doc.insert_block(b.clone());
            }
        }
        Step::Prompt(Prompt::point("Specify insertion point"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let (Input::Point(p), Some(c)) = (input, &self.clip) {
            let ids = paste(ctx.doc, c, &Affine2::translation(p - Point2::ZERO));
            ctx.print(draftwork_i18n::tf!("{} objects pasted.", ids.len()));
        }
        Step::Done
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        let Some(c) = &self.clip else { return vec![] };
        let t = Affine2::translation(cursor - Point2::ZERO);
        c.entities.iter().take(2000).map(|e| e.transformed(&t)).collect()
    }
}

/// PASTEBLOCK: pastes the clipboard as a block, named as AutoCAD names them.
#[derive(Default)]
pub struct PasteBlockCmd {
    name: Option<String>,
}

impl Command for PasteBlockCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let Some(c) = ctx.vars.clipboard.clone().filter(|c| !c.entities.is_empty()) else {
            ctx.print("The clipboard is empty.");
            return Step::Done;
        };
        for b in &c.blocks {
            if ctx.doc.block(&b.name).is_none() {
                ctx.doc.insert_block(b.clone());
            }
        }
        // A$C and eight hexadecimal digits.
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let name = (0u64..)
            .map(|i| format!("A$C{:08X}", (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(i) >> 32) as u32))
            .find(|n| ctx.doc.block(n).is_none())
            .unwrap_or_default();
        let mut b = Block::new(&name, Point2::ZERO);
        b.entities = c.entities;
        for e in &b.entities {
            ctx.doc.ensure_layer(&e.layer);
        }
        ctx.doc.insert_block(b);
        self.name = Some(name);
        Step::Prompt(Prompt::point("Specify insertion point"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let (Input::Point(p), Some(name)) = (input, &self.name) {
            let e = ctx.doc.new_entity(draftwork_core::entity::Insert::new(name, p));
            ctx.doc.add(e);
            ctx.print(draftwork_i18n::tf!("Block \"{}\" inserted.", name));
        }
        Step::Done
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        self.name.iter().map(|n| Entity::new(draftwork_core::entity::Insert::new(n, cursor))).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, default_registry};
    use draftwork_core::Document;
    use draftwork_geom::Point2;

    #[test]
    fn copy_and_paste_between_documents() {
        let mut e = Engine::new(default_registry());
        let mut a = Document::new();
        let mut b = Document::new();
        let mut s = vec![];
        let c = Point2::ZERO;
        for t in ["C", "10,10", "5"] {
            e.text(t, c, &mut a, &mut s, 0.1);
        }
        s = a.entities().map(|x| x.id).collect();
        e.text("COPYCLIP", c, &mut a, &mut s, 0.1);
        e.text("PASTECLIP", c, &mut b, &mut s, 0.1);
        e.text("100,0", c, &mut b, &mut s, 0.1);
        assert_eq!(b.entity_count(), 1);
        let bb = b.extents();
        // Clip base = lower-left (5,5): pasted at (100,0) → circle centered at (105,5).
        assert!(bb.center().approx_eq(Point2::new(105.0, 5.0), 1e-9));
    }

    #[test]
    fn paste_as_block() {
        let mut e = Engine::new(default_registry());
        let mut a = Document::new();
        let mut s = vec![];
        let c = Point2::ZERO;
        for t in ["C", "10,10", "5", "L", "0,0", "20,0", ""] {
            e.text(t, c, &mut a, &mut s, 0.1);
        }
        s = a.entities().map(|x| x.id).collect();
        e.text("COPYCLIP", c, &mut a, &mut s, 0.1);
        assert!(std::mem::take(&mut e.vars.clipboard_new));
        e.text("PASTEBLOCK", c, &mut a, &mut s, 0.1);
        e.text("100,0", c, &mut a, &mut s, 0.1);
        let last = a.entities().last().unwrap();
        let draftwork_core::EntityKind::Insert(i) = &last.kind else { panic!("{:?}", last.kind) };
        assert!(i.block.starts_with("A$C") && i.block.len() == 11, "{}", i.block);
        assert_eq!(a.block(&i.block).unwrap().entities.len(), 2);
        // The block keeps the copy's base point (the lower left corner, 0,0) at the insertion point.
        assert!(a.bbox_of(last.id).min.approx_eq(Point2::new(100.0, 0.0), 1e-9));
        // Twice: another block.
        e.text("PASTEBLOCK", c, &mut a, &mut s, 0.1);
        e.text("0,50", c, &mut a, &mut s, 0.1);
        let names: std::collections::HashSet<String> = a.entities().filter_map(|x| match &x.kind {
            draftwork_core::EntityKind::Insert(i) => Some(i.block.clone()),
            _ => None,
        }).collect();
        assert_eq!(names.len(), 2);
    }

    /// Groups copied whole come back as unnamed groups of the pasted objects; those
    /// copied in part do not.
    #[test]
    fn groups_go_through_the_clipboard() {
        use draftwork_core::Group;
        let mut e = Engine::new(default_registry());
        let mut a = Document::new();
        let mut b = Document::new();
        let mut s = vec![];
        let c = Point2::ZERO;
        for t in ["C", "10,10", "5", "C", "30,10", "5", "L", "0,0", "20,0", "", "L", "0,5", "20,5", ""] {
            e.text(t, c, &mut a, &mut s, 0.1);
        }
        let ids: Vec<_> = a.entities().map(|x| x.id).collect();
        a.edit_groups(|g| {
            g.push(Group { name: "WHEELS".into(), description: "two".into(), selectable: true, members: vec![ids[0], ids[1]] });
            g.push(Group { name: "LINES".into(), description: String::new(), selectable: false, members: vec![ids[2], ids[3]] });
        });
        s = vec![ids[0], ids[1], ids[2]];
        e.text("COPYCLIP", c, &mut a, &mut s, 0.1);
        e.text("PASTECLIP", c, &mut b, &mut s, 0.1);
        e.text("100,0", c, &mut b, &mut s, 0.1);
        assert_eq!(b.entity_count(), 3);
        assert_eq!(b.groups().len(), 1);
        let g = &b.groups()[0];
        assert!(g.is_unnamed() && g.selectable && g.description == "two");
        assert!(g.members.iter().all(|m| matches!(b.entity(*m).unwrap().kind, draftwork_core::EntityKind::Circle(_))));
        // Where they were, in the same drawing: another group.
        e.text("PASTEORIG", c, &mut a, &mut s, 0.1);
        assert_eq!(a.groups().len(), 3);
        assert_eq!(a.groups()[2].members.len(), 2);
    }
}
