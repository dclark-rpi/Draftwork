//! Title bar, quick access toolbar and ribbon with tabs and panels.

use crate::app::SmartCadApp;
use crate::{dialogs, files, icons, theme};
use egui::{Align2, FontId, Frame, Id, Margin, Rect, Sense, Ui, pos2, vec2};

const TABS: [&str; 6] = ["Home", "Insert", "Annotate", "View", "Manage", "Output"];

pub fn show(app: &mut SmartCadApp, ui: &mut Ui) {
    let c = theme::ui(app.settings.theme);
    egui::Panel::top("titlebar")
        .resizable(false)
        .frame(Frame::NONE.fill(c.title).inner_margin(Margin::symmetric(6, 3)))
        .show(ui, |ui| title_bar(app, ui));
    if !app.settings.show_ribbon {
        return;
    }
    egui::Panel::top("ribbon_tabs")
        .resizable(false)
        .frame(Frame::NONE.fill(c.title).inner_margin(Margin { left: 10, right: 10, top: 2, bottom: 0 }))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, t) in TABS.iter().enumerate() {
                    if ribbon_tab(ui, app.ribbon_tab == i, t, &c) {
                        app.ribbon_tab = i;
                    }
                }
            });
        });
    egui::Panel::top("ribbon")
        .resizable(false)
        .frame(Frame::NONE.fill(c.ribbon).inner_margin(Margin::symmetric(6, 4)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut rb = Rb::new(ui, app.ribbon_tab, app.settings.theme);
                match app.ribbon_tab {
                    0 => home_tab(app, ui, &mut rb),
                    1 => insert_tab(app, ui, &mut rb),
                    2 => annotate_tab(app, ui, &mut rb),
                    3 => view_tab(app, ui, &mut rb),
                    4 => manage_tab(app, ui, &mut rb),
                    _ => output_tab(app, ui, &mut rb),
                }
                rb.finish(ui);
            });
        });
}

fn title_bar(app: &mut SmartCadApp, ui: &mut Ui) {
    let dark = app.settings.theme == crate::settings::UiTheme::Dark;
    ui.horizontal(|ui| {
        // Application button (program icon) opening the application menu, as in AutoCAD.
        let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        icons::paint(ui.painter(), rect.shrink(2.0), "app", dark);
        let resp = resp.on_hover_text(t!("Application menu"));
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(260.0);
            ui.label(egui::RichText::new(t!("SmartCAD")).strong().size(15.0));
            ui.separator();
            let sc = |app: &SmartCadApp, a: &str| app.shortcut_label(a);
            if icons::menu_item(ui, "new", "New", &sc(app, "NEW")).clicked() {
                app.run_command("NEW");
                ui.close();
            }
            if icons::menu_item(ui, "open", "Open...", &sc(app, "OPEN")).clicked() {
                app.run_command("OPEN");
                ui.close();
            }
            if icons::menu_item(ui, "save", "Save", &sc(app, "QSAVE")).clicked() {
                files::save(app, false);
                ui.close();
            }
            if icons::menu_item(ui, "saveas", "Save As...", &sc(app, "SAVEAS")).clicked() {
                files::save(app, true);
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
                app.options_tab = 4;
                ui.close();
            }
            if icons::menu_item(ui, "help", "Command list", &sc(app, "@help")).clicked() {
                app.show_help = true;
                ui.close();
            }
            ui.separator();
            if icons::menu_item(ui, "exit", "Exit SmartCAD", "").clicked() {
                app.run_command("QUIT");
                ui.close();
            }
        });
        for (icon, cmd, tip) in [
            ("new", "NEW", "New (Ctrl+N)"),
            ("open", "OPEN", "Open (Ctrl+O)"),
            ("save", "QSAVE", "Save (Ctrl+S)"),
            ("saveas", "SAVEAS", "Save As (Ctrl+Shift+S)"),
            ("undo", "U", "Undo (Ctrl+Z)"),
            ("redo", "REDO", "Redo (Ctrl+Y)"),
        ] {
            if tool_icon(ui, icon, 22.0, dark).on_hover_text(t!(tip)).clicked() {
                match cmd {
                    "QSAVE" => files::save(app, false),
                    "SAVEAS" => files::save(app, true),
                    c => app.run_command(c),
                }
            }
        }
        let title = format!("SmartCAD   {}{}", app.doc.title(), if app.doc.modified { " *" } else { "" });
        let rect = ui.max_rect();
        ui.painter().text(
            pos2(rect.center().x, rect.center().y),
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(13.0),
            theme::ui(app.settings.theme).text,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !app.settings_native_titlebar() {
                window_buttons(ui, dark);
                ui.add_space(8.0);
            }
            if tool_icon(ui, "gear", 22.0, dark).on_hover_text(t!("Options (OP)")).clicked() {
                app.show_options = true;
            }
            let label = if app.settings.show_ribbon { "▲" } else { "▼" };
            if ui.small_button(label).on_hover_text(t!("Collapse/expand the ribbon")).clicked() {
                app.settings.show_ribbon = !app.settings.show_ribbon;
            }
            // The free central space acts as title bar: drag and double click.
            if !app.settings_native_titlebar() {
                let free = ui.available_rect_before_wrap();
                let resp = ui.interact(free, ui.scope_id().with("title_drag"), Sense::click_and_drag());
                if resp.double_clicked() {
                    toggle_maximize(ui.ctx());
                } else if resp.drag_started_by(egui::PointerButton::Primary) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
            }
        });
    });
}

fn toggle_maximize(ctx: &egui::Context) {
    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
}

/// Minimize / maximize / close buttons (integrated title bar).
fn window_buttons(ui: &mut Ui, dark: bool) {
    let fg = if dark { egui::Color32::from_rgb(225, 230, 238) } else { egui::Color32::from_rgb(40, 44, 52) };
    let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    for kind in ["close", "max", "min"] {
        let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 26.0), Sense::click());
        if resp.hovered() {
            let bg = if kind == "close" { egui::Color32::from_rgb(232, 17, 35) } else { ui.visuals().widgets.hovered.weak_bg_fill };
            ui.painter().rect_filled(rect, 0.0, bg);
        }
        let c = rect.center();
        let st = egui::Stroke::new(1.0, if resp.hovered() && kind == "close" { egui::Color32::WHITE } else { fg });
        let p = ui.painter();
        match kind {
            "close" => {
                p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
                p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], st);
            }
            "max" => {
                if max {
                    p.rect_stroke(Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(8.0, 8.0)), 0.0, st, egui::StrokeKind::Middle);
                    p.line_segment([c + vec2(-2.0, -5.0), c + vec2(6.0, -5.0)], st);
                    p.line_segment([c + vec2(6.0, -5.0), c + vec2(6.0, 3.0)], st);
                } else {
                    p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 0.0, st, egui::StrokeKind::Middle);
                }
            }
            _ => {
                p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], st);
            }
        }
        let tip = match kind {
            "close" => t!("Close"),
            "max" => if max { t!("Restore Down") } else { t!("Maximize") },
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

/// Resizing from the edges when the window has no system decorations.
pub fn resize_borders(ctx: &egui::Context) {
    use egui::{CursorIcon, ResizeDirection as D};
    let (max, rect, pos, pressed) = ctx.input(|i| {
        (i.viewport().maximized.unwrap_or(false), i.viewport_rect(), i.pointer.hover_pos(), i.pointer.primary_pressed())
    });
    if max {
        return;
    }
    let Some(p) = pos else { return };
    let m = 5.0;
    let (l, r, t, b) = (p.x - rect.left() < m, rect.right() - p.x < m, p.y - rect.top() < m, rect.bottom() - p.y < m);
    let dir = match (l, r, t, b) {
        (true, _, true, _) => Some((D::NorthWest, CursorIcon::ResizeNorthWest)),
        (_, true, true, _) => Some((D::NorthEast, CursorIcon::ResizeNorthEast)),
        (true, _, _, true) => Some((D::SouthWest, CursorIcon::ResizeSouthWest)),
        (_, true, _, true) => Some((D::SouthEast, CursorIcon::ResizeSouthEast)),
        (true, ..) => Some((D::West, CursorIcon::ResizeWest)),
        (_, true, ..) => Some((D::East, CursorIcon::ResizeEast)),
        (_, _, true, _) => Some((D::North, CursorIcon::ResizeNorth)),
        (_, _, _, true) => Some((D::South, CursorIcon::ResizeSouth)),
        _ => None,
    };
    if let Some((d, icon)) = dir {
        ctx.set_cursor_icon(icon);
        if pressed {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
        }
    }
}

/// Icon-only button.
pub fn tool_icon(ui: &mut Ui, icon: &str, size: f32, dark: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    icons::paint(ui.painter(), rect.shrink(2.0), icon, dark);
    resp
}

/// Text truncated with "…" to `max_width`.
fn paint_label(ui: &Ui, pos: egui::Pos2, align: Align2, text: &str, size: f32, max_width: f32, color: egui::Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(1.0));
    let galley = ui.painter().layout_job(job);
    let rect = align.anchor_size(pos, galley.size());
    ui.painter().galley(rect.min, galley, color);
}

/// Marks that a ribbon button was used (closes the popup of a collapsed panel).
fn fired(ui: &Ui) {
    ui.data_mut(|d| d.insert_temp(Id::NULL.with("ribbon_fired"), true));
}

/// Display level of the panel being drawn: 0 full, 1 compact (small buttons
/// without labels).
fn level(ui: &Ui) -> u8 {
    ui.data(|d| d.get_temp(Id::NULL.with("ribbon_level"))).unwrap_or(0)
}

fn set_level(ui: &Ui, l: u8) {
    ui.data_mut(|d| d.insert_temp(Id::NULL.with("ribbon_level"), l));
}

fn big(app: &SmartCadApp, ui: &mut Ui, icon: &str, label: &str, tip: &str) -> bool {
    let (label, tip) = (t!(label), t!(tip));
    let dark = app.settings.theme == crate::settings::UiTheme::Dark;
    let (rect, resp) = ui.allocate_exact_size(vec2(58.0, 72.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let icon_rect = Rect::from_center_size(pos2(rect.center().x, rect.top() + 21.0), vec2(34.0, 34.0));
    icons::paint(ui.painter(), icon_rect, icon, dark);
    let text_col = theme::ui(app.settings.theme).text;
    for (i, line) in label.split('\n').enumerate() {
        let pos = pos2(rect.center().x, rect.top() + 46.0 + i as f32 * 13.0);
        paint_label(ui, pos, Align2::CENTER_TOP, line, 11.5, rect.width() - 2.0, text_col);
    }
    let clicked = rich_tip(resp, icon, label, tip, dark).clicked();
    if clicked {
        fired(ui);
    }
    clicked
}

fn small(app: &SmartCadApp, ui: &mut Ui, icon: &str, label: &str, tip: &str) -> bool {
    let (label, tip) = (t!(label), t!(tip));
    let dark = app.settings.theme == crate::settings::UiTheme::Dark;
    let compact = level(ui) >= 1;
    let (rect, resp) = ui.allocate_exact_size(vec2(if compact { 24.0 } else { 92.0 }, 22.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    icons::paint(ui.painter(), Rect::from_min_size(rect.min + vec2(2.0, 2.0), vec2(18.0, 18.0)), icon, dark);
    if !compact {
        let col = theme::ui(app.settings.theme).text;
        paint_label(ui, pos2(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER, label, 12.0, rect.width() - 26.0, col);
    }
    let clicked = rich_tip(resp, icon, label, tip, dark).clicked();
    if clicked {
        fired(ui);
    }
    clicked
}

/// Height of every ribbon panel (title included): the ribbon keeps the same height
/// on every tab.
const PANEL_H: f32 = 92.0;

/// Width of a collapsed panel button.
const COLLAPSED_W: f32 = 64.0;

/// Widths of a panel measured at each display level (full, compact, collapsed).
#[derive(Clone, Debug)]
struct PanelInfo {
    title: String,
    widths: [Option<f32>; 3],
}

/// Adaptive layout of the panels of a ribbon tab: when the window is too narrow the
/// panels are reduced from right to left, first to compact (small buttons without
/// labels), then collapsed into a single button that opens the panel in a popup.
/// Widths are measured while drawing and kept between frames.
struct Rb {
    th: crate::settings::UiTheme,
    key: Id,
    stored: Vec<PanelInfo>,
    levels: Vec<u8>,
    seen: Vec<PanelInfo>,
}

impl Rb {
    fn new(ui: &Ui, tab: usize, th: crate::settings::UiTheme) -> Self {
        let key = Id::NULL.with(("ribbon_layout", tab));
        let stored: Vec<PanelInfo> = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        let levels = plan(&stored, ui.available_width());
        Rb { th, key, stored, levels, seen: vec![] }
    }

    fn finish(self, ui: &Ui) {
        let same = |a: &Option<f32>, b: &Option<f32>| match (a, b) {
            (Some(x), Some(y)) => (x - y).abs() <= 0.5,
            (x, y) => x.is_some() == y.is_some(),
        };
        let changed = self.seen.len() != self.stored.len()
            || self.seen.iter().zip(&self.stored).any(|(a, b)| a.title != b.title || !a.widths.iter().zip(&b.widths).all(|(x, y)| same(x, y)));
        if changed {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(self.key, self.seen));
        set_level(ui, 0);
    }
}

/// Display level of every panel so that the tab fits in `avail` pixels.
fn plan(panels: &[PanelInfo], avail: f32) -> Vec<u8> {
    let width = |p: &PanelInfo, l: u8| match l {
        0 => p.widths[0].unwrap_or(250.0),
        1 => p.widths[1].or(p.widths[0].map(|w| w * 0.7)).unwrap_or(180.0),
        _ => p.widths[2].unwrap_or(COLLAPSED_W + 10.0),
    };
    let mut lv = vec![0u8; panels.len()];
    let total = |lv: &[u8]| panels.iter().zip(lv).map(|(p, &l)| width(p, l)).sum::<f32>();
    for step in 1..=2 {
        for i in (0..panels.len()).rev() {
            if total(&lv) <= avail {
                return lv;
            }
            // Skip the compact step when it would not gain space.
            if step == 1 && width(&panels[i], 1) >= width(&panels[i], 0) - 1.0 {
                continue;
            }
            lv[i] = step;
        }
    }
    lv
}

/// Ribbon panel with the title at the bottom (or collapsed into a single button).
fn panel(rb: &mut Rb, ui: &mut Ui, icon: &str, title: &str, content: impl FnOnce(&mut Ui)) {
    let lvl = rb.levels.get(rb.seen.len()).copied().unwrap_or(0).min(2);
    let mut info = rb.stored.iter().find(|p| p.title == title).cloned().unwrap_or(PanelInfo { title: title.to_string(), widths: [None; 3] });
    let x0 = ui.cursor().min.x;
    if lvl == 2 {
        collapsed_panel(rb.th, ui, icon, title, content);
    } else {
        set_level(ui, lvl);
        panel_body(rb.th, ui, title, content);
        set_level(ui, 0);
    }
    ui.separator();
    info.widths[lvl as usize] = Some(ui.cursor().min.x - x0);
    rb.seen.push(info);
}

fn panel_body(th: crate::settings::UiTheme, ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    let title = t!(title);
    let c = theme::ui(th);
    ui.vertical(|ui| {
        ui.set_height(PANEL_H);
        ui.horizontal(|ui| {
            ui.set_height(PANEL_H - 16.0);
            content(ui);
        });
        ui.add_space(2.0);
        ui.label(egui::RichText::new(title).size(11.0).color(c.text_dim));
    });
}

/// Collapsed panel: a button with the panel icon and name that opens the full panel.
fn collapsed_panel(th: crate::settings::UiTheme, ui: &mut Ui, icon: &str, title: &str, content: impl FnOnce(&mut Ui)) {
    let c = theme::ui(th);
    let dark = th == crate::settings::UiTheme::Dark;
    let (rect, resp) = ui.allocate_exact_size(vec2(COLLAPSED_W, PANEL_H), Sense::click());
    let name = t!(title);
    let resp = resp.on_hover_text(name);
    let popup = egui::Popup::menu(&resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(Frame::popup(ui.style()).fill(c.ribbon));
    if popup.is_open() || resp.hovered() {
        ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let icon_rect = Rect::from_center_size(pos2(rect.center().x, rect.top() + 24.0), vec2(32.0, 32.0));
    icons::paint(ui.painter(), icon_rect, icon, dark);
    paint_label(ui, pos2(rect.center().x, rect.top() + 50.0), Align2::CENTER_TOP, name, 11.5, rect.width() - 4.0, c.text);
    ui.painter().text(pos2(rect.center().x, rect.top() + 66.0), Align2::CENTER_TOP, "▾", FontId::proportional(11.0), c.text);
    popup.show(|ui| {
        ui.data_mut(|d| d.remove_temp::<bool>(Id::NULL.with("ribbon_fired")));
        set_level(ui, 0);
        ui.horizontal(|ui| panel_body(th, ui, title, content));
        if ui.data_mut(|d| d.remove_temp::<bool>(Id::NULL.with("ribbon_fired"))).unwrap_or(false) {
            ui.close();
        }
    });
}

/// Runs a command from the ribbon.
macro_rules! cmd_btn {
    ($app:ident, $ui:ident, $kind:ident, $icon:expr, $label:expr, $cmd:expr, $tip:expr) => {
        if $kind($app, $ui, $icon, $label, $tip) {
            $app.run_command($cmd);
        }
    };
}

/// A ribbon variant: icon, label, macro tokens (`\` waits for one user input).
type Variant<'a> = (&'a str, &'a str, &'a [&'a str]);

fn variants_popup(app: &mut SmartCadApp, resp: &egui::Response, variants: &[Variant]) {
    egui::Popup::menu(resp).show(|ui| {
        ui.set_min_width(200.0);
        for (icon, label, tokens) in variants {
            if icons::menu_item(ui, icon, label, "").clicked() {
                fired(ui);
                app.run_macro(tokens);
                ui.close();
            }
        }
    });
}

/// Large split button: the icon runs the first variant, the lower part opens the list.
fn split_big(app: &mut SmartCadApp, ui: &mut Ui, label: &str, tip: &str, variants: &[Variant]) {
    let (label, tip) = (t!(label), t!(tip));
    let dark = app.settings.theme == crate::settings::UiTheme::Dark;
    let (rect, _) = ui.allocate_exact_size(vec2(58.0, 72.0), Sense::hover());
    let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 42.0));
    let bottom = Rect::from_min_max(pos2(rect.left(), rect.top() + 42.0), rect.max);
    let id = ui.make_persistent_id(("split_big", label));
    let main = ui.interact(top, id.with(1), Sense::click());
    let more = ui.interact(bottom, id.with(2), Sense::click());
    let hover_bg = ui.visuals().widgets.hovered.weak_bg_fill;
    if main.hovered() || more.hovered() {
        ui.painter().rect_filled(rect, 3.0, hover_bg.gamma_multiply(0.6));
        ui.painter().rect_filled(if main.hovered() { top } else { bottom }, 3.0, hover_bg);
    }
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.center().x, rect.top() + 21.0), vec2(34.0, 34.0)), variants[0].0, dark);
    let text_col = theme::ui(app.settings.theme).text;
    paint_label(ui, pos2(rect.center().x, rect.top() + 46.0), Align2::CENTER_TOP, label, 11.5, rect.width() - 2.0, text_col);
    ui.painter().text(pos2(rect.center().x, rect.top() + 60.0), Align2::CENTER_TOP, "▾", FontId::proportional(11.0), text_col);
    if rich_tip(main, variants[0].0, label, tip, dark).clicked() {
        fired(ui);
        app.run_macro(variants[0].2);
    }
    variants_popup(app, &more, variants);
}

/// Small split button with a dropdown arrow on the right.
fn split_small(app: &mut SmartCadApp, ui: &mut Ui, label: &str, tip: &str, variants: &[Variant]) {
    let (label, tip) = (t!(label), t!(tip));
    let dark = app.settings.theme == crate::settings::UiTheme::Dark;
    let compact = level(ui) >= 1;
    let (rect, _) = ui.allocate_exact_size(vec2(if compact { 38.0 } else { 104.0 }, 22.0), Sense::hover());
    let left = Rect::from_min_max(rect.min, pos2(rect.right() - 16.0, rect.bottom()));
    let right = Rect::from_min_max(pos2(rect.right() - 16.0, rect.top()), rect.max);
    let id = ui.make_persistent_id(("split_small", label));
    let main = ui.interact(left, id.with(1), Sense::click());
    let more = ui.interact(right, id.with(2), Sense::click());
    let hover_bg = ui.visuals().widgets.hovered.weak_bg_fill;
    if main.hovered() || more.hovered() {
        ui.painter().rect_filled(rect, 3.0, hover_bg.gamma_multiply(0.6));
        ui.painter().rect_filled(if main.hovered() { left } else { right }, 3.0, hover_bg);
    }
    icons::paint(ui.painter(), Rect::from_min_size(rect.min + vec2(2.0, 2.0), vec2(18.0, 18.0)), variants[0].0, dark);
    let text_col = theme::ui(app.settings.theme).text;
    if !compact {
        paint_label(ui, pos2(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER, label, 12.0, rect.width() - 42.0, text_col);
    }
    ui.painter().text(right.center(), Align2::CENTER_CENTER, "▾", FontId::proportional(11.0), text_col);
    if rich_tip(main, variants[0].0, label, tip, dark).clicked() {
        fired(ui);
        app.run_macro(variants[0].2);
    }
    variants_popup(app, &more, variants);
}

const CIRCLE_V: &[Variant] = &[
    ("circle", "Center, Radius", &["CIRCLE"]),
    ("circle_cd", "Center, Diameter", &["CIRCLE", "\\", "D"]),
    ("circle_2p", "2-Point", &["CIRCLE", "2P"]),
    ("circle_3p", "3-Point", &["CIRCLE", "3P"]),
];
const ARC_V: &[Variant] = &[
    ("arc", "3-Point", &["ARC"]),
    ("arc_cse", "Center, Start, End", &["ARC", "C"]),
    ("arc_cse", "Start, Center, End", &["ARC", "\\", "C"]),
];
const RECT_V: &[Variant] = &[
    ("rect", "Rectangle (two corners)", &["RECTANG"]),
    ("rect_center", "Rectangle from center", &["RECTANG", "C"]),
    ("rect_dims", "Rectangle with dimensions", &["RECTANG", "\\", "D"]),
    ("polygon", "Polygon", &["POLYGON"]),
];
const ELLIPSE_V: &[Variant] = &[("ellipse", "Axis, End", &["ELLIPSE"]), ("ellipse_c", "Center", &["ELLIPSE", "C"])];
const TRIM_V: &[Variant] = &[("trim", "Trim", &["TRIM"]), ("extend", "Extend", &["EXTEND"])];
const FILLET_V: &[Variant] = &[("fillet", "Fillet", &["FILLET"]), ("chamfer", "Chamfer", &["CHAMFER"])];
const ARRAY_V: &[Variant] = &[("array", "Rectangular Array", &["ARRAYRECT"]), ("arraypolar", "Polar Array", &["ARRAYPOLAR"]), ("arraypath", "Path Array", &["ARRAYPATH"])];
const BREAK_V: &[Variant] = &[("break", "Break", &["BREAK"]), ("break", "Break at Point", &["BREAKATPOINT"])];
const TEXT_V: &[Variant] = &[("mtext", "Multiline Text", &["MTEXT"]), ("text", "Single Line Text", &["TEXT"])];
const DIM_V: &[Variant] = &[
    ("dim_lin", "Linear", &["DIMLINEAR"]),
    ("dim_ali", "Aligned", &["DIMALIGNED"]),
    ("dim_ang", "Angular", &["DIMANGULAR"]),
    ("dim_rad", "Radius", &["DIMRADIUS"]),
    ("dim_dia", "Diameter", &["DIMDIAMETER"]),
    ("dim_cont", "Continue", &["DIMCONTINUE"]),
    ("dim_base", "Baseline", &["DIMBASELINE"]),
];

fn home_tab(app: &mut SmartCadApp, ui: &mut Ui, rb: &mut Rb) {
    let th = app.settings.theme;
    panel(rb, ui, "line", "Draw", |ui| {
        cmd_btn!(app, ui, big, "line", "Line", "LINE", "LINE (L): creates line segments");
        cmd_btn!(app, ui, big, "pline", "Polyline", "PLINE", "PLINE (PL): creates a polyline");
        split_big(app, ui, "Circle", "CIRCLE (C)", CIRCLE_V);
        split_big(app, ui, "Arc", "ARC (A)", ARC_V);
        ui.vertical(|ui| {
            split_small(app, ui, "Rectangle", "RECTANG (REC)", RECT_V);
            split_small(app, ui, "Ellipse", "ELLIPSE (EL)", ELLIPSE_V);
            cmd_btn!(app, ui, small, "hatch", "Hatch", "HATCH", "HATCH (H): select closed boundaries");
        });
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "point", "Point", "POINT", "POINT (PO): multiple points");
            cmd_btn!(app, ui, small, "xline", "Xline", "XLINE", "XLINE (XL): construction line");
            cmd_btn!(app, ui, small, "xline", "Ray", "RAY", "RAY: semi-infinite line");
        });
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "spline", "Spline", "SPLINE", "SPLINE (SPL): spline through control vertices");
            cmd_btn!(app, ui, small, "donut", "Donut", "DONUT", "DONUT (DO): filled rings");
            cmd_btn!(app, ui, small, "revcloud", "Rev. Cloud", "REVCLOUD", "REVCLOUD: revision cloud (rectangular, polygonal, object)");
        });
    });
    panel(rb, ui, "move", "Modify", |ui| {
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "move", "Move", "MOVE", "MOVE (M)");
            cmd_btn!(app, ui, small, "copy", "Copy", "COPY", "COPY (CO)");
            cmd_btn!(app, ui, small, "stretch", "Stretch", "STRETCH", "STRETCH (S): select with a window from right to left");
        });
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "rotate", "Rotate", "ROTATE", "ROTATE (RO)");
            cmd_btn!(app, ui, small, "mirror", "Mirror", "MIRROR", "MIRROR (MI)");
            cmd_btn!(app, ui, small, "scale", "Scale", "SCALE", "SCALE (SC)");
        });
        ui.vertical(|ui| {
            split_small(app, ui, "Trim", "TRIM (TR) / EXTEND (EX)", TRIM_V);
            split_small(app, ui, "Fillet", "FILLET (F) / CHAMFER (CHA)", FILLET_V);
            split_small(app, ui, "Array", "ARRAY (AR)", ARRAY_V);
        });
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "erase", "Erase", "ERASE", "ERASE (E / Del)");
            cmd_btn!(app, ui, small, "explode", "Explode", "EXPLODE", "EXPLODE (X)");
            cmd_btn!(app, ui, small, "offset", "Offset", "OFFSET", "OFFSET (O)");
        });
        ui.vertical(|ui| {
            split_small(app, ui, "Break", "BREAK (BR)", BREAK_V);
            cmd_btn!(app, ui, small, "matchprop", "Match Prop.", "MATCHPROP", "MATCHPROP (MA)");
            cmd_btn!(app, ui, small, "join", "Join", "JOIN", "JOIN (J): joins contiguous objects");
        });
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "lengthen", "Lengthen", "LENGTHEN", "LENGTHEN (LEN)");
            cmd_btn!(app, ui, small, "align", "Align", "ALIGN", "ALIGN (AL)");
        });
    });
    panel(rb, ui, "mtext", "Annotation", |ui| {
        split_big(app, ui, "Text", "MTEXT (T) / TEXT (DT)", TEXT_V);
        split_big(app, ui, "Dimension", "DIMLINEAR (DLI) and other dimensions", DIM_V);
    });
    panel(rb, ui, "layers", "Layer", |ui| {
        if big(app, ui, "layers", "Layer\nProperties", "LAYER (LA): layer properties manager") {
            app.show_layers = true;
        }
        ui.vertical(|ui| {
            ui.add_space(2.0);
            dialogs::layer_combo(app, ui);
            ui.horizontal(|ui| {
                let dark = th == crate::settings::UiTheme::Dark;
                for (icon, cmd, tip) in [
                    ("layoff", "LAYOFF", "Turn off the object's layer (LAYOFF)"),
                    ("layfrz", "LAYFRZ", "Freeze the object's layer (LAYFRZ)"),
                    ("laylck", "LAYLCK", "Lock the object's layer (LAYLCK)"),
                    ("layulk", "LAYULK", "Unlock the object's layer (LAYULK)"),
                    ("laymcur", "LAYMCUR", "Make the object's layer current (LAYMCUR)"),
                    ("layon", "LAYON", "Turn all layers on (LAYON)"),
                    ("laythw", "LAYTHW", "Thaw all layers (LAYTHW)"),
                ] {
                    if tool_icon(ui, icon, 22.0, dark).on_hover_text(t!(tip)).clicked() {
                        app.run_command(cmd);
                    }
                }
            });
        });
    });
    panel(rb, ui, "matchprop", "Properties", |ui| {
        ui.vertical(|ui| dialogs::current_props(app, ui));
    });
    panel(rb, ui, "dist", "Utilities", |ui| {
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "dist", "Distance", "DIST", "DIST (DI): measures distance");
            cmd_btn!(app, ui, small, "id", "ID Point", "ID", "ID: coordinates of a point");
            cmd_btn!(app, ui, small, "list", "List", "LIST", "LIST (LI)");
        });
    });
}

fn annotate_tab(app: &mut SmartCadApp, ui: &mut Ui, rb: &mut Rb) {
    panel(rb, ui, "mtext", "Text", |ui| {
        cmd_btn!(app, ui, big, "mtext", "Multiline\nText", "MTEXT", "MTEXT (T)");
        cmd_btn!(app, ui, big, "text", "Single\nLine", "TEXT", "TEXT (DT)");
    });
    panel(rb, ui, "hatch", "Hatch", |ui| {
        cmd_btn!(app, ui, big, "hatch", "Hatch", "HATCH", "HATCH (H)");
        ui.vertical(|ui| {
            ui.label(t!("Pattern:"));
            let current = app.engine.vars.hatch_pattern.clone();
            egui::ComboBox::from_id_salt("hatch_pat").selected_text(current.as_str()).width(110.0).show_ui(ui, |ui| {
                for n in smartcad_core::entity::pattern_names() {
                    ui.selectable_value(&mut app.engine.vars.hatch_pattern, n.to_string(), n);
                }
            });
            ui.horizontal(|ui| {
                ui.label(t!("Scale"));
                ui.add(egui::DragValue::new(&mut app.engine.vars.hatch_scale).speed(0.05).range(0.001..=1e6));
            });
        });
    });
    panel(rb, ui, "dim_lin", "Dimensions", |ui| {
        split_big(app, ui, "Dimension", "DIMLINEAR (DLI) and other dimensions", DIM_V);
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "dim_cont", "Continue", "DIMCONTINUE", "DIMCONTINUE (DCO)");
            cmd_btn!(app, ui, small, "dim_base", "Baseline", "DIMBASELINE", "DIMBASELINE (DBA)");
            cmd_btn!(app, ui, small, "dimstyle", "Dim Styles", "DIMSTYLE", "DIMSTYLE (D)");
        });
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "leader", "Leader", "MLEADER", "MLEADER (MLD): leader with text");
            cmd_btn!(app, ui, small, "table", "Table", "TABLE", "TABLE (TB): table with editable cells");
        });
        ui.vertical(|ui| {
            let cur = app.doc.header.current_dim_style.clone();
            let names: Vec<String> = app.doc.dim_styles.iter().map(|s| s.name.clone()).collect();
            egui::ComboBox::from_id_salt("cur_dimstyle")
                .selected_text(cur.as_str())
                .width(110.0)
                .show_ui(ui, |ui| {
                    for n in names {
                        ui.selectable_value(&mut app.doc.header.current_dim_style, n.clone(), n);
                    }
                })
                .response
                .on_hover_text(t!("Current style:"));
            // Sizes of the current style (DIMTXT / DIMASZ): existing dimensions follow.
            let mut st = app.doc.current_dim_style();
            let before = st.clone();
            for (label, v, tip) in [
                ("Text", &mut st.text_height, "DIMTXT: dimension text height"),
                ("Arrows", &mut st.arrow_size, "DIMASZ: arrow size"),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized([44.0, 18.0], egui::Label::new(egui::RichText::new(t!(label)).size(11.5)));
                    ui.add(egui::DragValue::new(v).speed(0.05).range(0.01..=1e6).max_decimals(3)).on_hover_text(t!(tip));
                });
            }
            if st != before {
                let name = st.name.clone();
                app.doc.dim_styles.insert(st);
                app.doc.begin("DIMSTYLE");
                app.doc.regenerate_dimensions(|d| d.style == name);
                app.doc.commit();
            }
        });
    });
}

fn view_tab(app: &mut SmartCadApp, ui: &mut Ui, rb: &mut Rb) {
    panel(rb, ui, "zoom_ext", "Navigate", |ui| {
        if big(app, ui, "zoom_ext", "Extents", "ZOOM Extents (double-click the wheel)") {
            app.zoom_extents();
        }
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "zoom_win", "Window", "ZOOM", "ZOOM Window");
            if small(app, ui, "zoom_prev", "Previous", "ZOOM Previous") {
                app.run_macro(&["ZOOM", "P"]);
            }
        });
    });
    panel(rb, ui, "zoom_win", "Layouts", |ui| {
        if big(app, ui, "layers", "New\nLayout", "New layout (A3): draw in paper space, add viewports with MVIEW") {
            app.new_layout();
        }
        cmd_btn!(app, ui, big, "zoom_win", "Viewport", "MVIEW", "MVIEW (MV): creates a viewport in the active layout");
    });
    panel(rb, ui, "st_clean", "Interface", |ui| {
        ui.vertical(|ui| {
            ui.checkbox(&mut app.settings.show_properties, t!("Properties (Ctrl+1)"));
            ui.checkbox(&mut app.settings.show_cmdline, t!("Command line (Ctrl+9)"));
            ui.checkbox(&mut app.settings.show_statusbar, t!("Status bar"));
        });
        ui.vertical(|ui| {
            ui.checkbox(&mut app.settings.show_ucs_icon, t!("UCS icon"));
            ui.checkbox(&mut app.settings.lineweight, t!("Lineweights"));
            ui.checkbox(&mut app.settings.grid, t!("Grid (F7)"));
        });
        if big(app, ui, "st_clean", "Clean\nScreen", "Clean screen (Ctrl+0)") {
            app.do_action("@cleanscreen");
        }
    });
    panel(rb, ui, "gear", "Theme", |ui| {
        ui.vertical(|ui| {
            ui.radio_value(&mut app.settings.theme, crate::settings::UiTheme::Dark, t!("Dark"));
            ui.radio_value(&mut app.settings.theme, crate::settings::UiTheme::Light, t!("Light"));
            if ui.button(t!("Options...")).clicked() {
                app.show_options = true;
            }
        });
    });
}

fn manage_tab(app: &mut SmartCadApp, ui: &mut Ui, rb: &mut Rb) {
    panel(rb, ui, "gear", "Customization", |ui| {
        if big(app, ui, "gear", "Options", "OPTIONS (OP)") {
            app.show_options = true;
            app.options_tab = 0;
        }
        if big(app, ui, "keyboard", "Shortcut\nKeys", "Customize shortcut keys and command aliases") {
            app.show_options = true;
            app.options_tab = 4;
        }
        if big(app, ui, "help", "Command\nList", "List of commands and aliases (F1)") {
            app.show_help = true;
        }
    });
    panel(rb, ui, "repeat", "Application", |ui| {
        cmd_btn!(app, ui, big, "repeat", "Regen", "REGEN", "REGEN (RE)");
    });
}

fn output_tab(app: &mut SmartCadApp, ui: &mut Ui, rb: &mut Rb) {
    panel(rb, ui, "plot", "Export", |ui| {
        if big(app, ui, "saveas", "Save\nAs", "Save as DXF or DWG") {
            files::save(app, true);
        }
        cmd_btn!(app, ui, big, "plot", "Plot", "PLOT", "PLOT (Ctrl+P): plots to PDF");
    });
}

/// AutoCAD-like ribbon tab: the active tab is a raised tab merged with the ribbon below.
fn ribbon_tab(ui: &mut Ui, active: bool, label: &str, c: &theme::Ui) -> bool {
    let label = t!(label);
    let font = FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), c.text);
    let size = vec2(galley.size().x + 26.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let radius = egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 };
    if active {
        p.rect_filled(rect, radius, c.ribbon);
        // Accent line on top of the active tab.
        let top = Rect::from_min_size(rect.min + vec2(4.0, 0.0), vec2(rect.width() - 8.0, 2.5));
        p.rect_filled(top, 1.0, theme::ACCENT);
    } else if resp.hovered() {
        p.rect_filled(rect.shrink2(vec2(0.0, 2.0)).translate(vec2(0.0, 2.0)), radius, c.hover.gamma_multiply(0.7));
    }
    let col = if active || resp.hovered() { c.text } else { c.text_dim };
    let font = if active { FontId::new(13.0, egui::FontFamily::Proportional) } else { font };
    p.text(rect.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, label, font, col);
    if active {
        // Bold effect: draw the label twice with a half-pixel offset.
        p.text(rect.center() + vec2(0.5, 1.0), Align2::CENTER_CENTER, label, FontId::proportional(13.0), col);
    }
    resp.clicked()
}

fn insert_tab(app: &mut SmartCadApp, ui: &mut Ui, rb: &mut Rb) {
    panel(rb, ui, "block_insert", "Block", |ui| {
        if big(app, ui, "block_insert", "Insert", "INSERT (I): inserts a block") {
            app.show_insert = true;
        }
        cmd_btn!(app, ui, big, "block_create", "Create", "BLOCK", "BLOCK (B): creates a block from the selected objects");
        cmd_btn!(app, ui, big, "block_edit", "Block
Editor", "BEDIT", "BEDIT (BE): edits a block definition");
        ui.vertical(|ui| {
            cmd_btn!(app, ui, small, "block_write", "Write Block", "WBLOCK", "WBLOCK (W): saves objects to a DXF file");
            cmd_btn!(app, ui, small, "explode", "Explode", "EXPLODE", "EXPLODE (X)");
            cmd_btn!(app, ui, small, "purge", "Purge", "PURGE", "PURGE (PU): removes unused blocks and layers");
        });
    });
    panel(rb, ui, "attedit", "Attributes", |ui| {
        cmd_btn!(app, ui, big, "attdef", "Define\nAttributes", "ATTDEF", "ATTDEF (ATT): attribute definition for blocks");
        cmd_btn!(app, ui, big, "attedit", "Edit\nAttributes", "ATTEDIT", "ATTEDIT (ATE): edits the attribute values of a block");
    });
}

/// AutoCAD-like rich tooltip: large icon, command name and description.
fn rich_tip(resp: egui::Response, icon: &str, label: &str, tip: &str, dark: bool) -> egui::Response {
    let label = label.replace('\n', " ");
    resp.on_hover_ui(|ui| {
        ui.set_max_width(320.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
            icons::paint(ui.painter(), r, icon, dark);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(&label).strong().size(14.0));
                // "NAME (alias): description" → name line + description.
                match tip.split_once(':') {
                    Some((cmd, desc)) => {
                        ui.label(egui::RichText::new(desc.trim()).size(12.5));
                        ui.label(egui::RichText::new(tf!("Command: {}", cmd.trim())).size(11.5).color(theme::ACCENT));
                    }
                    None => {
                        ui.label(egui::RichText::new(tf!("Command: {}", tip)).size(11.5).color(theme::ACCENT));
                    }
                }
            });
        });
        ui.separator();
        ui.label(egui::RichText::new(t!("Press F1 for the full list of commands")).size(11.0).italics());
    })
}
