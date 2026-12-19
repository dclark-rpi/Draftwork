// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! XREF: lists, reloads, unloads, binds and detaches the external references; the
//! placing of XATTACH.

use crate::engine::{Command, Ctx, Request};
use crate::prompt::{Input, InputMode, Prompt, Step};
use draftwork_core::entity::{EntityKind, Insert};
use draftwork_core::{Document, Entity, EntityId};
use draftwork_geom::Point2;
use draftwork_i18n::tf;

#[derive(Default)]
pub struct XrefCmd {
    option: String,
    /// The reference whose path is being changed.
    name: String,
}

/// XATTACH: the application asks for the file, defines the reference and runs the
/// command again to place it. Everything is one step of the history.
#[derive(Default)]
pub struct XattachCmd {
    name: String,
    scale: f64,
    rotation: f64,
    asking: char,
}

impl XattachCmd {
    fn ask(&mut self, ctx: &Ctx) -> Step {
        self.asking = ' ';
        let overlay = ctx.doc.block(&self.name).and_then(|b| b.xref.as_ref()).is_some_and(|x| x.overlay);
        let kind = if overlay { ("Attachment type", "A") } else { ("Overlay type", "O") };
        Step::Prompt(Prompt::point("Specify insertion point").keywords(&[kind, ("Scale factor", "S"), ("Rotate", "R")]).with_default("0,0"))
    }

    fn insert(&self, at: Point2) -> Insert {
        let mut i = Insert::new(&self.name, at);
        i.scale = Point2::new(self.scale, self.scale);
        i.rotation = self.rotation;
        i
    }

    fn place(&self, ctx: &mut Ctx, at: Point2) -> Step {
        let e = ctx.doc.new_entity(self.insert(at));
        ctx.doc.add(e);
        ctx.print(tf!("\"{}\" attached.", self.name));
        Step::Done
    }
}

impl Command for XattachCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if ctx.vars.paper.is_some() || ctx.vars.block_editor.is_some() {
            ctx.print("This command works in the model space only.");
            return Step::Done;
        }
        let Some(name) = ctx.vars.placing_xref.take() else {
            ctx.requests.push(Request::XrefAttach);
            return Step::Done;
        };
        *self = Self { name, scale: 1.0, rotation: 0.0, asking: ' ' };
        self.ask(ctx)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Keyword(k) => match k.as_str() {
                "S" => {
                    self.asking = 'S';
                    Step::Prompt(Prompt::value("Specify scale factor").with_default(1))
                }
                "R" => {
                    self.asking = 'R';
                    Step::Prompt(Prompt::new("Specify rotation angle", InputMode::Angle).with_default(0))
                }
                _ => {
                    let name = self.name.clone();
                    ctx.doc.edit_tables(|d| d.edit_xref(&name, |x| x.overlay = k == "O"));
                    self.ask(ctx)
                }
            },
            Input::Value(v) if self.asking == 'S' => {
                if v.abs() > 1e-12 {
                    self.scale = v;
                } else {
                    ctx.print("The value must not be zero.");
                }
                self.ask(ctx)
            }
            Input::Value(v) if self.asking == 'R' => {
                self.rotation = v;
                self.ask(ctx)
            }
            Input::Point(p) if self.asking == ' ' => self.place(ctx, p),
            Input::Enter if self.asking == ' ' => self.place(ctx, Point2::ZERO),
            // A point or Enter instead of a value.
            _ => self.ask(ctx),
        }
    }

    fn preview(&self, doc: &Document, cursor: Point2) -> Vec<Entity> {
        // Not for the drawings too dense to be redrawn with every movement.
        let light = doc.block(&self.name).is_some_and(|b| b.entities.len() <= 2000);
        if light && self.asking == ' ' { vec![Entity::new(self.insert(cursor))] } else { vec![] }
    }

    fn cancel(&mut self, ctx: &mut Ctx) {
        if !self.name.is_empty() {
            ctx.doc.rollback();
        }
    }
}

/// Removes a reference: its inserts everywhere, its contents and its definition.
pub fn detach(doc: &mut Document, name: &str) {
    let uses = |e: &draftwork_core::Entity| matches!(&e.kind, EntityKind::Insert(i) if i.block.eq_ignore_ascii_case(name));
    let ids: Vec<EntityId> = doc.entities().filter(|e| uses(e)).map(|e| e.id).collect();
    for id in ids {
        doc.erase(id);
    }
    doc.edit_tables(|d| {
        d.clear_xref(name);
        d.retain_block_entities(|e| !uses(e));
        d.remove_block(name);
    });
}

impl XrefCmd {
    /// Reloads a reference, or all of them (also those unloaded).
    fn reload(&self, ctx: &mut Ctx, name: Option<String>) -> Step {
        let off: Vec<String> = ctx
            .doc
            .blocks()
            .filter(|b| b.xref.as_ref().is_some_and(|x| x.unloaded) && name.as_ref().is_none_or(|n| *n == b.name))
            .map(|b| b.name.clone())
            .collect();
        if !off.is_empty() {
            ctx.doc.edit_tables(|d| off.iter().for_each(|n| d.edit_xref(n, |x| x.unloaded = false)));
        }
        ctx.requests.push(Request::XrefReload);
        Step::Done
    }
}

impl Command for XrefCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let names = ctx.doc.xrefs();
        if names.is_empty() {
            ctx.print("The drawing has no external references.");
        }
        for n in &names {
            if let Some(x) = ctx.doc.block(n).and_then(|b| b.xref.clone()) {
                ctx.print(if x.unloaded { tf!("{}: {} (unloaded)", n, x.path) } else if x.loaded { tf!("{}: {} (loaded)", n, x.path) } else { tf!("{}: {} (not found)", n, x.path) });
            }
        }
        if ctx.vars.paper.is_some() || ctx.vars.block_editor.is_some() {
            ctx.print("This command works in the model space only.");
            return Step::Done;
        }
        Step::Prompt(Prompt::new("Enter an option", InputMode::Keyword).keywords(&[("Attach", "A"), ("Reload", "R"), ("Unload", "U"), ("Path", "P"), ("Reference type", "T"), ("Bind", "B"), ("Detach", "D")]))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Keyword(k) if self.option.is_empty() => match k.as_str() {
                "A" => {
                    ctx.requests.push(Request::XrefAttach);
                    Step::Done
                }
                _ => {
                    self.option = k;
                    let p = Prompt::text("Enter the name of the reference");
                    Step::Prompt(if self.option == "R" { p.with_default("*") } else { p })
                }
            },
            Input::Enter if self.option == "R" => self.reload(ctx, None),
            Input::Text(t) if self.option == "R" && t.trim() == "*" => self.reload(ctx, None),
            Input::Text(t) if self.option == "P" && !self.name.is_empty() => {
                let (name, path) = (self.name.clone(), t.trim().trim_matches('"').to_string());
                ctx.doc.edit_tables(|d| d.edit_xref(&name, |x| x.path = path));
                ctx.requests.push(Request::XrefReload);
                Step::Done
            }
            Input::Text(t) if !self.option.is_empty() => {
                let Some(x) = ctx.doc.block(t.trim()).filter(|b| b.xref.is_some()).cloned() else {
                    ctx.print(tf!("\"{}\" does not exist.", t.trim()));
                    return Step::Done;
                };
                match self.option.as_str() {
                    "R" => return self.reload(ctx, Some(x.name)),
                    "U" => {
                        ctx.doc.edit_tables(|d| {
                            d.clear_xref(&x.name);
                            d.edit_xref(&x.name, |x| x.unloaded = true);
                        });
                        ctx.print(tf!("\"{}\" unloaded.", x.name));
                        return Step::Done;
                    }
                    "P" => {
                        if let Some(r) = &x.xref {
                            ctx.print(tf!("Current path: {}", r.path));
                        }
                        self.name = x.name;
                        return Step::Prompt(Prompt::text("Enter the new path"));
                    }
                    "T" => {
                        let overlay = !x.xref.as_ref().is_some_and(|r| r.overlay);
                        ctx.doc.edit_tables(|d| d.edit_xref(&x.name, |r| r.overlay = overlay));
                        ctx.print(if overlay { tf!("\"{}\" is now an overlay.", x.name) } else { tf!("\"{}\" is now an attachment.", x.name) });
                        return Step::Done;
                    }
                    _ => {}
                }
                if self.option == "D" {
                    detach(ctx.doc, &x.name);
                    ctx.print(tf!("\"{}\" detached.", x.name));
                } else if x.xref.as_ref().is_some_and(|x| x.loaded) {
                    ctx.doc.edit_tables(|d| d.bind_xref(&x.name));
                    ctx.print(tf!("\"{}\" is now part of the drawing.", x.name));
                } else {
                    ctx.print("A reference that was not found cannot be bound.");
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, default_registry};
    use draftwork_core::entity::{Insert, Line};
    use draftwork_core::xref::Xref;
    use draftwork_core::{Block, Document, Entity};
    use draftwork_geom::Point2;

    #[test]
    fn bind_detach_and_undo() {
        let mut src = Document::new();
        src.add(Entity::new(Line::new(Point2::ZERO, Point2::new(1.0, 0.0))));
        let mut d = Document::new();
        let mut b = Block::new("X", Point2::ZERO);
        b.xref = Some(Xref { path: "x.dwg".into(), overlay: false, unloaded: false, loaded: false });
        d.insert_block(b);
        d.add(Entity::new(Insert::new("X", Point2::ZERO)));
        d.fill_xref("X", &src);
        let mut e = Engine::new(default_registry());
        let mut s = vec![];
        let mut run = |d: &mut Document, t: &[&str]| t.iter().for_each(|t| e.text(t, Point2::ZERO, d, &mut s, 0.1));
        run(&mut d, &["XREF", "D", "X"]);
        assert!(d.block("X").is_none() && d.entity_count() == 0);
        run(&mut d, &["U"]);
        assert!(d.block("X").unwrap().entities.len() == 1 && d.entity_count() == 1);
        run(&mut d, &["XREF", "B", "X"]);
        assert!(d.xrefs().is_empty() && d.block("X").unwrap().entities.len() == 1);
        run(&mut d, &["U"]);
        assert_eq!(d.xrefs(), ["X"]);
    }

    #[test]
    fn place_unload_path_and_type() {
        let mut d = Document::new();
        let mut e = Engine::new(default_registry());
        let mut s = vec![];
        let mut b = Block::new("X", Point2::ZERO);
        b.xref = Some(Xref { path: "x.dwg".into(), overlay: false, unloaded: false, loaded: false });
        let define = |d: &mut Document, e: &mut Engine| {
            d.begin("XATTACH");
            d.edit_tables(|d| d.insert_block(b.clone()));
            e.vars.placing_xref = Some("X".into());
        };
        let run = |e: &mut Engine, d: &mut Document, s: &mut Vec<_>, t: &[&str]| t.iter().for_each(|t| e.text(t, Point2::ZERO, d, s, 0.1));
        // Cancelled: nothing is left, not even in the history.
        define(&mut d, &mut e);
        run(&mut e, &mut d, &mut s, &["XATTACH", "O"]);
        e.cancel(&mut d, &mut s, 0.1);
        assert!(d.block("X").is_none() && !d.can_undo());
        define(&mut d, &mut e);
        run(&mut e, &mut d, &mut s, &["XATTACH", "O", "S", "2", "R", "90", "5,6"]);
        let draftwork_core::EntityKind::Insert(i) = &d.entities().next().unwrap().kind else { panic!() };
        assert!(i.insert.approx_eq(Point2::new(5.0, 6.0), 1e-9) && i.scale.x == 2.0 && (i.rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        let x = |d: &Document| d.block("X").unwrap().xref.clone().unwrap();
        assert!(x(&d).overlay);
        run(&mut e, &mut d, &mut s, &["XREF", "T", "x", "XREF", "U", "x", "XREF", "P", "x", "other.dwg"]);
        assert_eq!(x(&d), Xref { path: "other.dwg".into(), overlay: false, unloaded: true, loaded: false });
        run(&mut e, &mut d, &mut s, &["XREF", "R", ""]);
        assert!(!x(&d).unloaded && !e.is_active());
        run(&mut e, &mut d, &mut s, &["U", "U", "U", "U", "U"]);
        assert!(d.block("X").is_none() && d.entity_count() == 0 && !d.can_undo());
    }
}
