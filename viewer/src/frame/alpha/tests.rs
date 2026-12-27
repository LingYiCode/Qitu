// SPDX-License-Identifier: AGPL-3.0-only
mod conversion;

use super::extend;
use crate::frame::{BORDER, Frame, TILE};
use image::{Rgba, RgbaImage};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const WHITE: [u8; 4] = [255; 4];
const CLEAR: [u8; 4] = [0xb5, 0x8d, 0x1a, 0]; // BGRA hidden #1a8db5

// Simulate GPUI's straight-channel texture sample and source-over on white.
fn on_white(left: [u8; 4], right: [u8; 4], t: f32) -> [u8; 3] {
    let sample = |i: usize| (1.0 - t) * f32::from(left[i]) + t * f32::from(right[i]);
    let alpha = sample(3) / 255.0;
    [2, 1, 0].map(|i| (255.0 + alpha * (sample(i) - 255.0)).round() as u8)
}

#[test]
fn white_on_white_stays_white_at_fractional_device_scales() {
    assert_eq!(on_white(CLEAR, WHITE, 0.5), [0xc6, 0xe3, 0xed]);
    assert_eq!(on_white(CLEAR, WHITE, 0.125), [0xe6, 0xf3, 0xf7]);
    let image = RgbaImage::from_fn(2, 1, |x, _| Rgba(if x == 0 { CLEAR } else { WHITE }));
    let frame = Frame::new(image, false, &AtomicBool::new(false)).unwrap();
    let upload = frame.thumbnail();
    let pixels = upload.as_bytes(0).unwrap().as_chunks::<4>().0;
    assert_eq!(pixels, &[[255, 255, 255, 0], WHITE]);
    for t in [0.0, 0.125, 0.5, 0.875, 1.0] {
        assert_eq!(on_white(pixels[0], pixels[1], t), [255; 3]);
    }
}

#[test]
fn weight_visible_neighbors_and_extend_exactly_one_texel_including_corners() {
    let mut image = RgbaImage::from_pixel(5, 4, Rgba(CLEAR));
    image[(1, 0)] = Rgba([255, 0, 0, 255]);
    image[(2, 1)] = Rgba([0, 0, 255, 128]);
    image[(0, 0)] = Rgba([0, 255, 0, 64]);
    let before = image.clone();
    extend(&mut image, || false).unwrap();
    for (old, new) in before.pixels().zip(image.pixels()) {
        assert_eq!(old[3], new[3]);
        if old[3] != 0 {
            assert_eq!(old, new);
        }
    }
    assert_eq!(image[(1, 1)].0, [157, 20, 79, 0]);
    assert_eq!(image[(3, 2)].0, [0, 0, 255, 0]);
    assert_eq!(image[(4, 0)].0, CLEAR);
    assert_eq!(image[(4, 2)].0, CLEAR);
    let once = image.clone();
    extend(&mut image, || false).unwrap();
    assert_eq!(image, once);
}

// Independent scalar oracle. Visit every neighbor of each zero-alpha texel.
fn color(pixels: &[[u8; 4]], width: usize, i: usize, x: usize) -> [u8; 4] {
    let mut sums = [0u32; 3];
    let mut total = 0;
    let mut add = |at: usize, weight: u32| {
        let [b, g, r, a] = pixels[at];
        let scale = weight * u32::from(a);
        total += scale;
        sums[0] += scale * u32::from(b);
        sums[1] += scale * u32::from(g);
        sums[2] += scale * u32::from(r);
    };
    if x > 0 {
        add(i - 1, 2);
    }
    if x + 1 < width {
        add(i + 1, 2);
    }
    let mut side = |at: usize| {
        add(at, 2);
        if x > 0 {
            add(at - 1, 1);
        }
        if x + 1 < width {
            add(at + 1, 1);
        }
    };
    if i >= width {
        side(i - width);
    }
    if i + width < pixels.len() {
        side(i + width);
    }
    if total == 0 {
        return pixels[i];
    }
    let [b, g, r] = sums.map(|s| ((s + total / 2) / total) as u8);
    [b, g, r, 0]
}

fn simple(image: &mut RgbaImage, cancel: &AtomicBool) {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let pixels = image.as_chunks_mut::<4>().0;
    for y in 0..h {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        for x in 0..w {
            let i = y * w + x;
            if pixels[i][3] == 0 {
                pixels[i] = color(pixels, w, i, x);
            }
        }
    }
}

#[test]
fn rows_match_the_scalar_result_for_thin_images_and_partial_blocks() {
    let cancel = AtomicBool::new(false);
    for w in [
        0, 1, 2, 60, 61, 62, 63, 64, 65, 123, 124, 125, 127, 191, 504, 513,
    ] {
        for h in [0, 1, 2, 7, 31] {
            let mut state = 17_u32;
            let mut pixels = RgbaImage::from_fn(w, h, |_, _| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                let mut p = state.to_le_bytes();
                if p[3] < 190 {
                    p[3] = 0;
                }
                Rgba(p)
            });
            let mut expected = pixels.clone();
            simple(&mut expected, &cancel);
            extend(&mut pixels, || false).unwrap();
            assert_eq!(pixels, expected, "{w}x{h}");
        }
    }
}

#[test]
fn every_neighborhood_matches_scalar_weights_across_block_edges() {
    let cancel = AtomicBool::new(false);
    for x in [1, 61, 62, 123, 124] {
        for bits in 0..512_u32 {
            if bits & 16 != 0 {
                continue; // center is transparent
            }
            let mut image = RgbaImage::from_fn(126, 3, |col, y| {
                if col.abs_diff(x) > 1 {
                    return Rgba(CLEAR);
                }
                let bit = y * 3 + col + 1 - x;
                if bits & (1 << bit) == 0 {
                    return Rgba(CLEAR);
                }
                let k = bit as u8;
                Rgba([255 - 19 * k, 30 * k, 15 * k, 1 + 31 * k])
            });
            let mut expected = image.clone();
            simple(&mut expected, &cancel);
            extend(&mut image, || false).unwrap();
            assert_eq!(image, expected, "x={x}, mask={bits:09b}");
        }
    }
}

#[test]
fn uniform_alpha_blocks_ignore_rgb_and_stop_at_the_last_column() {
    for w in [1, 2, 61, 62, 63, 64, 124, 125, 1920] {
        let mut image = RgbaImage::from_fn(w, 10, |x, y| {
            let alpha = [0, 0, 255, 255, 0, 0, 1, 1, 0, 0][y as usize];
            Rgba([x as u8, (x >> 3) as u8, (x ^ y) as u8, alpha])
        });
        let mut expected = image.clone();
        simple(&mut expected, &AtomicBool::new(false));
        extend(&mut image, || false).unwrap();
        assert_eq!(image, expected, "w={w}");
    }
}

#[test]
fn four_overlapping_tiles_share_the_same_colors_at_their_join() {
    let w = 5 * TILE + 16;
    let mut image = RgbaImage::from_pixel(w, 1024, Rgba(CLEAR));
    image[(TILE, TILE)] = Rgba(WHITE);
    let frame = Frame::new(image, true, &AtomicBool::new(false)).unwrap();
    for (x, y) in [(0, 0), (TILE, 0), (0, TILE), (TILE, TILE)] {
        let part = frame.parts.iter().find(|p| p.x == x && p.y == y).unwrap();
        let pixels = part.image.as_bytes(0).unwrap().as_chunks::<4>().0;
        let left = x.saturating_sub(BORDER);
        let top = y.saturating_sub(BORDER);
        let stride = (x + TILE + BORDER).min(w) - left;
        for j in TILE - 1..=TILE + 1 {
            for i in TILE - 1..=TILE + 1 {
                let alpha = if i == TILE && j == TILE { 255 } else { 0 };
                assert_eq!(
                    pixels[((j - top) * stride + i - left) as usize],
                    [255, 255, 255, alpha]
                );
            }
        }
    }
}

#[test]
fn cancelled_uploads_never_publish_a_partial_frame() {
    let cancelled = AtomicBool::new(true);
    assert!(Frame::new(RgbaImage::new(2, 1), false, &cancelled).is_none());
    let mut image = RgbaImage::from_pixel(192, 64, Rgba(CLEAR));
    let mut checks = 0;
    assert!(
        extend(&mut image, || {
            checks += 1;
            checks >= 5
        })
        .is_none()
    );
    assert_eq!(checks, 5);
}

fn measure(label: &str, w: u32, h: u32, sample: impl Fn(u32, u32) -> [u8; 4]) {
    let mut scalar = RgbaImage::from_fn(w, h, |x, y| Rgba(sample(x, y)));
    let mut masked = scalar.clone();
    let mut samples: [Vec<Duration>; 2] = Default::default();
    let cancel = AtomicBool::new(false);
    // RGB under zero alpha never contributes to a neighbor. Reuse the same
    // planes so allocations and input generation stay outside the timing.
    for turn in 0..5 {
        for k in [turn % 2, 1 - turn % 2] {
            let start = Instant::now();
            if k == 0 {
                simple(&mut scalar, &cancel);
            } else {
                extend(&mut masked, || cancel.load(Ordering::Relaxed)).unwrap();
            }
            samples[k].push(start.elapsed());
        }
        assert!(scalar.as_raw() == masked.as_raw(), "{label}");
    }
    for times in &mut samples {
        times.sort_unstable();
    }
    println!(
        "{label} {w}×{h} 上传前扩色 5 轮中位数 逐像素 {:.2?} 行掩码 {:.2?}",
        samples[0][2], samples[1][2]
    );
}

#[test]
#[ignore = "cargo test --release --locked --bin Qitu benchmark_alpha_edges -- --ignored --nocapture"]
fn benchmark_alpha_edges() {
    measure("不透明缩略图", 256, 256, |_, _| WHITE);
    measure("不透明大图", 4000, 2500, |_, _| WHITE);
    for (w, h) in [(960, 720), (4096, 4096)] {
        measure("透明图", w, h, |x, y| {
            if (w / 4..3 * w / 4).contains(&x) && (h / 4..3 * h / 4).contains(&y) {
                WHITE
            } else {
                CLEAR
            }
        });
    }
    measure("全透明帧", 1920, 1080, |_, _| CLEAR);
    measure("间断斜线帧", 1920, 1080, |x, y| {
        if y.is_multiple_of(2) && x == y * 16 / 9 {
            WHITE
        } else {
            CLEAR
        }
    });
    // At most eight transparent neighbors per visible pixel. This pattern
    // makes all 8/9 transparent pixels candidates for the color calculation.
    measure("密集网点帧", 1920, 1080, |x, y| {
        if x % 3 == 1 && y % 3 == 1 {
            WHITE
        } else {
            CLEAR
        }
    });
    measure("异色棋盘帧", 1920, 1080, |x, y| {
        if (x + y).is_multiple_of(2) {
            [x as u8, y as u8, (x ^ y) as u8, 255]
        } else {
            CLEAR
        }
    });
}
