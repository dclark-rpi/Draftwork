// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Undo/Redo history based on transactions of reversible changes.

use crate::entity::Entity;
use crate::style::Layer;

/// Elementary reversible change.
#[derive(Clone, Debug)]
pub enum Change {
    Added { entity: Entity, index: usize },
    Removed { entity: Entity, index: usize },
    Modified { before: Entity, after: Entity },
    Layer { name: String, before: Option<Layer>, after: Option<Layer> },
    Groups { before: Vec<crate::group::Group>, after: Vec<crate::group::Group> },
    /// The tables as a whole (see `Document::edit_tables`).
    Tables { before: std::sync::Arc<Tables>, after: std::sync::Arc<Tables> },
}

/// The tables, blocks and current names of a drawing (the blocks are shared: a copy
/// costs one pointer each).
#[derive(Clone, Debug)]
pub struct Tables {
    pub(crate) layers: crate::style::Table<Layer>,
    pub(crate) linetypes: crate::style::Table<crate::style::Linetype>,
    pub(crate) text_styles: crate::style::Table<crate::style::TextStyle>,
    pub(crate) dim_styles: crate::style::Table<crate::dimension::DimStyle>,
    pub(crate) blocks: indexmap::IndexMap<String, std::sync::Arc<crate::document::Block>>,
    /// Current layer, linetype, text style and dimension style.
    pub(crate) current: [String; 4],
}

impl Change {
    pub fn inverse(self) -> Change {
        match self {
            Change::Added { entity, index } => Change::Removed { entity, index },
            Change::Removed { entity, index } => Change::Added { entity, index },
            Change::Modified { before, after } => Change::Modified { before: after, after: before },
            Change::Layer { name, before, after } => Change::Layer { name, before: after, after: before },
            Change::Groups { before, after } => Change::Groups { before: after, after: before },
            Change::Tables { before, after } => Change::Tables { before: after, after: before },
        }
    }
}

/// Group of changes undone in a single step (usually one command).
#[derive(Clone, Debug)]
pub struct Transaction {
    pub name: String,
    pub changes: Vec<Change>,
}

impl Transaction {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), changes: vec![] }
    }
}

#[derive(Clone, Debug, Default)]
pub struct History {
    done: Vec<Transaction>,
    undone: Vec<Transaction>,
}

impl History {
    /// Maximum number of stored steps.
    pub const MAX: usize = 500;

    pub fn push(&mut self, tx: Transaction) {
        self.done.push(tx);
        self.undone.clear();
        if self.done.len() > Self::MAX {
            self.done.remove(0);
        }
    }

    /// Number of steps that can be undone.
    pub fn len(&self) -> usize {
        self.done.len()
    }

    /// Takes the steps done after the first `mark` ones, in order.
    pub fn take_after(&mut self, mark: usize) -> Vec<Transaction> {
        self.undone.clear();
        self.done.split_off(mark.min(self.done.len()))
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn undo(&mut self) -> Option<&Transaction> {
        let tx = self.done.pop()?;
        self.undone.push(tx);
        self.undone.last()
    }

    pub fn redo(&mut self) -> Option<&Transaction> {
        let tx = self.undone.pop()?;
        self.done.push(tx);
        self.done.last()
    }
}
