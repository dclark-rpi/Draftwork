// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Block attributes and block editor commands: ATTDEF, ATTEDIT, ATTSYNC, BEDIT,
//! BSAVE and BCLOSE.

use crate::engine::{Command, Ctx, Request};
use crate::prompt::{Input, InputMode, Prompt, Step};
use draftwork_core::entity::*;
use draftwork_core::{Document, Entity, EntityId};
use draftwork_geom::Point2;

fn n(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

// ------------------------------------------------------------------ ATTDEF

/// ATTDEF: modes, tag, prompt, default value, start point and height.
#[derive(Default)]
pub struct AttDefCmd {
    stage: u8,
    invisible: bool,
    constant: bool,
    preset: bool,
    tag: String,
    prompt: String,
    default: String,
    insert: Option<Point2>,
}

impl AttDefCmd {
    fn yn(b: bool) -> &'static str {
        if b { "Y" } else { "N" }
    }

    fn modes_prompt(&self, ctx: &mut Ctx) -> Step {
        ctx.print(draftwork_i18n::tf!(
            "Current attribute modes: Invisible={} Constant={} Preset={}",
            Self::yn(self.invisible),
            Self::yn(self.constant),
            Self::yn(self.preset)
        ));
        Step::Prompt(
            Prompt::new("Enter an option to change", InputMode::Keyword)
                .keywords(&[("Invisible", "I"), ("Constant", "C"), ("Preset", "P"), ("Done", "D")])
                .with_default("Done"),
        )
    }

    fn attdef(&self, doc: &Document, insert: Point2, height: f64) -> AttDef {
        let mut a = AttDef::new(insert, height, &self.tag, &self.prompt, &self.default);
        a.text.style = doc.header.current_text_style.clone();
        a.invisible = self.invisible;
        a.constant = self.constant;
        a.preset = self.preset;
        a
    }
}

impl Command for AttDefCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        self.modes_prompt(ctx)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match self.stage {
            0 => match input {
                Input::Keyword(k) if k != "D" => {
                    match k.as_str() {
                        "I" => self.invisible = !self.invisible,
                        "C" => self.constant = !self.constant,
                        _ => self.preset = !self.preset,
                    }
                    self.modes_prompt(ctx)
                }
                Input::Keyword(_) | Input::Enter => {
                    self.stage = 1;
                    Step::Prompt(Prompt::text("Enter attribute tag name"))
                }
                _ => Step::Done,
            },
            1 => match input {
                Input::Text(t) if !t.trim().is_empty() && !t.trim().contains(' ') => {
                    self.tag = t.trim().to_uppercase();
                    self.stage = 2;
                    if self.constant {
                        self.stage = 3;
                        return Step::Prompt(Prompt::text("Enter attribute value"));
                    }
                    Step::Prompt(Prompt::text("Enter attribute prompt"))
                }
                Input::Text(_) => {
                    ctx.print("The tag cannot be empty or contain spaces.");
                    Step::Prompt(Prompt::text("Enter attribute tag name"))
                }
                _ => Step::Done,
            },
            2 => {
                self.prompt = match input {
                    Input::Text(t) => t,
                    _ => self.tag.clone(),
                };
                self.stage = 3;
                Step::Prompt(Prompt::text("Enter default attribute value"))
            }
            3 => {
                if let Input::Text(t) = input {
                    self.default = t;
                }
                self.stage = 4;
                Step::Prompt(Prompt::point("Specify start point of text"))
            }
            4 => match input {
                Input::Point(p) => {
                    self.insert = Some(p);
                    self.stage = 5;
                    Step::Prompt(Prompt::value("Specify height").with_default(n(ctx.doc.header.text_size)).with_base(p))
                }
                _ => Step::Done,
            },
            _ => {
                let p = self.insert.unwrap();
                let mut h = match input {
                    Input::Value(v) => v,
                    Input::Point(q) => q.distance(p),
                    _ => ctx.doc.header.text_size,
                };
                if h <= 0.0 {
                    h = ctx.doc.header.text_size;
                }
                ctx.doc.header.text_size = h;
                let a = self.attdef(ctx.doc, p, h);
                ctx.doc.add(ctx.doc.new_entity(a));
                Step::Done
            }
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        match self.stage {
            4 => vec![Entity::new(self.attdef(doc, cursor, doc.header.text_size))],
            _ => vec![],
        }
    }
}

// ------------------------------------------------------------------ ATTEDIT

/// ATTEDIT: picks a block reference with attributes and opens the editor.
#[derive(Default)]
pub struct AttEditCmd;

fn first_with_attributes(doc: &Document, ids: &[EntityId]) -> Option<EntityId> {
    ids.iter().copied().find(|id| matches!(doc.entity(*id).map(|e| &e.kind), Some(EntityKind::Insert(i)) if !i.attributes.is_empty()))
}

impl Command for AttEditCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let pre = ctx.take_selection();
        if let Some(id) = first_with_attributes(ctx.doc, &pre) {
            ctx.requests.push(Request::AttributeEditor(id));
            return Step::Done;
        }
        Step::Prompt(Prompt::select("Select block reference"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::SelectionDone = input {
            let sel = ctx.take_selection();
            match first_with_attributes(ctx.doc, &sel) {
                Some(id) => ctx.requests.push(Request::AttributeEditor(id)),
                None => ctx.print("The selected object is not a block with attributes."),
            }
        }
        Step::Done
    }
}

// ------------------------------------------------------------------ block name

/// Block named by the pre-selected insert, if any.
fn preselected_block(ctx: &mut Ctx) -> Option<String> {
    let pre = ctx.take_selection();
    pre.iter().find_map(|id| match ctx.doc.entity(*id).map(|e| &e.kind) {
        Some(EntityKind::Insert(i)) => Some(i.block.clone()),
        _ => None,
    })
}

fn block_name_prompt(ctx: &Ctx) -> Step {
    let mut p = Prompt::text("Enter block name");
    if let Some(d) = ctx.vars.last_block.clone() {
        p.default = Some(d);
    }
    Step::Prompt(p)
}

/// Block name typed on the command line (Enter = last block used).
fn typed_block_name(ctx: &Ctx, input: Input) -> Option<String> {
    match input {
        Input::Text(t) if !t.trim().is_empty() => Some(t.trim().to_string()),
        Input::Enter => ctx.vars.last_block.clone(),
        _ => None,
    }
}

// ------------------------------------------------------------------ ATTSYNC

/// ATTSYNC: updates the attributes of every insert of a block to its definitions.
#[derive(Default)]
pub struct AttSyncCmd;

impl AttSyncCmd {
    fn sync(ctx: &mut Ctx, name: &str) -> Step {
        if ctx.doc.block(name).is_none() {
            ctx.print(draftwork_i18n::tf!("Block \"{}\" not found.", name));
            return Step::Done;
        }
        let updated = ctx.doc.synced_inserts(name);
        let n = updated.len();
        for e in updated {
            ctx.doc.replace(e.id, e);
        }
        ctx.print(draftwork_i18n::tf!("{} block references updated.", n));
        Step::Done
    }
}

impl Command for AttSyncCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        match preselected_block(ctx) {
            Some(name) => Self::sync(ctx, &name),
            None => block_name_prompt(ctx),
        }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match typed_block_name(ctx, input) {
            Some(name) => Self::sync(ctx, &name),
            None => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ BEDIT / BSAVE / BCLOSE

/// BEDIT: opens the block editor (a new block is created when the name is new).
#[derive(Default)]
pub struct BEditCmd;

impl BEditCmd {
    fn open(ctx: &mut Ctx, name: &str) -> Step {
        if name.starts_with('*') || name.contains(['<', '>', '/', '\\', '"', ':', '?', '|', '=']) {
            ctx.print("Invalid block name.");
            return Step::Done;
        }
        let name = ctx.doc.block(name).map(|b| b.name.clone()).unwrap_or_else(|| name.to_string());
        ctx.vars.last_block = Some(name.clone());
        ctx.requests.push(Request::BlockEditor(name));
        Step::Done
    }
}

impl Command for BEditCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if let Some(b) = &ctx.vars.block_editor {
            ctx.print(draftwork_i18n::tf!("The block editor is already open on \"{}\".", b));
            return Step::Done;
        }
        match preselected_block(ctx) {
            Some(name) => Self::open(ctx, &name),
            None => block_name_prompt(ctx),
        }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match typed_block_name(ctx, input) {
            Some(name) => Self::open(ctx, &name),
            None => Step::Done,
        }
    }
}

/// REFEDIT: edits a block in place, with the rest of the drawing in sight.
#[derive(Default)]
pub struct RefEditCmd;

impl RefEditCmd {
    fn begin(ctx: &mut Ctx, id: draftwork_core::EntityId) -> Step {
        if ctx.doc.is_locked(id) {
            ctx.print("The object is on a locked layer.");
            return Step::Done;
        }
        match ctx.doc.begin_refedit(id) {
            Ok(()) => {
                let name = ctx.doc.refedit.as_ref().map(|r| r.block.clone()).unwrap_or_default();
                ctx.print(draftwork_i18n::tf!("Editing \"{}\" in place. REFCLOSE saves or discards the changes.", name));
            }
            Err(m) => ctx.print(m),
        }
        ctx.selection.clear();
        Step::Done
    }
}

impl Command for RefEditCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.doc.refedit.is_some() {
            ctx.print("A block is already being edited in place: REFCLOSE ends it.");
            return Step::Done;
        }
        if ctx.vars.block_editor.is_some() || ctx.vars.paper.is_some() {
            ctx.print("This command works in the model space only.");
            return Step::Done;
        }
        let pre: Vec<_> = ctx.selection.iter().copied().filter(|id| ctx.doc.can_refedit(*id).is_ok()).collect();
        if let [id] = pre[..] {
            return Self::begin(ctx, id);
        }
        Step::Prompt(Prompt::entity("Select reference"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Entity(id, _) => Self::begin(ctx, id),
            _ => Step::Done,
        }
    }
}

/// REFCLOSE: ends REFEDIT, saving the block or not.
#[derive(Default)]
pub struct RefCloseCmd;

impl Command for RefCloseCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.doc.refedit.is_none() {
            ctx.print("No block is being edited in place.");
            return Step::Done;
        }
        Step::Prompt(
            Prompt::new("Enter option", crate::prompt::InputMode::Keyword).keywords(&[("Save changes", "S"), ("Discard changes", "D")]).with_default("Save changes"),
        )
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let save = match input {
            Input::Keyword(k) => k == "S",
            Input::Enter => true,
            _ => return Step::Done,
        };
        let name = ctx.doc.refedit.as_ref().map(|r| r.block.clone()).unwrap_or_default();
        let done = ctx.doc.end_refedit(save);
        ctx.print(match (done, save) {
            (true, true) => draftwork_i18n::tf!("Block \"{}\" saved.", name),
            (true, false) => draftwork_i18n::tr("The changes were discarded.").into(),
            (false, _) => draftwork_i18n::tr("The block would be empty: it was left as it was.").into(),
        });
        ctx.selection.clear();
        Step::Done
    }
}

/// BSAVE: stores the block being edited.
#[derive(Default)]
pub struct BSaveCmd;

impl Command for BSaveCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.vars.block_editor.is_none() {
            ctx.print("The block editor is not open.");
        } else {
            ctx.requests.push(Request::BlockEditorSave);
        }
        Step::Done
    }

    fn input(&mut self, _ctx: &mut Ctx, _input: Input) -> Step {
        Step::Done
    }
}

/// BCLOSE: leaves the block editor, asking whether to save the changes.
#[derive(Default)]
pub struct BCloseCmd;

impl Command for BCloseCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.vars.block_editor.is_none() {
            ctx.print("The block editor is not open.");
            return Step::Done;
        }
        Step::Prompt(
            Prompt::new("Save changes to the block?", InputMode::Keyword).keywords(&[("Yes", "Y"), ("No", "N")]).with_default("Yes"),
        )
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        let save = !matches!(input, Input::Keyword(ref k) if k == "N");
        ctx.requests.push(Request::BlockEditorClose(save));
        Step::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftwork_core::Block;

    #[test]
    fn attributes_follow_the_insert_transform() {
        let mut b = Block::new("TAG", Point2::new(10.0, 0.0));
        b.entities.push(Entity::new(AttDef::new(Point2::new(12.0, 1.0), 2.5, "code", "Code?", "A1")));
        let mut c = AttDef::new(Point2::new(12.0, 5.0), 2.5, "FIX", "", "K");
        c.constant = true;
        b.entities.push(Entity::new(c));
        let mut ins = Insert::new("TAG", Point2::new(100.0, 100.0));
        ins.scale = draftwork_geom::Vec2::new(2.0, 2.0);
        let attrs = b.attributes_for(&ins, &[("Code".into(), "B7".into())]);
        // Only the non-constant definition becomes an attribute, with the given value.
        assert_eq!(attrs.len(), 1);
        assert_eq!((attrs[0].tag.as_str(), attrs[0].text.value.as_str()), ("CODE", "B7"));
        assert!(attrs[0].text.insert.distance(Point2::new(104.0, 102.0)) < 1e-9);
        assert!((attrs[0].text.height - 5.0).abs() < 1e-9);
        // Missing values take the default.
        assert_eq!(b.attributes_for(&ins, &[])[0].text.value, "A1");
    }
}
