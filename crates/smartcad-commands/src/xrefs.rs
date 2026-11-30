//! XREF: lists, reloads, binds and detaches the external references.

use crate::engine::{Command, Ctx, Request};
use crate::prompt::{Input, InputMode, Prompt, Step};
use smartcad_core::entity::EntityKind;
use smartcad_core::{Document, EntityId};
use smartcad_i18n::tf;

#[derive(Default)]
pub struct XrefCmd {
    option: String,
}

/// Removes a reference: its inserts everywhere, its contents and its definition.
pub fn detach(doc: &mut Document, name: &str) {
    let uses = |e: &smartcad_core::Entity| matches!(&e.kind, EntityKind::Insert(i) if i.block.eq_ignore_ascii_case(name));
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

impl Command for XrefCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        let names = ctx.doc.xrefs();
        if names.is_empty() {
            ctx.print("The drawing has no external references.");
        }
        for n in &names {
            if let Some(x) = ctx.doc.block(n).and_then(|b| b.xref.clone()) {
                ctx.print(if x.loaded { tf!("{}: {} (loaded)", n, x.path) } else { tf!("{}: {} (not found)", n, x.path) });
            }
        }
        if ctx.vars.paper.is_some() || ctx.vars.block_editor.is_some() {
            ctx.print("This command works in the model space only.");
            return Step::Done;
        }
        Step::Prompt(Prompt::new("Enter an option", InputMode::Keyword).keywords(&[("Attach", "A"), ("Reload", "R"), ("Bind", "B"), ("Detach", "D")]))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Keyword(k) if self.option.is_empty() => match k.as_str() {
                "A" => {
                    ctx.requests.push(Request::XrefAttach);
                    Step::Done
                }
                "R" => {
                    ctx.requests.push(Request::XrefReload);
                    Step::Done
                }
                _ => {
                    self.option = k;
                    Step::Prompt(Prompt::text("Enter the name of the reference"))
                }
            },
            Input::Text(t) if !self.option.is_empty() => {
                let Some(x) = ctx.doc.block(t.trim()).filter(|b| b.xref.is_some()).cloned() else {
                    ctx.print(tf!("\"{}\" does not exist.", t.trim()));
                    return Step::Done;
                };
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
    use smartcad_core::entity::{Insert, Line};
    use smartcad_core::xref::Xref;
    use smartcad_core::{Block, Document, Entity};
    use smartcad_geom::Point2;

    #[test]
    fn bind_detach_and_undo() {
        let mut src = Document::new();
        src.add(Entity::new(Line::new(Point2::ZERO, Point2::new(1.0, 0.0))));
        let mut d = Document::new();
        let mut b = Block::new("X", Point2::ZERO);
        b.xref = Some(Xref { path: "x.dwg".into(), overlay: false, loaded: false });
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
}
