// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Options window, after SolidCraft's preferences window (design adapted, see
//! docs/THIRD_PARTY.md): pages listed on the left under section headings, a search
//! that narrows them, page title and subtitle, collapsible sections of label / control
//! rows, and Reset page / Cancel / Apply / OK at the bottom. Cancel (or closing the
//! window) restores the settings as they were when it opened or at the last Apply.

use crate::app::DraftworkApp;
use crate::dialogs;
use crate::settings::{DraftSettings, UiTheme};
use crate::theme;
use egui::{Align2, Color32, ComboBox, DragValue, FontId, Frame, Id, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

/// A page: section heading in the list, icon, title, subtitle and the words the search
/// looks for (English; their translations are searched too).
struct Page {
    group: &'static str,
    icon: &'static str,
    title: &'static str,
    subtitle: &'static str,
    keywords: &'static [&'static str],
}

pub const PAGE_SHORTCUTS: usize = 6;
const WIDTH: f32 = 880.0;
const HEIGHT: f32 = 600.0;
const PAGE_ALIASES: usize = 7;

const PAGES: [Page; 8] = [
    Page {
        group: "",
        icon: "gear",
        title: "General",
        subtitle: "Language, saving and file formats.",
        keywords: &["Language", "Save DWG as:", "Automatic save every", "Detected DWG converters", "DXF"],
    },
    Page {
        group: "APPEARANCE",
        icon: "display",
        title: "Appearance",
        subtitle: "Theme, size of the interface and colours of the drawing area.",
        keywords: &["Interface theme:", "Interface size:", "Model space background:", "Crosshair size (%):", "Dark", "Light"],
    },
    Page {
        group: "APPEARANCE",
        icon: "properties",
        title: "Interface",
        subtitle: "Which parts of the window are shown.",
        keywords: &["Show the ribbon", "Show the text command line", "Show the status bar", "Show the Properties palette", "Show the UCS icon", "Display lineweights (LWT)", "Use the Windows title bar (at next startup)", "Visible history lines:"],
    },
    Page {
        group: "DRAWING",
        icon: "st_osnap",
        title: "Drafting",
        subtitle: "Object snaps, polar tracking and the grid.",
        keywords: &["Object Snap", "Aperture size (px):", "Polar angle increment:", "Snap and grid spacing:", "Horizontal/vertical magnet when ORTHO and POLAR are off"],
    },
    Page {
        group: "DRAWING",
        icon: "select",
        title: "Selection",
        subtitle: "Pickbox and selection windows.",
        keywords: &["Pickbox size (px):", "Selection"],
    },
    Page {
        group: "INPUT",
        icon: "keyboard",
        title: "Input",
        subtitle: "Keyboard and mouse behaviour.",
        keywords: &["The space bar acts as Enter and repeats the last command", "Right click acts as Enter (Shift+right click menu for snaps only)", "Dynamic input near the cursor"],
    },
    Page {
        group: "INPUT",
        icon: "keyboard",
        title: "Shortcut keys",
        subtitle: "Key combinations of commands and actions.",
        keywords: &["Shortcut keys", "Combination", "Action"],
    },
    Page {
        group: "INPUT",
        icon: "list",
        title: "Command aliases",
        subtitle: "Short names typed on the command line, like acad.pgp.",
        keywords: &["Alias", "Command"],
    },
];

/// True when page `i` matches the search (title, subtitle or keywords, in English or in
/// the interface language).
fn page_matches(i: usize, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let p = &PAGES[i];
    let q = query.to_lowercase();
    std::iter::once(p.title).chain(std::iter::once(p.subtitle)).chain(p.keywords.iter().copied()).any(|w| w.to_lowercase().contains(&q) || t!(w).to_lowercase().contains(&q))
}

/// Shows the window while `app.show_options` is set.
pub fn show(app: &mut DraftworkApp, ctx: &egui::Context) {
    if !app.show_options {
        app.options_snapshot = None;
        ctx.data_mut(|d| d.remove_temp::<egui::Vec2>(Id::NULL.with("options_offset")));
        return;
    }
    if app.options_snapshot.is_none() {
        app.options_snapshot = Some((app.settings.clone(), app.keymap.clone()));
    }
    let c = theme::ui(app.settings.theme);
    let mut action = None;
    // Opens in the middle of the window; dragging the header moves it (the offset from the
    // middle is kept while the window stays open).
    let offset_id = Id::NULL.with("options_offset");
    let offset: egui::Vec2 = ctx.data(|d| d.get_temp(offset_id)).unwrap_or_default();
    let screen = ctx.content_rect();
    let mut pos = screen.center() - vec2(WIDTH, HEIGHT) / 2.0 + offset;
    pos.x = pos.x.clamp(screen.left() - WIDTH + 120.0, screen.right() - 120.0);
    pos.y = pos.y.clamp(screen.top(), screen.bottom() - 48.0);
    let frame = Frame::NONE
        .fill(c.panel)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(10)
        .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) });
    let win = egui::Window::new("options_window")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .movable(false)
        .fixed_size([WIDTH, HEIGHT])
        .frame(frame)
        .fixed_pos(pos);
    win.show(ctx, |ui| {
        action = window_body(app, ui, &c);
    });
    match action {
        Some(Action::Ok) => {
            app.settings.save();
            app.keymap.save();
            app.show_options = false;
            app.options_snapshot = None;
        }
        Some(Action::Apply) => {
            app.settings.save();
            app.keymap.save();
            app.options_snapshot = Some((app.settings.clone(), app.keymap.clone()));
        }
        Some(Action::Cancel) => {
            if let Some((s, k)) = app.options_snapshot.take() {
                let aliases_changed = k.aliases != app.keymap.aliases;
                app.settings = s;
                app.keymap = k;
                if aliases_changed {
                    dialogs::rebuild_registry(app);
                }
            }
            app.show_options = false;
        }
        None => {}
    }
}

enum Action {
    Ok,
    Apply,
    Cancel,
}

fn window_body(app: &mut DraftworkApp, ui: &mut Ui, c: &theme::Ui) -> Option<Action> {
    let mut action = None;
    // The window takes its whole size; every part is placed inside this rectangle.
    let (full, _) = ui.allocate_exact_size(vec2(WIDTH, HEIGHT), Sense::hover());
    let header_h = 48.0;
    let footer_h = 52.0;
    let nav_w = 210.0;
    // Header: title, search, close.
    let header = Rect::from_min_size(full.min, vec2(full.width(), header_h));
    // Dragging the header (outside the search box and the close button) moves the window.
    let drag = ui.interact(Rect::from_min_max(header.min, pos2(header.right() - 320.0, header.bottom())), Id::NULL.with("options_drag"), Sense::drag());
    if drag.dragged() {
        // The delta is read before locking the memory: `drag_delta` reads the input, and
        // calling it inside `data_mut` would lock the context twice (deadlock).
        let delta = drag.drag_delta();
        let id = Id::NULL.with("options_offset");
        let off: egui::Vec2 = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        ui.data_mut(|d| d.insert_temp(id, off + delta));
    }
    if drag.hovered() || drag.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let query_id = Id::NULL.with("options_search");
    let mut query: String = ui.data(|d| d.get_temp(query_id)).unwrap_or_default();
    {
        let p = ui.painter();
        crate::icons::paint(p, Rect::from_center_size(pos2(header.left() + 24.0, header.center().y), vec2(20.0, 20.0)), "gear", c.dark);
        p.text(pos2(header.left() + 42.0, header.center().y), Align2::LEFT_CENTER, t!("Options"), FontId::new(15.0, theme::semibold()), c.text);
        p.line_segment([pos2(full.left(), header.bottom()), pos2(full.right(), header.bottom())], Stroke::new(1.0, c.border));
    }
    let search_rect = Rect::from_min_size(pos2(header.right() - 300.0, header.top() + 11.0), vec2(250.0, 26.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(search_rect));
    child.add(egui::TextEdit::singleline(&mut query).hint_text(format!("🔍 {}", t!("Search settings"))).desired_width(250.0).margin(vec2(8.0, 4.0)));
    ui.data_mut(|d| d.insert_temp(query_id, query.clone()));
    let close = Rect::from_center_size(pos2(header.right() - 24.0, header.center().y), vec2(26.0, 26.0));
    let cresp = ui.interact(close, Id::NULL.with("options_close"), Sense::click());
    if cresp.hovered() {
        ui.painter().rect_filled(close, 5.0, c.hover);
    }
    let s = Stroke::new(1.4, c.text);
    ui.painter().line_segment([close.center() - vec2(5.0, 5.0), close.center() + vec2(5.0, 5.0)], s);
    ui.painter().line_segment([close.center() + vec2(-5.0, 5.0), close.center() + vec2(5.0, -5.0)], s);
    if cresp.on_hover_text(t!("Close")).clicked() {
        action = Some(Action::Cancel);
    }

    // Left list of pages.
    let body_top = header.bottom();
    let footer = Rect::from_min_max(pos2(full.left(), full.bottom() - footer_h), full.max);
    let nav = Rect::from_min_max(pos2(full.left(), body_top), pos2(full.left() + nav_w, footer.top()));
    ui.painter().rect_filled(nav, 0.0, c.panel_header.gamma_multiply(0.5));
    ui.painter().line_segment([pos2(nav.right(), nav.top()), pos2(nav.right(), footer.top())], Stroke::new(1.0, c.border));
    let q = query.trim().to_string();
    if !page_matches(app.options_tab.min(PAGES.len() - 1), &q)
        && let Some(first) = (0..PAGES.len()).find(|i| page_matches(*i, &q))
    {
        app.options_tab = first;
    }
    let mut y = nav.top() + 10.0;
    let mut last_group = "";
    for (i, page) in PAGES.iter().enumerate() {
        if !page_matches(i, &q) {
            continue;
        }
        if page.group != last_group && !page.group.is_empty() {
            y += 8.0;
            ui.painter().text(pos2(nav.left() + 18.0, y + 8.0), Align2::LEFT_CENTER, t!(page.group), FontId::new(11.0, theme::semibold()), c.text_dim);
            y += 22.0;
        }
        last_group = page.group;
        let r = Rect::from_min_size(pos2(nav.left() + 8.0, y), vec2(nav_w - 16.0, 32.0));
        let resp = ui.interact(r, Id::NULL.with(("options_page", i)), Sense::click());
        let selected = app.options_tab == i;
        if selected {
            ui.painter().rect_filled(r, 6.0, c.active);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 6.0, c.hover);
        }
        crate::icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), vec2(18.0, 18.0)), page.icon, c.dark);
        let (font, col) = if selected { (FontId::new(13.0, theme::semibold()), c.selected_ink) } else { (FontId::proportional(13.0), c.text) };
        ui.painter().text(pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, t!(page.title), font, col);
        if resp.clicked() {
            app.options_tab = i;
        }
        y += 34.0;
    }

    // Page content.
    let content = Rect::from_min_max(pos2(nav.right() + 1.0, body_top), pos2(full.right(), footer.top())).shrink2(vec2(22.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
    let page = app.options_tab.min(PAGES.len() - 1);
    egui::ScrollArea::vertical().id_salt("options_scroll").auto_shrink([false, false]).show(&mut child, |ui| {
        ui.set_width(content.width() - 12.0);
        ui.add_space(16.0);
        ui.label(RichText::new(t!(PAGES[page].title)).family(theme::semibold()).size(21.0));
        ui.label(RichText::new(t!(PAGES[page].subtitle)).size(12.5).color(c.text_dim));
        ui.add_space(10.0);
        page_body(app, ui, page, c);
        ui.add_space(16.0);
    });

    // Footer.
    ui.painter().line_segment([pos2(full.left(), footer.top()), pos2(full.right(), footer.top())], Stroke::new(1.0, c.border));
    let mut f = ui.new_child(egui::UiBuilder::new().max_rect(footer.shrink2(vec2(14.0, 10.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    if f.button(t!("Restore the page defaults")).clicked() {
        reset_page(app, page);
    }
    f.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let ok = egui::Button::new(RichText::new(t!("OK")).color(Color32::WHITE).family(theme::semibold())).fill(theme::ACCENT).min_size(vec2(72.0, 28.0));
        if ui.add(ok).clicked() {
            action = Some(Action::Ok);
        }
        let changed = app.options_snapshot.as_ref().is_some_and(|(s, k)| format!("{s:?}") != format!("{:?}", app.settings) || format!("{k:?}") != format!("{:?}", app.keymap));
        if ui.add_enabled(changed, egui::Button::new(t!("Apply")).min_size(vec2(72.0, 28.0))).clicked() {
            action = Some(Action::Apply);
        }
        if ui.add(egui::Button::new(t!("Cancel")).min_size(vec2(72.0, 28.0))).clicked() {
            action = Some(Action::Cancel);
        }
    });
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) && app.capturing_key.is_none() {
        action = Some(Action::Cancel);
    }
    action
}

fn reset_page(app: &mut DraftworkApp, page: usize) {
    let d = DraftSettings::default();
    let s = &mut app.settings;
    match page {
        0 => {
            s.language = d.language;
            s.dwg_version = d.dwg_version;
            s.autosave_minutes = d.autosave_minutes;
            s.check_updates = d.check_updates;
        }
        1 => {
            s.theme = d.theme;
            s.ui_scale = d.ui_scale;
            s.canvas_bg = d.canvas_bg;
            s.cursor_size = d.cursor_size;
        }
        2 => {
            s.show_ribbon = d.show_ribbon;
            s.show_cmdline = d.show_cmdline;
            s.cmdline_lines = d.cmdline_lines;
            s.show_statusbar = d.show_statusbar;
            s.show_properties = d.show_properties;
            s.show_ucs_icon = d.show_ucs_icon;
            s.lineweight = d.lineweight;
            s.native_titlebar = d.native_titlebar;
        }
        3 => {
            s.osnap = d.osnap;
            s.osnap_modes = d.osnap_modes;
            s.aperture = d.aperture;
            s.axis_magnet = d.axis_magnet;
            s.polar_angle = d.polar_angle;
            s.snap_spacing = d.snap_spacing;
        }
        4 => s.pickbox = d.pickbox,
        5 => {
            s.space_is_enter = d.space_is_enter;
            s.right_click_enter = d.right_click_enter;
            s.dynamic_input = d.dynamic_input;
        }
        PAGE_SHORTCUTS => app.keymap.bindings = crate::keys::KeyMap::default().bindings,
        PAGE_ALIASES => {
            app.keymap.aliases.clear();
            dialogs::rebuild_registry(app);
        }
        _ => {}
    }
}

/// A collapsible section: "▾ TITLE" with a line, open by default.
fn section(ui: &mut Ui, c: &theme::Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    let id = Id::NULL.with(("options_section", title));
    let mut open: bool = ui.data(|d| d.get_temp(id)).unwrap_or(true);
    ui.add_space(10.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
    let p = ui.painter();
    let ctr = pos2(rect.left() + 6.0, rect.center().y);
    let s = Stroke::new(1.2, c.text_dim);
    if open {
        p.line_segment([ctr + vec2(-3.5, -1.5), ctr + vec2(0.0, 2.0)], s);
        p.line_segment([ctr + vec2(0.0, 2.0), ctr + vec2(3.5, -1.5)], s);
    } else {
        p.line_segment([ctr + vec2(-1.5, -3.5), ctr + vec2(2.0, 0.0)], s);
        p.line_segment([ctr + vec2(2.0, 0.0), ctr + vec2(-1.5, 3.5)], s);
    }
    let title = t!(title).to_uppercase();
    let font = FontId::new(11.5, theme::semibold());
    let w = p.layout_no_wrap(title.clone(), font.clone(), c.text_dim).size().x;
    p.text(pos2(rect.left() + 16.0, rect.center().y), Align2::LEFT_CENTER, title, font, if resp.hovered() { c.text } else { c.text_dim });
    p.line_segment([pos2(rect.left() + 26.0 + w, rect.center().y), pos2(rect.right(), rect.center().y)], Stroke::new(1.0, c.border));
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if open {
        ui.add_space(6.0);
        ui.indent(id, body);
    }
}

/// A label / control row; the label column has a fixed width.
fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        let (r, _) = ui.allocate_exact_size(vec2(220.0, 22.0), Sense::hover());
        let mut job = egui::text::LayoutJob::simple_singleline(t!(label).trim_end_matches(':').to_string(), FontId::proportional(13.0), ui.visuals().text_color());
        job.wrap = egui::text::TextWrapping::truncate_at_width(212.0);
        let g = ui.painter().layout_job(job);
        ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, ui.visuals().text_color());
        add(ui);
    });
}

fn hint(ui: &mut Ui, c: &theme::Ui, text: &str) {
    ui.label(RichText::new(t!(text)).size(11.5).color(c.text_dim));
}

fn page_body(app: &mut DraftworkApp, ui: &mut Ui, page: usize, c: &theme::Ui) {
    match page {
        0 => {
            let s = &mut app.settings;
            section(ui, c, "Language", |ui| {
                row(ui, "Language:", |ui| {
                    let label = |code: &str| match draftwork_i18n::Lang::from_code(code) {
                        Some(l) => l.name().to_string(),
                        None => format!("{} ({})", t!("System"), draftwork_i18n::Lang::system().name()),
                    };
                    ComboBox::from_id_salt("ui_language").selected_text(label(&s.language)).width(240.0).show_ui(ui, |ui| {
                        for code in std::iter::once("auto").chain(draftwork_i18n::Lang::ALL.iter().map(|l| l.code())) {
                            ui.selectable_value(&mut s.language, code.to_string(), label(code));
                        }
                    });
                });
            });
            section(ui, c, "Saving", |ui| {
                row(ui, "Save DWG as:", |ui| {
                    let versions = draftwork_dwg::DwgVersion::ALL;
                    let label = |v: draftwork_dwg::DwgVersion| {
                        if v == draftwork_dwg::DwgVersion::R2000 {
                            format!("{} ({})", v.label(), t!("native"))
                        } else {
                            v.label().to_string()
                        }
                    };
                    ComboBox::from_id_salt("dwg_ver").selected_text(label(versions[s.dwg_version.min(versions.len() - 1)])).width(240.0).show_ui(ui, |ui| {
                        for (i, v) in versions.iter().enumerate() {
                            ui.selectable_value(&mut s.dwg_version, i, label(*v));
                        }
                    });
                });
                hint(ui, c, "DWG files are written by Draftwork itself. AutoCAD 2007 needs a converter; without one the file is saved as AutoCAD 2004.");
                hint(ui, c, "DXF files are saved in AutoCAD 2000 format (AC1015), readable by every version.");
                row(ui, "Automatic save every", |ui| {
                    ui.add(DragValue::new(&mut s.autosave_minutes).range(0..=120).suffix(" min"));
                    ui.label(RichText::new(t!("(0 = off)")).color(c.text_dim));
                });
            });
            section(ui, c, "Updates", |ui| {
                ui.checkbox(&mut s.check_updates, t!("Check for updates at startup"));
                hint(ui, c, "Only the version of the latest release is asked to GitHub: nothing about you or your drawings is sent.");
            });
            ui.horizontal(|ui| {
                if ui.button(t!("Check now")).clicked() {
                    app.updater.check_now(true);
                    app.updater.window = true;
                }
                if let Some(m) = &app.updater.message {
                    ui.label(m.clone());
                }
            });
            section(ui, c, "Detected DWG converters", |ui| {
                let b = draftwork_dwg::available_backends();
                if b.is_empty() {
                    ui.colored_label(Color32::from_rgb(230, 150, 80), t!("None (not needed): DWG files are opened and saved natively."));
                }
                for x in b {
                    ui.label(format!("✔ {}", x.name()));
                }
            });
        }
        1 => {
            let s = &mut app.settings;
            section(ui, c, "Appearance", |ui| {
                row(ui, "Interface theme:", |ui| {
                    ui.radio_value(&mut s.theme, UiTheme::Dark, t!("Dark"));
                    ui.radio_value(&mut s.theme, UiTheme::Light, t!("Light"));
                });
                row(ui, "Interface size:", |ui| {
                    ui.add(egui::Slider::new(&mut s.ui_scale, 0.75..=2.0).step_by(0.05));
                });
            });
            section(ui, c, "Drawing area", |ui| {
                row(ui, "Model space background:", |ui| {
                    ui.color_edit_button_srgb(&mut s.canvas_bg);
                    if ui.button(t!("Dark")).clicked() {
                        s.canvas_bg = DraftSettings::DARK_BG;
                    }
                    if ui.button(t!("Black")).clicked() {
                        s.canvas_bg = [0, 0, 0];
                    }
                    if ui.button(t!("White")).clicked() {
                        s.canvas_bg = DraftSettings::WHITE_BG;
                    }
                });
                row(ui, "Crosshair size (%):", |ui| {
                    ui.add(egui::Slider::new(&mut s.cursor_size, 1.0..=100.0));
                });
            });
        }
        2 => {
            let s = &mut app.settings;
            section(ui, c, "Window elements", |ui| {
                ui.checkbox(&mut s.show_ribbon, t!("Show the ribbon"));
                ui.checkbox(&mut s.show_cmdline, t!("Show the text command line"));
                row(ui, "Visible history lines:", |ui| {
                    ui.add(DragValue::new(&mut s.cmdline_lines).range(0..=15));
                });
                ui.checkbox(&mut s.show_statusbar, t!("Show the status bar"));
                ui.checkbox(&mut s.show_properties, t!("Show the Properties palette"));
                ui.checkbox(&mut s.show_ucs_icon, t!("Show the UCS icon"));
                ui.checkbox(&mut s.lineweight, t!("Display lineweights (LWT)"));
            });
            section(ui, c, "Window", |ui| {
                ui.checkbox(&mut s.native_titlebar, t!("Use the Windows title bar (at next startup)"));
            });
        }
        3 => {
            let s = &mut app.settings;
            section(ui, c, "Object Snap", |ui| {
                dialogs::osnap_settings(s, ui);
                row(ui, "Aperture size (px):", |ui| {
                    ui.add(egui::Slider::new(&mut s.aperture, 4.0..=40.0));
                });
            });
            section(ui, c, "Polar tracking and grid", |ui| {
                ui.checkbox(&mut s.axis_magnet, t!("Horizontal/vertical magnet when ORTHO and POLAR are off"))
                    .on_hover_text(t!("Segments close to horizontal or vertical lock to it (about 8 pixels), with a dotted alignment line"));
                row(ui, "Polar angle increment:", |ui| {
                    ComboBox::from_id_salt("polar_inc").selected_text(format!("{}°", s.polar_angle)).show_ui(ui, |ui| {
                        for a in [5.0, 10.0, 15.0, 18.0, 22.5, 30.0, 45.0, 90.0] {
                            ui.selectable_value(&mut s.polar_angle, a, format!("{a}°"));
                        }
                    });
                });
                row(ui, "Snap and grid spacing:", |ui| {
                    ui.add(DragValue::new(&mut s.snap_spacing).speed(0.5).range(0.001..=1e6));
                });
            });
        }
        4 => {
            let s = &mut app.settings;
            section(ui, c, "Selection", |ui| {
                row(ui, "Pickbox size (px):", |ui| {
                    ui.add(egui::Slider::new(&mut s.pickbox, 3.0..=30.0));
                });
                hint(ui, c, "Left→right = window (blue), right→left = crossing (green), Shift+click removes.");
            });
        }
        5 => {
            let s = &mut app.settings;
            section(ui, c, "Input", |ui| {
                ui.checkbox(&mut s.space_is_enter, t!("The space bar acts as Enter and repeats the last command"));
                ui.checkbox(&mut s.right_click_enter, t!("Right click acts as Enter (Shift+right click menu for snaps only)"));
                ui.checkbox(&mut s.dynamic_input, t!("Dynamic input near the cursor"));
            });
        }
        PAGE_SHORTCUTS => dialogs::shortcuts_editor(app, ui),
        _ => dialogs::aliases_editor(app, ui),
    }
}

