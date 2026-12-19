// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Table editor: cells, rows and columns of a table entity.

use crate::app::DraftworkApp;
use egui::{Context, DragValue, Id, RichText, Ui, vec2};
use draftwork_core::entity::Table;
use draftwork_core::{Document, Entity, EntityId, EntityKind};

/// Opens the editor for a table (called from the Properties palette).
pub fn request_edit(ui: &Ui) {
    ui.ctx().data_mut(|d| d.insert_temp(Id::NULL.with("table_edit_request"), true));
}

/// True (once) when the palette asked to open the editor.
pub fn take_request(ctx: &Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(Id::NULL.with("table_edit_request"))).unwrap_or(false)
}

/// Column name as in spreadsheets: A, B, ..., Z, AA...
fn col_name(mut c: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (c % 26) as u8) as char);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s
}

/// The table of an entity, also when it is an AutoCAD table.
pub fn table(doc: &Document, e: &Entity) -> Option<Table> {
    match &e.kind {
        EntityKind::Table(t) => Some(t.clone()),
        _ => doc.table_of(e),
    }
}

/// Shows the editor of table `app.table_edit` and applies the changes (one undo step each).
pub fn show(app: &mut DraftworkApp, ctx: &Context) {
    let Some(id) = app.table_edit else { return };
    let Some(orig) = app.doc.entity(id).and_then(|e| table(&app.doc, e)) else {
        app.table_edit = None;
        return;
    };
    let mut t = orig.clone();
    let mut open = true;
    let win = egui::Window::new(t!("▦ Table Editor")).open(&mut open).resizable(true).default_size([620.0, 360.0]);
    crate::dialogs::centered(win, ctx, "table_editor").show(ctx, |ui| editor(ui, &mut t));
    if t != orig && !app.doc.is_locked(id) {
        apply(app, id, t);
    }
    if !open {
        app.table_edit = None;
    }
}

fn apply(app: &mut DraftworkApp, id: EntityId, t: Table) {
    if let Some(mut e) = app.doc.entity(id).cloned() {
        if !matches!(e.kind, EntityKind::Table(_)) {
            app.engine.print(t!("The table is now a Draftwork table, without the cell styles it had in AutoCAD (Undo brings it back)."));
        }
        e.kind = EntityKind::Table(t);
        app.doc.begin("TABLEDIT");
        app.doc.replace(id, e);
        app.doc.commit();
    }
}

fn editor(ui: &mut Ui, t: &mut Table) {
    let cur_id = Id::NULL.with("table_edit_cell");
    let (mut r0, mut c0): (usize, usize) = ui.data_mut(|d| d.get_temp(cur_id)).unwrap_or((0, 0));
    r0 = r0.min(t.rows() - 1);
    c0 = c0.min(t.cols() - 1);
    ui.horizontal(|ui| {
        ui.checkbox(&mut t.title, t!("Title row (merged)"));
        ui.separator();
        ui.label(t!("Text height"));
        ui.add(DragValue::new(&mut t.text_height).speed(0.05).range(0.01..=1e6).max_decimals(3));
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(tf!("Active cell: {}{}", col_name(c0), r0 + 1)).strong());
        if ui.button(t!("Insert row below")).clicked() {
            t.insert_row(r0);
        }
        if ui.add_enabled(t.rows() > 1, egui::Button::new(t!("Delete row"))).clicked() {
            t.remove_row(r0);
        }
        if ui.button(t!("Insert column right")).clicked() {
            t.insert_col(c0);
        }
        if ui.add_enabled(t.cols() > 1, egui::Button::new(t!("Delete column"))).clicked() {
            t.remove_col(c0);
        }
    });
    ui.separator();
    r0 = r0.min(t.rows() - 1);
    c0 = c0.min(t.cols() - 1);
    egui::ScrollArea::both().show(ui, |ui| {
        egui::Grid::new("table_cells").spacing(vec2(4.0, 4.0)).show(ui, |ui| {
            // Header: column names and widths.
            ui.label("");
            for c in 0..t.cols() {
                ui.vertical(|ui| {
                    ui.label(RichText::new(col_name(c)).strong());
                    ui.add(DragValue::new(&mut t.col_widths[c]).speed(0.1).range(0.1..=1e6).max_decimals(2)).on_hover_text(t!("Column width"));
                });
            }
            ui.end_row();
            for r in 0..t.rows() {
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("{}", r + 1)).strong());
                    ui.add(DragValue::new(&mut t.row_heights[r]).speed(0.1).range(0.1..=1e6).max_decimals(2)).on_hover_text(t!("Row height"));
                });
                for c in 0..t.cols() {
                    // The title row has one merged cell.
                    if r == 0 && t.title && c > 0 {
                        ui.label("");
                        continue;
                    }
                    let cell = t.cell_mut(r, c).unwrap();
                    let resp = ui.add_sized([120.0, 22.0], egui::TextEdit::singleline(cell));
                    if resp.has_focus() || resp.gained_focus() {
                        r0 = r;
                        c0 = c;
                    }
                }
                ui.end_row();
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(cur_id, (r0, c0)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftwork_geom::Point2;

    #[test]
    fn column_names_and_row_column_editing() {
        assert_eq!((col_name(0), col_name(25), col_name(26), col_name(27)), ("A".into(), "Z".into(), "AA".into(), "AB".into()));
        let mut t = Table::new(Point2::ZERO, 2, 2, 5.0, 20.0, 2.5);
        *t.cell_mut(1, 1).unwrap() = "x".into();
        t.insert_col(0);
        assert_eq!((t.cols(), t.cell(1, 2)), (3, "x"));
        t.insert_row(0);
        assert_eq!((t.rows(), t.cell(2, 2)), (3, "x"));
        t.remove_col(1);
        t.remove_row(1);
        assert_eq!((t.rows(), t.cols(), t.cell(1, 1)), (2, 2, "x"));
    }
}
