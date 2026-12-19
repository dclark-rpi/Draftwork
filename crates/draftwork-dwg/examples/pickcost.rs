// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Diagnostics: cost of picking, selecting, editing and undoing in a drawing.
//!
//! ```sh
//! cargo run --release -p draftwork-dwg --example pickcost -- drawing.dwg
//! ```

use draftwork_core::geom::{BBox, Point2};
use std::time::Instant;

fn main() {
    let (mut d, _, _) = draftwork_dwg::read_file(std::env::args().nth(1).expect("path")).expect("read");
    let e = d.extents();
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    d.pick(e.center(), 1.0);
    println!("first pick (index) {:.1} ms", ms(t));
    let (mut worst, mut sum, mut hits) = (0.0f64, 0.0, 0);
    for i in 0..400 {
        let p = Point2::new(e.min.x + e.width() * (i % 20) as f64 / 19.0, e.min.y + e.height() * (i / 20) as f64 / 19.0);
        let t = Instant::now();
        hits += d.pick(p, e.width() / 2000.0).is_some() as usize;
        worst = worst.max(ms(t));
        sum += ms(t);
    }
    println!("pick {:.2} ms, worst {worst:.2} ms, {hits} of 400 found", sum / 400.0);
    let area = BBox::new(e.min, Point2::new(e.min.x + e.width() / 3.0, e.center().y));
    let t = Instant::now();
    let n = d.select_crossing(&area).len();
    println!("crossing {:.1} ms ({n})", ms(t));
    let t = Instant::now();
    let n = d.select_window(&e).len();
    println!("window {:.1} ms ({n})", ms(t));
    // The quick rejection must not change what is found.
    let tol = e.width() / 2000.0;
    for i in 0..60 {
        let p = Point2::new(e.min.x + e.width() * (i % 10) as f64 / 9.0, e.min.y + e.height() * (i / 10) as f64 / 5.0);
        let near = d.query(&BBox::new(p, p).inflate(tol)).into_iter().filter_map(|id| d.entity(id)).map(|x| d.distance_to(x, p)).fold(f64::INFINITY, f64::min);
        let got = d.pick(p, tol).and_then(|id| d.entity(id)).map(|x| d.distance_to(x, p));
        assert_eq!(got.is_some(), near <= tol, "{p:?}");
        assert!(got.is_none_or(|g| (g - near).abs() < 1e-9), "{p:?} {got:?} {near}");
    }
    let Some(id) = d.entities().next().map(|e| e.id) else { return };
    let t = Instant::now();
    d.begin("MOVE");
    d.modify(id, |e| e.kind.transform(&draftwork_core::geom::Affine2::translation(draftwork_core::geom::Vec2::new(1.0, 0.0))));
    d.commit();
    println!("edit {:.1} ms", ms(t));
    let t = Instant::now();
    d.undo();
    println!("undo {:.1} ms", ms(t));
}
