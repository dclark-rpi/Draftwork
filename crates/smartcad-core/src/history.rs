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
}

impl Change {
    pub fn inverse(self) -> Change {
        match self {
            Change::Added { entity, index } => Change::Removed { entity, index },
            Change::Removed { entity, index } => Change::Added { entity, index },
            Change::Modified { before, after } => Change::Modified { before: after, after: before },
            Change::Layer { name, before, after } => Change::Layer { name, before: after, after: before },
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
