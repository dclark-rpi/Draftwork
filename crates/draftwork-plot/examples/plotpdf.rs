// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Plots a DXF to PDF: model extents (A3 landscape, fit) or, with a third argument,
//! the first paper space layout at 1:1.
//!
//! ```sh
//! cargo run -p draftwork-plot --example plotpdf -- input.dxf output.pdf [layout]
//! ```

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (doc, _) = draftwork_dxf::read_file(&a[1]).expect("read DXF");
    if a.get(3).is_some() {
        let l = doc.layouts.iter().find(|l| doc.block(&l.block).is_some_and(|b| !b.entities.is_empty())).expect("no layout");
        std::fs::write(&a[2], draftwork_plot::plot_layout_pdf(&doc, l, &draftwork_plot::PlotSettings::new(doc.extents()))).expect("write PDF");
        println!("layout {}", l.name);
        return;
    }
    let st = draftwork_plot::PlotSettings::new(doc.extents());
    std::fs::write(&a[2], draftwork_plot::plot_pdf(&doc, &st)).expect("write PDF");
    println!("scale {}", st.scale_label());
}
