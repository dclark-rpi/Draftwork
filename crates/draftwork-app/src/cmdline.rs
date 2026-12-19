// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Command line with history, clickable options and completion.

use crate::app::DraftworkApp;
use crate::theme;
use egui::{Color32, FontId, Frame, Key, Margin, Rect, Response, RichText, Sense, Stroke, Ui, pos2, vec2};

/// Height of the input row.
const INPUT_H: f32 = 30.0;
/// Size of the text of the console.
const FONT: f32 = 13.0;

pub fn show(app: &mut DraftworkApp, ui: &mut Ui) {
    let c = theme::ui(app.settings.theme);
    egui::Panel::bottom("cmdline")
        .resizable(false)
        .frame(Frame::NONE.fill(c.panel).inner_margin(Margin { left: 8, right: 8, top: 5, bottom: 6 }))
        .show(ui, |ui| {
            // A thin line between the drawing and the console.
            let top = ui.max_rect().top() - 5.0;
            let (l, r) = (ui.max_rect().left() - 8.0, ui.max_rect().right() + 8.0);
            ui.painter().line_segment([pos2(l, top), pos2(r, top)], Stroke::new(1.0, c.border));
            ui.spacing_mut().item_spacing.y = 1.0;
            history(app, ui, &c);
            ui.add_space(3.0);
            input_row(app, ui, &c);
        });
    if app.show_text_window {
        let mut open = true;
        crate::dialogs::centered(egui::Window::new(t!("📜 Text Window (F2)")).open(&mut open).default_size([640.0, 400.0]), &ui.ctx().clone(), "textwindow").show(ui.ctx(), |ui| {
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                for l in &app.engine.history {
                    ui.label(RichText::new(l).monospace());
                }
            });
        });
        app.show_text_window = open;
    }
}

/// Recent history: only the lines there are (no empty space when there are none), up
/// to the lines set in the options; older lines are fainter.
fn history(app: &DraftworkApp, ui: &mut Ui, c: &theme::Ui) {
    let n = app.settings.cmdline_lines;
    let hist = &app.engine.history;
    let start = hist.len().saturating_sub(n);
    let shown = hist.len() - start;
    for (i, line) in hist[start..].iter().enumerate() {
        let age = (shown - 1 - i) as f32;
        let col = c.text_dim.gamma_multiply((1.0 - age * 0.15).max(0.45));
        ui.horizontal(|ui| {
            ui.add_space(30.0);
            ui.label(RichText::new(line).size(FONT - 0.5).color(col).monospace());
        });
    }
}

/// The input box: prompt with its options, typed text, caret and completions.
fn input_row(app: &mut DraftworkApp, ui: &mut Ui, c: &theme::Ui) {
    let active = app.engine.is_active() || !app.input.is_empty();
    let border = if active { theme::ACCENT.gamma_multiply(0.8) } else { c.border };
    Frame::NONE
        .fill(c.input_bg)
        .stroke(Stroke::new(1.0, border))
        .inner_margin(Margin { left: 4, right: 4, top: 0, bottom: 0 })
        .corner_radius(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(INPUT_H);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                prompt_mark(ui);
                ui.add_space(4.0);
                prompt(app, ui, c);
                ui.add_space(6.0);
                ui.label(RichText::new(&app.input).size(FONT).monospace().strong().color(c.text));
                caret(ui, c);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if text_window_button(ui, c) {
                        app.show_text_window = !app.show_text_window;
                    }
                    suggestions(app, ui, c);
                });
            });
        });
}

/// The ">_" mark at the start of the input box.
fn prompt_mark(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(24.0, INPUT_H), Sense::hover());
    let p = ui.painter();
    let ctr = rect.center() + vec2(-2.0, 0.0);
    let s = Stroke::new(1.8, theme::ACCENT);
    p.line_segment([ctr + vec2(-4.0, -4.5), ctr + vec2(0.5, 0.0)], s);
    p.line_segment([ctr + vec2(0.5, 0.0), ctr + vec2(-4.0, 4.5)], s);
    p.line_segment([ctr + vec2(3.0, 5.0), ctr + vec2(8.0, 5.0)], s);
}

/// Blinking caret.
fn caret(ui: &mut Ui, c: &theme::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(4.0, INPUT_H), Sense::hover());
    let t = ui.input(|i| i.time);
    if (t * 2.0) as i64 % 2 == 0 {
        let r = Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(1.5, FONT + 2.0));
        ui.painter().rect_filled(r, 0.0, c.text);
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
}

/// A rounded, clickable label (command options and completions).
fn chip(ui: &mut Ui, text: &str, fill: Color32, ink: Color32, hover: Color32) -> Response {
    let font = FontId::monospace(FONT - 1.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, ink);
    let size = vec2(galley.size().x + 12.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if resp.hovered() { hover } else { fill };
    ui.painter().rect_filled(rect, 4.0, bg);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn prompt(app: &mut DraftworkApp, ui: &mut Ui, c: &theme::Ui) {
    let text = |s: &str| RichText::new(s).size(FONT).monospace().color(c.text);
    let Some(p) = app.engine.prompt().cloned() else {
        let txt = t!(if app.grip.is_some() { "** STRETCH ** Specify stretch point:" } else { "Command:" });
        ui.label(text(txt).color(c.text_dim));
        return;
    };
    ui.label(text(p.message.trim_end_matches(':')));
    if !p.keywords.is_empty() {
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.x = 4.0;
        let fill = theme::ACCENT.gamma_multiply(if c.dark { 0.22 } else { 0.12 });
        let hover = theme::ACCENT.gamma_multiply(if c.dark { 0.4 } else { 0.25 });
        let ink = if c.dark { c.selected_ink } else { theme::ACCENT };
        for k in &p.keywords {
            let resp = chip(ui, &k.display_label(), fill, ink, hover);
            if resp.on_hover_text(tf!("Type {}", k.display_key())).clicked() {
                app.input = k.key.clone();
                app.submit_input();
            }
        }
        ui.spacing_mut().item_spacing.x = 0.0;
    }
    if let Some(d) = &p.default {
        ui.add_space(6.0);
        ui.label(RichText::new(format!("<{d}>")).size(FONT).monospace().color(c.text_dim));
    }
    ui.label(text(":"));
}

/// The button that opens the full history (F2).
fn text_window_button(ui: &mut Ui, c: &theme::Ui) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, c.hover);
    }
    let s = Stroke::new(1.3, if resp.hovered() { c.text } else { c.text_dim });
    let ctr = rect.center();
    for (i, w) in [10.0, 10.0, 6.0].iter().enumerate() {
        let y = ctr.y - 4.0 + i as f32 * 4.0;
        ui.painter().line_segment([pos2(ctr.x - 5.0, y), pos2(ctr.x - 5.0 + w, y)], s);
    }
    resp.on_hover_text(t!("Text Window (F2)")).clicked()
}

/// Auto-completion of command names, right-aligned in the input box.
fn suggestions(app: &mut DraftworkApp, ui: &mut Ui, c: &theme::Ui) {
    if app.engine.is_active() || app.input.trim().is_empty() {
        return;
    }
    let list = app.engine.registry.complete(&app.input);
    if list.is_empty() {
        return;
    }
    let mut run = None;
    // Right to left: the best match (Tab) ends up leftmost.
    for (i, name) in list.iter().take(8).enumerate().rev() {
        let (fill, ink) = if i == 0 { (theme::ACCENT, Color32::WHITE) } else { (c.panel_header, c.text) };
        let resp = chip(ui, name, fill, ink, if i == 0 { theme::ACCENT.gamma_multiply(0.85) } else { c.hover });
        let resp = if i == 0 { resp.on_hover_text(t!("Tab runs it")) } else { resp };
        if resp.clicked() {
            run = Some(name.to_string());
        }
    }
    if !ui.ctx().egui_wants_keyboard_input() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab)) {
        run = list.first().map(|s| s.to_string());
    }
    if let Some(n) = run {
        app.input.clear();
        app.run_command(&n);
    }
}
