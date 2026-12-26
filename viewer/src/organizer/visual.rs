// SPDX-License-Identifier: AGPL-3.0-only
use image::{RgbaImage, imageops};
use std::sync::LazyLock;

pub type Point = [f32; 3];

pub fn rgb(hex: &str) -> Option<Point> {
    static CHANNELS: LazyLock<[f32; 256]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let v = i as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    // Decode and validate all six ASCII digits together. Invalid bytes
    // contribute 0xff to the mask and never reach the channel lookup.
    const DIGIT: [u8; 256] = {
        let mut digits = [u8::MAX; 256];
        let mut i = 0;
        while i < 16 {
            digits[b"0123456789abcdef"[i] as usize] = i as u8;
            digits[b"0123456789ABCDEF"[i] as usize] = i as u8;
            i += 1;
        }
        digits
    };
    let &[b'#', a, b, c, d, e, f] = hex.as_bytes() else {
        return None;
    };
    let [a, b, c, d, e, f] = [a, b, c, d, e, f].map(|v| DIGIT[v as usize]);
    if a | b | c | d | e | f == u8::MAX {
        return None;
    }
    let channels = &*CHANNELS;
    let [r, g, b] = [a << 4 | b, c << 4 | d, e << 4 | f].map(|i| channels[i as usize]);
    // Oklab scaled to the 0..100 range used by saved color filters.
    let l = (0.41222146 * r + 0.53633255 * g + 0.051445995 * b).cbrt();
    let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
    let s = (0.08830246 * r + 0.28171885 * g + 0.6299787 * b).cbrt();
    Some([
        100.0 * (0.21045426 * l + 0.7936178 * m - 0.004072047 * s),
        100.0 * (1.9779985 * l - 2.4285922 * m + 0.4505937 * s),
        100.0 * (0.025904037 * l + 0.78277177 * m - 0.80867577 * s),
    ])
}
pub fn distance(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

pub fn analyze(image: &RgbaImage) -> (Vec<String>, String) {
    let sample = imageops::resize(image, 48, 48, imageops::FilterType::Triangle);
    let mut bins = vec![[0u32; 4]; 4096];
    let mut keys = Vec::new();
    for p in sample.pixels() {
        let [r, g, b, a] = p.0.map(usize::from);
        if a < 100 {
            continue;
        }
        let key = (r >> 4) * 256 + (g >> 4) * 16 + (b >> 4);
        let bin = &mut bins[key];
        if bin[0] == 0 {
            keys.push(key);
        }
        bin[0] += 1;
        bin[1] += r as u32;
        bin[2] += g as u32;
        bin[3] += b as u32;
    }
    keys.sort_by_key(|i| std::cmp::Reverse(bins[*i][0]));
    let mut palette = Vec::new();
    let mut selected = Vec::new();
    for key in keys {
        let [n, r, g, b] = bins[key];
        let [r, g, b] = [r, g, b].map(|v| (v + n / 2) / n);
        let hex = format!("#{r:02x}{g:02x}{b:02x}");
        let point = rgb(&hex).unwrap();
        if !selected.iter().any(|&other| distance(other, point) < 65.0) {
            selected.push(point);
            palette.push(hex);
            if palette.len() == 6 {
                break;
            }
        }
    }
    let sample = imageops::resize(image, 9, 8, imageops::FilterType::Triangle);
    let mut hash = 0u64;
    for y in 0..8 {
        let light = |x| {
            let [r, g, b, _] = sample[(x, y)].0.map(u32::from);
            r * 299 + g * 587 + b * 114
        };
        for x in 0..8 {
            hash = (hash << 1) | u64::from(light(x) > light(x + 1));
        }
    }
    (palette, format!("{hash:016x}"))
}
