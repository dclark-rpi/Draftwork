// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Style tables: layers, linetypes, lineweights, text styles.

use crate::color::Color;

/// Lineweight (hundredths of a millimeter, as in DXF).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum LineWeight {
    #[default]
    ByLayer,
    ByBlock,
    Default,
    /// Hundredths of mm (e.g. 25 = 0.25 mm).
    Value(i16),
}

impl LineWeight {
    /// Standard values selectable in AutoCAD.
    pub const STANDARD: [i16; 24] = [
        0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158,
        200, 211,
    ];

    pub fn from_dxf(v: i16) -> Self {
        match v {
            -1 => LineWeight::ByLayer,
            -2 => LineWeight::ByBlock,
            -3 => LineWeight::Default,
            v if v >= 0 => LineWeight::Value(v),
            _ => LineWeight::Default,
        }
    }

    pub fn to_dxf(self) -> i16 {
        match self {
            LineWeight::ByLayer => -1,
            LineWeight::ByBlock => -2,
            LineWeight::Default => -3,
            LineWeight::Value(v) => v,
        }
    }

    /// Millimeters, using the AutoCAD default (0.25 mm).
    pub fn mm(self) -> f64 {
        match self {
            LineWeight::Value(v) => v as f64 / 100.0,
            _ => 0.25,
        }
    }

    pub fn display_name(self) -> String {
        match self {
            LineWeight::ByLayer => draftwork_i18n::tr("ByLayer").into(),
            LineWeight::ByBlock => draftwork_i18n::tr("ByBlock").into(),
            LineWeight::Default => draftwork_i18n::tr("Default").into(),
            LineWeight::Value(v) => format!("{:.2} mm", v as f64 / 100.0),
        }
    }
}

/// Linetype definition.
/// `pattern`: dash lengths (>0 dash, <0 gap, 0 dot).
#[derive(Clone, Debug, PartialEq)]
pub struct Linetype {
    pub name: String,
    pub description: String,
    pub pattern: Vec<f64>,
}

impl Linetype {
    pub fn new(name: &str, description: &str, pattern: &[f64]) -> Self {
        Self { name: name.into(), description: description.into(), pattern: pattern.to_vec() }
    }

    pub fn is_continuous(&self) -> bool {
        self.pattern.is_empty() || self.pattern.iter().all(|v| *v >= 0.0)
    }

    pub fn pattern_length(&self) -> f64 {
        self.pattern.iter().map(|v| v.abs()).sum()
    }

    /// Standard linetypes (acadiso.lin, in mm).
    pub fn standard_set() -> Vec<Linetype> {
        vec![
            Linetype::new("ByBlock", "", &[]),
            Linetype::new("ByLayer", "", &[]),
            Linetype::new("Continuous", "Solid line", &[]),
            Linetype::new("DASHED", "Dashed __ __ __ __", &[12.7, -6.35]),
            Linetype::new("HIDDEN", "Hidden __ __ __ __", &[6.35, -3.175]),
            Linetype::new("CENTER", "Center ____ _ ____ _", &[31.75, -6.35, 6.35, -6.35]),
            Linetype::new("PHANTOM", "Phantom ______  __  __", &[31.75, -6.35, 6.35, -6.35, 6.35, -6.35]),
            Linetype::new("DOT", "Dot . . . . . . . .", &[0.0, -6.35]),
            Linetype::new("DASHDOT", "Dash dot __ . __ .", &[12.7, -6.35, 0.0, -6.35]),
            Linetype::new("BORDER", "Border __ __ . __ __", &[12.7, -6.35, 12.7, -6.35, 0.0, -6.35]),
            Linetype::new("DIVIDE", "Divide ____ . . ____", &[12.7, -6.35, 0.0, -6.35, 0.0, -6.35]),
        ]
    }
}

/// Layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    /// Layer color (always ACI or TrueColor).
    pub color: Color,
    pub linetype: String,
    pub lineweight: LineWeight,
    pub on: bool,
    pub frozen: bool,
    pub locked: bool,
    pub plot: bool,
    pub description: String,
}

impl Layer {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            color: Color::WHITE,
            linetype: "Continuous".into(),
            lineweight: LineWeight::Default,
            on: true,
            frozen: false,
            locked: false,
            plot: true,
            description: String::new(),
        }
    }

    pub fn with_color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }

    /// Visible on screen (on and not frozen).
    pub fn is_visible(&self) -> bool {
        self.on && !self.frozen
    }
}

/// Text style.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub name: String,
    pub font: String,
    pub height: f64,
    pub width_factor: f64,
    pub oblique: f64,
}

impl TextStyle {
    pub fn standard() -> Self {
        Self {
            name: "Standard".into(),
            font: "arial.ttf".into(),
            height: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
        }
    }
}

/// Named item of a table (case-insensitive lookup, as AutoCAD).
pub trait Named {
    fn name(&self) -> &str;
}

impl Named for Layer {
    fn name(&self) -> &str {
        &self.name
    }
}
impl Named for Linetype {
    fn name(&self) -> &str {
        &self.name
    }
}
impl Named for TextStyle {
    fn name(&self) -> &str {
        &self.name
    }
}

/// Symbol table with case-insensitive keys and insertion order.
#[derive(Clone, Debug)]
pub struct Table<T: Named> {
    items: indexmap::IndexMap<String, T>,
}

impl<T: Named> Default for Table<T> {
    fn default() -> Self {
        Self { items: indexmap::IndexMap::new() }
    }
}

impl<T: Named> Table<T> {
    fn key(name: &str) -> String {
        name.to_uppercase()
    }

    pub fn get(&self, name: &str) -> Option<&T> {
        self.items.get(&Self::key(name))
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut T> {
        self.items.get_mut(&Self::key(name))
    }

    pub fn contains(&self, name: &str) -> bool {
        self.items.contains_key(&Self::key(name))
    }

    /// Inserts or replaces; returns the previous value.
    pub fn insert(&mut self, item: T) -> Option<T> {
        self.items.insert(Self::key(item.name()), item)
    }

    /// Renames an item keeping its place; `set` stores the name in it. False when it
    /// does not exist or the new name is taken.
    pub fn rename(&mut self, name: &str, new: &str, set: impl FnOnce(&mut T)) -> bool {
        let Some(i) = self.items.get_index_of(&Self::key(name)) else { return false };
        if self.items.get_index_of(&Self::key(new)).is_some_and(|j| j != i) {
            return false;
        }
        if let Some((_, mut item)) = self.items.shift_remove_index(i) {
            set(&mut item);
            self.items.shift_insert(i, Self::key(new), item);
        }
        true
    }

    pub fn remove(&mut self, name: &str) -> Option<T> {
        self.items.shift_remove(&Self::key(name))
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.values()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
