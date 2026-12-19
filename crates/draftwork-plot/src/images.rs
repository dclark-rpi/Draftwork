// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Image files of the raster images of a drawing, decoded once and shared by the
//! screen and the plots.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// A decoded image: RGBA pixels, row 0 at the top.
pub type Pixels = Arc<image::RgbaImage>;

/// Images larger than this (on their longest side) are reduced when loaded.
pub const MAX_SIDE: u32 = 4096;

type Cache = HashMap<PathBuf, (Option<SystemTime>, Option<Pixels>)>;

fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// The pixels of an image file (cached until the file changes); `None` when it
/// cannot be read.
pub fn load(path: &Path) -> Option<Pixels> {
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    if let Some((m, px)) = cache().lock().ok()?.get(path)
        && *m == modified
    {
        return px.clone();
    }
    let px = decode(path).map(Arc::new);
    if let Ok(mut c) = cache().lock() {
        c.insert(path.to_path_buf(), (modified, px.clone()));
    }
    px
}

/// Width and height in pixels of an image file (read from its header).
pub fn size(path: &Path) -> Option<(u32, u32)> {
    image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok().filter(|(w, h)| *w > 0 && *h > 0)
}

fn decode(path: &Path) -> Option<image::RgbaImage> {
    let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let img = if img.width().max(img.height()) > MAX_SIDE { img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle) } else { img };
    Some(img.to_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_caches() {
        let dir = std::env::temp_dir().join(format!("draftwork_images_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.png");
        image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255])).save(&file).unwrap();
        let a = load(&file).unwrap();
        assert_eq!((a.width(), a.height()), (3, 2));
        assert!(Arc::ptr_eq(&a, &load(&file).unwrap()));
        assert!(load(&dir.join("missing.png")).is_none());
        assert_eq!(size(&file), Some((3, 2)));
    }
}
