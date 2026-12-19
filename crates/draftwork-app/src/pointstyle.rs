// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Point Style (DDPTYPE): the symbol points are drawn with (PDMODE) and their size (PDSIZE),
//! chosen among the 20 symbols as in AutoCAD.

use crate::app::DraftworkApp;
use egui::{Color32, Painter, Pos2, Rect, Sense, Stroke, pos2, vec2};
use draftwork_i18n::t;

/// The symbols, as AutoCAD lays them out: four rows of five.
const MODES: [[i32; 5]; 4] = [[0, 1, 2, 3, 4], [32, 33, 34, 35, 36], [64, 65, 66, 67, 68], [96, 97, 98, 99, 100]];

/// Draws the symbol of a point at `p`, `size` pixels wide.
pub fn paint(painter: &Painter, p: Pos2, size: f32, pdmode: i32, color: Color32) {
    let h = size / 2.0;
    let st = Stroke::new(1.0, color);
    match pdmode & 7 {
        0 => {
            painter.circle_filled(p, 1.5, color);
        }
        1 => {}
        2 => {
            painter.line_segment([pos2(p.x - h, p.y), pos2(p.x + h, p.y)], st);
            painter.line_segment([pos2(p.x, p.y - h), pos2(p.x, p.y + h)], st);
        }
        3 => {
            painter.line_segment([pos2(p.x - h, p.y - h), pos2(p.x + h, p.y + h)], st);
            painter.line_segment([pos2(p.x - h, p.y + h), pos2(p.x + h, p.y - h)], st);
        }
        _ => {
            painter.line_segment([p, pos2(p.x, p.y - h)], st);
        }
    }
    if pdmode & 32 != 0 {
        painter.circle_stroke(p, h, st);
    }
    if pdmode & 64 != 0 {
        painter.rect_stroke(Rect::from_center_size(p, vec2(size, size)), 0.0, st, egui::StrokeKind::Middle);
    }
}

/// The window, while it is open.
pub fn show(app: &mut DraftworkApp, ctx: &egui::Context) {
    if !app.show_point_style {
        return;
    }
    let mut open = true;
    let (mut mode, mut size) = (app.doc.header.pdmode, app.doc.header.pdsize);
    let mut relative = size <= 0.0;
    let mut amount = if size == 0.0 { 5.0 } else { size.abs() };
    let c = crate::theme::ui(app.settings.theme);
    crate::dialogs::centered(egui::Window::new(t!("Point Style")).open(&mut open).resizable(false), ctx, "point_style").show(ctx, |ui| {
        for row in MODES {
            ui.horizontal(|ui| {
                for m in row {
                    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                    let chosen = m == mode;
                    let fill = if chosen { c.active } else if resp.hovered() { c.hover } else { c.input_bg };
                    ui.painter().rect_filled(rect, 4.0, fill);
                    if chosen {
                        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.5, crate::theme::ACCENT), egui::StrokeKind::Inside);
                    }
                    paint(ui.painter(), rect.center(), 24.0, m, c.text);
                    if resp.on_hover_text(format!("PDMODE = {m}")).clicked() {
                        mode = m;
                    }
                }
            });
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(t!("Point Size:"));
            ui.add(egui::DragValue::new(&mut amount).range(0.0001..=1e9).speed(0.1).max_decimals(4).suffix(if relative { " %" } else { "" }));
        });
        ui.radio_value(&mut relative, true, t!("Set Size Relative to Screen"));
        ui.radio_value(&mut relative, false, t!("Set Size in Absolute Units"));
        size = if relative { -amount } else { amount };
    });
    if (mode, size) != (app.doc.header.pdmode, app.doc.header.pdsize) {
        app.doc.header.pdmode = mode;
        app.doc.header.pdsize = size;
        app.doc.modified = true;
        app.cache.invalidate();
    }
    app.show_point_style = open;
}
