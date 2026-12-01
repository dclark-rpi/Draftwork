//! Visibility states of dynamic blocks.

use crate::document::{Block, Document};
use crate::entity::{Entity, EntityId, EntityKind};
use crate::preserve::Preserved;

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
}

/// The dynamic block a block is a state of (itself, when it is one).
pub fn definition(p: &Preserved, b: &Block) -> Option<u64> {
    if b.dynamic != 0 {
        return Some(b.dynamic);
    }
    if p.visibility.contains_key(&b.source) {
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
            None => by_order(true),
        }
    };
    let same = list.iter().zip(&def.entities).all(|(a, b)| std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind));
    same.then_some(list)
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
