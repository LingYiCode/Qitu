// SPDX-License-Identifier: AGPL-3.0-only
//! GPUI samples straight BGRA before blending. Arbitrary RGB hidden under
//! zero alpha can otherwise show up at fractional zoom and display scales.
use image::RgbaImage;

#[cfg(test)]
mod tests;

// Reduce whole pixels with bitwise operations so the compiler can vectorize
// the common opaque and empty spans. RGB differences are irrelevant here.
fn visible(row: &[[u8; 4]]) -> u64 {
    let first = u32::from_le_bytes(row[0]);
    let diff = row
        .iter()
        .fold(0, |bits, &p| bits | (first ^ u32::from_le_bytes(p)));
    if diff >> 24 == 0 {
        if row[0][3] == 0 {
            return 0;
        }
        return u64::MAX >> (64 - row.len());
    }
    row.iter()
        .rev()
        .fold(0, |bits, p| (bits << 1) | u64::from(p[3] != 0))
}

// One bit per visible neighbor in row-major order in the 3x3 footprint.
// Border padding in the masks guarantees every set bit is inside the image.
fn color(pixels: &[[u8; 4]], width: usize, i: usize, mut mask: u64) -> [u8; 4] {
    let sample = |bit: u32| {
        let k = bit as usize;
        pixels[i + (k / 3) * width + k % 3 - (width + 1)]
    };
    if mask.is_power_of_two() {
        let [b, g, r, _] = sample(mask.trailing_zeros());
        return [b, g, r, 0];
    }
    let mut sums = [0u32; 3];
    let mut total = 0;
    while mask != 0 {
        let bit = mask.trailing_zeros();
        mask &= mask - 1;
        let [b, g, r, a] = sample(bit);
        // Odd positions are axial neighbors. Give them double the diagonal
        // weight and scale both by alpha so faint colors do not dominate.
        let scale = u32::from(a) * (1 + (bit & 1));
        total += scale;
        sums[0] += scale * u32::from(b);
        sums[1] += scale * u32::from(g);
        sums[2] += scale * u32::from(r);
    }
    let [b, g, r] = sums.map(|s| ((s + total / 2) / total) as u8);
    [b, g, r, 0]
}

pub(super) fn extend(image: &mut RgbaImage, mut cancelled: impl FnMut() -> bool) -> Option<()> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if cancelled() {
        return None;
    }
    if w == 0 || h == 0 {
        return Some(());
    }
    let pixels = &mut image.as_chunks_mut::<4>().0[..w * h];
    // Read rows in memory order. Keep two rows of visibility bits (496
    // bytes at 1920 px), including one neighboring column on each side.
    const SPAN: usize = 62;
    let mut previous = vec![[0u64; 2]; w.div_ceil(SPAN)];
    for y in 0..=h {
        if cancelled() {
            return None;
        }
        for (j, state) in previous.iter_mut().enumerate() {
            let x = j * SPAN;
            let len = SPAN.min(w - x);
            let below = if y == h {
                0
            } else {
                let start = y * w + x.saturating_sub(1);
                let end = y * w + (x + len + 1).min(w);
                visible(&pixels[start..end]) << usize::from(x == 0)
            };
            let [above, here] = *state;
            *state = [here, below];
            if y == 0 {
                continue;
            }
            // Only zero-alpha texels with a visible neighbor need RGB.
            // Recolored texels keep alpha zero and never propagate further.
            let columns = above | here | below;
            let owned = ((1u64 << len) - 1) << 1;
            let mut edges = (columns | columns << 1 | columns >> 1) & !here & owned;
            while edges != 0 {
                let offset = edges.trailing_zeros() - 1;
                edges &= edges - 1;
                let mask = ((above >> offset) & 7)
                    | (((here >> offset) & 7) << 3)
                    | (((below >> offset) & 7) << 6);
                let i = (y - 1) * w + x + offset as usize;
                pixels[i] = color(pixels, w, i, mask);
            }
        }
    }
    (!cancelled()).then_some(())
}
