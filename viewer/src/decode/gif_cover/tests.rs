// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::decode::{finish, load_bytes, tests::Input};
use image::{GenericImageView, ImageFormat, metadata::Orientation};
use std::{
    borrow::Cow,
    io::{self, BufReader, Cursor},
    sync::Arc,
    time::Instant,
};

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

// Former full-canvas decoder. Keep this oracle out of the production binary.
fn reference(data: &[u8], edge: u32) -> Picture {
    let image = image::load_from_memory_with_format(data, ImageFormat::Gif).unwrap();
    let dimensions = image.dimensions();
    finish(
        image,
        dimensions,
        Orientation::NoTransforms,
        edge,
        false,
        &AtomicBool::new(false),
    )
    .unwrap()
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
                            actual.bgra, expected.bgra,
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
    let expected = reference(&boundary, 14).bgra;
    // Both axes of output (6,6) include source coordinate 8. Rounding
    // shared integer boundaries would discard this pixel from that cell.
    assert_eq!(expected[(6, 6)][3], 64);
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
                reference(&data, edge).bgra,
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
        assert_eq!(picture.bgra[(0, 0)], Rgba([0; 4]));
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
    assert_eq!(actual.bgra, reference(&data, 8).bgra);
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
                        decode(data.as_slice(), edge, &cancel).unwrap()
                    };
                    samples[k].push(start.elapsed());
                    if let Some(previous) = &expected {
                        assert_eq!(&cover.bgra, previous);
                    } else {
                        expected = Some(cover.bgra);
                    }
                }
            }
            let [before, after] = samples.map(|mut times| {
                times.sort_unstable();
                times[times.len() / 2]
            });
            eprintln!(
                "GIF 4096², patch {width}×{height}, edge {edge}, 5 alternating rounds, median decode {before:?} -> {after:?}"
            );
        }
    }
}
