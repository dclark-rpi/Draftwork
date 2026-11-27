//! Command line with history, clickable options and completion.

use crate::app::SmartCadApp;
use crate::theme;
use egui::{Frame, Key, Margin, RichText, Ui};

pub fn show(app: &mut SmartCadApp, ui: &mut Ui) {
    let c = theme::ui(app.settings.theme);
    egui::Panel::bottom("cmdline")
        .resizable(false)
        .frame(Frame::NONE.fill(c.panel).inner_margin(Margin::symmetric(8, 4)))
        .show(ui, |ui| {
            // Recent history.
            let n = app.settings.cmdline_lines;
            let hist = &app.engine.history;
            let start = hist.len().saturating_sub(n);
            for line in &hist[start..] {
                ui.label(RichText::new(line).size(12.5).color(c.text_dim).monospace());
            }
            for _ in hist.len()..n {
                ui.label(RichText::new(" ").size(12.5).monospace());
            }
            Frame::NONE.fill(c.input_bg).inner_margin(Margin::symmetric(6, 3)).corner_radius(2.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label(RichText::new(t!("▶ ")).color(theme::ACCENT));
                    prompt(app, ui);
                    ui.label(RichText::new(format!(" {}", app.input)).monospace().strong());
                    // Blinking caret.
                    let t = ui.input(|i| i.time);
                    if (t * 2.0) as i64 % 2 == 0 {
                        ui.label(RichText::new(t!("▏")).color(c.text));
                    }
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    suggestions(app, ui);
                });
            });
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

fn prompt(app: &mut SmartCadApp, ui: &mut Ui) {
    let Some(p) = app.engine.prompt().cloned() else {
        let txt = t!(if app.grip.is_some() { "** STRETCH ** Specify stretch point:" } else { "Command:" });
        ui.label(RichText::new(txt).monospace());
        return;
    };
    ui.label(RichText::new(p.message.trim_end_matches(':')).monospace());
    if !p.keywords.is_empty() {
        ui.label(RichText::new(" [").monospace());
        for (i, k) in p.keywords.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("/").monospace());
            }
            let resp = ui.link(RichText::new(k.display_label()).monospace().color(theme::ACCENT));
            if resp.on_hover_text(tf!("Type {}", k.display_key())).clicked() {
                app.input = k.key.clone();
                app.submit_input();
            }
        }
        ui.label(RichText::new("]").monospace());
    }
    if let Some(d) = &p.default {
        ui.label(RichText::new(format!(" <{d}>")).monospace());
    }
    ui.label(RichText::new(":").monospace());
}

/// Auto-completion of command names.
fn suggestions(app: &mut SmartCadApp, ui: &mut Ui) {
    if app.engine.is_active() || app.input.trim().is_empty() {
        return;
    }
    let list = app.engine.registry.complete(&app.input);
    if list.is_empty() {
        return;
    }
    ui.add_space(16.0);
    let mut run = None;
    for name in list.iter().take(8) {
        if ui.small_button(*name).clicked() {
            run = Some(name.to_string());
        }
        ui.add_space(4.0);
    }
    if !ui.ctx().egui_wants_keyboard_input() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab)) {
        run = list.first().map(|s| s.to_string());
    }
    if let Some(n) = run {
        app.input.clear();
        app.run_command(&n);
    }
}
