// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Boundary detection for HATCH "pick internal point" (AutoCAD BOUNDARY logic).
//!
//! 1. All visible geometry is flattened into line segments.
//! 2. Segments are split at their mutual intersections (uniform grid acceleration).
//! 3. A planar graph is built and the smallest face containing the pick point is
//!    walked keeping the face on the left (clockwise-first rule at each node).
//! 4. Closed loops fully inside the boundary become islands (holes).

use draftwork_core::entity::{EntityKind, HatchLoop, PolyVertex};
use draftwork_core::geometry::{ellipse_points, polyline_points, spline_points};
use draftwork_core::{Document, EntityId};
use draftwork_geom::{Affine2, BBox, Point2, normalize_angle, tessellate_arc};
use std::collections::HashMap;
use std::f64::consts::TAU;

type Seg = (Point2, Point2);

/// Flattens an entity kind (world coordinates) into segments.
fn kind_segments(k: &EntityKind, tol: f64, out: &mut Vec<Seg>) {
    let mut push_pts = |pts: &[Point2], closed: bool| {
        for w in pts.windows(2) {
            if w[0] != w[1] {
                out.push((w[0], w[1]));
            }
        }
        if closed && pts.len() > 2 && pts[0] != pts[pts.len() - 1] {
            out.push((pts[pts.len() - 1], pts[0]));
        }
    };
    match k {
        EntityKind::Line(l) => push_pts(&[l.start, l.end], false),
        EntityKind::Circle(c) => push_pts(&tessellate_arc(c.center, c.radius, 0.0, TAU, tol), false),
        EntityKind::Arc(a) => push_pts(&tessellate_arc(a.center, a.radius, a.start_angle, a.end_angle, tol), false),
        EntityKind::Ellipse(e) => push_pts(&ellipse_points(e, tol), false),
        EntityKind::Polyline(p) => push_pts(&polyline_points(p, tol), p.closed),
        EntityKind::Spline(s) => push_pts(&spline_points(s), s.closed),
        EntityKind::Solid(s) => push_pts(&[s.points[0], s.points[1], s.points[3], s.points[2]], true),
        EntityKind::XLine(_) | EntityKind::Text(_) | EntityKind::AttDef(_) | EntityKind::MText(_) | EntityKind::Hatch(_) | EntityKind::Point(_) => {}
        EntityKind::Leader(l) => push_pts(&l.vertices, false),
        EntityKind::Image(im) => push_pts(&im.boundary(), true),
        EntityKind::MLine(ml) => {
            for p in ml.element_paths().iter().flatten() {
                push_pts(p, false);
            }
        }
        EntityKind::Tolerance(_) => {}
        EntityKind::Table(t) => {
            for [a, b] in t.grid_lines() {
                push_pts(&[a, b], false);
            }
        }
        EntityKind::Insert(_) | EntityKind::Dimension(_) | EntityKind::Viewport(_) => {}
    }
}

fn seg_intersection(a: Seg, b: Seg) -> Option<(f64, f64)> {
    let r = a.1 - a.0;
    let s = b.1 - b.0;
    let den = r.cross(s);
    if den.abs() < 1e-18 {
        return None;
    }
    let qp = b.0 - a.0;
    let t = qp.cross(s) / den;
    let u = qp.cross(r) / den;
    let e = 1e-9;
    ((-e..=1.0 + e).contains(&t) && (-e..=1.0 + e).contains(&u)).then_some((t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)))
}

/// Splits segments at their mutual intersections using a uniform grid.
fn split_segments(segs: &[Seg]) -> Vec<Seg> {
    let bb = BBox::from_points(segs.iter().flat_map(|s| [s.0, s.1]));
    let n = (segs.len() as f64).sqrt().ceil().max(1.0) as usize;
    let cw = (bb.width() / n as f64).max(1e-9);
    let ch = (bb.height() / n as f64).max(1e-9);
    let cell = |p: Point2| -> (usize, usize) {
        (
            (((p.x - bb.min.x) / cw) as usize).min(n - 1),
            (((p.y - bb.min.y) / ch) as usize).min(n - 1),
        )
    };
    let mut grid: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        let (a, b) = (cell(s.0.min(s.1)), cell(s.0.max(s.1)));
        for x in a.0..=b.0 {
            for y in a.1..=b.1 {
                grid.entry((x, y)).or_default().push(i);
            }
        }
    }
    let mut params: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; segs.len()];
    let mut seen = std::collections::HashSet::new();
    for list in grid.values() {
        for (ii, &i) in list.iter().enumerate() {
            for &j in &list[ii + 1..] {
                if !seen.insert((i.min(j), i.max(j))) {
                    continue;
                }
                if let Some((t, u)) = seg_intersection(segs[i], segs[j]) {
                    params[i].push(t);
                    params[j].push(u);
                }
            }
        }
    }
    let mut out = Vec::with_capacity(segs.len() * 2);
    for (s, mut ps) in segs.iter().zip(params) {
        ps.sort_by(|a, b| a.partial_cmp(b).unwrap());
        ps.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        for w in ps.windows(2) {
            let (a, b) = (s.0.lerp(s.1, w[0]), s.0.lerp(s.1, w[1]));
            if a.distance(b) > 1e-12 {
                out.push((a, b));
            }
        }
    }
    out
}

/// Planar graph with merged nodes.
struct Graph {
    nodes: Vec<Point2>,
    adj: Vec<Vec<usize>>,
}

impl Graph {
    fn build(segs: &[Seg], tol: f64) -> Self {
        let mut index: HashMap<(i64, i64), usize> = HashMap::new();
        let mut nodes = Vec::new();
        let mut adj: Vec<Vec<usize>> = Vec::new();
        let mut node = |p: Point2, nodes: &mut Vec<Point2>, adj: &mut Vec<Vec<usize>>| -> usize {
            let key = ((p.x / tol).round() as i64, (p.y / tol).round() as i64);
            *index.entry(key).or_insert_with(|| {
                nodes.push(p);
                adj.push(vec![]);
                nodes.len() - 1
            })
        };
        for s in segs {
            let a = node(s.0, &mut nodes, &mut adj);
            let b = node(s.1, &mut nodes, &mut adj);
            if a != b && !adj[a].contains(&b) {
                adj[a].push(b);
                adj[b].push(a);
            }
        }
        Self { nodes, adj }
    }

    /// Walks the face on the left of the half-edge `a → b`.
    fn walk(&self, a: usize, b: usize) -> Option<Vec<Point2>> {
        let (mut u, mut v) = (a, b);
        let mut poly = vec![self.nodes[a]];
        for _ in 0..200_000 {
            poly.push(self.nodes[v]);
            let back = (self.nodes[u] - self.nodes[v]).angle();
            // Next edge: first one found turning clockwise from the edge back to u.
            let next = self.adj[v]
                .iter()
                .copied()
                .filter(|w| *w != u || self.adj[v].len() == 1)
                .min_by(|x, y| {
                    let ax = normalize_angle(back - (self.nodes[*x] - self.nodes[v]).angle());
                    let ay = normalize_angle(back - (self.nodes[*y] - self.nodes[v]).angle());
                    let ax = if ax < 1e-12 { TAU } else { ax };
                    let ay = if ay < 1e-12 { TAU } else { ay };
                    ax.partial_cmp(&ay).unwrap()
                })?;
            u = v;
            v = next;
            if u == a && v == b {
                poly.pop();
                return Some(poly);
            }
        }
        None
    }
}

fn signed_area(p: &[Point2]) -> f64 {
    let n = p.len();
    (0..n).map(|i| p[i].cross(p[(i + 1) % n])).sum::<f64>() / 2.0
}

fn inside(p: Point2, poly: &[Point2]) -> bool {
    draftwork_core::document::point_in_polygon(p, poly)
}

/// Removes back-and-forth spikes produced by dangling edges.
fn remove_spikes(mut p: Vec<Point2>) -> Vec<Point2> {
    let mut changed = true;
    while changed && p.len() > 3 {
        changed = false;
        let n = p.len();
        for i in 0..n {
            let (a, c) = (p[(i + n - 1) % n], p[(i + 1) % n]);
            if a.distance(c) < 1e-9 {
                p.remove(i);
                let j = if i < p.len() { i } else { 0 };
                p.remove(j.min(p.len() - 1));
                changed = true;
                break;
            }
        }
    }
    p
}

/// Collects the world geometry of the visible entities (blocks expanded).
fn world_segments(doc: &Document, tol: f64, exclude: &[EntityId]) -> Vec<Seg> {
    let mut segs = Vec::new();
    for e in doc.entities() {
        if !doc.is_visible(e) || exclude.contains(&e.id) {
            continue;
        }
        doc.visit_world_kinds(e, &Affine2::IDENTITY, 0, &mut |k| kind_segments(k, tol, &mut segs));
    }
    segs
}

/// Finds the closed boundary around `p` and the islands inside it.
pub fn find_boundary(doc: &Document, p: Point2) -> Result<Vec<HatchLoop>, String> {
    let ext = doc.extents();
    if ext.is_empty() {
        return Err("The drawing is empty.".into());
    }
    let diag = ext.width().hypot(ext.height()).max(1e-6);
    let tol = diag * 2e-4;
    let segs = world_segments(doc, tol, &[]);
    let split = split_segments(&segs);
    let g = Graph::build(&split, diag * 1e-9);
    // Ray towards +X: nearest crossed edge.
    let mut best: Option<(f64, usize, usize)> = None;
    for (a, list) in g.adj.iter().enumerate() {
        for &b in list {
            if a > b {
                continue;
            }
            let (pa, pb) = (g.nodes[a], g.nodes[b]);
            if (pa.y > p.y) == (pb.y > p.y) {
                continue;
            }
            let x = pa.x + (p.y - pa.y) / (pb.y - pa.y) * (pb.x - pa.x);
            if x > p.x && best.is_none_or(|(bx, _, _)| x < bx) {
                best = Some((x, a, b));
            }
        }
    }
    let (_, a, b) = best.ok_or("No closed boundary found around the point.")?;
    // Orient the edge so that the pick point lies on its left.
    let (a, b) = if (g.nodes[b] - g.nodes[a]).cross(p - g.nodes[a]) > 0.0 { (a, b) } else { (b, a) };
    let poly = remove_spikes(g.walk(a, b).ok_or("Closed boundary not found.")?);
    if poly.len() < 3 || signed_area(&poly) <= 0.0 || !inside(p, &poly) {
        return Err("Boundary not closed: check that the lines touch.".into());
    }
    let mut loops = vec![HatchLoop { vertices: poly.iter().map(|q| PolyVertex::new(*q)).collect() }];
    // Islands: closed entities entirely inside the boundary that do not contain the point.
    for e in doc.entities() {
        if !doc.is_visible(e) {
            continue;
        }
        if let Some(l) = crate::more::boundary_of(&e.kind) {
            let pts: Vec<Point2> = polyline_points(&draftwork_core::entity::Polyline { vertices: l.vertices.clone(), closed: true, frame: None }, tol);
            // Loops coinciding with the outer boundary are not islands.
            let smaller = signed_area(&pts).abs() < signed_area(&poly) * 0.98;
            if smaller && pts.iter().all(|q| inside(*q, &poly)) && !inside(p, &pts) {
                loops.push(l);
            }
        }
    }
    Ok(loops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftwork_core::Entity;
    use draftwork_core::entity::{Circle, Line};

    fn line(d: &mut Document, a: (f64, f64), b: (f64, f64)) {
        d.add(Entity::new(Line::new(Point2::new(a.0, a.1), Point2::new(b.0, b.1))));
    }

    #[test]
    fn rectangle_of_lines_with_overhangs_and_island() {
        let mut d = Document::new();
        // Lines that overshoot the corners, plus a diagonal splitting the rectangle.
        line(&mut d, (-5.0, 0.0), (105.0, 0.0));
        line(&mut d, (100.0, -5.0), (100.0, 55.0));
        line(&mut d, (105.0, 50.0), (-5.0, 50.0));
        line(&mut d, (0.0, 55.0), (0.0, -5.0));
        line(&mut d, (50.0, 0.0), (50.0, 50.0));
        d.add(Entity::new(Circle { center: Point2::new(25.0, 25.0), radius: 5.0 }));
        let loops = find_boundary(&d, Point2::new(10.0, 10.0)).unwrap();
        assert_eq!(loops.len(), 2, "boundary + island");
        let bb = BBox::from_points(loops[0].vertices.iter().map(|v| v.pos));
        assert!(bb.min.approx_eq(Point2::new(0.0, 0.0), 1e-6));
        assert!(bb.max.approx_eq(Point2::new(50.0, 50.0), 1e-6));
    }

    #[test]
    fn open_region_fails() {
        let mut d = Document::new();
        line(&mut d, (0.0, 0.0), (10.0, 0.0));
        line(&mut d, (10.0, 0.0), (10.0, 10.0));
        assert!(find_boundary(&d, Point2::new(5.0, 5.0)).is_err());
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;
    use draftwork_core::Entity;
    use draftwork_core::entity::Polyline;

    #[test]
    fn closed_polyline_is_not_its_own_island() {
        let mut d = Document::new();
        let pts = [Point2::new(0.0, 0.0), Point2::new(10.0, 0.0), Point2::new(10.0, 10.0), Point2::new(0.0, 10.0)];
        d.add(Entity::new(Polyline::from_points(&pts, true)));
        let loops = find_boundary(&d, Point2::new(5.0, 5.0)).unwrap();
        assert_eq!(loops.len(), 1);
    }
}
