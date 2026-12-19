// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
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

/// A group of the objects of a layout, kept while another space is edited: the members
/// are the places of the objects in the layout block. While the layout is edited it is
/// a group of its document (see [`Document::extract_space`] and
/// [`Document::merge_space`]).
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutGroup {
    /// The layout block.
    pub block: String,
    /// Name, description and selectable (no members).
    pub group: Group,
    pub members: Vec<usize>,
}

impl Document {
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// The groups of the layouts that are not being edited.
    pub fn layout_groups(&self) -> &[LayoutGroup] {
        &self.layout_groups
    }

    /// The groups of the layouts, as read from a file.
    pub fn set_layout_groups(&mut self, list: Vec<LayoutGroup>) {
        self.layout_groups = list;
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

    /// After a copy of `from` into `to` (in the same order): the groups copied whole get
    /// an unnamed group of copies.
    pub fn copy_groups(&mut self, from: &[EntityId], to: &[EntityId]) {
        if self.groups.is_empty() || from.len() != to.len() {
            return;
        }
        let map: std::collections::HashMap<EntityId, EntityId> = from.iter().copied().zip(to.iter().copied()).collect();
        let whole: Vec<(String, bool, Vec<EntityId>)> = self
            .groups
            .iter()
            .filter_map(|g| {
                let live = g.members.iter().filter(|m| self.entity(**m).is_some());
                let copies: Option<Vec<EntityId>> = live.map(|m| map.get(m).copied()).collect();
                copies.filter(|c| !c.is_empty()).map(|c| (g.description.clone(), g.selectable, c))
            })
            .collect();
        for (description, selectable, members) in whole {
            let name = self.free_group_name();
            self.edit_groups(|list| list.push(Group { name, description, selectable, members }));
        }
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
