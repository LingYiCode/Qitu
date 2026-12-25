// SPDX-License-Identifier: AGPL-3.0-only
use image::RgbaImage;
use std::sync::atomic::{AtomicBool, Ordering};

// GPUI packs textures up to 512² in its D3D atlas. Neighboring tiles overlap
// so bilinear filtering at fractional zoom never samples outside the image.
pub const BORDER: u32 = 4;
pub const TILE: u32 = 512 - BORDER * 2;

pub fn split<T>(
    raw: RgbaImage,
    full: bool,
    cancel: &AtomicBool,
    mut make: impl FnMut(u32, u32, RgbaImage) -> T,
) -> Option<Vec<T>> {
    let (width, height) = raw.dimensions();
    if !full || width * height <= 2_560_000 {
        return Some(vec![make(0, 0, raw)]);
    }
    let mut parts = Vec::new();
    let mut source = raw.into_raw();
    // Bottom-right first: release each completed strip of the source before
    // allocating the next one. The row above still needs BORDER pixels below it.
    for y in (0..height).step_by(TILE as usize).rev() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        for x in (0..width).step_by(TILE as usize).rev() {
            let (left, top) = (x.saturating_sub(BORDER), y.saturating_sub(BORDER));
            let (right, bottom) = (
                (x + TILE + BORDER).min(width),
                (y + TILE + BORDER).min(height),
            );
            let span = ((right - left) * 4) as usize;
            let mut bytes = Vec::with_capacity(span * (bottom - top) as usize);
            for row in top..bottom {
                let from = ((row * width + left) * 4) as usize;
                bytes.extend_from_slice(&source[from..from + span]);
            }
            parts.push(make(
                x,
                y,
                RgbaImage::from_raw(right - left, bottom - top, bytes)?,
            ));
        }
        if y > 0 {
            source.truncate(((y + BORDER) * width * 4) as usize);
            source.shrink_to_fit();
        }
    }
    parts.reverse();
    Some(parts)
}
