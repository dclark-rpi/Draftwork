// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Groups: GROUP, UNGROUP, GROUPEDIT, PICKSTYLE; and SKETCH.

use crate::draw::ghost;
use crate::engine::{Command, Ctx};
use crate::prompt::{Input, InputMode, Prompt, Step};
use draftwork_core::entity::Polyline;
use draftwork_core::{Document, Entity, EntityId, Group};
use draftwork_geom::Point2;
use draftwork_i18n::tf;
use std::cell::RefCell;

/// Groups hold model space objects: a layout or a block being edited is another drawing.
fn model_only(ctx: &mut Ctx) -> bool {
    let ok = ctx.vars.paper.is_none() && ctx.vars.block_editor.is_none();
    if !ok {
        ctx.print("This command works in the model space only.");
    }
    ok
}

/// A name for a group: no empty or unnamed ones, no duplicates.
fn check_name(ctx: &mut Ctx, name: &str) -> bool {
    let valid = !name.is_empty() && !name.chars().any(|c| "<>/\\\":;?*|,=`".contains(c) || c.is_control());
    if !valid {
        ctx.print("Invalid name.");
    } else if ctx.doc.group(name).is_some() {
        ctx.print(tf!("Group \"{}\" already exists.", name));
        return false;
    }
    valid
}

// ------------------------------------------------------------------ GROUP

#[derive(Default)]
pub struct GroupCmd {
    name: Option<String>,
    description: String,
    asking: char,
}

impl GroupCmd {
    fn ask(&mut self) -> Step {
        self.asking = ' ';
        Step::Prompt(Prompt::select("Select objects").keywords(&[("Group name", "N"), ("Group description", "D")]))
    }

    fn create(&self, ctx: &mut Ctx) -> Step {
        let ids: Vec<EntityId> = std::mem::take(ctx.selection).into_iter().filter(|id| ctx.doc.entity(*id).is_some()).collect();
        if ids.is_empty() {
            ctx.print("No objects selected.");
            return Step::Done;
        }
        let name = self.name.clone().unwrap_or_else(|| ctx.doc.free_group_name());
        let g = Group { name: name.clone(), description: self.description.clone(), selectable: true, members: ids };
        let count = g.members.len();
        ctx.doc.edit_groups(|list| list.push(g));
        ctx.print(if self.name.is_some() { tf!("Group \"{}\" created with {} objects.", name, count) } else { tf!("Unnamed group created with {} objects.", count) });
        Step::Done
    }
}

impl Command for GroupCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if !model_only(ctx) {
            return Step::Done;
        }
        if ctx.selection.is_empty() { self.ask() } else { self.create(ctx) }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => self.create(ctx),
            Input::Keyword(k) if k == "N" => {
                self.asking = 'N';
                Step::Prompt(Prompt::text("Enter a group name"))
            }
            Input::Keyword(_) => {
                self.asking = 'D';
                Step::Prompt(Prompt::text("Enter a group description"))
            }
            Input::Text(t) if self.asking == 'N' => {
                let t = t.trim().to_string();
                if check_name(ctx, &t) {
                    self.name = Some(t);
                }
                self.ask()
            }
            Input::Text(t) if self.asking == 'D' => {
                self.description = t.trim().to_string();
                self.ask()
            }
            Input::Enter => self.ask(),
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ UNGROUP

/// UNGROUP: removes the groups of the selected objects, or a group by name.
#[derive(Default)]
pub struct UngroupCmd;

impl UngroupCmd {
    fn remove(ctx: &mut Ctx, names: &[String]) -> Step {
        ctx.doc.edit_groups(|list| list.retain(|g| !names.contains(&g.name)));
        ctx.print(tf!("{} groups exploded.", names.len()));
        Step::Done
    }

    fn selected(ctx: &mut Ctx) -> Step {
        let ids = std::mem::take(ctx.selection);
        let names: Vec<String> = ctx.doc.groups().iter().filter(|g| g.members.iter().any(|m| ids.contains(m))).map(|g| g.name.clone()).collect();
        if names.is_empty() {
            ctx.print("The objects belong to no group.");
            return Step::Done;
        }
        Self::remove(ctx, &names)
    }
}

impl Command for UngroupCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if !model_only(ctx) {
            return Step::Done;
        }
        if ctx.selection.is_empty() { Step::Prompt(Prompt::select("Select group").keywords(&[("Group name", "N")])) } else { Self::selected(ctx) }
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::SelectionDone => Self::selected(ctx),
            Input::Keyword(_) => Step::Prompt(Prompt::text("Enter a group name")),
            Input::Text(t) => match ctx.doc.group(t.trim()).map(|g| g.name.clone()) {
                Some(name) => Self::remove(ctx, &[name]),
                None => {
                    ctx.print("Group not found.");
                    Step::Done
                }
            },
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ GROUPEDIT

/// GROUPEDIT: adds and removes objects, renames a group.
#[derive(Default)]
pub struct GroupEditCmd {
    group: Option<String>,
    option: String,
}

impl GroupEditCmd {
    fn options(&mut self, name: String) -> Step {
        self.group = Some(name);
        self.option.clear();
        Step::Prompt(Prompt::new("Enter an option", InputMode::Keyword).keywords(&[("Add objects", "A"), ("Remove objects", "R"), ("Rename group", "REN")]))
    }

    fn edit(&self, ctx: &mut Ctx, f: impl FnOnce(&mut Group)) {
        let Some(name) = &self.group else { return };
        ctx.doc.edit_groups(|list| {
            if let Some(g) = list.iter_mut().find(|g| g.name == *name) {
                f(g);
            }
            list.retain(|g| !g.members.is_empty());
        });
    }
}

impl Command for GroupEditCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        if !model_only(ctx) {
            return Step::Done;
        }
        ctx.selection.clear();
        Step::Prompt(Prompt::entity("Select group").keywords(&[("Group name", "N")]))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.group.clone(), input) {
            (None, Input::Entity(id, _)) => match ctx.doc.groups().iter().find(|g| g.members.contains(&id)).map(|g| g.name.clone()) {
                Some(n) => self.options(n),
                None => {
                    ctx.print("The objects belong to no group.");
                    Step::Done
                }
            },
            (None, Input::Keyword(_)) => Step::Prompt(Prompt::text("Enter a group name")),
            (None, Input::Text(t)) => match ctx.doc.group(t.trim()).map(|g| g.name.clone()) {
                Some(n) => self.options(n),
                None => {
                    ctx.print("Group not found.");
                    Step::Done
                }
            },
            (Some(_), Input::Keyword(k)) => {
                self.option = k;
                Step::Prompt(match self.option.as_str() {
                    "A" => Prompt::select("Select objects to add"),
                    // One at a time: a selection would take the whole group.
                    "R" => Prompt::entity("Select object to remove"),
                    _ => Prompt::text("Enter a new name for the group"),
                })
            }
            (Some(_), Input::SelectionDone) => {
                let ids = std::mem::take(ctx.selection);
                self.edit(ctx, |g| {
                    for id in ids {
                        if !g.members.contains(&id) {
                            g.members.push(id);
                        }
                    }
                });
                Step::Done
            }
            (Some(name), Input::Entity(id, _)) if self.option == "R" => {
                if !ctx.doc.group(&name).is_some_and(|g| g.members.contains(&id)) {
                    ctx.print("The object is not in the group.");
                } else {
                    self.edit(ctx, |g| g.members.retain(|m| *m != id));
                    ctx.print("1 object removed from the group.");
                    if ctx.doc.group(&name).is_none() {
                        return Step::Done;
                    }
                }
                Step::Prompt(Prompt::entity("Select object to remove"))
            }
            (Some(_), Input::Text(t)) => {
                let t = t.trim().to_string();
                if check_name(ctx, &t) {
                    self.edit(ctx, |g| g.name = t);
                }
                Step::Done
            }
            _ => Step::Done,
        }
    }
}

// ------------------------------------------------------------------ PICKSTYLE

/// PICKSTYLE: 1 picks whole groups, 0 single objects (2 and 3, about associative
/// hatches, count as 0 and 1).
pub struct PickStyleCmd;

impl Command for PickStyleCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::value("Enter new value for PICKSTYLE").with_default(ctx.vars.pick_groups as i32))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::Value(v) = input {
            if !(0.0..=3.0).contains(&v) || v.fract() != 0.0 {
                ctx.print("Enter a whole number from 0 to 3.");
                return self.start(ctx);
            }
            ctx.vars.pick_groups = v as i32 & 1 != 0;
        }
        Step::Done
    }
}

// ------------------------------------------------------------------ SKETCH

/// SKETCH: freehand polylines; a click lowers and raises the pen.
#[derive(Default)]
pub struct SketchCmd {
    increment: f64,
    down: bool,
    /// The stroke under the pen: `preview` follows the cursor.
    stroke: RefCell<Vec<Point2>>,
    done: Vec<Vec<Point2>>,
}

impl SketchCmd {
    fn ask(&self) -> Step {
        let msg = if self.down { "Click to raise the pen" } else { "Click to lower the pen, Enter to finish" };
        Step::Prompt(Prompt::point(msg).keywords(&[("Increment", "I")]))
    }

    fn raise(&mut self) {
        self.down = false;
        let s = std::mem::take(&mut *self.stroke.borrow_mut());
        if s.len() > 1 {
            self.done.push(s);
        }
    }

    fn store(&mut self, ctx: &mut Ctx) {
        self.raise();
        let count = self.done.len();
        for s in self.done.drain(..) {
            let e = ctx.doc.new_entity(Polyline::from_points(&s, false));
            ctx.doc.add(e);
        }
        ctx.print(tf!("{} polylines created.", count));
    }
}

impl Command for SketchCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        self.increment = if ctx.vars.sketch_increment > 0.0 { ctx.vars.sketch_increment } else { ctx.pick_tol };
        self.ask()
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Point(p) => {
                if self.down {
                    if self.stroke.borrow().last().is_some_and(|l| l.distance(p) > 1e-12) {
                        self.stroke.borrow_mut().push(p);
                    }
                    self.raise();
                } else {
                    self.down = true;
                    *self.stroke.borrow_mut() = vec![p];
                }
                self.ask()
            }
            Input::Keyword(_) => Step::Prompt(Prompt::value("Specify sketch increment").with_default(format!("{:.4}", self.increment))),
            Input::Value(v) if v > 0.0 => {
                self.increment = v;
                ctx.vars.sketch_increment = v;
                self.ask()
            }
            _ => {
                self.store(ctx);
                Step::Done
            }
        }
    }

    fn preview(&self, _doc: &Document, cursor: Point2) -> Vec<Entity> {
        if self.down {
            let mut s = self.stroke.borrow_mut();
            if s.last().is_some_and(|l| l.distance(cursor) >= self.increment) {
                s.push(cursor);
            }
        }
        let stroke = self.stroke.borrow();
        self.done.iter().map(|s| &s[..]).chain([&stroke[..]]).filter(|s| s.len() > 1).map(|s| ghost(Polyline::from_points(s, false))).collect()
    }

    fn cancel(&mut self, ctx: &mut Ctx) {
        // As in AutoCAD, Esc throws the sketch away.
        ctx.print("The sketch was discarded.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, default_registry};
    use draftwork_core::entity::Line;

    struct H {
        e: Engine,
        d: Document,
        s: Vec<EntityId>,
        ids: Vec<EntityId>,
    }

    fn harness() -> H {
        let mut d = Document::new();
        let ids = (0..4).map(|i| d.add(Entity::new(Line::new(Point2::new(0.0, i as f64), Point2::new(5.0, i as f64))))).collect();
        H { e: Engine::new(default_registry()), d, s: vec![], ids }
    }

    impl H {
        fn run(&mut self, t: &[&str]) {
            for t in t {
                self.e.text(t, Point2::new(1e4, 1e4), &mut self.d, &mut self.s, 0.1);
            }
        }
        fn click(&mut self, x: f64, y: f64) {
            self.e.point(Point2::new(x, y), &mut self.d, &mut self.s, 0.1);
        }
    }

    #[test]
    fn groups() {
        let mut h = harness();
        h.run(&["GROUP", "N", "A 1", "1,0", "1,1", ""]);
        assert!(!h.e.is_active());
        assert_eq!(h.d.group("a 1").unwrap().members, h.ids[..2]);
        // Picking one selects both; PICKSTYLE 0 does not.
        h.s.clear();
        h.run(&["SELECTSIMILAR", "1,0"]);
        assert_eq!(h.s, h.ids[..2]);
        h.e.cancel(&mut h.d, &mut h.s, 0.1);
        h.s.clear();
        h.run(&["PICKSTYLE", "0", "MOVE", "1,0"]);
        assert_eq!(h.s, h.ids[..1]);
        h.e.cancel(&mut h.d, &mut h.s, 0.1);
        h.run(&["PICKSTYLE", "1"]);
        // An unnamed one of the rest.
        h.s = h.ids[2..].to_vec();
        h.run(&["GROUP"]);
        assert_eq!(h.d.groups()[1].name, "*A1");
        h.run(&["GROUPEDIT", "N", "A 1", "R"]);
        h.click(1.0, 1.0);
        h.run(&[""]);
        assert_eq!(h.d.group("A 1").unwrap().members, h.ids[..1]);
        h.run(&["GROUPEDIT"]);
        h.click(1.0, 0.0);
        h.run(&["REN", "B"]);
        assert!(h.d.group("A 1").is_none() && h.d.group("B").is_some());
        h.d.undo();
        assert!(h.d.group("A 1").is_some());
        h.s = vec![h.ids[3]];
        h.run(&["UNGROUP"]);
        assert_eq!(h.d.groups().len(), 1);
        h.d.undo();
        assert_eq!(h.d.groups().len(), 2);
        h.d.redo();
        assert_eq!(h.d.groups().len(), 1);
    }

    #[test]
    fn erased_members_come_back_with_undo() {
        let mut h = harness();
        h.s = h.ids[..2].to_vec();
        h.run(&["GROUP"]);
        h.s = vec![h.ids[1]];
        h.run(&["ERASE"]);
        assert_eq!(h.d.with_groups(vec![h.ids[0]]), h.ids[..1]);
        h.d.undo();
        assert_eq!(h.d.with_groups(vec![h.ids[0]]), h.ids[..2]);
    }

    #[test]
    fn copies_of_whole_groups_are_grouped() {
        let mut h = harness();
        h.s = h.ids[..2].to_vec();
        h.run(&["GROUP"]);
        h.s = h.ids[..3].to_vec();
        h.run(&["COPY", "0,0", "50,0", ""]);
        assert_eq!(h.d.groups().len(), 2);
        assert_eq!(h.d.groups()[1].members.len(), 2);
        // Half a group is not.
        h.s = vec![h.ids[0]];
        h.run(&["COPY", "0,0", "90,0", ""]);
        assert_eq!(h.d.groups().len(), 2);
    }

    #[test]
    fn sketch() {
        let mut h = harness();
        h.run(&["SKETCH", "I", "1"]);
        h.click(100.0, 100.0);
        for i in 0..=10 {
            h.e.preview(&h.d, Point2::new(100.0 + i as f64 / 2.0, 100.0));
        }
        h.click(105.0, 101.0);
        // The pen is up: the cursor draws nothing.
        h.e.preview(&h.d, Point2::new(200.0, 100.0));
        h.run(&[""]);
        assert_eq!(h.d.entity_count(), 5);
        let draftwork_core::EntityKind::Polyline(p) = &h.d.entities().last().unwrap().kind else { panic!() };
        assert_eq!(p.vertices.len(), 7);
    }
}
