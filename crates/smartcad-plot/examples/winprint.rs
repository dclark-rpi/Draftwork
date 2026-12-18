// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Lists the Windows printers and prints a DXF (model extents, A4 landscape, fit)
//! to a printer, optionally to a file.
//!
//! ```sh
//! cargo run -p smartcad-plot --example winprint                      # list printers
//! cargo run -p smartcad-plot --example winprint -- in.dxf "Printer" [out.pdf]
//! ```

fn main() {
    #[cfg(windows)]
    {
        let a: Vec<String> = std::env::args().collect();
        if a.len() < 3 {
            println!("default: {:?}", smartcad_plot::winprint::default_printer());
            for p in smartcad_plot::winprint::printers() {
                println!("  {p}");
            }
            return;
        }
        let (doc, _) = smartcad_dxf::read_file(&a[1]).expect("read DXF");
        let mut st = smartcad_plot::PlotSettings::new(doc.extents());
        st.paper = smartcad_plot::PAPERS[0];
        let sheet = smartcad_plot::sheet_model(&doc, &st);
        let out = a.get(3).map(std::path::PathBuf::from);
        match smartcad_plot::winprint::print_sheet(&a[2], &sheet, st.landscape, 1, out.as_deref()) {
            Ok(fit) => println!("printed at {:.0}%", fit * 100.0),
            Err(e) => println!("error: {e}"),
        }
    }
}
