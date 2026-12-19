// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Block insertion dialog with thumbnails, and WBLOCK file writing.

use crate::app::DraftworkApp;
use crate::raster::{Raster, Style};
use crate::view::View;
use egui::{Color32, DragValue, Rect, RichText, Sense, Stroke, Ui, vec2};
use draftwork_core::entity::Insert;
use draftwork_core::{Entity, EntityId};
use draftwork_geom::{Affine2, BBox, Point2};

/// Extents of a block drawn at the origin with unit scale.
fn block_extents(app: &DraftworkApp, name: &str) -> BBox {
    let ins = Entity::new(Insert::new(name, Point2::ZERO));
    let mut bb = BBox::EMPTY;
    app.doc.visit_world_kinds(&ins, &Affine2::IDENTITY, 0, &mut |k| bb = bb.union(&app.doc.kind_bbox(k)));
    bb
}

/// Paints a block thumbnail fitted into `rect`.
fn thumbnail(app: &DraftworkApp, ui: &Ui, rect: Rect, name: &str) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, crate::theme::ui(app.settings.theme).input_bg);
    let bb = block_extents(app, name);
    if bb.is_empty() {
        return;
    }
    let mut view = View { center: bb.center(), scale: 1.0, rect: rect.shrink(6.0) };
    view.fit(&bb);
    let light = !crate::theme::ui(app.settings.theme).dark;
    let raster = Raster::new(&painter, &view, Style { lineweight: false, pdmode: 0, pdsize: 0.0, light_bg: light, mask: crate::theme::ui(app.settings.theme).input_bg });
    raster.draw_entities(&app.doc, &[Entity::new(Insert::new(name, Point2::ZERO))], None);
}

pub fn show(app: &mut DraftworkApp, ctx: &egui::Context) {
    if !app.show_insert {
        return;
    }
    let mut open = true;
    let mut insert: Option<String> = None;
    let names: Vec<String> = app.doc.blocks().filter(|b| !b.is_anonymous()).map(|b| b.name.clone()).collect();
    let sel_id = egui::Id::NULL.with("insert_sel");
    let mut sel: String = ctx.data_mut(|d| d.get_temp::<String>(sel_id)).unwrap_or_else(|| names.first().cloned().unwrap_or_default());
    crate::dialogs::centered(egui::Window::new(t!("📦 Insert Block")).open(&mut open).collapsible(false).resizable(false), ctx, "insert").show(ctx, |ui| {
        if names.is_empty() {
            ui.label(t!("The drawing contains no blocks. Use BLOCK to create one."));
            return;
        }
        ui.label(RichText::new(t!("Blocks in the drawing")).strong());
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.set_max_width(560.0);
                for n in &names {
                    let (rect, resp) = ui.allocate_exact_size(vec2(130.0, 120.0), Sense::click());
                    thumbnail(app, ui, Rect::from_min_size(rect.min, vec2(130.0, 96.0)), n);
                    if *n == sel {
                        ui.painter().rect_stroke(rect, 4.0, Stroke::new(2.0, crate::theme::ACCENT), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Inside);
                    }
                    let label: String = if n.chars().count() > 18 { format!("{}…", n.chars().take(17).collect::<String>()) } else { n.clone() };
                    ui.painter().text(rect.center_bottom() - vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.0), ui.visuals().text_color());
                    if resp.clicked() {
                        sel = n.clone();
                    }
                    if resp.double_clicked() {
                        insert = Some(n.clone());
                    }
                    resp.on_hover_text(n);
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(t!("Scale:"));
            ui.add(DragValue::new(&mut app.engine.vars.insert_scale).speed(0.05).range(0.0001..=1e6));
            ui.add_space(12.0);
            ui.label(t!("Rotation:"));
            ui.add(DragValue::new(&mut app.engine.vars.insert_rotation).speed(1.0).suffix("°"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::dialogs::dialog_button(ui, "Insert", true).clicked() {
                    insert = Some(sel.clone());
                }
            });
        });
    });
    ctx.data_mut(|d| d.insert_temp(sel_id, sel));
    if let Some(name) = insert {
        app.show_insert = false;
        app.run_macro(&["INSERTCMD", &name]);
    } else if !open {
        app.show_insert = false;
    }
}

/// WBLOCK: writes the objects to a new DXF chosen by the user.
pub fn write_block(app: &mut DraftworkApp, ids: &[EntityId], base: Point2) {
    let Some(path) = rfd::FileDialog::new().set_title(t!("Write Block to File")).set_file_name(format!("{}.dxf", t!("Block"))).add_filter("DXF", &["dxf"]).save_file() else {
        return;
    };
    let doc = draftwork_commands::blocks::extract_document(&app.doc, ids, base);
    match draftwork_dxf::write_file(&doc, &path) {
        Ok(()) => app.engine.print(tf!("{} objects written to {}", ids.len(), path.display())),
        Err(e) => app.engine.print(tf!("Error: {}", e)),
    }
}
