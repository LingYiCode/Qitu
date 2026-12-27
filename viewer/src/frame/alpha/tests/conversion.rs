// SPDX-License-Identifier: AGPL-3.0-only
use super::{Frame, extend};
use image::{Rgba, RgbaImage};
use qitu_view::decode::Picture;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

// Compare the original swap + unconditional extension with the actual upload
// path. Native JPEG output already arrives in BGRA byte order in both paths.
fn upload(mut image: RgbaImage, native: bool, fast: bool) -> (RgbaImage, Duration, Duration) {
    let cancel = AtomicBool::new(false);
    let (width, height) = image.dimensions();
    let start = Instant::now();
    let mut picture = if fast && !native {
        Picture::from_rgba(image, width, height)
    } else {
        if !native {
            for p in image.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
        }
        Picture {
            bgra: image,
            width,
            height,
            needs_alpha_edges: !native,
        }
    };
    let converted = start.elapsed();
    if fast {
        Frame::prepare(&mut picture, &cancel).unwrap();
    } else {
        extend(&mut picture.bgra, || cancel.load(Ordering::Relaxed)).unwrap();
    }
    (picture.bgra, converted, start.elapsed())
}

#[test]
fn conversion_and_edge_extension_match_the_original_bytes() {
    for n in [1, 63, 4095, 4096, 4097, 8193] {
        for (base, last) in [(0, 0), (255, 255), (0, 1), (128, 0), (1, 255)] {
            let raw = RgbaImage::from_fn(n, 1, |x, _| {
                Rgba([x as u8, 19, 37, if x + 1 == n { last } else { base }])
            });
            let converted = Picture::from_rgba(raw.clone(), n, 1);
            assert_eq!(
                converted.needs_alpha_edges,
                n > 1 && ((base == 0) != (last == 0))
            );
            assert_eq!(
                upload(raw.clone(), false, false).0,
                upload(raw, false, true).0
            );
        }
    }
}

#[test]
fn opaque_upload_keeps_coded_and_rendered_sizes_and_honors_cancellation() {
    let picture =
        || Picture::from_rgba(RgbaImage::from_pixel(3, 2, Rgba([5, 9, 22, 255])), 300, 200);
    assert!(Frame::from_picture(picture(), false, &AtomicBool::new(true)).is_none());
    let (frame, w, h) = Frame::from_picture(picture(), false, &AtomicBool::new(false)).unwrap();
    assert_eq!((w, h), (300, 200));
    assert_eq!((frame.width, frame.height), (3, 2));
    assert_eq!(
        &frame.thumbnail().as_bytes(0).unwrap()[..4],
        &[22, 9, 5, 255]
    );
}

fn measure(label: &str, w: u32, h: u32, native: bool, alpha: impl Fn(u32, u32) -> u8) {
    let raw = RgbaImage::from_fn(w, h, |x, y| {
        Rgba([x as u8, y as u8, (x ^ y) as u8, alpha(x, y)])
    });
    let expected = upload(raw.clone(), native, false).0;
    let mut conversion = [[Duration::ZERO; 7]; 2];
    let mut total = conversion;
    // Allocate/reset the source outside the timer. Verify the full upload
    // bytes in each round, including RGB hidden under zero alpha.
    for turn in 0..7 {
        for k in [turn % 2, 1 - turn % 2] {
            let (got, swap, both) = upload(raw.clone(), native, k == 1);
            assert!(expected.as_raw() == got.as_raw(), "{label}");
            conversion[k][turn] = swap;
            total[k][turn] = both;
        }
    }
    for samples in conversion.iter_mut().chain(&mut total) {
        samples.sort_unstable();
    }
    println!(
        "{label} {w}×{h} 交替 7 轮中位数 转换 {:.2?}→{:.2?} 含扩色 {:.2?}→{:.2?}",
        conversion[0][3], conversion[1][3], total[0][3], total[1][3]
    );
}

#[test]
#[ignore = "cargo test --release --locked --bin Qitu benchmark_opaque_upload -- --ignored --nocapture"]
fn benchmark_opaque_upload() {
    measure("JPEG 原生 BGRA", 4000, 2500, true, |_, _| 255);
    for (w, h) in [(256, 256), (512, 512), (4000, 2500)] {
        measure("不透明 RGBA", w, h, false, |_, _| 255);
        measure("透明边框 RGBA", w, h, false, |x, y| {
            if (w / 4..3 * w / 4).contains(&x) && (h / 4..3 * h / 4).contains(&y) {
                127
            } else {
                0
            }
        });
    }
    measure("全透明帧", 1920, 1080, false, |_, _| 0);
    measure(
        "稀疏帧",
        1920,
        1080,
        false,
        |x, y| if x == y { 255 } else { 0 },
    );
}
