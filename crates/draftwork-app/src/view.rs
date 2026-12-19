// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! World ⇄ screen transform of the current view.

use egui::{Pos2, Rect, pos2};
use draftwork_geom::{BBox, Point2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// World point at the center of the view.
    pub center: Point2,
    /// Pixels per drawing unit.
    pub scale: f64,
    /// Screen rectangle occupied by the view.
    pub rect: Rect,
}

impl Default for View {
    fn default() -> Self {
        Self { center: Point2::new(210.0, 148.5), scale: 2.5, rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0)) }
    }
}

impl View {
    pub const MIN_SCALE: f64 = 1e-9;
    pub const MAX_SCALE: f64 = 1e9;

    #[inline]
    pub fn w2s(&self, p: Point2) -> Pos2 {
        let c = self.rect.center();
        pos2(
            (c.x as f64 + (p.x - self.center.x) * self.scale) as f32,
            (c.y as f64 - (p.y - self.center.y) * self.scale) as f32,
        )
    }

    #[inline]
    pub fn s2w(&self, p: Pos2) -> Point2 {
        let c = self.rect.center();
        Point2::new(
            self.center.x + (p.x - c.x) as f64 / self.scale,
            self.center.y - (p.y - c.y) as f64 / self.scale,
        )
    }

    /// Length in world units of `px` pixels.
    pub fn px(&self, px: f64) -> f64 {
        px / self.scale
    }

    /// Visible world area.
    pub fn world_bbox(&self) -> BBox {
        BBox::new(self.s2w(self.rect.left_top()), self.s2w(self.rect.right_bottom()))
    }

    /// Zoom keeping the point under the cursor fixed.
    pub fn zoom_at(&mut self, screen: Pos2, factor: f64) {
        let before = self.s2w(screen);
        self.scale = (self.scale * factor).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        let after = self.s2w(screen);
        self.center = self.center + (before - after);
    }

    pub fn pan_pixels(&mut self, dx: f32, dy: f32) {
        self.center.x -= dx as f64 / self.scale;
        self.center.y += dy as f64 / self.scale;
    }

    /// Fits the view to some extents with a small margin.
    pub fn fit(&mut self, bb: &BBox) {
        if bb.is_empty() {
            return;
        }
        let w = bb.width().max(1e-9);
        let h = bb.height().max(1e-9);
        let sx = self.rect.width() as f64 / w;
        let sy = self.rect.height() as f64 / h;
        self.scale = (sx.min(sy) * 0.92).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        if !self.scale.is_finite() || bb.width() == 0.0 && bb.height() == 0.0 {
            self.scale = 1.0;
        }
        self.center = bb.center();
    }
}
