// SPDX-License-Identifier: AGPL-3.0-only
//! Downscale straight RGBA without bleeding hidden RGB into visible pixels.
use super::{Failure, RgbaImage, checked};
use std::{ops::Range, sync::atomic::AtomicBool};

#[cfg(test)]
mod tests;

// Match image 0.25's f32 thumbnail grid, including non-integral ratios.
// Rounding (start + step) can differ from rounding ((i + 1) * step).
fn spans(input: u32, output: u32) -> impl Iterator<Item = Range<usize>> {
    debug_assert!(0 < output && output <= input);
    let step = input as f32 / output as f32;
    (0..output).map(move |i| {
        let start = i as f32 * step;
        let lo = (start.ceil() as u32).min(input - 1);
        let hi = ((start + step).ceil() as u32).min(input);
        lo as usize..hi as usize
    })
}

pub(super) fn thumbnail(
    image: RgbaImage,
    width: u32,
    height: u32,
    cancel: &AtomicBool,
) -> Result<RgbaImage, Failure> {
    checked(cancel)?;
    let (w, h) = image.dimensions();
    let columns: Vec<_> = spans(w, width).collect();
    let stride = w as usize;
    let mut bytes = image.into_raw();
    let pixels = bytes.as_chunks_mut::<4>().0;
    // A downsampled cell always starts at or after its output index, so we
    // can consume the source in place even where adjacent spans overlap.
    let mut dst = 0;
    for rows in spans(h, height) {
        checked(cancel)?;
        for cols in &columns {
            let count = (rows.len() * cols.len()) as u64;
            if count == 1 {
                pixels[dst] = pixels[rows.start * stride + cols.start];
                dst += 1;
                continue;
            }
            // At the 20 MP limit even a single channel can overflow u32.
            // Keep straight hidden RGB only for wholly transparent cells.
            let mut hidden = [0u64; 3];
            let mut weighted = [0u64; 3];
            let mut alpha = 0;
            for y in rows.clone() {
                if rows.len() >= 64 && y.is_multiple_of(64) {
                    checked(cancel)?;
                }
                let base = y * stride;
                for &[r, g, b, a] in &pixels[base + cols.start..base + cols.end] {
                    if a == 0 {
                        hidden[0] += u64::from(r);
                        hidden[1] += u64::from(g);
                        hidden[2] += u64::from(b);
                    } else {
                        let a = u64::from(a);
                        alpha += a;
                        weighted[0] += a * u64::from(r);
                        weighted[1] += a * u64::from(g);
                        weighted[2] += a * u64::from(b);
                    }
                }
            }
            let (rgb, weight) = if alpha == 0 {
                (hidden, count)
            } else {
                (weighted, alpha)
            };
            let [r, g, b] = rgb.map(|v| ((v + weight / 2) / weight) as u8);
            pixels[dst] = [r, g, b, ((alpha + count / 2) / count) as u8];
            dst += 1;
        }
    }
    checked(cancel)?;
    bytes.truncate(dst * 4);
    bytes.shrink_to_fit();
    RgbaImage::from_raw(width, height, bytes).ok_or(Failure::Corrupt)
}
