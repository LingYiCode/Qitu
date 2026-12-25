// SPDX-License-Identifier: AGPL-3.0-only
//! Split large frames off the UI thread. Only visible tiles reach the D3D atlas.
use gpui::{
    App, Bounds, ContentMask, Div, Pixels, RenderImage, Window, canvas, div, point, prelude::*, px,
};
use image::RgbaImage;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

// GPUI's D3D atlas packs textures up to 512². The gutter keeps bilinear samples
// inside the source frame at shared edges when the zoom is fractional.
const BORDER: u32 = 4;
const TILE: u32 = 512 - BORDER * 2;

struct Piece {
    x: u32,
    y: u32,
    image: Arc<RenderImage>,
}
pub struct Frame {
    width: u32,
    height: u32,
    parts: Vec<Piece>,
}

impl Frame {
    pub fn new(raw: RgbaImage, full: bool, cancel: &AtomicBool) -> Option<Arc<Self>> {
        let (width, height) = raw.dimensions();
        let mut parts = Vec::new();
        let mut push = |x, y, buffer| {
            parts.push(Piece {
                x,
                y,
                image: Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])),
            })
        };
        if !full || width * height <= 2_560_000 {
            push(0, 0, raw);
        } else {
            for y in (0..height).step_by(TILE as usize) {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                for x in (0..width).step_by(TILE as usize) {
                    let (left, top) = (x.saturating_sub(BORDER), y.saturating_sub(BORDER));
                    let (right, bottom) = (
                        (x + TILE + BORDER).min(width),
                        (y + TILE + BORDER).min(height),
                    );
                    let mut bytes =
                        Vec::with_capacity(((right - left) * (bottom - top) * 4) as usize);
                    for row in top..bottom {
                        let from = ((row * width + left) * 4) as usize;
                        bytes.extend_from_slice(
                            &raw.as_raw()[from..from + ((right - left) * 4) as usize],
                        );
                    }
                    push(
                        x,
                        y,
                        RgbaImage::from_raw(right - left, bottom - top, bytes)?,
                    );
                }
            }
        }
        Some(Arc::new(Self {
            width,
            height,
            parts,
        }))
    }

    pub fn thumbnail(&self) -> Arc<RenderImage> {
        self.parts[0].image.clone()
    }

    pub fn release(&self, cx: &mut App, mut window: Option<&mut Window>) {
        for piece in &self.parts {
            cx.drop_image(piece.image.clone(), window.as_deref_mut());
        }
    }

    pub fn draw(self: Arc<Self>, rect: Bounds<f32>) -> Div {
        // Keep a single layout box: independent flex layout would snap each tile
        // in logical pixels before the DPI transform, causing seams at 125%.
        div().absolute().inset_0().child(
            canvas(
                |_, _, _| (),
                move |area, _, window, _| self.paint(rect, area, window),
            )
            .size_full(),
        )
    }

    fn paint(&self, rect: Bounds<f32>, area: Bounds<Pixels>, window: &mut Window) {
        let dpi = window.scale_factor();
        let step = if self.parts.len() == 1 {
            self.width.max(self.height)
        } else {
            TILE
        };
        let map = |x: u32, y: u32| {
            let axis = |origin: Pixels, offset: f32, span: f32, pos: u32, extent: u32| {
                // Snap the origin once before adding any relative distances.
                // At 125% DPI, a half-pixel origin would otherwise round in
                // different directions across zero while the image is panned.
                let anchor = ((f32::from(origin) + offset) * dpi).round();
                let delta = (span * dpi).round() * pos.min(extent) as f32 / extent as f32;
                px((anchor + delta.round()) / dpi)
            };
            point(
                axis(area.origin.x, rect.origin.x, rect.size.width, x, self.width),
                axis(
                    area.origin.y,
                    rect.origin.y,
                    rect.size.height,
                    y,
                    self.height,
                ),
            )
        };
        for part in &self.parts {
            let (x, y) = (part.x, part.y);
            let bounds = Bounds::from_corners(map(x, y), map(x + step, y + step));
            if !bounds.intersects(&area) {
                continue;
            }
            let expanded = Bounds::from_corners(
                map(x.saturating_sub(BORDER), y.saturating_sub(BORDER)),
                map(x + step + BORDER, y + step + BORDER),
            );
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let _ = window.paint_image(
                    expanded,
                    expanded,
                    Default::default(),
                    part.image.clone(),
                    0,
                    false,
                );
            });
        }
    }
}
