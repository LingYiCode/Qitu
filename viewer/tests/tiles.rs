// SPDX-License-Identifier: AGPL-3.0-only
#[path = "../src/tiles.rs"]
mod tiles;

use image::{Rgba, RgbaImage};
use std::sync::atomic::{AtomicBool, Ordering};
use tiles::{BORDER, TILE, split};

#[test]
fn strips_preserve_order_and_every_pixel_including_overlapping_gutters() {
    // Both an exact grid and edges narrower than the shared gutter.
    for (w, h) in [(TILE * 4, TILE * 3), (TILE * 4 + 1, TILE * 3 + 2)] {
        let source = RgbaImage::from_fn(w, h, |x, y| {
            Rgba([x as u8, (x >> 8) as u8, y as u8, (y >> 8) as u8])
        });
        let cancel = AtomicBool::new(false);
        let tiles = split(source.clone(), true, &cancel, |x, y, data| (x, y, data)).unwrap();
        let columns = w.div_ceil(TILE);
        assert_eq!(tiles.len() as u32, columns * h.div_ceil(TILE));
        for (idx, (x, y, data)) in tiles.into_iter().enumerate() {
            assert_eq!(
                (x, y),
                (idx as u32 % columns * TILE, idx as u32 / columns * TILE)
            );
            let left = x.saturating_sub(BORDER);
            let top = y.saturating_sub(BORDER);
            let right = (x + TILE + BORDER).min(w);
            let bottom = (y + TILE + BORDER).min(h);
            assert_eq!(data.dimensions(), (right - left, bottom - top));
            assert!(data.width() <= 512 && data.height() <= 512);
            for row in top..bottom {
                let start = ((row * w + left) * 4) as usize;
                let span = data.width() as usize * 4;
                let dest = (row - top) as usize * span;
                assert_eq!(
                    &data.as_raw()[dest..dest + span],
                    &source.as_raw()[start..start + span]
                );
            }
        }
    }
}

#[test]
fn fitting_images_keep_their_buffer_and_cancelled_splits_return_no_partial_frame() {
    let cancel = AtomicBool::new(false);
    for (full, side) in [(true, 1600), (false, 1601)] {
        let raw = RgbaImage::new(side, side);
        let original = raw.as_raw().as_ptr();
        let output = split(raw, full, &cancel, |x, y, buffer| {
            assert_eq!((x, y), (0, 0));
            buffer
        })
        .unwrap();
        assert_eq!(output.len(), 1);
        assert_eq!(output[0].as_raw().as_ptr(), original);
    }
    let result = split(RgbaImage::new(1601, 1601), true, &cancel, |_, _, _| {
        cancel.store(true, Ordering::Relaxed)
    });
    assert!(result.is_none());
}
