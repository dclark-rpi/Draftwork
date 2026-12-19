// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Uniform grid spatial index of the model space, rebuilt lazily when the document changes.

use crate::document::Document;
use crate::entity::{EntityId, EntityKind};
use draftwork_geom::BBox;
use std::collections::HashMap;

/// Entities spanning more cells than this go into a separate list.
const MAX_CELLS: i64 = 64;

#[derive(Clone, Debug, Default)]
pub struct SpatialIndex {
    revision: u64,
    cell: f64,
    origin: (f64, f64),
    cells: HashMap<(i64, i64), Vec<u32>>,
    /// Large entities and infinite lines, always tested.
    big: Vec<u32>,
    ids: Vec<EntityId>,
    boxes: Vec<BBox>,
    visible: Vec<bool>,
    infinite: Vec<bool>,
    /// Slot of every entity (slots follow the drawing order).
    slots: HashMap<EntityId, u32>,
    /// Slots of removed entities.
    dead: usize,
}

impl SpatialIndex {
    pub fn build(doc: &Document) -> Self {
        let n = doc.entity_count();
        let ext = doc.extents();
        let span = ext.width().max(ext.height()).max(1e-6);
        let cell = (span / ((n as f64).sqrt().max(1.0) * 2.0)).max(span * 1e-4);
        let mut idx = SpatialIndex {
            revision: doc.revision(),
            cell,
            origin: (ext.min.x, ext.min.y),
            ..Default::default()
        };
        if ext.is_empty() {
            idx.origin = (0.0, 0.0);
        }
        for e in doc.entities() {
            idx.push(doc, e);
        }
        idx
    }

    /// Adds an entity in a new slot.
    fn push(&mut self, doc: &Document, e: &crate::entity::Entity) {
        let i = self.ids.len() as u32;
        self.ids.push(e.id);
        self.boxes.push(BBox::default());
        self.visible.push(false);
        self.infinite.push(false);
        self.slots.insert(e.id, i);
        self.place(doc, e, i);
    }

    /// Stores the extents of the entity of slot `i` and puts it in its cells.
    fn place(&mut self, doc: &Document, e: &crate::entity::Entity, i: u32) {
        let bb = doc.bbox_of(e.id);
        let infinite = matches!(e.kind, EntityKind::XLine(_));
        let s = i as usize;
        self.boxes[s] = bb;
        self.visible[s] = doc.is_visible(e);
        self.infinite[s] = infinite;
        match self.cell_range(&bb).filter(|_| !infinite) {
            Some((x0, y0, x1, y1)) => {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        self.cells.entry((x, y)).or_default().push(i);
                    }
                }
            }
            None => self.big.push(i),
        }
    }

    /// Takes the entity of slot `i` out of its cells.
    fn unplace(&mut self, i: u32) {
        let s = i as usize;
        match self.cell_range(&self.boxes[s]).filter(|_| !self.infinite[s]) {
            Some((x0, y0, x1, y1)) => {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        if let Some(list) = self.cells.get_mut(&(x, y)) {
                            list.retain(|&k| k != i);
                        }
                    }
                }
            }
            None => self.big.retain(|&k| k != i),
        }
        self.visible[s] = false;
    }

    /// Cells covered by an extent; `None` for empty or too large extents (kept
    /// in the list tested by every query).
    fn cell_range(&self, bb: &BBox) -> Option<(i64, i64, i64, i64)> {
        if bb.is_empty() {
            return None;
        }
        let (x0, y0) = self.key(bb.min.x, bb.min.y);
        let (x1, y1) = self.key(bb.max.x, bb.max.y);
        ((x1 - x0 + 1).saturating_mul(y1 - y0 + 1) <= MAX_CELLS).then_some((x0, y0, x1, y1))
    }

    /// Brings the index up to the document after the changes of `changed` (see
    /// [`Document::changes_since`]); false when it must be rebuilt instead (an
    /// entity added elsewhere than at the end, or too many removed slots).
    pub fn update(&mut self, doc: &Document, changed: &[EntityId]) -> bool {
        let mut seen = std::collections::HashSet::new();
        for &id in changed {
            if !seen.insert(id) {
                continue;
            }
            match (self.slots.get(&id).copied(), doc.entity(id)) {
                (Some(i), Some(e)) => {
                    self.unplace(i);
                    self.place(doc, e, i);
                }
                (Some(i), None) => {
                    self.unplace(i);
                    self.slots.remove(&id);
                    self.dead += 1;
                }
                (None, Some(e)) => {
                    // Slots follow the drawing order: only additions at the end.
                    if doc.entity_position(id) != Some(self.slots.len()) {
                        return false;
                    }
                    self.push(doc, e);
                }
                (None, None) => {}
            }
        }
        self.revision = doc.revision();
        self.dead * 4 <= self.ids.len()
    }

    fn key(&self, x: f64, y: f64) -> (i64, i64) {
        (((x - self.origin.0) / self.cell).floor() as i64, ((y - self.origin.1) / self.cell).floor() as i64)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Visible entities whose extents intersect `area`, in draw order.
    pub fn query(&self, area: &BBox) -> Vec<EntityId> {
        let mut hits: Vec<u32> = Vec::new();
        let (x0, y0) = self.key(area.min.x, area.min.y);
        let (x1, y1) = self.key(area.max.x, area.max.y);
        let cells = (x1 - x0 + 1).saturating_mul(y1 - y0 + 1);
        if cells > self.cells.len() as i64 {
            // Huge area: scanning the occupied cells is cheaper.
            for list in self.cells.values() {
                hits.extend_from_slice(list);
            }
        } else {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    if let Some(list) = self.cells.get(&(x, y)) {
                        hits.extend_from_slice(list);
                    }
                }
            }
        }
        hits.extend_from_slice(&self.big);
        hits.sort_unstable();
        hits.dedup();
        hits.into_iter()
            .filter(|&i| {
                let i = i as usize;
                self.visible[i] && (self.infinite[i] || self.boxes[i].intersects(area))
            })
            .map(|i| self.ids[i as usize])
            .collect()
    }
}
