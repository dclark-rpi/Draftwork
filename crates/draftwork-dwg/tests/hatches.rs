// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Hatch patterns survive every DWG version.

use draftwork_core::geom::{Point2, Vec2};
use draftwork_core::{Document, Entity, EntityKind, Hatch, HatchLoop, PatternLine, Polyline};
use draftwork_dwg::native::{Ver, read_document, write::write_version};

#[test]
fn patterns() {
    let sq = |x: f64| HatchLoop { vertices: Polyline::from_points(&[Point2::new(x, 0.0), Point2::new(x + 10.0, 0.0), Point2::new(x + 10.0, 10.0)], true).vertices };
    let line = |angle: f64, base: (f64, f64), offset: (f64, f64), dashes: &[f64]| PatternLine {
        angle,
        base: Point2::new(base.0, base.1),
        offset: Vec2::new(offset.0, offset.1),
        dashes: dashes.to_vec(),
    };
    let mut d = Document::new();
    let lines = vec![line(0.0, (0.0, 0.0), (0.0, 3.75), &[]), line(0.5, (1.5, 2.5), (-1.25, 3.75), &[1.25, -1.25, 0.0]), line(1.0, (-3.0, 4.0), (2.0, 1.0), &[0.5, -0.25])];
    let h = Hatch { pattern: "INSUL".into(), solid: false, angle: 0.25, scale: 10.0, loops: vec![sq(0.0)], pattern_lines: lines, flags: draftwork_core::HatchFlags { style: 2, kind: 2, double: false }, gradient: None };
    d.add(Entity::new(h));
    // Two hatches: what follows the first one is read from its place.
    d.add(Entity::new(Hatch { pattern: "ANSI31".into(), solid: false, angle: 0.0, scale: 2.0, loops: vec![sq(50.0)], pattern_lines: vec![], flags: draftwork_core::HatchFlags { style: 1, kind: 1, double: false }, gradient: None }));
    let get = |d: &Document| -> Vec<Hatch> {
        d.entities()
            .filter_map(|e| match &e.kind {
                EntityKind::Hatch(h) => Some(Hatch { pattern_lines: h.effective_pattern(), ..h.clone() }),
                _ => None,
            })
            .collect()
    };
    let want = get(&d);
    for v in [Ver::R2000, Ver::R2004, Ver::R2010, Ver::R2013, Ver::R2018] {
        let r = read_document(&write_version(&d, v).unwrap()).unwrap().0;
        let got = get(&r);
        assert_eq!(got.len(), want.len());
        for (a, b) in got.iter().zip(&want) {
            assert_eq!((a.pattern.as_str(), a.pattern_lines.len(), a.flags), (b.pattern.as_str(), b.pattern_lines.len(), b.flags), "{v:?}");
            for (x, y) in a.pattern_lines.iter().zip(&b.pattern_lines) {
                let near = |p: f64, q: f64| (p - q).abs() < 1e-9;
                assert!(near(x.angle, y.angle) && x.base.approx_eq(y.base, 1e-9) && x.offset.approx_eq(y.offset, 1e-9), "{v:?} {x:?} {y:?}");
                assert!(x.dashes.len() == y.dashes.len() && x.dashes.iter().zip(&y.dashes).all(|(p, q)| near(*p, *q)), "{v:?}");
            }
        }
    }
}

#[test]
fn gradients() {
    use draftwork_core::color::Rgb;
    use draftwork_core::entity::Gradient;
    let sq = |x: f64| HatchLoop { vertices: Polyline::from_points(&[Point2::new(x, 0.0), Point2::new(x + 10.0, 0.0), Point2::new(x + 10.0, 10.0), Point2::new(x, 10.0)], true).vertices };
    let mut d = draftwork_core::Document::new();
    let g = Gradient { name: "CYLINDER".into(), color1: Rgb(10, 60, 200), color2: Rgb(250, 240, 20), angle: 0.5, shift: 0.0, one_color: false, tint: 1.0 };
    let h = Hatch { pattern: "SOLID".into(), solid: true, angle: 0.0, scale: 1.0, loops: vec![sq(0.0)], pattern_lines: vec![], flags: Default::default(), gradient: Some(Box::new(g.clone())) };
    d.add(Entity::new(h));
    let dxf = draftwork_dxf::read_bytes(draftwork_dxf::write_string(&d).as_bytes()).unwrap().0;
    let back = [Ver::R2004, Ver::R2010, Ver::R2018]
        .into_iter()
        .map(|v| read_document(&write_version(&d, v).unwrap()).unwrap().0);
    for r in std::iter::once(dxf).chain(back) {
        let found: Vec<Gradient> = r.entities().filter_map(|e| match &e.kind {
            EntityKind::Hatch(h) => h.gradient.as_deref().cloned(),
            _ => None,
        }).collect();
        assert_eq!(found.len(), 1);
        let f = &found[0];
        assert_eq!((f.name.as_str(), f.color1, f.color2), ("CYLINDER", g.color1, g.color2));
        assert!((f.angle - g.angle).abs() < 1e-9);
    }
    // Drawn as pieces of the two colours and of those between: the edges of a cylinder
    // are the first, its middle the second.
    let mut items = vec![];
    let e = d.entities().next().unwrap().clone();
    d.draw_items(&e, 0.01, &mut items);
    let colors: std::collections::HashSet<(u8, u8, u8)> = items.iter().map(|i| (i.color.0, i.color.1, i.color.2)).collect();
    assert!(colors.len() > 10, "{}", colors.len());
    assert_eq!((g.color_at(g.amount(0.0, 0.5)), g.color_at(g.amount(0.5, 0.5))), (g.color1, g.color2));
}
