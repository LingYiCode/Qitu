// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::decode::{load_bytes, tests::Input};
use image::{ImageFormat, imageops};
use std::{
    borrow::Cow,
    io::{self, BufReader, Cursor},
    sync::Arc,
    time::Instant,
};

mod benchmark;

fn indexed(
    canvas: (u16, u16),
    (left, top, width, height): (u16, u16, u16, u16),
    transparent: Option<u8>,
    indices: &[u8],
) -> Vec<u8> {
    let palette = [255, 255, 255, 26, 141, 181, 255, 0, 0, 0, 0, 0];
    let mut data = Vec::new();
    let mut encoder = gif::Encoder::new(&mut data, canvas.0, canvas.1, &palette).unwrap();
    encoder
        .write_frame(&gif::Frame {
            left,
            top,
            width,
            height,
            transparent,
            buffer: Cow::Borrowed(indices),
            ..Default::default()
        })
        .unwrap();
    drop(encoder);
    data
}

#[test]
fn white_edges_ignore_transparent_blue_and_the_clear_canvas() {
    let cancel = AtomicBool::new(false);
    for (left, row, transparent, old) in [
        (0, &[0, 1][..], Some(1), [141, 198, 218, 128]),
        (1, &[0][..], None, [128, 128, 128, 128]),
    ] {
        let data = indexed((2, 1), (left, 0, row.len() as u16, 1), transparent, row);
        let src = image::load_from_memory_with_format(&data, ImageFormat::Gif)
            .unwrap()
            .into_rgba8();
        assert_eq!(imageops::thumbnail(&src, 1, 1)[(0, 0)].0, old);
        let result = decode(data.as_slice(), 1, &cancel).unwrap();
        assert_eq!(result.bgra[(0, 0)].0, [255, 255, 255, 128]);
        assert_eq!(result.bgra, reference(&data, 1));
    }
}

#[test]
fn entirely_clear_cells_keep_hidden_rgb_while_mixed_cells_use_visible_colors() {
    let cancel = AtomicBool::new(false);
    for (left, row, expected) in [
        (0, &[1, 1, 1, 1][..], [181, 141, 26, 0]),
        (2, &[1, 1][..], [91, 71, 13, 0]),
        (0, &[0, 1, 2, 1][..], [128, 128, 255, 128]),
        (2, &[0, 2][..], [128, 128, 255, 128]),
        (5, &[0, 2][..], [0; 4]),
    ] {
        let data = indexed((4, 1), (left, 0, row.len() as u16, 1), Some(1), row);
        let result = decode(data.as_slice(), 1, &cancel).unwrap();
        assert_eq!(result.bgra[(0, 0)].0, expected);
        assert_eq!(result.bgra, reference(&data, 1));
    }
}

#[test]
fn opaque_covers_stay_byte_exact_and_weighted_gifs_match_equivalent_pngs() {
    let cancel = Arc::new(AtomicBool::new(false));
    let indices: Vec<_> = (0..(91 * 41)).map(|i| ((i + i / 11) % 4) as u8).collect();
    for transparent in [None, Some(1)] {
        let data = indexed((91, 41), (0, 0, 91, 41), transparent, &indices);
        let src = image::load_from_memory_with_format(&data, ImageFormat::Gif)
            .unwrap()
            .into_rgba8();
        let mut png = Cursor::new(Vec::new());
        src.write_to(&mut png, ImageFormat::Png).unwrap();
        for edge in [1, 3, 17, 45, 51, 89, 91] {
            let gif = decode(data.as_slice(), edge, &cancel).unwrap();
            let rgba = load_bytes(png.get_ref().clone(), edge, &cancel).unwrap();
            assert_eq!(gif.bgra, reference(&data, edge));
            assert_eq!(gif.bgra, rgba.bgra);
            if transparent.is_none() {
                let (w, h) = gif.bgra.dimensions();
                let mut old = imageops::thumbnail(&src, w, h);
                for p in old.pixels_mut() {
                    p.0.swap(0, 2);
                }
                assert_eq!(gif.bgra, old);
            }
        }
    }
}

#[test]
fn pairs_and_squares_match_full_canvas_for_every_four_color_combination() {
    // Each two-column cell contains four base-4 digits. Its top row
    // cycles through all 16 ordered pairs before the lower row changes.
    let mut grid = [0u8; 1024];
    for i in 0..256 {
        let [a, b, c, d] = [0, 2, 4, 6].map(|shift| ((i >> shift) & 3) as u8);
        grid[2 * i..2 * i + 2].copy_from_slice(&[a, b]);
        grid[512 + 2 * i..514 + 2 * i].copy_from_slice(&[c, d]);
    }
    let cancel = AtomicBool::new(false);
    for transparent in [None, Some(1), Some(3)] {
        for (width, height, edge) in [(512, 2, 256), (32, 1, 16), (1, 32, 16)] {
            let data = indexed(
                (width, height),
                (0, 0, width, height),
                transparent,
                &grid[..usize::from(width * height)],
            );
            let actual = decode(data.as_slice(), edge, &cancel).unwrap();
            assert_eq!(actual.bgra, reference(&data, edge));
        }
    }
}

#[test]
fn fractional_scale_keeps_clear_margins_outside_a_partial_cell() {
    let cancel = AtomicBool::new(false);
    // 8 → 5 has the same mix of narrow and wide cells as 2048 → 1280.
    for patch in [(1, 0, 7, 8), (0, 1, 8, 7), (1, 1, 7, 7), (4, 4, 1, 2)] {
        let len = usize::from(patch.2 * patch.3);
        let indices: Vec<_> = (0..len).map(|i| (i % 4) as u8).collect();
        for transparent in [None, Some(0), Some(1)] {
            let data = indexed((8, 8), patch, transparent, &indices);
            let actual = decode(data.as_slice(), 5, &cancel).unwrap();
            assert_eq!(
                actual.bgra,
                reference(&data, 5),
                "{patch:?} {transparent:?}"
            );
        }
    }
}

#[test]
fn compact_and_wide_cells_match_at_channel_boundaries() {
    let cancel = AtomicBool::new(false);
    for (width, height) in [(1, 255), (16, 16), (1, 257), (258, 1), (16, 17)] {
        let samples = u32::from(width) * u32::from(height);
        let data = indexed(
            (width, height),
            (0, 0, width, height),
            Some(1),
            &vec![0; samples as usize],
        );
        let mut cover = read_cover(data.as_slice(), &cancel).unwrap();
        // Index 255 lies beyond this palette. Its clear black must not
        // replace the nonzero hidden RGB at the transparent index.
        for pattern in [&[0][..], &[1], &[1, 255], &[2, 3], &[0, 1, 2, 3, 255]] {
            let mut wide = Cell::default();
            for (i, index) in cover.indices.iter_mut().enumerate() {
                *index = pattern[i % pattern.len()];
                wide.add(cover.colors[usize::from(*index)]);
            }
            let image = cover.thumbnail(1, 1, &cancel).unwrap();
            assert_eq!(
                image[(0, 0)],
                wide.average(samples),
                "{samples} {pattern:?}"
            );
        }
    }
}

#[test]
fn single_cell_covers_do_not_overflow_at_twenty_megapixels() {
    let pixels = 20_000_000u64;
    let mut cell = Cell {
        visible: pixels - 1,
        color: [255 * (pixels - 1); 3],
        ..Cell::default()
    };
    cell.add(Rgba([255; 4]));
    assert_eq!(cell.average(pixels as u32), Rgba([255; 4]));
}

fn sample(
    canvas: (u16, u16),
    (left, top, width, height): (u16, u16, u16, u16),
    interlaced: bool,
    local: bool,
    metadata: &[u8],
) -> Vec<u8> {
    // The transparent entry intentionally has nonzero RGB.
    let palette = [21, 41, 61, 71, 91, 111, 121, 141, 161, 171, 191, 211];
    let mut data = vec![];
    let mut encoder = gif::Encoder::new(&mut data, canvas.0, canvas.1, &palette).unwrap();
    if !metadata.is_empty() {
        for header in [b"ICCRGBG1012", b"XMP DataXMP"] {
            encoder
                .write_raw_extension(gif::AnyExtension(0xff), &[header, metadata])
                .unwrap();
        }
    }
    let mut local_palette = palette;
    local_palette.reverse();
    let n = usize::from(width) * usize::from(height);
    let indices: Vec<_> = (0..n).map(|i| ((i + i / 5 + i / 13) % 4) as u8).collect();
    encoder
        .write_frame(&gif::Frame {
            top,
            left,
            width,
            height,
            interlaced,
            transparent: Some(1),
            palette: local.then(|| local_palette.to_vec()),
            buffer: Cow::Owned(indices),
            ..Default::default()
        })
        .unwrap();
    drop(encoder);
    data
}

// Independent full-canvas oracle. Let image decode offsets, interlacing,
// palette and alpha. Use its original thumbnail for coverage and hidden
// color, and floating point source weights for visible RGB.
fn reference(data: &[u8], edge: u32) -> RgbaImage {
    let src = image::load_from_memory_with_format(data, ImageFormat::Gif)
        .unwrap()
        .into_rgba8();
    let longest = src.width().max(src.height());
    let fit = |v| {
        (f64::from(v) * f64::from(edge) / f64::from(longest))
            .round()
            .max(1.) as u32
    };
    let mut result = if longest > edge {
        let (w, h) = (fit(src.width()), fit(src.height()));
        let dx = src.width() as f32 / w as f32;
        let dy = src.height() as f32 / h as f32;
        let mut result = imageops::thumbnail(&src, w, h);
        for (x, y, p) in result.enumerate_pixels_mut() {
            let left = x as f32 * dx;
            let top = y as f32 * dy;
            let mut sums = [0.; 3];
            let mut weight = 0.;
            for j in top.ceil() as u32..((top + dy).ceil() as u32).min(src.height()) {
                for i in left.ceil() as u32..((left + dx).ceil() as u32).min(src.width()) {
                    let rgba = src[(i, j)].0;
                    weight += f64::from(rgba[3]);
                    for (sum, value) in sums.iter_mut().zip(rgba) {
                        *sum += f64::from(value) * f64::from(rgba[3]);
                    }
                }
            }
            if weight > 0. {
                for (v, sum) in p.0.iter_mut().zip(sums) {
                    *v = (sum / weight).round() as u8;
                }
            }
        }
        result
    } else {
        src
    };
    for p in result.pixels_mut() {
        p.0.swap(0, 2);
    }
    result
}

#[test]
fn indexed_covers_match_image_for_transparency_local_colors_interlace_and_clipping() {
    let cancel = Arc::new(AtomicBool::new(false));
    for patch in [
        (0, 0, 11, 13),
        (0, 1, 11, 8),
        (3, 2, 4, 5),
        (4, 6, 13, 15),
        (12, 14, 1, 1),
    ] {
        for interlaced in [false, true] {
            for local in [false, true] {
                let data = sample((11, 13), patch, interlaced, local, &[]);
                let file = Input::new(&data);
                for edge in [1, 3, 7, 12, 13, 512] {
                    let expected = reference(&data, edge);
                    let buffered = BufReader::with_capacity(3, Cursor::new(&data));
                    for actual in [
                        decode(buffered, edge, &cancel).unwrap(),
                        file.load(edge).unwrap(),
                        load_bytes(data.clone(), edge, &cancel).unwrap(),
                    ] {
                        assert_eq!((actual.width, actual.height), (11, 13));
                        assert_eq!(
                            actual.bgra, expected,
                            "{patch:?} {local} {interlaced} {edge}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn clipped_cells_match_image_at_fractional_boundaries_and_interlaced_edges() {
    let cancel = AtomicBool::new(false);
    let boundary = sample((16, 16), (8, 8, 1, 1), false, false, &[]);
    let expected = reference(&boundary, 14);
    // Both axes of output (6,6) include source coordinate 8. Rounding
    // shared integer boundaries would discard this pixel from that cell.
    assert_eq!(expected[(6, 6)].0, [61, 41, 21, 64]);
    assert_eq!(
        decode(boundary.as_slice(), 14, &cancel).unwrap().bgra,
        expected
    );

    for (width, height) in [(1, 47), (22, 20), (24, 25), (37, 49), (91, 41), (127, 8)] {
        let patch = (width / 3, height / 2, width / 2 + 1, height + 1);
        let data = sample((width, height), patch, true, true, &[]);
        for edge in 2..u32::from(width.max(height)) {
            let actual = decode(data.as_slice(), edge, &cancel).unwrap();
            assert_eq!(
                actual.bgra,
                reference(&data, edge),
                "{width}×{height} -> {edge}"
            );
        }
    }
    let cover = read_cover(boundary.as_slice(), &cancel).unwrap();
    cancel.store(true, Ordering::Relaxed);
    assert_eq!(
        cover.thumbnail(14, 14, &cancel).unwrap_err(),
        Failure::Cancelled
    );
}

#[test]
fn a_sparse_cover_keeps_the_logical_canvas_at_the_pixel_and_side_limits() {
    let cancel = AtomicBool::new(false);
    for (width, height) in [(5000, 4000), (16384, 1)] {
        let data = sample(
            (width, height),
            (width - 1, height - 1, 1, 1),
            false,
            false,
            &[],
        );
        let picture = decode(data.as_slice(), 1, &cancel).unwrap();
        assert_eq!(
            (picture.width, picture.height),
            (u32::from(width), u32::from(height))
        );
        // One visible pixel still determines RGB even if the final 8-bit
        // alpha rounds down to zero, matching the RGBA8 downsampler.
        assert_eq!(picture.bgra[(0, 0)], Rgba([61, 41, 21, 0]));
    }
}

#[test]
fn cover_skips_large_extensions_and_cancels_between_blocks() {
    struct CancelOnRead<'a>(&'a AtomicBool, &'a [u8]);
    impl Read for CancelOnRead<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.store(true, Ordering::Relaxed);
            self.1.read(buf)
        }
    }
    let data = sample(
        (19, 23),
        (3, 1, 8, 17),
        true,
        true,
        &vec![42; 1024 * 1024 + 129],
    );
    let cancel = AtomicBool::new(false);
    let actual = decode(Cursor::new(&data), 8, &cancel).unwrap();
    assert_eq!(actual.bgra, reference(&data, 8));
    let interrupted = BufReader::new(CancelOnRead(&cancel, &data));
    assert_eq!(
        decode(interrupted, 8, &cancel).unwrap_err(),
        Failure::Cancelled
    );
}

#[test]
fn reject_bad_canvas_oversized_patch_and_truncated_pixels_before_display() {
    let data = sample((11, 13), (1, 2, 7, 9), false, false, &[]);
    let cancel = AtomicBool::new(false);
    let failure = |bytes: &[u8]| decode(bytes, 256, &cancel).unwrap_err();
    for (w, h, reason) in [
        (0_u16, 1_u16, Failure::Corrupt),
        (16385, 1, Failure::TooLarge),
        (5000, 4001, Failure::TooLarge),
    ] {
        let mut bad = data.clone();
        bad[6..8].copy_from_slice(&w.to_le_bytes());
        bad[8..10].copy_from_slice(&h.to_le_bytes());
        assert_eq!(failure(&bad), reason);
    }
    let frame = data.iter().position(|&b| b == 0x2c).unwrap();
    let mut bad = data.clone();
    bad[frame + 5..frame + 9].fill(255);
    assert_eq!(failure(&bad), Failure::TooLarge);
    assert_eq!(failure(&data[..frame + 13]), Failure::Corrupt);
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_gif_cover -- --ignored --nocapture"]
fn benchmark_gif_cover() {
    let cancel = AtomicBool::new(false);
    for (width, height) in [(4096, 4096), (4095, 4096), (37, 29)] {
        let data = sample(
            (4096, 4096),
            (4096 - width, 4096 - height, width, height),
            false,
            false,
            &[],
        );
        for edge in [512, 1920, 4096] {
            let mut samples = [Vec::new(), Vec::new()];
            for round in 0..5 {
                let mut expected = None;
                for k in [round % 2, 1 - round % 2] {
                    let start = Instant::now();
                    let cover = if k == 0 {
                        reference(&data, edge)
                    } else {
                        decode(data.as_slice(), edge, &cancel).unwrap().bgra
                    };
                    samples[k].push(start.elapsed());
                    if let Some(previous) = &expected {
                        assert_eq!(&cover, previous);
                    } else {
                        expected = Some(cover);
                    }
                }
            }
            let [before, after] = samples.map(|mut times| {
                times.sort_unstable();
                times[times.len() / 2]
            });
            eprintln!(
                "GIF 4096², patch {width}×{height}, edge {edge}, 5 alternating rounds, full-canvas reference {before:?}, indexed decode {after:?}"
            );
        }
    }
}
