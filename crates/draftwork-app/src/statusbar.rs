// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Status bar: coordinates and drawing-aid toggles with icons, AutoCAD style.

use crate::app::DraftworkApp;
use crate::menus::osnap_icon;
use crate::{icons, theme};
use egui::{FontId, Frame, Id, Margin, RichText, Sense, Ui, vec2};
use draftwork_core::OsnapModes;

/// Icon toggle button; returns true when clicked.
fn icon_toggle(ui: &mut Ui, on: bool, icon: &str, tip: &str, dark: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
    let v = ui.visuals();
    if on {
        ui.painter().rect_filled(rect, 3.0, v.selection.bg_fill);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 3.0, v.widgets.hovered.weak_bg_fill);
    }
    let icon_dark = dark || on;
    icons::paint(ui.painter(), rect.shrink2(vec2(5.0, 3.0)), icon, icon_dark);
    resp.on_hover_text(tip)
}

/// Width of the right part of the status bar without the object count (annotation
/// scale, options, clean screen and separators).
const RIGHT_CORE_W: f32 = 175.0;

/// Text width in the status bar font.
fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), font, egui::Color32::WHITE).size().x
}

pub fn show(app: &mut DraftworkApp, ui: &mut Ui) {
    let c = theme::ui(app.settings.theme);
    let dark = c.dark;
    egui::Panel::bottom("statusbar")
        .resizable(false)
        .frame(Frame::NONE.fill(c.title).inner_margin(Margin::symmetric(8, 2)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let coords = app
                    .cursor
                    .or(app.raw_cursor)
                    .map(|p| format!("{}, {}", app.doc.header.format_ucs_point(p), app.doc.header.format_length(0.0)))
                    .unwrap_or_else(|| "—".into());
                let count = tf!("{} objects  |  {} selected", app.doc.entity_count(), app.selection.len()).to_string();
                // Adaptive layout: when the window is narrow the object count is hidden
                // first, then the coordinates. The layout tabs and toggles are measured
                // while drawing (previous frame).
                let key = Id::NULL.with("statusbar_widths");
                let middle_w: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(330.0);
                let coords_w = text_width(ui, "-00000.0000, -00000.0000, 0.0000", FontId::monospace(12.0)) + 22.0;
                let count_w = text_width(ui, &count, FontId::proportional(11.5)) + 12.0;
                let busy_w = if app.job.is_some() { 130.0 } else { 0.0 };
                let avail = ui.available_width();
                let base = middle_w + RIGHT_CORE_W + busy_w;
                let show_coords = base + coords_w <= avail;
                let show_count = base + coords_w + count_w <= avail;
                if show_coords {
                    ui.add_sized([coords_w - 12.0, 18.0], egui::Label::new(RichText::new(coords).monospace().size(12.0)).truncate());
                    ui.separator();
                }
                let x0 = ui.cursor().min.x;
                crate::layoutview::tabs(app, ui);
                // In a layout: PAPER / MODEL switch (PSPACE / MSPACE), as in AutoCAD.
                if app.in_layout() {
                    let ms = app.in_mspace();
                    let label = if ms { t!("MODEL") } else { t!("PAPER") };
                    let r = ui.selectable_label(ms, RichText::new(label).size(11.5).strong()).on_hover_text(t!("Edit the model through a viewport or the paper space (MSPACE / PSPACE); double click inside or outside a viewport does the same"));
                    if r.clicked() {
                        if ms {
                            app.exit_mspace();
                        } else if !app.enter_mspace(None) {
                            app.engine.print("No viewport in this layout: create one with MVIEW.");
                        }
                    }
                }
                ui.separator();
                let sc = |app: &DraftworkApp, a: &str| {
                    let s = app.shortcut_label(a);
                    if s.is_empty() { String::new() } else { format!(" ({s})") }
                };
                let items: [(&str, &str, &str, bool); 8] = [
                    ("st_grid", "Grid", "@toggle_grid", app.settings.grid),
                    ("st_snap", "Snap to grid", "@toggle_snap", app.settings.snap),
                    ("st_ortho", "Ortho mode", "@toggle_ortho", app.settings.ortho),
                    ("st_polar", "Polar tracking", "@toggle_polar", app.settings.polar),
                    ("st_osnap", "Object Snap", "@toggle_osnap", app.settings.osnap),
                    ("st_otrack", "Object snap tracking", "@toggle_otrack", app.settings.otrack),
                    ("st_lwt", "Show/hide lineweights", "@toggle_lwt", app.settings.lineweight),
                    ("st_dyn", "Dynamic input", "@toggle_dyn", app.settings.dynamic_input),
                ];
                for (icon, name, action, on) in items {
                    let tip = format!("{}{}", t!(name), sc(app, action));
                    let resp = icon_toggle(ui, on, icon, &tip, dark);
                    if resp.clicked() {
                        app.do_action(action);
                    }
                    // Dropdowns next to the polar and object snap toggles, as in AutoCAD.
                    if action == "@toggle_osnap" {
                        let r = ui.add(egui::Button::new(RichText::new(t!("▾")).size(10.0)).frame(false));
                        egui::Popup::menu(&r).show(|ui| {
                            ui.set_min_width(220.0);
                            for (flag, label) in OsnapModes::ALL {
                                ui.horizontal(|ui| {
                                    let mut on = app.settings.osnap_modes.has(flag);
                                    if ui.checkbox(&mut on, "").changed() {
                                        app.settings.osnap_modes.toggle(flag);
                                    }
                                    let (rr, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                    icons::paint(ui.painter(), rr, osnap_icon(flag), dark);
                                    ui.label(t!(label));
                                });
                            }
                            ui.separator();
                            if icons::menu_item(ui, "st_osnap", "Object Snap Settings...", "").clicked() {
                                app.show_osnap = true;
                                ui.close();
                            }
                        });
                    }
                    if action == "@toggle_polar" {
                        let r = ui.add(egui::Button::new(RichText::new(t!("▾")).size(10.0)).frame(false));
                        egui::Popup::menu(&r).show(|ui| {
                            for a in [90.0, 45.0, 30.0, 22.5, 18.0, 15.0, 10.0, 5.0] {
                                if ui.radio(app.settings.polar_angle == a, format!("{a}°, {}°, {}°...", a * 2.0, a * 3.0)).clicked() {
                                    app.settings.polar_angle = a;
                                    app.settings.polar = true;
                                    app.settings.ortho = false;
                                }
                            }
                        });
                    }
                }
                ui.separator();
                let middle = ui.cursor().min.x - x0;
                if (middle - middle_w).abs() > 0.5 {
                    ui.data_mut(|d| d.insert_temp(key, middle));
                    ui.ctx().request_repaint();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = icon_toggle(ui, false, "st_clean", &format!("{}{}", t!("Clean screen"), sc(app, "@cleanscreen")), dark);
                    if r.clicked() {
                        app.do_action("@cleanscreen");
                    }
                    let r = icon_toggle(ui, false, "gear", t!("Options"), dark);
                    if r.clicked() {
                        app.show_options = true;
                    }
                    ui.separator();
                    annotation_scale(app, ui, if show_count { None } else { Some(&count) });
                    ui.separator();
                    if app.job.is_some() {
                        ui.spinner();
                        ui.label(t!("Processing..."));
                    }
                    if show_count {
                        ui.label(RichText::new(&count).size(11.5).color(c.text_dim));
                    }
                });
            });
        });
}

/// Annotation scale list of the status bar (annotative dimensions follow it).
/// `extra`: text added to the tooltip (the object count when it is hidden).
fn annotation_scale(app: &mut DraftworkApp, ui: &mut Ui, extra: Option<&str>) {
    use draftwork_commands::utility::annotation_scale_label;
    let current = app.doc.header.annotation_scale;
    let mut chosen = None;
    let resp = egui::ComboBox::from_id_salt("annotation_scale")
        .selected_text(RichText::new(format!("▲ {}", annotation_scale_label(current))).size(11.5))
        .width(78.0)
        .height(360.0)
        .show_ui(ui, |ui| {
            for s in [1.0, 2.0, 4.0, 5.0, 8.0, 10.0, 16.0, 20.0, 25.0, 30.0, 40.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 0.5, 0.25, 0.125, 0.1] {
                if ui.selectable_label((s - current).abs() < 1e-9, annotation_scale_label(s)).clicked() {
                    chosen = Some(s);
                }
            }
        });
    let tip = t!("Annotation scale: sets the size of annotative dimensions (CANNOSCALE)");
    resp.response.on_hover_text(match extra {
        Some(e) => format!("{tip}\n{e}"),
        None => tip.to_string(),
    });
    if let Some(s) = chosen {
        app.doc.begin("CANNOSCALE");
        let n = app.doc.set_annotation_scale(s);
        app.doc.commit();
        app.engine.print(tf!("Annotation scale {}: {} annotative dimensions updated.", annotation_scale_label(s), n));
    }
}
