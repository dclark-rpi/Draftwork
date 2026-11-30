//! Clipboard commands: COPYCLIP, CUTCLIP, PASTECLIP (also across open drawings).

use crate::engine::{Command, Ctx};
use crate::prompt::{Input, Prompt, Step};
use smartcad_core::{Block, Document, Entity, EntityId};
use smartcad_geom::{Affine2, BBox, Point2};

/// Clipboard content: entities relative to the base point, plus the blocks they use.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    pub entities: Vec<Entity>,
    pub blocks: Vec<Block>,
    /// Where the base point was in the drawing (PASTEORIG).
    pub origin: Point2,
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
    Clip { entities: sub.entities().cloned().collect(), blocks: sub.blocks().cloned().collect(), origin: base }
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
            ctx.print(if self.cut { smartcad_i18n::tf!("{} objects cut to the clipboard.", c.entities.len()) } else { smartcad_i18n::tf!("{} objects copied to the clipboard.", c.entities.len()) });
            ctx.vars.clipboard = Some(c);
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
            let t = Affine2::translation(p - Point2::ZERO);
            let mut ids = vec![];
            for e in &c.entities {
                ctx.doc.ensure_layer(&e.layer);
                ids.push(ctx.doc.add(e.transformed(&t)));
            }
            ctx.print(smartcad_i18n::tf!("{} objects pasted.", ids.len()));
        }
        Step::Done
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        let Some(c) = &self.clip else { return vec![] };
        let t = Affine2::translation(cursor - Point2::ZERO);
        c.entities.iter().take(2000).map(|e| e.transformed(&t)).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, default_registry};
    use smartcad_core::Document;
    use smartcad_geom::Point2;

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
}
