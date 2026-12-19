// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Drawing Units (UNITS): how lengths and angles are shown, and the units the inserted
//! content is scaled to, as the AutoCAD window.

use crate::app::DraftworkApp;
use draftwork_core::dimension::{AngleUnit, LinearUnit};
use draftwork_core::units::{ANGLE_TYPES, INSERTION_UNITS, LENGTH_TYPES};
use draftwork_i18n::t;

fn length_name(u: LinearUnit) -> &'static str {
    match u {
        LinearUnit::Architectural => "Architectural",
        LinearUnit::Engineering => "Engineering",
        LinearUnit::Fractional => "Fractional",
        LinearUnit::Scientific => "Scientific",
        _ => "Decimal",
    }
}

fn angle_name(u: AngleUnit) -> &'static str {
    match u {
        AngleUnit::Degrees => "Decimal Degrees",
        AngleUnit::DegMinSec => "Deg/Min/Sec",
        AngleUnit::Gradians => "Grads",
        AngleUnit::Radians => "Radians",
    }
}

/// The window, while it is open. Every change applies at once (Undo does not take it back,
/// as the AutoCAD variables).
pub fn show(app: &mut DraftworkApp, ctx: &egui::Context) {
    if !app.show_units {
        return;
    }
    let mut open = true;
    let mut h = app.doc.header.clone();
    let window = egui::Window::new(t!("Drawing Units")).open(&mut open).resizable(false);
    crate::dialogs::centered(window, ctx, "units").show(ctx, |ui| {
        ui.columns(2, |cols| {
            cols[0].strong(t!("Length"));
            egui::Grid::new("units_length").num_columns(2).show(&mut cols[0], |ui| {
                ui.label(t!("Type:"));
                let now = h.length_unit();
                egui::ComboBox::from_id_salt("lunits").selected_text(t!(length_name(now))).width(150.0).show_ui(ui, |ui| {
                    for u in LENGTH_TYPES {
                        if ui.selectable_label(now == u, t!(length_name(u))).clicked() {
                            h.lunits = u.code() as i16;
                        }
                    }
                });
                ui.end_row();
                ui.label(t!("Precision:"));
                let mut sample = h.clone();
                let label = |s: &mut draftwork_core::document::Header, p: i16| {
                    s.luprec = p;
                    s.format_length(0.0)
                };
                let current = label(&mut sample, h.luprec);
                egui::ComboBox::from_id_salt("luprec").selected_text(current).width(150.0).show_ui(ui, |ui| {
                    for p in 0..=8 {
                        if ui.selectable_label(h.luprec == p, label(&mut sample, p)).clicked() {
                            h.luprec = p;
                        }
                    }
                });
                ui.end_row();
            });
            cols[1].strong(t!("Angle"));
            egui::Grid::new("units_angle").num_columns(2).show(&mut cols[1], |ui| {
                ui.label(t!("Type:"));
                let now = AngleUnit::from_code(h.aunits as i64);
                egui::ComboBox::from_id_salt("aunits").selected_text(t!(angle_name(now))).width(150.0).show_ui(ui, |ui| {
                    for u in ANGLE_TYPES {
                        if ui.selectable_label(now == u, t!(angle_name(u))).clicked() {
                            h.aunits = u.code() as i16;
                        }
                    }
                });
                ui.end_row();
                ui.label(t!("Precision:"));
                let mut sample = h.clone();
                let label = |s: &mut draftwork_core::document::Header, p: i16| {
                    s.auprec = p;
                    s.format_angle(0.0)
                };
                let current = label(&mut sample, h.auprec);
                egui::ComboBox::from_id_salt("auprec").selected_text(current).width(150.0).show_ui(ui, |ui| {
                    for p in 0..=8 {
                        if ui.selectable_label(h.auprec == p, label(&mut sample, p)).clicked() {
                            h.auprec = p;
                        }
                    }
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut h.angdir, t!("Clockwise"));
                ui.end_row();
            });
        });
        ui.separator();
        ui.strong(t!("Insertion scale"));
        ui.horizontal(|ui| {
            ui.label(t!("Units to scale inserted content:"));
            egui::ComboBox::from_id_salt("insunits").selected_text(t!(h.insertion_units_name())).width(170.0).show_ui(ui, |ui| {
                for (code, name) in INSERTION_UNITS {
                    ui.selectable_value(&mut h.insunits, code, t!(name));
                }
            });
        });
        ui.separator();
        ui.strong(t!("Sample Output"));
        ui.monospace(format!("{}\n{}<{}", h.format_point(draftwork_geom::Point2::new(1.5, 2.0039)), h.format_length(3.0), h.format_angle(45f64.to_radians())));
    });
    if h != app.doc.header {
        app.doc.header = h;
        app.doc.modified = true;
    }
    app.show_units = open;
}
