// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::decode::{load_bytes, reduced_size};
use image::{
    DynamicImage, ExtendedColorType, ImageBuffer, ImageEncoder, ImageFormat, LumaA, Rgba,
    codecs::png::PngEncoder, imageops,
};
use std::{io::Cursor, sync::Arc, time::Instant};

// Independent oracle for small images. Use the original sampler for alpha
// and fully transparent cells. For visible colors, test each source point
// against the floating bounds and average with unquantized f64 weights.
fn reference(src: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let mut expected = imageops::thumbnail(src, w, h);
    let dx = src.width() as f32 / w as f32;
    let dy = src.height() as f32 / h as f32;
    for (x, y, pixel) in expected.enumerate_pixels_mut() {
        let left = x as f32 * dx;
        let top = y as f32 * dy;
        let mut sums = [0.; 3];
        let mut alpha = 0.;
        for (i, j, p) in src.enumerate_pixels() {
            if (left..left + dx).contains(&(i as f32)) && (top..top + dy).contains(&(j as f32)) {
                let a = f64::from(p[3]);
                alpha += a;
                for (sum, value) in sums.iter_mut().zip(p.0) {
                    *sum += f64::from(value) * a;
                }
            }
        }
        if alpha > 0. {
            for (channel, sum) in pixel.0.iter_mut().zip(sums) {
                *channel = (sum / alpha).round() as u8;
            }
        }
    }
    expected
}

#[test]
fn match_image_grid_and_rounding_for_partial_alpha_odd_ratios_and_thin_strips() {
    let cancel = AtomicBool::new(false);
    for (w, h) in [(1, 9), (15, 1), (16, 16), (17, 13), (23, 29)] {
        let src = RgbaImage::from_fn(w, h, |x, y| {
            let a = [0, 0, 1, 128, 0, 254, 255, 13][((x + 3 * y) % 8) as usize];
            Rgba([(x * 19) as u8, (y * 31) as u8, (x * y) as u8, a])
        });
        // 16 → 14 includes a cell where rounding (i + 1) * step differs.
        for edge in [1, 2, 5, 9, 14, 16, 22, 27] {
            if let Some((tw, th)) = reduced_size(w, h, edge) {
                assert_eq!(
                    thumbnail(src.clone(), tw, th, &cancel).unwrap(),
                    reference(&src, tw, th),
                    "{w}×{h} → {tw}×{th}"
                );
            }
        }
    }
}

#[test]
fn uniform_alpha_preserves_all_channels_and_a_wide_accumulator_does_not_wrap() {
    for a in [0, 1, 128, 255] {
        let src = RgbaImage::from_fn(512, 257, |x, y| Rgba([255, x as u8, y as u8, a]));
        for (w, h) in [(1, 1), (362, 182), (256, 129)] {
            assert_eq!(
                thumbnail(src.clone(), w, h, &AtomicBool::new(false)).unwrap(),
                imageops::thumbnail(&src, w, h)
            );
        }
        assert_eq!(
            thumbnail(src, 3, 2, &AtomicBool::new(true)).unwrap_err(),
            Failure::Cancelled
        );
    }
}

#[test]
fn transparent_blue_under_a_white_box_does_not_tint_png_or_webp_thumbnails() {
    let src = RgbaImage::from_fn(960, 720, |x, y| {
        if (173..346).contains(&x) && (195..526).contains(&y) {
            Rgba([255; 4])
        } else {
            Rgba([26, 141, 181, 0])
        }
    });
    let old = imageops::thumbnail(&src, 512, 384);
    assert_eq!(old[(92, 280)].0, [141, 198, 218, 128]);
    let cancel = Arc::new(AtomicBool::new(false));
    for format in [ImageFormat::Png, ImageFormat::WebP] {
        let mut bytes = Cursor::new(Vec::new());
        src.write_to(&mut bytes, format).unwrap();
        for (edge, x, y, a) in [(512, 92, 280, 128), (256, 46, 140, 64)] {
            let picture = load_bytes(bytes.get_ref().clone(), edge, &cancel).unwrap();
            assert_eq!((picture.width, picture.height), (960, 720));
            assert_eq!(picture.bgra[(x, y)].0, [255, 255, 255, a]);
            assert!(
                picture
                    .bgra
                    .pixels()
                    .all(|p| p[3] == 0 || p.0[..3] == [255; 3])
            );
        }
    }
}

#[test]
fn png_is_scaled_before_exif_rotation_and_channel_conversion() {
    let mut bytes = Vec::new();
    let mut png = PngEncoder::new(&mut bytes);
    let mut exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend([6, 0, 0, 0, 0, 0, 0, 0]);
    png.set_exif_metadata(exif).unwrap();
    let src = RgbaImage::from_fn(4, 2, |x, _| match x {
        0 => Rgba([101, 7, 9, 255]),
        1 => Rgba([1, 3, 7, 0]),
        _ => Rgba([5, 7, 205, 255]),
    });
    png.write_image(src.as_raw(), 4, 2, ExtendedColorType::Rgba8)
        .unwrap();
    let picture = load_bytes(bytes, 2, &Arc::new(AtomicBool::new(false))).unwrap();
    assert_eq!((picture.width, picture.height), (2, 4));
    assert_eq!(picture.bgra.dimensions(), (1, 2));
    assert_eq!(picture.bgra[(0, 0)].0, [9, 7, 101, 128]);
    assert_eq!(picture.bgra[(0, 1)].0, [205, 7, 5, 255]);
}

#[test]
fn other_png_pixel_types_keep_the_image_sampler() {
    for src in [
        DynamicImage::ImageLumaA8(ImageBuffer::from_fn(8, 4, |x, _| {
            LumaA([x as u8, (x * 30) as u8])
        })),
        DynamicImage::ImageRgba16(ImageBuffer::from_fn(8, 4, |x, _| {
            Rgba([x as u16, 42, 333, (x * 8800) as u16])
        })),
    ] {
        let mut bytes = Cursor::new(Vec::new());
        src.write_to(&mut bytes, ImageFormat::Png).unwrap();
        let picture = load_bytes(bytes.into_inner(), 4, &Arc::new(AtomicBool::new(false))).unwrap();
        let mut expected = src.thumbnail_exact(4, 2).into_rgba8();
        for p in expected.pixels_mut() {
            p.0.swap(0, 2);
        }
        assert_eq!(picture.bgra, expected);
    }
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_alpha_scale -- --ignored --nocapture"]
fn benchmark_alpha_scale() {
    let cancel = AtomicBool::new(false);
    let limit = RgbaImage::from_pixel(5000, 4000, Rgba([255; 4]));
    assert_eq!(thumbnail(limit, 1, 1, &cancel).unwrap()[(0, 0)].0, [255; 4]);
    for (w, h, edge) in [
        (512, 384, 256),
        (960, 720, 512),
        (4000, 2500, 512),
        (4000, 2500, 2560),
    ] {
        let (tw, th) = reduced_size(w, h, edge).unwrap();
        for opaque in [true, false] {
            let src = RgbaImage::from_fn(w, h, |x, y| {
                if opaque {
                    Rgba([x as u8, y as u8, (x ^ y) as u8, 255])
                } else if (w / 4..3 * w / 4).contains(&x) && (h / 4..3 * h / 4).contains(&y) {
                    Rgba([251, 137, 43, 1 + (x % 255) as u8])
                } else {
                    Rgba([26, 141, 181, 0])
                }
            });
            let mut times = [Vec::new(), Vec::new()];
            for turn in 0..5 {
                let mut previous = None;
                for k in [turn % 2, 1 - turn % 2] {
                    let input = src.clone();
                    let start = Instant::now();
                    let result = if k == 0 {
                        imageops::thumbnail(&input, tw, th)
                    } else {
                        thumbnail(input, tw, th, &cancel).unwrap()
                    };
                    times[k].push(start.elapsed());
                    if !opaque && k == 1 {
                        assert!(
                            result
                                .pixels()
                                .all(|p| p[3] == 0 || p.0[..3] == [251, 137, 43])
                        );
                    }
                    let planes = if opaque {
                        result.into_raw()
                    } else {
                        result.pixels().map(|p| p[3]).collect()
                    };
                    if let Some(old) = &previous {
                        assert!(old == &planes);
                    }
                    previous = Some(planes);
                }
            }
            let [before, after] = times.map(|mut v| {
                v.sort_unstable();
                v[2]
            });
            println!(
                "{w}×{h} → {tw}×{th}, opaque={opaque}, 5 alternating rounds, median box filter {before:?} → {after:?}"
            );
        }
    }
}
