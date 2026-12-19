// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! AutoCAD colors: ACI index (1..255), TrueColor, ByLayer, ByBlock.

/// 8-bit RGB color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const WHITE: Rgb = Rgb(255, 255, 255);
    pub const BLACK: Rgb = Rgb(0, 0, 0);

    pub fn to_u32(self) -> u32 {
        ((self.0 as u32) << 16) | ((self.1 as u32) << 8) | self.2 as u32
    }

    pub fn from_u32(v: u32) -> Self {
        Rgb(((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8)
    }

    /// Perceived luminance in [0,1].
    pub fn luminance(self) -> f64 {
        (0.299 * self.0 as f64 + 0.587 * self.1 as f64 + 0.114 * self.2 as f64) / 255.0
    }
}

/// Color of an entity or a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Color {
    #[default]
    ByLayer,
    ByBlock,
    /// ACI index 1..=255 (7 = white/black depending on the background).
    Aci(u8),
    True(Rgb),
}

impl Color {
    pub const RED: Color = Color::Aci(1);
    pub const YELLOW: Color = Color::Aci(2);
    pub const GREEN: Color = Color::Aci(3);
    pub const CYAN: Color = Color::Aci(4);
    pub const BLUE: Color = Color::Aci(5);
    pub const MAGENTA: Color = Color::Aci(6);
    pub const WHITE: Color = Color::Aci(7);

    /// Effective RGB color; ByLayer/ByBlock must be resolved by the caller first.
    pub fn rgb(self) -> Rgb {
        match self {
            Color::Aci(i) => aci_to_rgb(i),
            Color::True(c) => c,
            Color::ByLayer | Color::ByBlock => Rgb::WHITE,
        }
    }

    /// Name as shown in the AutoCAD properties (Italian UI).
    pub fn display_name(self) -> String {
        match self {
            Color::ByLayer => draftwork_i18n::tr("ByLayer").into(),
            Color::ByBlock => draftwork_i18n::tr("ByBlock").into(),
            Color::Aci(1) => draftwork_i18n::tr("Red").into(),
            Color::Aci(2) => draftwork_i18n::tr("Yellow").into(),
            Color::Aci(3) => draftwork_i18n::tr("Green").into(),
            Color::Aci(4) => draftwork_i18n::tr("Cyan").into(),
            Color::Aci(5) => draftwork_i18n::tr("Blue").into(),
            Color::Aci(6) => draftwork_i18n::tr("Magenta").into(),
            Color::Aci(7) => draftwork_i18n::tr("White").into(),
            Color::Aci(i) => draftwork_i18n::tf!("Color {}", i),
            Color::True(Rgb(r, g, b)) => format!("{r},{g},{b}"),
        }
    }
}

/// Converts an ACI index to RGB using the standard AutoCAD palette.
pub fn aci_to_rgb(index: u8) -> Rgb {
    match index {
        0 => Rgb::BLACK,
        1 => Rgb(255, 0, 0),
        2 => Rgb(255, 255, 0),
        3 => Rgb(0, 255, 0),
        4 => Rgb(0, 255, 255),
        5 => Rgb(0, 0, 255),
        6 => Rgb(255, 0, 255),
        7 => Rgb(255, 255, 255),
        8 => Rgb(128, 128, 128),
        9 => Rgb(192, 192, 192),
        250 => Rgb(51, 51, 51),
        251 => Rgb(80, 80, 80),
        252 => Rgb(105, 105, 105),
        253 => Rgb(130, 130, 130),
        254 => Rgb(190, 190, 190),
        255 => Rgb(255, 255, 255),
        i => {
            // 10..249: 24 hues (15° steps), 5 brightness levels, full/half saturation.
            let hue = ((i / 10) as f64 - 1.0) * 15.0;
            let sub = i % 10;
            let value = [1.0, 1.0, 0.65, 0.65, 0.5, 0.5, 0.3, 0.3, 0.15, 0.15][sub as usize];
            let sat = if sub % 2 == 0 { 1.0 } else { 0.5 };
            hsv_to_rgb(hue, sat, value)
        }
    }
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> Rgb {
    let c = v * s;
    let hp = (h / 60.0) % 6.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to = |f: f64| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb(to(r), to(g), to(b))
}

/// Finds the ACI index closest to an RGB color (for R12 export).
pub fn rgb_to_nearest_aci(c: Rgb) -> u8 {
    (1..=255u8)
        .min_by_key(|i| {
            let a = aci_to_rgb(*i);
            let dr = a.0 as i32 - c.0 as i32;
            let dg = a.1 as i32 - c.1 as i32;
            let db = a.2 as i32 - c.2 as i32;
            dr * dr + dg * dg + db * db
        })
        .unwrap_or(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aci_known_values() {
        assert_eq!(aci_to_rgb(10), Rgb(255, 0, 0));
        assert_eq!(aci_to_rgb(11), Rgb(255, 128, 128));
        assert_eq!(aci_to_rgb(30), Rgb(255, 128, 0));
        assert_eq!(aci_to_rgb(140), Rgb(0, 191, 255));
    }

    #[test]
    fn nearest_aci_roundtrip() {
        assert_eq!(rgb_to_nearest_aci(Rgb(255, 0, 0)), 1);
        assert_eq!(rgb_to_nearest_aci(Rgb(0, 0, 255)), 5);
    }
}
