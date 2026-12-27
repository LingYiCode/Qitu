// SPDX-License-Identifier: AGPL-3.0-only
//! Split large frames off the UI thread. Only visible tiles reach the D3D atlas.
use gpui::{
    App, Bounds, ContentMask, Div, Pixels, RenderImage, Window, canvas, div, point, prelude::*, px,
};
use qitu_view::decode::Picture;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
mod alpha;
#[path = "tiles.rs"]
mod tiles;
use tiles::{BORDER, TILE};

/// Draw the underlay once per image, before any tiles. None preserves the
/// existing surface without adding quads to the default rendering path.
#[derive(Clone, Copy)]
pub struct Backdrop {
    pub base: u32,
    pub checker: Option<u32>,
}

impl Backdrop {
    pub fn paint(self, bounds: Bounds<Pixels>, radius: Pixels, window: &mut Window) {
        if bounds.is_empty() || !window.content_mask().bounds.intersects(&bounds) {
            return;
        }
        let radius = radius.min(bounds.size.width.min(bounds.size.height) * 0.5);
        window.paint_quad(gpui::fill(bounds, gpui::rgb(self.base)).corner_radii(radius));
        if let Some(color) = self.checker {
            // Both D3D11 and WGPU measure checkerboard cells in device pixels.
            let cell = (8. * window.scale_factor()).round().max(1.);
            let pattern = gpui::checkerboard(gpui::rgb(color), cell);
            window.paint_quad(gpui::fill(bounds, pattern).corner_radii(radius));
        }
    }
}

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
    fn prepare(picture: &mut Picture, cancel: &AtomicBool) -> Option<()> {
        // The upload copy is still contiguous here, including across tile seams.
        if picture.needs_alpha_edges {
            alpha::extend(&mut picture.bgra, || cancel.load(Ordering::Relaxed))
        } else {
            (!cancel.load(Ordering::Relaxed)).then_some(())
        }
    }

    pub fn from_picture(
        mut picture: Picture,
        full: bool,
        cancel: &AtomicBool,
    ) -> Option<(Arc<Self>, u32, u32)> {
        Self::prepare(&mut picture, cancel)?;
        let (width, height) = picture.bgra.dimensions();
        let parts = tiles::split(picture.bgra, full, cancel, |x, y, buffer| Piece {
            x,
            y,
            image: Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])),
        })?;
        let frame = Arc::new(Self {
            width,
            height,
            parts,
        });
        Some((frame, picture.width, picture.height))
    }

    #[cfg(test)]
    pub fn new(bgra: image::RgbaImage, full: bool, cancel: &AtomicBool) -> Option<Arc<Self>> {
        let (width, height) = bgra.dimensions();
        let picture = Picture {
            bgra,
            width,
            height,
            needs_alpha_edges: true,
        };
        Self::from_picture(picture, full, cancel).map(|(frame, _, _)| frame)
    }

    pub fn thumbnail(&self) -> Arc<RenderImage> {
        self.parts[0].image.clone()
    }

    pub fn release(&self, cx: &mut App, mut window: Option<&mut Window>) {
        for piece in &self.parts {
            cx.drop_image(piece.image.clone(), window.as_deref_mut());
        }
    }

    pub fn draw(self: Arc<Self>, rect: Bounds<f32>, background: Option<Backdrop>) -> Div {
        // Keep a single layout box: independent flex layout would snap each tile
        // in logical pixels before the DPI transform, causing seams at 125%.
        div().absolute().inset_0().child(
            canvas(
                |_, _, _| (),
                move |area, _, window, _| self.paint(rect, area, background, window),
            )
            .size_full(),
        )
    }

    fn paint(
        &self,
        rect: Bounds<f32>,
        area: Bounds<Pixels>,
        background: Option<Backdrop>,
        window: &mut Window,
    ) {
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
        if let Some(background) = background {
            let bounds = Bounds::from_corners(map(0, 0), map(self.width, self.height));
            background.paint(bounds, px(0.), window);
        }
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
