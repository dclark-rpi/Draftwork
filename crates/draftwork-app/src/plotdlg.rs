// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! AutoCAD-style plot dialog ("Plot - Model" / "Plot - Layout"): page setup,
//! printer/plotter, paper size, plot area, offset, scale, plot style table,
//! plot options, drawing orientation, partial and full preview. Output to PDF.

use crate::app::DraftworkApp;
use crate::raster::{Raster, Style};
use crate::theme;
use crate::view::View;
use egui::{Color32, ComboBox, DragValue, Rect, RichText, Sense, Stroke, Ui, vec2};
use draftwork_geom::{BBox, Point2};
use draftwork_plot::{PAPERS, PlotScale, PlotSettings, PlotStyle, STANDARD_SCALES};

/// "What to plot" of the plot area group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhatToPlot {
    Display,
    Extents,
    Window,
    Layout,
}

impl WhatToPlot {
    fn label(self) -> &'static str {
        match self {
            WhatToPlot::Display => "Display",
            WhatToPlot::Extents => "Extents",
            WhatToPlot::Window => "Window",
            WhatToPlot::Layout => "Layout",
        }
    }
}

/// The only plotter: a vector PDF writer (the equivalent of "DWG To PDF.pc3").
const PLOTTER: &str = "Draftwork PDF.pc3";

/// State of the plot dialog.
#[derive(Clone)]
pub struct PlotDialog {
    pub settings: PlotSettings,
    pub paper_idx: usize,
    pub what: WhatToPlot,
    /// View shown when the dialog was opened (for "Display").
    pub display: BBox,
    /// Window picked with "Window<".
    pub window: Option<BBox>,
    pub fit: bool,
    /// Index into `STANDARD_SCALES`, `None` = custom.
    pub scale_idx: Option<usize>,
    pub ratio_paper: f64,
    pub ratio_units: f64,
    pub open_after: bool,
    pub stamp_on: bool,
    /// Plotter selected (false = "None": the plot button is disabled).
    pub plotter: bool,
    /// Windows printer selected instead of the PDF plotter.
    pub printer: Option<String>,
    /// Installed printers (read when the dialog opens).
    pub printers: Vec<String>,
    pub copies: u32,
    /// Printer output written to a file instead of the device.
    pub to_file: bool,
    /// Layout being plotted (`None` = model space).
    pub layout: Option<usize>,
    /// Page setup: 0 = <None>, 1 = <Previous plot>.
    pub page_setup: usize,
    /// Right column ("More options") expanded.
    pub more: bool,
    pub full_preview: bool,
}

impl PlotDialog {
    fn new(display: BBox, layout: Option<usize>) -> Self {
        let mut settings = PlotSettings::new(display);
        settings.margin_mm = 5.0;
        Self {
            settings,
            paper_idx: 1,
            what: if layout.is_some() { WhatToPlot::Layout } else { WhatToPlot::Display },
            display,
            window: None,
            fit: true,
            scale_idx: Some(0),
            ratio_paper: 1.0,
            ratio_units: 1.0,
            open_after: true,
            stamp_on: false,
            plotter: true,
            printer: None,
            printers: vec![],
            copies: 1,
            to_file: false,
            layout,
            page_setup: 0,
            more: true,
            full_preview: false,
        }
    }

    /// Opens the dialog: the previous plot settings are reused, as AutoCAD does.
    pub fn open(app: &DraftworkApp) -> Self {
        let display = app.view.world_bbox();
        let layout = app.active_layout;
        let mut d = match &app.last_plot {
            Some(prev) if prev.layout.is_some() == layout.is_some() => {
                let mut d = prev.clone();
                d.display = display;
                d.layout = layout;
                d.page_setup = 1;
                d.full_preview = false;
                if d.what == WhatToPlot::Window && d.window.is_none() {
                    d.what = WhatToPlot::Display;
                }
                d
            }
            _ => Self::new(display, layout),
        };
        d.printers = printers();
        if d.printer.as_ref().is_some_and(|p| !d.printers.contains(p)) {
            d.printer = None;
        }
        d
    }

    /// Dialog for a plot area picked on the command line (-PLOT).
    pub fn with_area(app: &DraftworkApp, area: draftwork_commands::PlotArea) -> Self {
        let mut d = Self::open(app);
        match area {
            draftwork_commands::PlotArea::Extents => d.what = WhatToPlot::Extents,
            draftwork_commands::PlotArea::Display => d.what = WhatToPlot::Display,
            draftwork_commands::PlotArea::Window(b) => {
                d.what = WhatToPlot::Window;
                d.window = Some(b);
            }
        }
        if d.layout.is_some() && d.what != WhatToPlot::Window {
            d.what = WhatToPlot::Layout;
        }
        d
    }

    /// Area of the drawing to plot, in world (or paper space) coordinates.
    fn area(&self, app: &DraftworkApp) -> BBox {
        match (self.what, self.layout.and_then(|i| app.doc.layouts.get(i))) {
            (WhatToPlot::Layout, Some(l)) => BBox::new(Point2::ZERO, Point2::new(l.paper_width, l.paper_height)),
            (WhatToPlot::Extents, _) => {
                let e = app.doc.extents();
                if e.is_empty() { self.display } else { e }
            }
            (WhatToPlot::Window, _) => self.window.unwrap_or(self.display),
            _ => self.display,
        }
    }

    /// Updates the plot settings from the dialog controls.
    fn sync(&mut self, app: &DraftworkApp) {
        self.settings.area = self.area(app);
        self.settings.paper = PAPERS[self.paper_idx];
        if self.is_layout() {
            self.fit = false;
            self.ratio_paper = 1.0;
            self.ratio_units = 1.0;
        }
        self.settings.scale = if self.fit {
            PlotScale::Fit
        } else {
            PlotScale::Ratio { paper_mm: self.ratio_paper.max(1e-6), units: self.ratio_units.max(1e-6) }
        };
        self.settings.stamp = self.stamp_on.then(|| stamp_text(app, &self.settings));
    }

    fn is_layout(&self) -> bool {
        self.what == WhatToPlot::Layout && self.layout.is_some()
    }

    fn layout<'a>(&self, app: &'a DraftworkApp) -> Option<&'a draftwork_core::entity::Layout> {
        if self.is_layout() { self.layout.and_then(|i| app.doc.layouts.get(i)) } else { None }
    }

    /// Paper size of the output (the layout sheet when plotting a layout).
    fn sheet(&self, app: &DraftworkApp) -> (f64, f64) {
        match self.layout(app) {
            Some(l) => (l.paper_width, l.paper_height),
            None => self.settings.paper_size(),
        }
    }
}

/// Shows the dialog (and the full preview when requested).
pub fn show(app: &mut DraftworkApp, ctx: &egui::Context) {
    let Some(mut dlg) = app.plot.take() else { return };
    dlg.sync(app);
    if dlg.full_preview {
        // Plotting from the preview closes the dialog, as in AutoCAD.
        if !full_preview(app, &mut dlg, ctx) {
            app.plot = Some(dlg);
        }
        return;
    }
    let mut open = true;
    let mut action: Option<Action> = None;
    let title = match dlg.layout(app) {
        Some(l) => format!("🖨 {} - {}", t!("Plot"), l.name),
        None => format!("🖨 {} - {}", t!("Plot"), t!("Model")),
    };
    let win = egui::Window::new(title).id(egui::Id::NULL.with("plot_dialog")).open(&mut open).resizable(false).collapsible(false);
    crate::dialogs::centered(win, ctx, "plot")
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(500.0);
                    left_column(app, &mut dlg, ui, &mut action);
                });
                if dlg.more {
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        right_column(app, &mut dlg, ui);
                    });
                }
            });
            ui.add_space(4.0);
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(format!("🔍 {}", t!("Preview..."))).clicked() {
                    dlg.full_preview = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let more = if dlg.more { "◀" } else { "▶" };
                    if ui.small_button(more).on_hover_text(t!("More options")).clicked() {
                        dlg.more = !dlg.more;
                    }
                    if crate::dialogs::dialog_button(ui, "Cancel", false).clicked() {
                        action = Some(Action::Cancel);
                    }
                    let ok = ui.add_enabled_ui(dlg.plotter, |ui| crate::dialogs::dialog_button(ui, "OK", true)).inner;
                    if ok.clicked() {
                        action = Some(Action::Plot);
                    }
                });
            });
        });
    dlg.sync(app);
    match action {
        Some(Action::Cancel) => return,
        Some(Action::Plot) => {
            if plot_to_file(app, &dlg) {
                app.last_plot = Some(dlg);
            } else {
                app.plot = Some(dlg);
            }
            return;
        }
        Some(Action::PickWindow) => {
            // Hide the dialog, pick two corners, then reopen it (see Request::Plot).
            app.plot_window_pick = Some(dlg);
            app.run_macro(&["-PLOT", "W"]);
            return;
        }
        None => {}
    }
    if open {
        app.plot = Some(dlg);
    }
}

enum Action {
    Plot,
    Cancel,
    PickWindow,
}

/// Titled group box, as in the AutoCAD dialogs.
fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::group(ui.style()).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t!(title)).strong().color(theme::ACCENT));
            add(ui);
        });
    });
}

fn left_column(app: &mut DraftworkApp, dlg: &mut PlotDialog, ui: &mut Ui, action: &mut Option<Action>) {
    let layout = dlg.is_layout();
    group(ui, "Page setup", |ui| {
        ui.horizontal(|ui| {
            ui.label(t!("Name:"));
            let names = [t!("<None>"), t!("<Previous plot>")];
            let has_prev = app.last_plot.is_some();
            ComboBox::from_id_salt("plot_page_setup").width(300.0).selected_text(names[dlg.page_setup]).show_ui(ui, |ui| {
                if ui.selectable_label(dlg.page_setup == 0, names[0]).clicked() && dlg.page_setup != 0 {
                    let keep = (dlg.display, dlg.layout);
                    *dlg = PlotDialog::new(keep.0, keep.1);
                }
                let prev = ui.add_enabled_ui(has_prev, |ui| ui.selectable_label(dlg.page_setup == 1, names[1])).inner;
                if prev.clicked() {
                    if let Some(p) = &app.last_plot {
                        let keep = (dlg.display, dlg.layout);
                        *dlg = p.clone();
                        dlg.display = keep.0;
                        dlg.layout = keep.1;
                        dlg.page_setup = 1;
                    }
                }
            });
        });
    });
    group(ui, "Printer/plotter", |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(300.0);
                ui.horizontal(|ui| {
                    ui.label(t!("Name:"));
                    let current = match (&dlg.printer, dlg.plotter) {
                        (_, false) => t!("None").to_string(),
                        (Some(p), true) => p.clone(),
                        (None, true) => PLOTTER.to_string(),
                    };
                    ComboBox::from_id_salt("plot_device").width(240.0).height(360.0).selected_text(current).show_ui(ui, |ui| {
                        if ui.selectable_label(!dlg.plotter, t!("None")).clicked() {
                            dlg.plotter = false;
                        }
                        if ui.selectable_label(dlg.plotter && dlg.printer.is_none(), format!("🖨 {PLOTTER}")).clicked() {
                            dlg.plotter = true;
                            dlg.printer = None;
                        }
                        for p in dlg.printers.clone() {
                            if ui.selectable_label(dlg.printer.as_ref() == Some(&p), format!("🖨 {p}")).clicked() {
                                dlg.plotter = true;
                                dlg.printer = Some(p);
                            }
                        }
                    });
                });
                let dim = ui.visuals().weak_text_color();
                let (plotter, place, desc) = match (&dlg.printer, dlg.plotter) {
                    (_, false) => (t!("None").to_string(), "-".to_string(), "-".to_string()),
                    (Some(p), true) => (t!("Windows system printer driver").to_string(), p.clone(), t!("Vector output through the printer driver").to_string()),
                    (None, true) => (t!("Vector PDF writer").to_string(), t!("File").to_string(), t!("Plots to an Adobe PDF file").to_string()),
                };
                ui.label(RichText::new(format!("{} {}", t!("Plotter:"), plotter)).color(dim));
                ui.label(RichText::new(format!("{} {}", t!("Where:"), place)).color(dim));
                ui.label(RichText::new(format!("{} {}", t!("Description:"), desc)).color(dim));
                if dlg.printer.is_some() {
                    ui.checkbox(&mut dlg.to_file, t!("Plot to file"));
                } else {
                    ui.add_enabled(false, egui::Checkbox::new(&mut true, t!("Plot to file")));
                }
            });
            paper_thumbnail(ui, dlg.sheet(app));
        });
    });
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(340.0);
            group(ui, "Paper size", |ui| {
                if let Some(l) = dlg.layout(app) {
                    ui.label(format!("{}  ({} × {} mm)", l.name, l.paper_width, l.paper_height));
                } else {
                    let label = |p: &draftwork_plot::Paper| format!("{}  ({:.2} × {:.2} mm)", p.name, p.w, p.h);
                    ComboBox::from_id_salt("plot_paper").width(310.0).selected_text(label(&PAPERS[dlg.paper_idx])).show_ui(ui, |ui| {
                        for (i, p) in PAPERS.iter().enumerate() {
                            ui.selectable_value(&mut dlg.paper_idx, i, label(p));
                        }
                    });
                }
            });
        });
        group(ui, "Number of copies", |ui| {
            // Copies only make sense on a printer (as in AutoCAD).
            if dlg.printer.is_some() && !dlg.to_file {
                ui.add(DragValue::new(&mut dlg.copies).range(1..=99));
            } else {
                let mut one = 1u32;
                ui.add_enabled(false, DragValue::new(&mut one).range(1..=1));
            }
        });
    });
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(230.0);
            group(ui, "Plot area", |ui| {
                ui.label(t!("What to plot:"));
                ui.horizontal(|ui| {
                    let choices: &[WhatToPlot] = if dlg.layout.is_some() {
                        &[WhatToPlot::Layout, WhatToPlot::Window]
                    } else {
                        &[WhatToPlot::Display, WhatToPlot::Extents, WhatToPlot::Window]
                    };
                    ComboBox::from_id_salt("plot_what").width(110.0).selected_text(t!(dlg.what.label())).show_ui(ui, |ui| {
                        for w in choices {
                            if ui.selectable_label(dlg.what == *w, t!(w.label())).clicked() {
                                dlg.what = *w;
                                if *w == WhatToPlot::Window && dlg.window.is_none() {
                                    *action = Some(Action::PickWindow);
                                }
                            }
                        }
                    });
                    if dlg.what == WhatToPlot::Window && ui.button(format!("{}<", t!("Window"))).clicked() {
                        *action = Some(Action::PickWindow);
                    }
                });
            });
            group(ui, "Plot offset (origin set to printable area)", |ui| {
                ui.add_enabled_ui(!layout, |ui| {
                    if dlg.settings.center {
                        dlg.settings.offset_mm = dlg.settings.centered_offset();
                    }
                    egui::Grid::new("plot_offset").num_columns(3).show(ui, |ui| {
                        ui.label("X:");
                        ui.add_enabled(!dlg.settings.center, DragValue::new(&mut dlg.settings.offset_mm.0).speed(0.5).max_decimals(2));
                        ui.label("mm");
                        ui.end_row();
                        ui.label("Y:");
                        ui.add_enabled(!dlg.settings.center, DragValue::new(&mut dlg.settings.offset_mm.1).speed(0.5).max_decimals(2));
                        ui.label("mm");
                        ui.end_row();
                    });
                    ui.checkbox(&mut dlg.settings.center, t!("Center the plot"));
                });
            });
        });
        group(ui, "Plot scale", |ui| {
            ui.add_enabled_ui(!layout, |ui| {
                ui.checkbox(&mut dlg.fit, t!("Fit to paper"));
                ui.horizontal(|ui| {
                    ui.label(t!("Scale:"));
                    let current = if dlg.fit { t!("Custom").to_string() } else { dlg.scale_idx.map(|i| STANDARD_SCALES[i].2.to_string()).unwrap_or_else(|| t!("Custom").to_string()) };
                    ui.add_enabled_ui(!dlg.fit, |ui| {
                        ComboBox::from_id_salt("plot_scale").width(120.0).height(360.0).selected_text(current).show_ui(ui, |ui| {
                            if ui.selectable_label(dlg.scale_idx.is_none(), t!("Custom")).clicked() {
                                dlg.scale_idx = None;
                            }
                            for (i, (p, u, l)) in STANDARD_SCALES.iter().enumerate() {
                                if ui.selectable_label(dlg.scale_idx == Some(i), *l).clicked() {
                                    dlg.scale_idx = Some(i);
                                    dlg.ratio_paper = *p;
                                    dlg.ratio_units = *u;
                                }
                            }
                        });
                    });
                });
                if dlg.fit {
                    // As AutoCAD: the fields show the computed ratio.
                    let k = dlg.settings.mm_per_unit();
                    dlg.ratio_paper = 1.0;
                    dlg.ratio_units = 1.0 / k.max(1e-12);
                }
                ui.horizontal(|ui| {
                    let before = (dlg.ratio_paper, dlg.ratio_units);
                    ui.add_enabled(!dlg.fit, DragValue::new(&mut dlg.ratio_paper).speed(0.1).range(0.0001..=1e6).max_decimals(4));
                    ui.label("mm  =");
                    ui.add_enabled(!dlg.fit, DragValue::new(&mut dlg.ratio_units).speed(0.1).range(0.0001..=1e9).max_decimals(4));
                    ui.label(t!("units"));
                    if before != (dlg.ratio_paper, dlg.ratio_units) {
                        dlg.scale_idx = STANDARD_SCALES.iter().position(|(p, u, _)| (p / u - dlg.ratio_paper / dlg.ratio_units).abs() < 1e-9);
                    }
                });
                ui.checkbox(&mut dlg.settings.scale_lineweights, t!("Scale lineweights"));
            });
        });
    });
}

fn right_column(app: &mut DraftworkApp, dlg: &mut PlotDialog, ui: &mut Ui) {
    group(ui, "Plot style table (pen assignments)", |ui| {
        ComboBox::from_id_salt("plot_ctb").width(230.0).selected_text(t!(dlg.settings.style.file_name())).show_ui(ui, |ui| {
            for s in PlotStyle::ALL {
                ui.selectable_value(&mut dlg.settings.style, s, t!(s.file_name()));
            }
        });
    });
    group(ui, "Plot options", |ui| {
        ui.checkbox(&mut dlg.settings.lineweights, t!("Plot object lineweights"));
        let mut styles = dlg.settings.style != PlotStyle::None;
        ui.add_enabled(false, egui::Checkbox::new(&mut styles, t!("Plot with plot styles")));
        ui.checkbox(&mut dlg.stamp_on, t!("Plot stamp on"));
        ui.checkbox(&mut dlg.open_after, t!("Open in PDF viewer when done"));
    });
    group(ui, "Drawing orientation", |ui| {
        ui.add_enabled_ui(!dlg.is_layout(), |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.radio_value(&mut dlg.settings.landscape, false, t!("Portrait"));
                    ui.radio_value(&mut dlg.settings.landscape, true, t!("Landscape"));
                    ui.checkbox(&mut dlg.settings.upside_down, t!("Plot upside-down"));
                });
                // Orientation glyph: the letter A on a sheet.
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                let (w, h) = if dlg.settings.landscape { (40.0, 28.0) } else { (28.0, 40.0) };
                let sheet = Rect::from_center_size(r.center(), vec2(w, h));
                ui.painter().rect_filled(sheet, 1.0, Color32::WHITE);
                ui.painter().rect_stroke(sheet, 1.0, Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Inside);
                let glyph = if dlg.settings.upside_down { "∀" } else { "A" };
                ui.painter().text(sheet.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(20.0), theme::ACCENT);
            });
        });
    });
    group(ui, "Preview", |ui| {
        let (pw, ph) = dlg.sheet(app);
        let max = vec2(250.0, 180.0);
        preview(app, dlg, ui, max);
        let k = dlg.settings.mm_per_unit();
        ui.label(RichText::new(format!("{} {:.0} × {:.0} mm   {} {}", t!("Sheet:"), pw, ph, t!("Scale:"), if dlg.is_layout() { "1:1".to_string() } else { dlg.settings.scale_label() })).size(11.5));
        if !dlg.is_layout() {
            let a = dlg.settings.area;
            let (aw, ah) = dlg.settings.printable_size();
            if a.width() * k > aw + 1e-6 || a.height() * k > ah + 1e-6 {
                ui.label(RichText::new(t!("⚠ The plot area exceeds the printable area")).size(11.5).color(Color32::from_rgb(230, 140, 60)));
            }
        }
    });
}

/// Small sheet icon with the paper dimensions (top right of the plotter group).
fn paper_thumbnail(ui: &mut Ui, (pw, ph): (f64, f64)) {
    let (r, _) = ui.allocate_exact_size(vec2(130.0, 96.0), Sense::hover());
    let s = (70.0 / pw.max(ph)) as f32;
    let sheet = Rect::from_center_size(r.center() + vec2(8.0, 6.0), vec2(pw as f32 * s, ph as f32 * s));
    let p = ui.painter();
    p.rect_filled(sheet.translate(vec2(2.0, 2.0)), 0.0, Color32::from_black_alpha(70));
    p.rect_filled(sheet, 0.0, Color32::WHITE);
    p.rect_stroke(sheet.shrink(3.0), 0.0, Stroke::new(0.5, Color32::from_rgb(150, 150, 170)), egui::StrokeKind::Inside);
    let col = ui.visuals().text_color();
    p.text(sheet.center_top() - vec2(0.0, 3.0), egui::Align2::CENTER_BOTTOM, format!("{pw:.0} mm"), egui::FontId::proportional(10.5), col);
    let left = sheet.left_center() - vec2(4.0, 0.0);
    p.text(left, egui::Align2::RIGHT_CENTER, format!("{ph:.0}"), egui::FontId::proportional(10.5), col);
}

/// Draws the sheet, the printable area and the drawing at the plot scale.
fn preview(app: &mut DraftworkApp, dlg: &PlotDialog, ui: &mut Ui, max: egui::Vec2) {
    let (pw, ph) = dlg.sheet(app);
    let px_per_mm = (max.x / pw as f32).min(max.y / ph as f32);
    let (outer, _) = ui.allocate_exact_size(max + vec2(0.0, 6.0), Sense::hover());
    let size = vec2(pw as f32 * px_per_mm, ph as f32 * px_per_mm);
    let sheet = Rect::from_center_size(outer.center(), size);
    paint_sheet(app, dlg, &ui.painter_at(outer), sheet, px_per_mm);
}

/// Paints the sheet `sheet` (pixels) with `px_per_mm` pixels per paper millimeter.
fn paint_sheet(app: &mut DraftworkApp, dlg: &PlotDialog, painter: &egui::Painter, sheet: Rect, px_per_mm: f32) {
    let (pw, ph) = dlg.sheet(app);
    painter.rect_filled(sheet.translate(vec2(4.0, 4.0)), 2.0, Color32::from_black_alpha(80));
    painter.rect_filled(sheet, 0.0, Color32::WHITE);
    let lw = dlg.settings.lineweights;
    if let Some(l) = dlg.layout(app).cloned() {
        // Paper space at 1:1: paper mm -> pixels, origin at the sheet's lower-left corner.
        let pv = View { center: Point2::new(pw / 2.0, ph / 2.0), scale: px_per_mm as f64, rect: sheet };
        crate::layoutview::draw_layout_content(app, painter, &pv, &l, sheet, lw);
        if !app.gpu {
            app.cache.invalidate();
        }
        return;
    }
    let m = dlg.settings.margin_mm as f32 * px_per_mm;
    let printable = sheet.shrink(m);
    let pts = [printable.left_top(), printable.right_top(), printable.right_bottom(), printable.left_bottom(), printable.left_top()];
    painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, Color32::from_rgb(170, 170, 190)), 4.0, 3.0));
    // World -> preview: the paper position of the area center gives the view center.
    let st = &dlg.settings;
    let k = st.mm_per_unit();
    let c = st.area.center();
    let q = st.to_paper(c);
    let sheet_center_mm = Point2::new(pw / 2.0, ph / 2.0);
    let shift = egui::vec2(((q.x - sheet_center_mm.x) as f32) * px_per_mm, -((q.y - sheet_center_mm.y) as f32) * px_per_mm);
    let flip = if st.upside_down { -1.0 } else { 1.0 };
    let view = View { center: c, scale: k * px_per_mm as f64, rect: sheet.translate(shift) };
    let clipped = painter.with_clip_rect(printable);
    // On the GPU the preview reuses the display list of the canvas (no rebuild).
    if !app.gpu {
        app.cache.update(&app.doc, &view, None);
    }
    let style = Style { lineweight: lw, pdmode: app.doc.header.pdmode, pdsize: app.doc.header.pdsize, light_bg: true, mask: Color32::WHITE };
    if flip < 0.0 {
        // Upside-down: the preview shows the area outline only, rotated content is in the PDF.
        clipped.text(sheet.center(), egui::Align2::CENTER_CENTER, "∀", egui::FontId::proportional(28.0), Color32::from_rgb(200, 200, 210));
    } else if app.gpu {
        let key = crate::gpu::SceneKey { generation: app.cache.generation, lineweight: lw, light_bg: true, mask: Color32::WHITE };
        if app.plot_scene_key != Some(key) || app.plot_scene.is_none() {
            app.plot_scene = Some(std::sync::Arc::new(crate::gpu::Scene::build(&app.cache, &style)));
            app.plot_scene_key = Some(key);
        }
        if let Some(s) = app.plot_scene.clone() {
            let ppp = clipped.ctx().pixels_per_point();
            let raster = Raster::new(&clipped, &view, style);
            raster.draw_images(&app.cache, &[]);
            clipped.add(crate::gpu::Draw::new(s.clone(), &view, ppp).slot(crate::gpu::Slot(crate::gpu::Slot::PREVIEW)).shape(view.rect));
            raster.draw_overlay(&app.cache, &app.cache.overlay);
        }
    } else {
        Raster::new(&clipped, &view, style).draw_cache(&app.cache, &[]);
    }
    let a = st.area;
    let r = Rect::from_two_pos(view.w2s(a.min), view.w2s(a.max));
    clipped.rect_stroke(r, 0.0, Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.6)), egui::StrokeKind::Middle);
    if !app.gpu {
        app.cache.invalidate();
    }
}

/// Full window preview, as the AutoCAD "Preview..." button. Returns true when plotted.
fn full_preview(app: &mut DraftworkApp, dlg: &mut PlotDialog, ctx: &egui::Context) -> bool {
    let screen = ctx.content_rect();
    let mut close = false;
    let mut plot = false;
    egui::Area::new(egui::Id::NULL.with("plot_full_preview")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(60, 64, 72));
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 40.0));
        ui.painter().rect_filled(bar, 0.0, Color32::from_rgb(40, 43, 50));
        let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(12.0, 6.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if bar_ui.button(format!("🖨 {}", t!("Plot"))).clicked() {
            plot = true;
        }
        if bar_ui.button(format!("✖ {}", t!("Close Preview"))).clicked() {
            close = true;
        }
        bar_ui.label(RichText::new(t!("Esc or Enter closes the preview")).color(Color32::from_gray(190)));
        let (pw, ph) = dlg.sheet(app);
        let area = Rect::from_min_max(bar.left_bottom(), rect.max).shrink(30.0);
        let px_per_mm = (area.width() / pw as f32).min(area.height() / ph as f32);
        let sheet = Rect::from_center_size(area.center(), vec2(pw as f32 * px_per_mm, ph as f32 * px_per_mm));
        paint_sheet(app, dlg, &ui.painter_at(rect), sheet, px_per_mm);
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)) {
        close = true;
    }
    if close {
        dlg.full_preview = false;
    }
    if plot {
        dlg.full_preview = false;
        if plot_to_file(app, dlg) {
            app.last_plot = Some(dlg.clone());
            return true;
        }
    }
    false
}

/// Plot stamp: drawing name, layout, date/time, scale and device.
fn stamp_text(app: &DraftworkApp, st: &PlotSettings) -> String {
    let what = app.active_layout.and_then(|i| app.doc.layouts.get(i)).map(|l| l.name.clone()).unwrap_or_else(|| t!("Model").to_string());
    format!("{}  —  {}  —  {}  —  {}  —  {}", app.doc.title(), what, now_text(), st.scale_label(), PLOTTER)
}

/// Current local date and time as "YYYY-MM-DD HH:MM" (UTC when the offset is unknown).
fn now_text() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

/// "Browse for Plot File", then writes the PDF.
/// Installed Windows printers.
fn printers() -> Vec<String> {
    #[cfg(windows)]
    {
        draftwork_plot::winprint::printers()
    }
    #[cfg(not(windows))]
    {
        vec![]
    }
}

/// Plots: to the selected Windows printer (in the background) or to a PDF file.
fn plot_to_file(app: &mut DraftworkApp, dlg: &PlotDialog) -> bool {
    let stem = app.doc.file_path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| t!("Drawing1").into());
    let base = match dlg.layout(app) {
        Some(l) => format!("{stem}-{}", l.name),
        None => format!("{stem}-{}", t!("Model")),
    };
    let sheet = match dlg.layout(app) {
        Some(l) => draftwork_plot::sheet_layout(&app.full_document(), l, &dlg.settings),
        None => draftwork_plot::sheet_model(&app.doc, &dlg.settings),
    };
    #[cfg(windows)]
    if let Some(printer) = dlg.printer.clone() {
        if app.job.is_some() {
            app.engine.print("Wait for the current operation to finish.");
            return false;
        }
        let output = if dlg.to_file {
            let Some(p) = rfd::FileDialog::new().set_title(t!("Browse for Plot File")).set_file_name(format!("{base}.prn")).save_file() else {
                return false;
            };
            Some(p)
        } else {
            None
        };
        let copies = dlg.copies.clamp(1, 99) as u16;
        let landscape = sheet.width > sheet.height;
        app.engine.print(tf!("Plotting to {}...", printer));
        app.job = Some(crate::files::spawn(move || match draftwork_plot::winprint::print_sheet(&printer, &sheet, landscape, copies, output.as_deref()) {
            Ok(fit) if fit > 0.999 => crate::files::JobResult::Message(tf!("Plot and Publish job complete: {}", printer)),
            Ok(fit) => crate::files::JobResult::Message(tf!("Plot and Publish job complete: {} (scaled to {}% to fit the printer paper)", printer, (fit * 100.0).round())),
            Err(e) => crate::files::JobResult::Error(e),
        }));
        return true;
    }
    let Some(path) = rfd::FileDialog::new().set_title(t!("Browse for Plot File")).set_file_name(format!("{base}.pdf")).add_filter("PDF", &["pdf"]).save_file() else {
        return false;
    };
    let pdf = draftwork_plot::sheet_pdf(&sheet);
    match std::fs::write(&path, pdf) {
        Ok(()) => {
            let scale = if dlg.is_layout() { "1:1".to_string() } else { dlg.settings.scale_label() };
            app.engine.print(tf!("Plot and Publish job complete: {} (scale {})", path.display(), scale));
            if dlg.open_after {
                open_file(&path);
            }
            true
        }
        Err(e) => {
            app.engine.print(tf!("Plot error: {}", e));
            false
        }
    }
}

/// Opens a file with the default application.
pub fn open_file(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}
