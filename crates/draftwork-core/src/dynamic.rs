// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Dynamic blocks: visibility states, and the parameters that are followed (linear,
//! flip and rotation) with their actions.

use crate::document::{Block, Document};
use crate::entity::{Entity, EntityId, EntityKind};
use crate::preserve::Preserved;
use draftwork_geom::{Affine2, Point2, Vec2};
use std::collections::HashMap;

/// The visibility parameter of a block: which of its objects each state shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visibility {
    /// Its node in the evaluation graph of the block.
    pub node: i32,
    pub name: String,
    pub point: [f64; 3],
    /// The objects (handles in the file) the states show or hide.
    pub all: Vec<u64>,
    /// Name and objects shown.
    pub states: Vec<(String, Vec<u64>)>,
}

/// What the file says of a reference to a dynamic block: entries of its extension
/// dictionary and those of the values of the parameters (by node).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Representation {
    pub extension: Vec<(String, u64)>,
    pub values: Vec<(String, u64)>,
    /// The values: points and flags, by node.
    pub points: HashMap<i32, (Vec<Point2>, Vec<i16>)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Linear,
    Rotation,
    Flip,
    Alignment,
    Point,
    #[default]
    Other,
    /// Solved by geometric constraints: not followed.
    Constraint,
}

/// A parameter of a dynamic block.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Param {
    pub node: i32,
    pub handle: u64,
    pub kind: Kind,
    /// In the properties of the references.
    pub shown: bool,
    pub name: String,
    pub base: Point2,
    pub end: Point2,
    /// Rotation: where the angle is zero. Flip: where its grip is.
    pub origin: Point2,
    /// The base is in the middle: both ends move.
    pub middle: bool,
    /// Flip: the names of its two states.
    pub states: [String; 2],
    pub limits: u32,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub list: Vec<f64>,
}

impl Param {
    fn value(&self) -> f64 {
        match self.kind {
            Kind::Linear => self.base.distance(self.end),
            Kind::Rotation => draftwork_geom::normalize_angle(self.base.angle_to(self.end) - self.base.angle_to(self.origin)),
            _ => 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Move { times: f64, turn: f64 },
    /// Entities and the vertices that move; parameters of which points move.
    Stretch { points: Vec<(u64, Vec<usize>)>, params: Vec<i32>, times: f64, turn: f64 },
    Scale { base: Point2 },
    Rotate { base: Point2 },
    Flip,
    /// Driven by the base of its parameter, that stays.
    Base,
    Other,
}

/// What the block does when a parameter changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub node: i32,
    /// Node of the parameter.
    pub param: i32,
    pub objects: Vec<u64>,
    pub act: Act,
}

/// The parameters and the actions of a block.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    pub params: Vec<Param>,
    pub actions: Vec<Action>,
}

/// The value given to a parameter of a reference, as it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub node: i32,
    pub kind: Kind,
    pub value: f64,
    pub base: Point2,
    pub end: Point2,
    pub origin: Point2,
}

/// A parameter that can be changed, as the properties show it.
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub node: i32,
    pub kind: Kind,
    pub name: String,
    pub value: f64,
    pub states: [String; 2],
    pub list: Vec<f64>,
}

/// A grip of a dynamic block reference, in the coordinates of the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct DynGrip {
    /// The node of its parameter (-1: the visibility states).
    pub node: i32,
    pub kind: GripKind,
    pub at: Point2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripKind {
    /// Dragged along the direction from the base.
    Linear { dir: Vec2 },
    /// Turned around the base.
    Rotation,
    /// Clicked: the other side.
    Flip,
    /// Clicked: the list of the states.
    Visibility,
}

/// Points that tell where an object is; `None` for objects that are not followed.
fn marks(k: &EntityKind) -> Option<Vec<Point2>> {
    Some(match k {
        EntityKind::Line(l) => vec![l.start, l.end],
        EntityKind::Circle(c) => vec![c.center, c.center + Vec2::new(c.radius.abs(), 0.0)],
        EntityKind::Arc(a) => vec![a.center, a.start_point(), a.end_point()],
        EntityKind::Ellipse(e) => vec![e.center, e.center + e.major_axis],
        EntityKind::Polyline(p) => p.vertices.iter().map(|v| v.pos).collect(),
        EntityKind::Point(p) => vec![p.pos],
        EntityKind::Text(t) => vec![t.align_point.unwrap_or(t.insert)],
        EntityKind::AttDef(a) => vec![a.text.align_point.unwrap_or(a.text.insert)],
        EntityKind::MText(m) => vec![m.insert],
        EntityKind::Spline(s) => s.control_points.clone(),
        EntityKind::Insert(i) => vec![i.insert],
        EntityKind::Solid(s) => s.points.to_vec(),
        EntityKind::Hatch(h) => h.loops.iter().flat_map(|l| l.vertices.iter().map(|v| v.pos)).collect(),
        EntityKind::Dimension(_) => return None,
        _ => return None,
    })
}

fn same_place(a: &Entity, b: &Entity) -> bool {
    match (marks(&a.kind), marks(&b.kind)) {
        (Some(x), Some(y)) if x.len() == y.len() => {
            let size = x.iter().chain(&y).fold(1.0f64, |m, p| m.max(p.x.abs()).max(p.y.abs()));
            let near = |p: &Point2, q: &Point2| p.distance(*q) <= 1e-6 * size;
            // The ends of an arc change places when it is mirrored.
            x.iter().zip(&y).all(|(p, q)| near(p, q)) || matches!(a.kind, EntityKind::Arc(_)) && near(&x[0], &y[0]) && near(&x[1], &y[2]) && near(&x[2], &y[1])
        }
        _ => false,
    }
}

/// Moves some of the points of an object; false if that is not known.
fn stretch(k: &mut EntityKind, points: &[usize], by: Vec2) -> bool {
    let pick = |p: &mut Point2, i: usize| {
        if points.contains(&i) {
            *p = *p + by;
        }
    };
    match k {
        EntityKind::Line(l) => {
            pick(&mut l.start, 0);
            pick(&mut l.end, 1);
        }
        EntityKind::Polyline(p) => p.vertices.iter_mut().enumerate().for_each(|(i, v)| pick(&mut v.pos, i)),
        EntityKind::Solid(s) => s.points.iter_mut().enumerate().for_each(|(i, p)| pick(p, i)),
        EntityKind::Circle(_) | EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::AttDef(_) | EntityKind::Insert(_) | EntityKind::Point(_) | EntityKind::Ellipse(_) => k.transform(&Affine2::translation(by)),
        EntityKind::Arc(_) if points.len() >= 2 => k.transform(&Affine2::translation(by)),
        _ => return false,
    }
    true
}

/// The entities of a block (its definition) and its parameters when they have the given
/// values; `None` when an action is not followed.
fn evaluate(g: &Graph, def: &[Entity], values: &HashMap<i32, f64>) -> Option<(Vec<Entity>, Vec<Param>)> {
    let mut list = def.to_vec();
    let mut params = g.params.clone();
    let at: HashMap<u64, usize> = def.iter().enumerate().map(|(i, e)| (e.source, i)).collect();
    let mut order: Vec<&Action> = g.actions.iter().collect();
    let late = |a: &Action| match a.act {
        Act::Rotate { .. } => 1,
        Act::Flip => 2,
        _ => 0,
    };
    order.sort_by_key(|a| (late(a), a.node));
    for p in params.iter_mut().filter(|p| p.kind == Kind::Linear) {
        let (old, new) = (p.value(), values.get(&p.node).copied().unwrap_or(p.value()));
        if (new - old).abs() > 1e-12 && (old <= 1e-12 || p.middle) {
            return None;
        }
    }
    // What the linear parameters measure changes before the actions move them.
    let mut changes: HashMap<i32, (Vec2, f64)> = HashMap::new();
    for p in params.iter_mut().filter(|p| p.kind == Kind::Linear) {
        let old = p.value();
        let new = values.get(&p.node).copied().unwrap_or(old);
        if old > 1e-12 && (new - old).abs() > 1e-12 {
            let by = (p.end - p.base) * ((new - old) / old);
            p.end = p.end + by;
            changes.insert(p.node, (by, new / old));
        }
    }
    for a in order {
        let Some(i) = params.iter().position(|p| p.node == a.param) else {
            continue;
        };
        let p = params[i].clone();
        let now = values.get(&p.node).copied().unwrap_or(p.value());
        let change = changes.get(&p.node).copied();
        let t = match (&a.act, p.kind) {
            (Act::Flip, Kind::Flip) if now != 0.0 => Affine2::mirror(p.base, p.end),
            (Act::Rotate { base }, Kind::Rotation) => {
                let turn = now - g.params[i].value();
                if turn.abs() < 1e-12 {
                    continue;
                }
                let _ = base;
                Affine2::rotate_about(p.base, turn)
            }
            (Act::Move { times, turn }, Kind::Linear) => match change {
                Some((by, _)) => Affine2::translation((by * *times).rotate(*turn)),
                None => continue,
            },
            (Act::Scale { base }, Kind::Linear) => match change {
                Some((_, k)) => Affine2::scale_about(*base, k),
                None => continue,
            },
            (Act::Stretch { points, params: others, times, turn }, Kind::Linear) => {
                let Some((by, _)) = change else { continue };
                // Their values would change too.
                if params.iter().any(|p| others.contains(&p.node) && matches!(p.kind, Kind::Linear | Kind::Rotation)) {
                    return None;
                }
                let by = (by * *times).rotate(*turn);
                for (h, pts) in points {
                    let e = &mut list[*at.get(h)?];
                    if !stretch(&mut e.kind, pts, by) {
                        return None;
                    }
                }
                for h in &a.objects {
                    if !points.iter().any(|p| p.0 == *h)
                        && let Some(q) = params.iter_mut().find(|q| q.handle == *h && !others.contains(&q.node) && q.node != a.param)
                    {
                        (q.base, q.end, q.origin) = (q.base + by, q.end + by, q.origin + by);
                    }
                }
                continue;
            }
            (Act::Base, _) | (Act::Flip, Kind::Flip) => continue,
            (_, Kind::Alignment) => continue,
            // Of a parameter that is as it was.
            (_, Kind::Other | Kind::Point) => continue,
            _ => return None,
        };
        for h in &a.objects {
            if let Some(i) = at.get(h) {
                list[*i].kind.transform(&t);
            } else if let Some(q) = params.iter_mut().find(|q| q.handle == *h && q.node != a.param) {
                (q.base, q.end, q.origin) = (t.apply(q.base), t.apply(q.end), t.apply(q.origin));
            }
        }
        if let (Act::Rotate { .. }, Some(q)) = (&a.act, params.iter_mut().find(|q| q.node == a.param)) {
            q.end = t.apply(q.end);
        }
    }
    Some((list, params))
}

/// The dynamic block a block is a state of (itself, when it is one).
pub fn definition(p: &Preserved, b: &Block) -> Option<u64> {
    if b.dynamic != 0 {
        return Some(b.dynamic);
    }
    if p.visibility.contains_key(&b.source) || p.graphs.contains_key(&b.source) {
        return Some(b.source);
    }
    let (_, data) = p.eed.get(&b.source)?.iter().find(|(a, _)| a.eq_ignore_ascii_case("AcDbBlockRepBTag"))?;
    // 1070 (two bytes), then the handle.
    let h = data.get(4..12).filter(|_| data[0] == 70 && data[3] == 5)?;
    Some(u64::from_be_bytes(h.try_into().ok()?))
}

/// The entities of a block that is a state of a dynamic block, in the order of those of
/// its definition; `None` if they are not the same ones.
fn paired<'a>(p: &Preserved, shown: &'a Block, def: &Block) -> Option<Vec<&'a Entity>> {
    if shown.entities.len() != def.entities.len() {
        return None;
    }
    let by_order = |sort: bool| {
        let (mut a, mut b): (Vec<&'a Entity>, Vec<(usize, &Entity)>) = (shown.entities.iter().collect(), def.entities.iter().enumerate().collect());
        if sort {
            a.sort_by_key(|e| e.source);
            b.sort_by_key(|e| e.1.source);
        }
        let mut out: Vec<(usize, &'a Entity)> = b.iter().map(|x| x.0).zip(a).collect();
        out.sort_by_key(|x| x.0);
        out.into_iter().map(|x| x.1).collect::<Vec<_>>()
    };
    // The definition itself, or a block made here.
    let list = if shown.source == 0 || shown.source == def.source {
        by_order(false)
    } else {
        // The tags name the entities of the definition (not always: drawings copied).
        let named = |e: &Entity| {
            let (_, t) = p.eed.get(&e.source)?.iter().find(|(a, _)| a.eq_ignore_ascii_case("AcDbBlockRepETag"))?;
            let h = t.get(9..17).filter(|_| t[0] == 70 && t[3] == 71 && t[8] == 5)?;
            Some(u64::from_be_bytes(h.try_into().ok()?))
        };
        let tags: std::collections::HashMap<u64, &'a Entity> = shown.entities.iter().filter_map(|e| Some((named(e)?, e))).collect();
        match def.entities.iter().map(|e| tags.get(&e.source).copied()).collect::<Option<Vec<_>>>() {
            Some(l) => l,
            None => by_place(p, shown, def).unwrap_or_else(|| by_order(true)),
        }
    };
    let same = list.iter().zip(&def.entities).all(|(a, b)| std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind));
    same.then_some(list)
}

/// The entities of a block in the order of the definition, by the place their tags say
/// they had in it.
fn by_place<'a>(p: &Preserved, shown: &'a Block, def: &Block) -> Option<Vec<&'a Entity>> {
    let place = |e: &Entity| {
        let (_, t) = p.eed.get(&e.source)?.iter().find(|(a, _)| a.eq_ignore_ascii_case("AcDbBlockRepETag"))?;
        let i = t.get(4..8).filter(|_| t[0] == 70 && t[3] == 71)?;
        Some(i32::from_le_bytes(i.try_into().ok()?))
    };
    let at: HashMap<i32, &'a Entity> = shown.entities.iter().filter_map(|e| Some((place(e)?, e))).collect();
    let mut order: Vec<(usize, &Entity)> = def.entities.iter().enumerate().collect();
    order.sort_by_key(|x| x.1.source);
    let mut out = order.iter().enumerate().map(|(i, x)| Some((x.0, *at.get(&(i as i32))?))).collect::<Option<Vec<_>>>()?;
    out.sort_by_key(|x| x.0);
    Some(out.into_iter().map(|x| x.1).collect())
}

impl Document {
    /// The parameter, the objects to start from and the definition.
    fn visibility_parts(&self, e: &Entity) -> Option<(&Visibility, Vec<&Entity>, &Block)> {
        let EntityKind::Insert(i) = &e.kind else { return None };
        let p = self.preserved.as_deref()?;
        let shown = self.block(&i.block)?;
        let source = definition(p, shown)?;
        let def = self.blocks().find(|b| b.source == source)?;
        let v = p.visibility.get(&source).filter(|v| v.states.len() > 1)?;
        // Edited since it was read: the states no longer tell all of its objects.
        if def.entities.iter().any(|e| e.source == 0) {
            return None;
        }
        // From the definition, when they are not the same, if nothing else was changed.
        let only = || p.representations.get(&e.source).is_none_or(|r| r.values.iter().all(|x| x.0 == v.node.to_string()));
        let list = match paired(p, shown, def) {
            Some(l) => l,
            None if only() => def.entities.iter().collect(),
            None => return None,
        };
        Some((v, list, def))
    }

    /// Visibility states of a block reference: the name of the parameter, those of the
    /// states and the one shown.
    pub fn visibility(&self, e: &Entity) -> Option<(String, Vec<String>, Option<usize>)> {
        let (v, from, def) = self.visibility_parts(e)?;
        let EntityKind::Insert(i) = &e.kind else { return None };
        let names: Vec<String> = v.states.iter().map(|s| s.0.clone()).collect();
        let now = match &i.state {
            Some(s) => names.iter().position(|n| n == s),
            None => {
                let pairs: Vec<(bool, u64)> = from.iter().zip(&def.entities).filter(|(_, d)| v.all.contains(&d.source)).map(|(a, d)| (!a.invisible, d.source)).collect();
                v.states.iter().position(|(_, l)| pairs.iter().all(|(seen, h)| l.contains(h) == *seen))
            }
        };
        Some((v.name.clone(), names, now))
    }

    /// The values the parameters of a reference have now.
    fn parameter_values(p: &Preserved, g: &Graph, e: &Entity) -> HashMap<i32, f64> {
        let EntityKind::Insert(i) = &e.kind else { return HashMap::new() };
        let rep = p.representations.get(&e.source);
        g.params
            .iter()
            .filter(|q| matches!(q.kind, Kind::Linear | Kind::Rotation | Kind::Flip))
            .map(|q| {
                let v = match (i.records.iter().find(|r| r.node == q.node), rep.and_then(|r| r.points.get(&q.node))) {
                    (Some(r), _) => r.value,
                    (None, Some((_, flags))) if q.kind == Kind::Flip => flags.last().copied().unwrap_or(0) as f64,
                    (None, Some((pts, _))) if q.kind == Kind::Linear && pts.len() >= 2 => pts[0].distance(pts[1]),
                    (None, Some((pts, _))) if q.kind == Kind::Rotation && pts.len() >= 4 => Param { base: pts[0], end: pts[1], origin: pts[3], kind: Kind::Rotation, ..Default::default() }.value(),
                    _ => q.value(),
                };
                (q.node, v)
            })
            .collect()
    }

    /// The graph and the definition of a reference whose shape is what its parameters
    /// say: those of which the values can be changed.
    fn followed(&self, e: &Entity) -> Option<(&Graph, &Block, Vec<&Entity>, HashMap<i32, f64>)> {
        let EntityKind::Insert(i) = &e.kind else { return None };
        let p = self.preserved.as_deref()?;
        let shown = self.block(&i.block)?;
        let source = definition(p, shown)?;
        let def = self.blocks().find(|b| b.source == source)?;
        let g = p.graphs.get(&source)?;
        if def.entities.iter().any(|e| e.source == 0) || g.params.iter().any(|q| q.kind == Kind::Constraint) {
            return None;
        }
        let values = Self::parameter_values(p, g, e);
        let (now, _) = evaluate(g, &def.entities, &values)?;
        if let Some(list) = paired(p, shown, def)
            && now.iter().zip(&list).all(|(a, b)| same_place(a, b))
        {
            return Some((g, def, list, values));
        }
        // Without tags: each one is where an object of the same kind should be.
        if now.len() != shown.entities.len() {
            return None;
        }
        let mut rest: Vec<&Entity> = shown.entities.iter().collect();
        let mut list = vec![];
        for x in &now {
            let alike = |o: &&Entity| {
                let tags = match (&o.kind, &x.kind) {
                    (EntityKind::AttDef(a), EntityKind::AttDef(b)) => a.tag == b.tag,
                    _ => true,
                };
                std::mem::discriminant(&o.kind) == std::mem::discriminant(&x.kind) && o.layer == x.layer && tags && same_place(o, x)
            };
            list.push(rest.remove(rest.iter().position(alike)?));
        }
        Some((g, def, list, values))
    }

    /// True if the shape of a reference to a dynamic block is what its parameters say.
    pub fn follows(&self, e: &Entity) -> bool {
        self.followed(e).is_some()
    }

    /// The parameters that can be changed, their graph, the definition, the objects of the
    /// reference and the values they have.
    fn changeable(&self, e: &Entity) -> Option<(&Graph, &Block, Vec<&Entity>, HashMap<i32, f64>, Vec<i32>)> {
        let (g, def, list, values) = self.followed(e)?;
        let acts = |q: &Param| g.actions.iter().any(|a| a.param == q.node && a.act != Act::Base);
        let nodes = g.params.iter().filter(|q| q.shown && !q.middle && matches!(q.kind, Kind::Linear | Kind::Rotation | Kind::Flip) && acts(q)).map(|q| q.node).collect();
        Some((g, def, list, values, nodes))
    }

    /// The shape of a reference with one of its parameters at `value`: the objects of its
    /// block and its parameters. `None` if that cannot be followed.
    fn shape_with(&self, e: &Entity, node: i32, value: f64) -> Option<(Vec<Entity>, Vec<Param>, HashMap<i32, f64>)> {
        let (g, def, _, mut values, _) = self.changeable(e)?;
        let q = g.params.iter().find(|q| q.node == node)?;
        if !value.is_finite() || q.kind == Kind::Linear && value <= 1e-9 {
            return None;
        }
        values.insert(node, value);
        // Which way a mirrored angle runs is not known.
        let turned = g.params.iter().any(|q| q.kind == Kind::Rotation && (values[&q.node] - q.value()).abs() > 1e-9);
        if turned && g.params.iter().any(|q| q.kind == Kind::Flip && values[&q.node] != 0.0) {
            return None;
        }
        let (now, params) = evaluate(g, &def.entities, &values)?;
        Some((now, params, values))
    }

    /// From the coordinates of the block to those of the drawing.
    fn placement(&self, e: &Entity) -> Option<Affine2> {
        let EntityKind::Insert(i) = &e.kind else { return None };
        Some(i.transform(self.block(&i.block)?.base, 0, 0))
    }

    /// The grips of the parameters of a dynamic block reference.
    pub fn dynamic_grips(&self, e: &Entity) -> Vec<DynGrip> {
        let mut out = vec![];
        let Some(xf) = self.placement(e) else { return out };
        if let Some((g, def, _, values, nodes)) = self.changeable(e)
            && let Some((_, params)) = evaluate(g, &def.entities, &values)
        {
            for q in params.iter().filter(|q| nodes.contains(&q.node)) {
                let (kind, at) = match q.kind {
                    Kind::Linear => (GripKind::Linear { dir: (xf.apply(q.end) - xf.apply(q.base)).normalize() }, q.end),
                    Kind::Rotation => (GripKind::Rotation, q.end),
                    // Where the file puts its grip, or halfway along its axis.
                    _ => (GripKind::Flip, if q.origin != Point2::ZERO { q.origin } else { q.base.midpoint(q.end) }),
                };
                out.push(DynGrip { node: q.node, kind, at: xf.apply(at) });
            }
        }
        if self.visibility(e).is_some()
            && let Some(v) = self.preserved.as_deref().and_then(|p| {
                let EntityKind::Insert(i) = &e.kind else { return None };
                p.visibility.get(&definition(p, self.block(&i.block)?)?)
            })
        {
            out.push(DynGrip { node: -1, kind: GripKind::Visibility, at: xf.apply(Point2::new(v.point[0], v.point[1])) });
        }
        out
    }

    /// The value a parameter takes when its grip is dragged to `to` (drawing coordinates).
    pub fn grip_value(&self, e: &Entity, node: i32, to: Point2) -> Option<f64> {
        let (g, def, _, values, nodes) = self.changeable(e)?;
        if !nodes.contains(&node) {
            return None;
        }
        let (_, params) = evaluate(g, &def.entities, &values)?;
        let q = params.iter().find(|q| q.node == node)?;
        let local = self.placement(e)?.inverse()?.apply(to);
        match q.kind {
            Kind::Linear => {
                let dir = (q.end - q.base).normalize();
                let v = (local - q.base).dot(dir);
                let d = g.params.iter().find(|d| d.node == node)?;
                // A value of its list, the nearest.
                let v = if d.limits & 8 != 0 && !d.list.is_empty() { d.list.iter().copied().min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))? } else { v };
                (v > 1e-9).then_some(v)
            }
            Kind::Rotation => {
                let d = g.params.iter().find(|d| d.node == node)?;
                Some(draftwork_geom::normalize_angle(q.base.angle_to(local) - d.base.angle_to(d.origin)))
            }
            _ => None,
        }
    }

    /// The objects of a reference with a parameter at `value`, in drawing coordinates: what
    /// dragging its grip would make.
    pub fn parameter_preview(&self, e: &Entity, node: i32, value: f64) -> Vec<Entity> {
        let (Some((now, _, _)), Some(xf)) = (self.shape_with(e, node, value), self.placement(e)) else { return vec![] };
        let Some((_, _, list, _, _)) = self.changeable(e) else { return vec![] };
        now.into_iter()
            .zip(list)
            .filter(|(_, old)| !old.invisible && !matches!(old.kind, EntityKind::AttDef(_)))
            .map(|(x, old)| {
                let mut n = old.clone();
                n.kind = x.kind;
                n.kind.transform(&xf);
                if n.layer == "0" {
                    n.layer = e.layer.clone();
                }
                n
            })
            .collect()
    }

    /// The parameters of a block reference that can be changed.
    pub fn parameters(&self, e: &Entity) -> Vec<Property> {
        let Some((g, _, _, values, nodes)) = self.changeable(e) else { return vec![] };
        g.params
            .iter()
            .filter(|q| nodes.contains(&q.node))
            .map(|q| Property { node: q.node, kind: q.kind, name: q.name.clone(), value: values[&q.node], states: q.states.clone(), list: if q.limits & 8 != 0 { q.list.clone() } else { vec![] } })
            .collect()
    }

    /// Changes a parameter of a block reference, which gets a block of its own.
    pub fn set_parameter(&mut self, id: EntityId, node: i32, value: f64) -> bool {
        let Some(mut e) = self.entity(id).cloned() else { return false };
        let Some((now, params, values)) = self.shape_with(&e, node, value) else { return false };
        let Some((g, def, list, _)) = self.followed(&e) else { return false };
        let mut nb = def.clone();
        (nb.dynamic, nb.source) = (def.source, 0);
        // The place from the parameters, the rest (what is shown too) from what there is.
        let entities: Vec<Entity> = now
            .into_iter()
            .zip(list)
            .map(|(x, old)| {
                let mut n = old.clone();
                n.kind = x.kind;
                (n.source, n.touched) = (0, true);
                n
            })
            .collect();
        nb.entities = entities;
        let n = (1..).find(|n| self.block(&format!("*U{n}")).is_none()).unwrap_or(1);
        nb.name = format!("*U{n}");
        let rep = self.preserved.as_deref().and_then(|p| p.representations.get(&e.source));
        let records: Vec<Record> = params
            .iter()
            .filter(|q| matches!(q.kind, Kind::Linear | Kind::Rotation | Kind::Flip))
            .filter(|q| {
                let d = g.params.iter().find(|d| d.node == q.node);
                d != Some(q) || values[&q.node] != d.map_or(0.0, Param::value) || rep.is_some_and(|r| r.points.contains_key(&q.node))
            })
            .map(|q| Record { node: q.node, kind: q.kind, value: values[&q.node], base: q.base, end: q.end, origin: q.origin })
            .collect();
        let EntityKind::Insert(i) = &mut e.kind else { return false };
        // The attributes follow their definitions.
        let xf = i.transform(nb.base, 0, 0);
        for a in &mut i.attributes {
            let of = |x: &&Entity| matches!(&x.kind, EntityKind::AttDef(d) if d.tag.eq_ignore_ascii_case(&a.tag));
            if let Some(EntityKind::AttDef(d)) = nb.entities.iter().find(of).map(|x| &x.kind) {
                let t = d.attribute(&a.text.value, &xf).text;
                (a.text.insert, a.text.align_point, a.text.rotation) = (t.insert, t.align_point, t.rotation);
            }
        }
        i.block = nb.name.clone();
        i.records = records;
        self.insert_block(nb);
        self.replace(id, e)
    }

    /// Shows a visibility state of a block reference, which gets a block of its own.
    pub fn set_visibility(&mut self, id: EntityId, state: &str) -> bool {
        let Some(mut e) = self.entity(id).cloned() else { return false };
        let Some((v, from, def)) = self.visibility_parts(&e) else { return false };
        let Some((_, list)) = v.states.iter().find(|s| s.0 == state) else { return false };
        let mut nb = def.clone();
        nb.dynamic = def.source;
        nb.source = 0;
        nb.entities = from
            .into_iter()
            .zip(&def.entities)
            .map(|(x, d)| {
                let mut x = x.clone();
                if v.all.contains(&d.source) {
                    x.invisible = !list.contains(&d.source);
                }
                (x.source, x.touched) = (0, true);
                x
            })
            .collect();
        let n = (1..).find(|n| self.block(&format!("*U{n}")).is_none()).unwrap_or(1);
        nb.name = format!("*U{n}");
        let EntityKind::Insert(i) = &mut e.kind else { return false };
        // An attribute is seen when its definition is.
        for a in &mut i.attributes {
            let of = |x: &&Entity| matches!(&x.kind, EntityKind::AttDef(d) if d.tag.eq_ignore_ascii_case(&a.tag));
            if let Some(d) = nb.entities.iter().find(of) {
                a.hidden = d.invisible;
            }
        }
        i.block = nb.name.clone();
        i.state = Some(state.to_string());
        self.insert_block(nb);
        self.replace(id, e)
    }
}
