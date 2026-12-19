// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Groups written to and read from DWG files of every version, with a closed spline
//! and a fitted polyline. `DRAFTWORK_OUT=folder` keeps the files.

use draftwork_core::geom::{Point2, spline::clamped_uniform_knots};
use draftwork_core::{Document, Entity, EntityKind, Group, Line, Polyline, Spline};
use draftwork_dwg::DwgVersion;

#[test]
fn groups_in_every_version() {
    let mut d = Document::new();
    let pts: Vec<Point2> = [(0.0, 20.0), (10.0, 20.0), (12.0, 28.0), (5.0, 32.0), (-3.0, 26.0)].iter().map(|p| Point2::new(p.0, p.1)).collect();
    let a = d.add(Entity::new(Line::new(Point2::ZERO, Point2::new(10.0, 0.0))));
    let b = d.add(Entity::new(Line::new(Point2::ZERO, Point2::new(0.0, 10.0))));
    let s = Spline { degree: 3, control_points: pts.clone(), weights: vec![], knots: clamped_uniform_knots(5, 3), fit_points: vec![], closed: false };
    let c = d.add(Entity::new(draftwork_commands::everyday2::closed_spline(&s).unwrap()));
    let shifted: Vec<Point2> = pts.iter().map(|p| Point2::new(p.x + 40.0, p.y)).collect();
    d.add(Entity::new(draftwork_commands::everyday::fitted(&Polyline::from_points(&shifted, true))));
    d.edit_groups(|g| {
        g.push(Group { name: "Port\u{e0} 1".into(), description: "Left \u{e8}".into(), selectable: true, members: vec![b, a] });
        g.push(Group { name: "*A1".into(), description: String::new(), selectable: false, members: vec![c, a] });
    });
    let dir = std::env::var_os("DRAFTWORK_OUT").map(Into::into).unwrap_or_else(std::env::temp_dir);
    for v in [DwgVersion::R2000, DwgVersion::R2004, DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let path = dir.join(format!("draftwork_groups_{v:?}.dwg"));
        draftwork_dwg::write_native(&d, &path, v).unwrap();
        let (r, _, _) = draftwork_dwg::read_file(&path).unwrap();
        assert!(r.dropped.is_empty(), "{v:?} {:?}", r.dropped);
        let y = |id: &draftwork_core::EntityId| (r.bbox_of(*id).max.x * 10.0).round() as i64;
        let g: Vec<_> = r.groups().iter().map(|g| (g.name.as_str(), g.description.as_str(), g.selectable, g.members.iter().map(y).collect::<Vec<_>>())).collect();
        let cx = (r.bbox_of(r.groups()[1].members[0]).max.x * 10.0).round() as i64;
        assert_eq!(g, [("Port\u{e0} 1", "Left \u{e8}", true, vec![0, 100]), ("*A1", "", false, vec![cx, 100])], "{v:?}");
        let EntityKind::Spline(s) = &r.entity(r.groups()[1].members[0]).unwrap().kind else { panic!("{v:?}") };
        assert!(s.closed && s.control_points.len() == 8, "{v:?}");
        if std::env::var_os("DRAFTWORK_OUT").is_none() {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Groups of the objects of two layouts (the active one and another), with the same
/// name as a group of the model: kept with unique names.
#[test]
fn layout_groups_in_every_version() {
    use draftwork_core::{Block, Layout, LayoutGroup};
    let line = |y: f64| Entity::new(Line::new(Point2::new(0.0, y), Point2::new(5.0, y)));
    let group = |selectable| Group { name: "*A1".into(), description: "d".into(), selectable, members: vec![] };
    let mut d = Document::new();
    let id = d.add(line(0.0));
    d.edit_groups(|g| g.push(Group { members: vec![id], ..group(true) }));
    for (name, block, tab) in [("Uno", "*Paper_Space", 1), ("Due", "*Paper_Space7", 2)] {
        d.layouts.push(Layout { name: name.into(), block: block.into(), paper_width: 420.0, paper_height: 297.0, tab_order: tab });
        let mut b = Block::new(block, Point2::ZERO);
        b.entities = (0..3).map(|i| line(10.0 * tab as f64 + i as f64)).collect();
        d.insert_block(b);
    }
    d.set_layout_groups(vec![
        LayoutGroup { block: "*Paper_Space".into(), group: group(true), members: vec![0, 2] },
        LayoutGroup { block: "*Paper_Space7".into(), group: group(false), members: vec![1] },
    ]);
    let dir = std::env::var_os("DRAFTWORK_OUT").map(Into::into).unwrap_or_else(std::env::temp_dir);
    for v in [DwgVersion::R2000, DwgVersion::R2004, DwgVersion::R2018] {
        let path = dir.join(format!("draftwork_layout_groups_{v:?}.dwg"));
        draftwork_dwg::write_native(&d, &path, v).unwrap();
        let (r, _, _) = draftwork_dwg::read_file(&path).unwrap();
        let mut got: Vec<(String, String, bool, Vec<f64>)> = r
            .layout_groups()
            .iter()
            .map(|g| {
                let layout = r.layouts.iter().find(|l| l.block.eq_ignore_ascii_case(&g.block)).unwrap().name.clone();
                let ents = &r.block(&g.block).unwrap().entities;
                let ys = g.members.iter().map(|m| match &ents[*m].kind {
                    EntityKind::Line(l) => l.start.y,
                    _ => -1.0,
                });
                (layout, g.group.name.clone(), g.group.selectable, ys.collect())
            })
            .collect();
        got.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(got, [("Due".to_string(), "*A3".to_string(), false, vec![21.0]), ("Uno".to_string(), "*A2".to_string(), true, vec![10.0, 12.0])], "{v:?}");
        assert_eq!(r.groups().len(), 1, "{v:?}");
        if std::env::var_os("DRAFTWORK_OUT").is_none() {
            let _ = std::fs::remove_file(&path);
        }
    }
}
