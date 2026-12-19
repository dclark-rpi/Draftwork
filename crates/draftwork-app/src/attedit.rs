// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Attribute editor (ATTEDIT): values of the attributes of a block reference.

use crate::app::DraftworkApp;
use egui::{Context, RichText, vec2};
use draftwork_core::{EntityId, EntityKind};

/// State of the open editor: the block reference and the edited values.
pub struct AttEdit {
    pub id: EntityId,
    pub values: Vec<(String, String)>,
}

impl AttEdit {
    /// Opens the editor for a block reference with attributes.
    pub fn open(app: &DraftworkApp, id: EntityId) -> Option<Self> {
        let Some(EntityKind::Insert(ins)) = app.doc.entity(id).map(|e| &e.kind) else { return None };
        if ins.attributes.is_empty() {
            return None;
        }
        Some(Self { id, values: ins.attributes.iter().map(|a| (a.tag.clone(), a.text.value.clone())).collect() })
    }
}

/// Shows the editor; OK applies all the values as one undo step.
pub fn show(app: &mut DraftworkApp, ctx: &Context) {
    let Some(mut st) = app.att_edit.take() else { return };
    let Some(EntityKind::Insert(ins)) = app.doc.entity(st.id).map(|e| e.kind.clone()) else { return };
    let mut open = true;
    let mut ok = false;
    let mut cancel = false;
    let win = egui::Window::new(t!("Edit Attributes")).open(&mut open).resizable(false).collapsible(false);
    crate::dialogs::centered(win, ctx, "att_edit").show(ctx, |ui| {
        ui.label(RichText::new(tf!("Block: {}", ins.block)).strong());
        ui.add_space(4.0);
        egui::Grid::new("att_edit_grid").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
            ui.label(RichText::new(t!("Tag")).strong());
            ui.label(RichText::new(t!("Value")).strong());
            ui.end_row();
            for (tag, value) in &mut st.values {
                ui.label(tag.as_str());
                ui.add(egui::TextEdit::singleline(value).desired_width(240.0));
                ui.end_row();
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ok = ui.button(t!("OK")).clicked();
            cancel = ui.button(t!("Cancel")).clicked();
        });
    });
    if ok {
        apply(app, &st);
        return;
    }
    if open && !cancel {
        app.att_edit = Some(st);
    }
}

fn apply(app: &mut DraftworkApp, st: &AttEdit) {
    if app.doc.is_locked(st.id) {
        app.engine.print("The object is on a locked layer.");
        return;
    }
    let Some(mut e) = app.doc.entity(st.id).cloned() else { return };
    let EntityKind::Insert(ins) = &mut e.kind else { return };
    let mut changed = false;
    for (a, (_, v)) in ins.attributes.iter_mut().zip(&st.values) {
        if a.text.value != *v {
            a.text.value = v.clone();
            changed = true;
        }
    }
    if changed {
        app.doc.begin("ATTEDIT");
        app.doc.replace(st.id, e);
        app.doc.commit();
    }
}
