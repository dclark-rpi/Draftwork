//! Groups: named sets of objects of the model space selected together.

use crate::document::Document;
use crate::entity::EntityId;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Unnamed groups are called "*A1", "*A2"...
    pub name: String,
    pub description: String,
    /// Picking a member selects the whole group.
    pub selectable: bool,
    /// Members; erased ones stay listed (an undo brings them back).
    pub members: Vec<EntityId>,
}

impl Group {
    pub fn is_unnamed(&self) -> bool {
        self.name.starts_with('*')
    }
}

impl Document {
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group(&self, name: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.name.eq_ignore_ascii_case(name))
    }

    /// Changes the groups as one change of the history.
    pub fn edit_groups(&mut self, f: impl FnOnce(&mut Vec<Group>)) {
        let before = self.groups.clone();
        f(&mut self.groups);
        self.record_groups(before);
    }

    /// The first free name of an unnamed group.
    pub fn free_group_name(&self) -> String {
        (1..).map(|i| format!("*A{i}")).find(|n| self.group(n).is_none()).unwrap_or_default()
    }

    /// `ids` followed by the visible members of the selectable groups they belong to.
    pub fn with_groups(&self, ids: Vec<EntityId>) -> Vec<EntityId> {
        if ids.is_empty() || self.groups.is_empty() {
            return ids;
        }
        let picked: HashSet<EntityId> = ids.iter().copied().collect();
        let (mut out, mut seen) = (ids, picked.clone());
        for g in self.groups.iter().filter(|g| g.selectable && g.members.iter().any(|m| picked.contains(m))) {
            for m in &g.members {
                if self.entity(*m).is_some_and(|e| self.is_visible(e)) && seen.insert(*m) {
                    out.push(*m);
                }
            }
        }
        out
    }
}

/// Adds objects to a selection, or removes them from it; the number of objects changed.
pub fn change_selection(selection: &mut Vec<EntityId>, ids: &[EntityId], remove: bool) -> usize {
    let before = selection.len();
    if remove {
        let set: HashSet<_> = ids.iter().collect();
        selection.retain(|x| !set.contains(x));
        before - selection.len()
    } else {
        let mut seen: HashSet<_> = selection.iter().copied().collect();
        selection.extend(ids.iter().copied().filter(|id| seen.insert(*id)));
        selection.len() - before
    }
}
