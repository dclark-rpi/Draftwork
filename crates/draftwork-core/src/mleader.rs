// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Multileaders (MULTILEADER) and their styles, kept as they are in the file.
//!
//! A multileader is drawn as an insert of a generated block; its DXF groups come with
//! the insert, so that it can be written back as it was, where it has been moved to.

use draftwork_geom::{Affine2, Point2};

/// The groups of a multileader (from the class version on). Handles are replaced by
/// the names of what they refer to.
#[derive(Clone, Debug, PartialEq)]
pub struct MLeaderData {
    pub groups: Vec<(i32, String)>,
    /// What was done to it since it was read.
    pub moved: Affine2,
}

/// A multileader style: its groups, with names instead of handles.
#[derive(Clone, Debug, PartialEq)]
pub struct MLeaderStyle {
    pub name: String,
    pub groups: Vec<(i32, String)>,
}

/// Part of the groups of a multileader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Context,
    Leader,
    Line,
    Entity,
}

/// What a handle of a multileader refers to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refers {
    MLeaderStyle,
    TextStyle,
    Linetype,
    Block,
}

impl Part {
    /// The part after the group, in a walk over the groups (`Entity` at the start).
    pub fn next(self, code: i32, value: &str) -> Part {
        match (code, value.trim()) {
            (300, "CONTEXT_DATA{") => Part::Context,
            (302, "LEADER{") => Part::Leader,
            (304, "LEADER_LINE{") => Part::Line,
            (305, "}") => Part::Leader,
            (303, "}") => Part::Context,
            (301, "}") => Part::Entity,
            _ => self,
        }
    }

    pub fn refers(self, code: i32) -> Option<Refers> {
        use Refers::*;
        Some(match (self, code) {
            (Part::Context, 340) | (Part::Entity, 343) => TextStyle,
            (Part::Context, 341) | (Part::Line, 341) | (Part::Entity, 342 | 344) => Block,
            (Part::Line, 340) | (Part::Entity, 341) => Linetype,
            (Part::Entity, 340) => MLeaderStyle,
            _ => return None,
        })
    }

    /// First code of a point (true) or of a direction (false).
    fn point(self, code: i32) -> Option<bool> {
        match (self, code) {
            (Part::Context, 10 | 12 | 15 | 110) => Some(true),
            (Part::Context, 13 | 111 | 112) => Some(false),
            (Part::Leader, 10 | 12 | 13) => Some(true),
            (Part::Leader, 11) => Some(false),
            (Part::Line, 10 | 11 | 12) => Some(true),
            _ => None,
        }
    }

    fn length(self, code: i32) -> bool {
        matches!((self, code), (Part::Context, 41 | 140 | 145 | 43 | 44) | (Part::Leader, 40))
    }
}

/// What a handle of a multileader style refers to.
pub fn style_refers(code: i32) -> Option<Refers> {
    match code {
        340 => Some(Refers::Linetype),
        341 | 343 => Some(Refers::Block),
        342 => Some(Refers::TextStyle),
        _ => None,
    }
}

impl MLeaderData {
    /// The groups where the multileader is now.
    pub fn placed(&self) -> Vec<(i32, String)> {
        let t = &self.moved;
        if *t == Affine2::IDENTITY {
            return self.groups.clone();
        }
        let s = t.scale_factor();
        let mut out = self.groups.clone();
        let mut part = Part::Entity;
        let mut i = 0;
        while i < out.len() {
            let (code, value) = (out[i].0, out[i].1.clone());
            part = part.next(code, &value);
            if let Some(pos) = part.point(code)
                && out.get(i + 1).is_some_and(|n| n.0 == code + 10)
            {
                let num = |v: &str| v.trim().parse().unwrap_or(0.0);
                let p = Point2::new(num(&value), num(&out[i + 1].1));
                let p = if pos { t.apply(p) } else { t.apply_vec(p).normalize() };
                out[i].1 = p.x.to_string();
                out[i + 1].1 = p.y.to_string();
            } else if part.length(code)
                && let Ok(v) = value.trim().parse::<f64>()
            {
                out[i].1 = (v * s).to_string();
            } else if part == Part::Context
                && code == 42
                && let Ok(v) = value.trim().parse::<f64>()
            {
                out[i].1 = t.apply_vec(Point2::from_angle(v)).angle().to_string();
            }
            i += 1;
        }
        out
    }
}

impl MLeaderStyle {
    /// The "Standard" style of AutoCAD.
    pub fn standard() -> Self {
        let g: &[(i32, &str)] = &[
            (179, "2"), (170, "2"), (171, "1"), (172, "0"), (90, "2"), (40, "0"), (41, "0"), (173, "1"), (91, "-1056964608"), (340, "ByLayer"), (92, "-2"), (290, "1"), (42, "2"),
            (291, "1"), (43, "8"), (3, "Standard"), (341, ""), (44, "4"), (300, ""), (342, "Standard"), (174, "1"), (178, "1"), (175, "1"), (176, "0"), (93, "-1056964608"), (45, "4"),
            (292, "0"), (297, "0"), (46, "4"), (343, ""), (94, "-1056964608"), (47, "1"), (49, "1"), (140, "1"), (293, "1"), (141, "0"), (294, "1"), (177, "0"), (142, "1"), (295, "0"),
            (296, "0"), (143, "3.75"), (271, "0"), (272, "9"), (273, "9"), (298, "0"),
        ];
        Self { name: "Standard".into(), groups: g.iter().map(|(c, v)| (*c, v.to_string())).collect() }
    }
}
