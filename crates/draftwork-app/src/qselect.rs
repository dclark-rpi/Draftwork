// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! QSELECT: quick selection by object type and property, as the AutoCAD dialog.

use crate::app::DraftworkApp;
use egui::{ComboBox, Context, RichText, Ui, vec2};
use draftwork_core::{Document, Entity, EntityId};

/// Property compared by the quick selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QProperty {
    Layer,
    Color,
    Linetype,
    Lineweight,
}

impl QProperty {
    const ALL: [QProperty; 4] = [QProperty::Layer, QProperty::Color, QProperty::Linetype, QProperty::Lineweight];

    fn label(self) -> &'static str {
        match self {
            QProperty::Layer => "Layer",
            QProperty::Color => "Color",
            QProperty::Linetype => "Linetype",
            QProperty::Lineweight => "Lineweight",
        }
    }

    /// Value of the property of an entity, as shown in the list.
    fn value(self, e: &Entity) -> String {
        match self {
            QProperty::Layer => e.layer.clone(),
            QProperty::Color => e.color.display_name(),
            QProperty::Linetype => e.linetype.clone(),
            QProperty::Lineweight => e.lineweight.display_name(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QOperator {
    Equals,
    NotEqual,
    All,
}

/// State of the quick select dialog.
#[derive(Clone, Debug)]
pub struct QuickSelect {
    /// Apply to the current selection instead of the whole drawing.
    pub in_selection: bool,
    /// Object type (DXF name), `None` = all types.
    pub object_type: Option<String>,
    pub property: QProperty,
    pub operator: QOperator,
    pub value: String,
    /// Include the matching objects (true) or the others (false).
    pub include: bool,
    pub append: bool,
}

impl Default for QuickSelect {
    fn default() -> Self {
        Self { in_selection: false, object_type: None, property: QProperty::Layer, operator: QOperator::Equals, value: String::new(), include: true, append: false }
    }
}

impl QuickSelect {
    /// Objects selected by the current settings.
    pub fn select(&self, doc: &Document, current: &[EntityId]) -> Vec<EntityId> {
        let candidates: Vec<&Entity> = if self.in_selection {
            current.iter().filter_map(|id| doc.entity(*id)).collect()
        } else {
            doc.entities().filter(|e| doc.is_visible(e)).collect()
        };
        let matches = |e: &Entity| {
            let type_ok = self.object_type.as_deref().is_none_or(|t| e.type_name() == t);
            let prop_ok = match self.operator {
                QOperator::All => true,
                QOperator::Equals => self.property.value(e).eq_ignore_ascii_case(&self.value),
                QOperator::NotEqual => !self.property.value(e).eq_ignore_ascii_case(&self.value),
            };
            type_ok && prop_ok
        };
        let mut out: Vec<EntityId> = candidates.into_iter().filter(|e| matches(e) == self.include).map(|e| e.id).collect();
        if self.append {
            for id in current {
                if !out.contains(id) {
                    out.push(*id);
                }
            }
        }
        out
    }
}

/// Shows the quick select dialog when open.
pub fn show(app: &mut DraftworkApp, ctx: &Context) {
    let Some(mut qs) = app.quick_select.take() else { return };
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    let win = egui::Window::new(t!("⚡ Quick Select")).open(&mut open).resizable(false).collapsible(false);
    crate::dialogs::centered(win, ctx, "qselect").show(ctx, |ui| {
        ui.set_width(380.0);
        body(app, &mut qs, ui);
        ui.add_space(6.0);
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::dialogs::dialog_button(ui, "Cancel", false).clicked() {
                cancel = true;
            }
            if crate::dialogs::dialog_button(ui, "OK", true).clicked() {
                apply = true;
            }
        });
    });
    if apply {
        let sel = qs.select(&app.doc, &app.selection);
        app.engine.print(tf!("{} objects selected.", sel.len()));
        app.selection = sel;
        app.last_quick_select = Some(qs);
        return;
    }
    if open && !cancel {
        app.quick_select = Some(qs);
    }
}

fn body(app: &DraftworkApp, qs: &mut QuickSelect, ui: &mut Ui) {
    let doc = &app.doc;
    egui::Grid::new("qselect_grid").num_columns(2).spacing(vec2(12.0, 8.0)).show(ui, |ui| {
        ui.label(t!("Apply to:"));
        let label = |s: bool| if s { t!("Current selection") } else { t!("Entire drawing") };
        ComboBox::from_id_salt("qs_apply").width(210.0).selected_text(label(qs.in_selection)).show_ui(ui, |ui| {
            ui.selectable_value(&mut qs.in_selection, false, label(false));
            if !app.selection.is_empty() {
                ui.selectable_value(&mut qs.in_selection, true, label(true));
            }
        });
        ui.end_row();
        // Types present in the drawing (or in the selection).
        let mut types: Vec<&'static str> = if qs.in_selection {
            app.selection.iter().filter_map(|id| doc.entity(*id)).map(|e| e.type_name()).collect()
        } else {
            doc.entities().map(|e| e.type_name()).collect()
        };
        types.sort();
        types.dedup();
        ui.label(t!("Object type:"));
        let shown = qs.object_type.clone().unwrap_or_else(|| t!("Multiple").to_string());
        ComboBox::from_id_salt("qs_type").width(210.0).height(300.0).selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut qs.object_type, None, t!("Multiple"));
            for t in types {
                ui.selectable_value(&mut qs.object_type, Some(t.to_string()), t);
            }
        });
        ui.end_row();
        ui.label(t!("Properties:"));
        ComboBox::from_id_salt("qs_prop").width(210.0).selected_text(t!(qs.property.label())).show_ui(ui, |ui| {
            for p in QProperty::ALL {
                if ui.selectable_value(&mut qs.property, p, t!(p.label())).changed() {
                    qs.value.clear();
                }
            }
        });
        ui.end_row();
        ui.label(t!("Operator:"));
        let op_label = |o: QOperator| match o {
            QOperator::Equals => t!("= Equals"),
            QOperator::NotEqual => t!("<> Not Equal"),
            QOperator::All => t!("* Select All"),
        };
        ComboBox::from_id_salt("qs_op").width(210.0).selected_text(op_label(qs.operator)).show_ui(ui, |ui| {
            for o in [QOperator::Equals, QOperator::NotEqual, QOperator::All] {
                ui.selectable_value(&mut qs.operator, o, op_label(o));
            }
        });
        ui.end_row();
        // Values used by the objects of the chosen type.
        let mut values: Vec<String> = doc
            .entities()
            .filter(|e| qs.object_type.as_deref().is_none_or(|t| e.type_name() == t))
            .map(|e| qs.property.value(e))
            .collect();
        values.sort();
        values.dedup();
        if qs.value.is_empty() {
            if let Some(v) = values.first() {
                qs.value = v.clone();
            }
        }
        ui.add_enabled_ui(qs.operator != QOperator::All, |ui| ui.label(t!("Value:")));
        ui.add_enabled_ui(qs.operator != QOperator::All, |ui| {
            ComboBox::from_id_salt("qs_value").width(210.0).height(300.0).selected_text(qs.value.clone()).show_ui(ui, |ui| {
                for v in values {
                    ui.selectable_value(&mut qs.value, v.clone(), v);
                }
            });
        });
        ui.end_row();
    });
    ui.add_space(6.0);
    ui.label(RichText::new(t!("How to apply:")).strong());
    ui.radio_value(&mut qs.include, true, t!("Include in new selection set"));
    ui.radio_value(&mut qs.include, false, t!("Exclude from new selection set"));
    ui.checkbox(&mut qs.append, t!("Append to current selection set"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftwork_core::entity::{Circle, Line};
    use draftwork_geom::Point2;

    #[test]
    fn select_by_type_and_layer() {
        let mut d = Document::new();
        let mut l = Entity::new(Line::new(Point2::ZERO, Point2::new(1.0, 0.0)));
        l.layer = "WALLS".into();
        let a = d.add(l);
        let b = d.add(Entity::new(Line::new(Point2::ZERO, Point2::new(0.0, 1.0))));
        let c = d.add(Entity::new(Circle { center: Point2::ZERO, radius: 1.0 }));
        let mut qs = QuickSelect { object_type: Some("LINE".into()), value: "WALLS".into(), ..Default::default() };
        assert_eq!(qs.select(&d, &[]), vec![a]);
        qs.operator = QOperator::NotEqual;
        assert_eq!(qs.select(&d, &[]), vec![b]);
        qs.operator = QOperator::All;
        qs.object_type = None;
        qs.include = false;
        assert!(qs.select(&d, &[]).is_empty());
        qs.include = true;
        assert_eq!(qs.select(&d, &[]), vec![a, b, c]);
        // Applied to the current selection only.
        qs.in_selection = true;
        assert_eq!(qs.select(&d, &[c]), vec![c]);
    }
}
