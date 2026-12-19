// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Diagnostics: display list cost of the texts of drawings (SHX characters and
//! TrueType characters).
//!
//! ```sh
//! cargo run --release -p draftwork-dwg --example textcost -- file.dwg file.dxf
//! ```

use draftwork_core::render::Prim;
use std::time::Instant;

fn main() {
    for path in std::env::args().skip(1) {
        let doc = if path.to_lowercase().ends_with(".dwg") {
            draftwork_dwg::read_file(&path).map(|(d, _, _)| d).map_err(|e| e.to_string())
        } else {
            draftwork_dxf::read_file(&path).map(|(d, _)| d).map_err(|e| e.to_string())
        };
        let doc = match doc {
            Ok(d) => d,
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        let fonts: Vec<String> = doc.text_styles.iter().map(|s| format!("{}={}", s.name, s.font)).collect();
        let t0 = Instant::now();
        let mut items = vec![];
        for e in doc.entities() {
            doc.draw_items(e, 0.01, &mut items);
        }
        let t_items = t0.elapsed();
        let t1 = Instant::now();
        let (mut shx_chars, mut shx_segs, mut ttf_chars) = (0usize, 0usize, 0usize);
        for it in &items {
            match &it.prim {
                Prim::Shx(t) => t.chars(|g, _, _, _| {
                    shx_chars += 1;
                    shx_segs += g.strokes.iter().map(|s| s.len().saturating_sub(1)).sum::<usize>();
                }),
                Prim::Text { text, .. } => ttf_chars += text.chars().count(),
                _ => {}
            }
        }
        println!(
            "{path}\n  {} entities: display list {:.1} ms, SHX placement {:.1} ms\n  SHX: {shx_chars} chars, {shx_segs} segments; TrueType: {ttf_chars} chars\n  styles: {}",
            doc.entity_count(),
            t_items.as_secs_f64() * 1000.0,
            t1.elapsed().as_secs_f64() * 1000.0,
            fonts.join(", ")
        );
    }
}
