//! Uniform grid spatial index of the model space, rebuilt lazily when the document changes.

use crate::document::Document;
use crate::entity::{EntityId, EntityKind};
use smartcad_geom::BBox;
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
        for (i, e) in doc.entities().enumerate() {
            let bb = doc.bbox_of(e.id);
            let infinite = matches!(e.kind, EntityKind::XLine(_));
            idx.ids.push(e.id);
            idx.boxes.push(bb);
            idx.visible.push(doc.is_visible(e));
            idx.infinite.push(infinite);
            if infinite || bb.is_empty() {
                idx.big.push(i as u32);
                continue;
            }
            let (x0, y0) = idx.key(bb.min.x, bb.min.y);
            let (x1, y1) = idx.key(bb.max.x, bb.max.y);
            if (x1 - x0 + 1) * (y1 - y0 + 1) > MAX_CELLS {
                idx.big.push(i as u32);
                continue;
            }
            for x in x0..=x1 {
                for y in y0..=y1 {
                    idx.cells.entry((x, y)).or_default().push(i as u32);
                }
            }
        }
        idx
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
