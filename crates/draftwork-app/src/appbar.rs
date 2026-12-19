// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Application bar: the window's title bar, after SolidCraft's (design adapted, see
//! docs/THIRD_PARTY.md). One row with the logo and name, the File menu, save / undo /
//! redo, the drawing tabs, and on the right options, help, the version and the window
//! buttons. Empty bar space moves the window; a double click maximizes it.

use crate::app::DraftworkApp;
use crate::{files, icons, theme};
use egui::{Align2, Color32, FontId, Frame, Margin, Rect, Sense, Stroke, Ui, pos2, vec2};
use draftwork_core::Document;

/// Height of the bar.
pub const HEIGHT: f32 = 34.0;
/// Size of a square bar button.
const ITEM: f32 = 28.0;

fn hover_fill(ui: &Ui, rect: Rect, resp: &egui::Response, c: &theme::Ui) {
    if resp.hovered() || resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 5.0, c.app_bar_hover);
    }
}

/// Square icon button of the bar.
fn icon_button(ui: &mut Ui, icon: &str, tip: &str, c: &theme::Ui) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ITEM, ITEM), Sense::click());
    hover_fill(ui, rect, &resp, c);
    icons::paint(ui.painter(), rect.shrink(4.0), icon, true);
    resp.on_hover_text(tip).clicked()
}

fn separator(ui: &mut Ui, c: &theme::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, ITEM), Sense::hover());
    ui.painter().line_segment([pos2(rect.center().x, rect.top() + 7.0), pos2(rect.center().x, rect.bottom() - 7.0)], Stroke::new(1.0, c.app_bar_text.gamma_multiply(0.3)));
}

pub fn show(app: &mut DraftworkApp, ui: &mut Ui) {
    let c = theme::ui(app.settings.theme);
    egui::Panel::top("appbar")
        .resizable(false)
        .exact_size(HEIGHT)
        .frame(Frame::NONE.fill(c.app_bar).inner_margin(Margin { left: 8, right: 0, top: 3, bottom: 3 }))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                left(app, ui, &c);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    right(app, ui, &c);
                    // The free space between the two sides moves the window.
                    if !app.settings_native_titlebar() {
                        let free = ui.available_rect_before_wrap();
                        let resp = ui.interact(free, ui.scope_id().with("appbar_drag"), Sense::click_and_drag());
                        if resp.double_clicked() {
                            toggle_maximize(ui.ctx());
                        } else if resp.drag_started_by(egui::PointerButton::Primary) {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                    }
                });
            });
        });
}

fn left(app: &mut DraftworkApp, ui: &mut Ui, c: &theme::Ui) {
    // Logo and name: they open the File menu.
    let font = FontId::new(13.5, theme::semibold());
    let name_w = ui.painter().layout_no_wrap("Draftwork".into(), font.clone(), c.app_bar_text).size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(8.0 + 20.0 + 6.0 + name_w + 18.0, ITEM), Sense::click());
    hover_fill(ui, rect, &resp, c);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    if open {
        ui.painter().rect_filled(rect, 5.0, c.app_bar_hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(20.0, 20.0)), "app", true);
    ui.painter().text(pos2(rect.left() + 34.0, rect.center().y), Align2::LEFT_CENTER, "Draftwork", font, c.app_bar_text);
    let ch = pos2(rect.right() - 9.0, rect.center().y);
    let s = Stroke::new(1.2, c.app_bar_text.gamma_multiply(0.7));
    ui.painter().line_segment([ch + vec2(-3.5, -1.5), ch + vec2(0.0, 2.0)], s);
    ui.painter().line_segment([ch + vec2(0.0, 2.0), ch + vec2(3.5, -1.5)], s);
    let resp = resp.on_hover_text(t!("File"));
    file_menu(app, &resp);
    separator(ui, c);
    let sc = |app: &DraftworkApp, a: &str| {
        let k = app.shortcut_label(a);
        if k.is_empty() { String::new() } else { format!(" ({k})") }
    };
    if icon_button(ui, "save", &format!("{}{}", t!("Save"), sc(app, "QSAVE")), c) {
        files::save(app, false);
    }
    if icon_button(ui, "undo", &format!("{}{}", t!("Undo"), sc(app, "U")), c) {
        app.run_command("U");
    }
    if icon_button(ui, "redo", &format!("{}{}", t!("Redo"), sc(app, "REDO")), c) {
        app.run_command("REDO");
    }
    separator(ui, c);
    doc_tabs(app, ui, c);
}

fn file_menu(app: &mut DraftworkApp, resp: &egui::Response) {
    egui::Popup::menu(resp).show(|ui| {
        ui.set_min_width(260.0);
        let sc = |app: &DraftworkApp, a: &str| app.shortcut_label(a);
        if icons::menu_item(ui, "new", "New", &sc(app, "NEW")).clicked() {
            app.run_command("NEW");
            ui.close();
        }
        if icons::menu_item(ui, "open", "Open...", &sc(app, "OPEN")).clicked() {
            app.run_command("OPEN");
            ui.close();
        }
        ui.separator();
        if icons::menu_item(ui, "save", "Save", &sc(app, "QSAVE")).clicked() {
            files::save(app, false);
            ui.close();
        }
        if icons::menu_item(ui, "saveas", "Save As...", &sc(app, "SAVEAS")).clicked() {
            files::save(app, true);
            ui.close();
        }
        if icons::menu_item(ui, "block_write", "Write Block...", "").clicked() {
            app.run_command("WBLOCK");
            ui.close();
        }
        ui.separator();
        if icons::menu_item(ui, "plot", "Plot...", &sc(app, "PLOT")).clicked() {
            app.run_command("PLOT");
            ui.close();
        }
        ui.separator();
        if icons::menu_item(ui, "gear", "Options...", &sc(app, "@options")).clicked() {
            app.show_options = true;
            ui.close();
        }
        if icons::menu_item(ui, "keyboard", "Shortcuts and aliases...", "").clicked() {
            app.show_options = true;
            app.options_tab = crate::dialogs::PAGE_SHORTCUTS;
            ui.close();
        }
        if icons::menu_item(ui, "help", "Command list", &sc(app, "@help")).clicked() {
            app.show_help = true;
            ui.close();
        }
        if icons::menu_item(ui, "app", "About Draftwork", "").clicked() {
            app.show_about = true;
            ui.close();
        }
        ui.separator();
        if icons::menu_item(ui, "exit", "Exit Draftwork", "").clicked() {
            app.run_command("QUIT");
            ui.close();
        }
    });
}

/// The open drawings as tabs in the bar, with "+" for a new one.
fn doc_tabs(app: &mut DraftworkApp, ui: &mut Ui, c: &theme::Ui) {
    let mut switch = None;
    let mut close = None;
    // Room left for the tabs: the right side keeps about 260 px.
    let room = (ui.available_width() - 300.0).max(120.0);
    let n = app.tab_count().max(1);
    let max_w = (room / n as f32 - 2.0).clamp(90.0, 220.0);
    for i in 0..app.tab_count() {
        let (title, modified) = app.tab_title(i);
        let active = i == app.active_tab;
        let font = if active { FontId::new(12.5, theme::semibold()) } else { FontId::proportional(12.5) };
        let text_w = ui.painter().layout_no_wrap(title.clone(), font.clone(), c.app_bar_text).size().x;
        let w = (text_w + 50.0).min(max_w);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, ITEM), Sense::click());
        if active {
            ui.painter().rect_filled(rect, 6.0, c.app_bar_tab);
        } else {
            hover_fill(ui, rect, &resp, c);
        }
        let col = if active { c.app_bar_text } else { c.app_bar_text.gamma_multiply(0.7) };
        let text_rect = Rect::from_min_max(rect.min + vec2(10.0, 0.0), pos2(rect.right() - 36.0, rect.bottom()));
        let mut job = egui::text::LayoutJob::simple_singleline(title, font, col);
        job.wrap = egui::text::TextWrapping::truncate_at_width(text_rect.width());
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(pos2(text_rect.left(), rect.center().y - galley.size().y / 2.0), galley, col);
        // Modified marker, then the close button.
        if modified {
            ui.painter().circle_filled(pos2(rect.right() - 30.0, rect.center().y), 3.0, col);
        }
        let xr = Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), vec2(18.0, 18.0));
        let xresp = ui.interact(xr, ui.make_persistent_id(("appbar_tab_close", i)), Sense::click());
        if xresp.hovered() {
            ui.painter().rect_filled(xr, 4.0, c.app_bar_hover);
        }
        if active || resp.hovered() || xresp.hovered() {
            let s = Stroke::new(1.2, col);
            ui.painter().line_segment([xr.center() - vec2(4.0, 4.0), xr.center() + vec2(4.0, 4.0)], s);
            ui.painter().line_segment([xr.center() + vec2(-4.0, 4.0), xr.center() + vec2(4.0, -4.0)], s);
        }
        if xresp.on_hover_text(t!("Close")).clicked() {
            close = Some(i);
        } else if resp.clicked() {
            switch = Some(i);
        }
        resp.on_hover_text(crate::tabs::tab_tooltip(app, i));
    }
    let (rect, resp) = ui.allocate_exact_size(vec2(ITEM, ITEM), Sense::click());
    hover_fill(ui, rect, &resp, c);
    let s = Stroke::new(1.4, c.app_bar_text.gamma_multiply(0.8));
    ui.painter().line_segment([rect.center() - vec2(6.0, 0.0), rect.center() + vec2(6.0, 0.0)], s);
    ui.painter().line_segment([rect.center() - vec2(0.0, 6.0), rect.center() + vec2(0.0, 6.0)], s);
    let new = resp.on_hover_text(t!("New drawing (Ctrl+N)")).clicked();
    if let Some(i) = switch {
        app.switch_tab(i);
    }
    if let Some(i) = close {
        app.switch_tab(i);
        app.request_pending(crate::app::Pending::Close);
    }
    if new {
        app.open_in_tab(Document::new());
    }
}

fn right(app: &mut DraftworkApp, ui: &mut Ui, c: &theme::Ui) {
    if !app.settings_native_titlebar() {
        window_buttons(ui, c);
        ui.add_space(6.0);
    }
    let version = egui::Label::new(egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).size(11.5).color(c.app_bar_text.gamma_multiply(0.6))).sense(egui::Sense::click());
    if ui.add(version).on_hover_text(t!("About Draftwork")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        app.show_about = true;
    }
    ui.add_space(6.0);
    crate::update::title_button(app, ui);
    if icon_button(ui, "help", &format!("{} (F1)", t!("Command list")), c) {
        app.show_help = true;
    }
    if icon_button(ui, "gear", t!("Options (OP)"), c) {
        app.show_options = true;
    }
    // Ribbon collapse / expand.
    let (rect, resp) = ui.allocate_exact_size(vec2(ITEM, ITEM), Sense::click());
    hover_fill(ui, rect, &resp, c);
    let (a, b) = if app.settings.show_ribbon { (-3.0, 3.0) } else { (3.0, -3.0) };
    let s = Stroke::new(1.4, c.app_bar_text);
    ui.painter().line_segment([rect.center() + vec2(-5.0, b), rect.center() + vec2(0.0, a)], s);
    ui.painter().line_segment([rect.center() + vec2(0.0, a), rect.center() + vec2(5.0, b)], s);
    if resp.on_hover_text(t!("Collapse/expand the ribbon")).clicked() {
        app.settings.show_ribbon = !app.settings.show_ribbon;
    }
}

pub fn toggle_maximize(ctx: &egui::Context) {
    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
}

/// Minimize / maximize / close, full bar height in the window's corner.
fn window_buttons(ui: &mut Ui, c: &theme::Ui) {
    let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    for kind in ["close", "max", "min"] {
        let (rect, resp) = ui.allocate_exact_size(vec2(46.0, HEIGHT), Sense::click());
        if resp.hovered() {
            let bg = if kind == "close" { Color32::from_rgb(232, 17, 35) } else { c.app_bar_hover };
            ui.painter().rect_filled(rect, 0.0, bg);
        }
        let ctr = rect.center();
        let st = Stroke::new(1.0, if resp.hovered() && kind == "close" { Color32::WHITE } else { c.app_bar_text });
        let p = ui.painter();
        match kind {
            "close" => {
                p.line_segment([ctr + vec2(-5.0, -5.0), ctr + vec2(5.0, 5.0)], st);
                p.line_segment([ctr + vec2(-5.0, 5.0), ctr + vec2(5.0, -5.0)], st);
            }
            "max" => {
                if max {
                    p.rect_stroke(Rect::from_center_size(ctr + vec2(-1.0, 1.0), vec2(8.0, 8.0)), 0.0, st, egui::StrokeKind::Middle);
                    p.line_segment([ctr + vec2(-2.0, -5.0), ctr + vec2(6.0, -5.0)], st);
                    p.line_segment([ctr + vec2(6.0, -5.0), ctr + vec2(6.0, 3.0)], st);
                } else {
                    p.rect_stroke(Rect::from_center_size(ctr, vec2(10.0, 10.0)), 0.0, st, egui::StrokeKind::Middle);
                }
            }
            _ => {
                p.line_segment([ctr + vec2(-5.0, 0.0), ctr + vec2(5.0, 0.0)], st);
            }
        }
        let tip = match kind {
            "close" => t!("Close"),
            "max" => {
                if max {
                    t!("Restore Down")
                } else {
                    t!("Maximize")
                }
            }
            _ => t!("Minimize"),
        };
        if resp.on_hover_text(tip).clicked() {
            let ctx = ui.ctx();
            match kind {
                "close" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                "max" => toggle_maximize(ctx),
                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            }
        }
    }
}
