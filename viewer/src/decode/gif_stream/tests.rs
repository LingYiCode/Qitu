// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::decode::{FILE_LIMIT, THUMB_EDGE, tests::Input as FileInput};
use std::{fs::OpenOptions, sync::atomic::Ordering};

// A 2x1 canvas containing one-pixel patches. The high-level GIF encoder
// always resets the patch origin and disposal, so keep this fixture explicit.
const HEADER: &[u8] = b"GIF89a\x02\0\x01\0\x81\0\0\0\0\0\xff\0\0\0\0\xff\0\xff\0";

fn patch(data: &mut Vec<u8>, x: u8, color: u8, dispose: u8, delay: u16) {
    data.extend([0x21, 0xf9, 4, (dispose << 2) | 1]);
    data.extend(delay.to_le_bytes());
    data.extend([0, 0, 0x2c, x, 0, 0, 0, 1, 0, 1, 0, 0]);
    // LZW clear, palette index, end code, each packed into three bits.
    data.extend([2, 2, 0x44 | (color << 3), 1, 0]);
}

fn gif(n: u64) -> Vec<u8> {
    let mut data = HEADER.to_vec();
    for _ in 0..n {
        patch(&mut data, 0, 1, 1, 4);
    }
    data.push(0x3b);
    data
}

#[test]
fn composite_local_frames_and_keep_transparency_timing_and_bgra() {
    let mut data = HEADER.to_vec();
    patch(&mut data, 0, 1, 1, 0);
    patch(&mut data, 1, 2, 3, 1);
    patch(&mut data, 0, 0, 1, 2);
    patch(&mut data, 0, 3, 2, 3);
    patch(&mut data, 1, 2, 1, 12);
    data.push(0x3b);
    let file = FileInput::new(&data);
    let cancel = AtomicBool::new(false);
    let mut stream = GifStream::open(&file.0, &cancel).unwrap();
    let clear = [0; 4];
    let red = [0, 0, 255, 255];
    let blue = [255, 0, 0, 255];
    let green = [0, 255, 0, 255];
    for (left, right, ms) in [
        (red, clear, 100),
        (red, blue, 100),
        (red, clear, 33),
        (green, clear, 33),
        (clear, blue, 120),
    ] {
        let (picture, delay) = stream.next_frame().unwrap().unwrap();
        assert_eq!((picture.width, picture.height), (2, 1));
        assert_eq!(picture.bgra[(0, 0)].0, left);
        assert_eq!(picture.bgra[(1, 0)].0, right);
        assert_eq!(picture.needs_alpha_edges, left == clear || right == clear);
        assert_eq!(delay, Duration::from_millis(ms));
    }
    assert!(stream.next_frame().unwrap().is_none());
}

#[test]
fn single_frame_and_truncated_second_frame_keep_the_static_preview() {
    let cancel = AtomicBool::new(false);
    for truncated in [false, true] {
        let mut data = gif(if truncated { 2 } else { 1 });
        if truncated {
            data.truncate(data.len() - 4);
        }
        let file = FileInput::new(&data);
        let mut stream = GifStream::open(&file.0, &cancel).unwrap();
        let (frame, delay) = stream.next_frame().unwrap().unwrap();
        assert_eq!(frame.bgra, file.load(THUMB_EDGE).unwrap().bgra);
        assert_eq!(delay, Duration::from_millis(40));
        if truncated {
            assert_eq!(stream.next_frame().unwrap_err(), Failure::Corrupt);
        } else {
            assert!(stream.next_frame().unwrap().is_none());
        }
    }
}

#[test]
fn enforce_file_header_canvas_and_local_frame_budgets() {
    let cancel = AtomicBool::new(false);
    let check = |data: &[u8], reason| {
        let file = FileInput::new(data);
        assert_eq!(GifStream::open(&file.0, &cancel).err(), Some(reason));
    };
    check(b"not a GIF", Failure::Corrupt);
    for (w, h, reason) in [
        (0_u16, 1_u16, Failure::Corrupt),
        (4097, 1, Failure::TooLarge),
        (1600, 1601, Failure::TooLarge),
    ] {
        let mut data = gif(1);
        data[6..8].copy_from_slice(&w.to_le_bytes());
        data[8..10].copy_from_slice(&h.to_le_bytes());
        check(&data, reason);
    }
    let mut data = HEADER.to_vec();
    data.extend([0x21, 0xfe]);
    for _ in 0..=MAX_HEADER / 256 {
        data.push(255);
        data.extend([b'x'; 255]);
    }
    data.push(0);
    data.extend_from_slice(&gif(1)[HEADER.len()..]);
    check(&data, Failure::TooLarge);
    let mut data = gif(1);
    data[HEADER.len() + 8 + 5] = 3; // wider than the logical canvas
    let file = FileInput::new(&data);
    let mut stream = GifStream::open(&file.0, &cancel).unwrap();
    assert_eq!(stream.next_frame().unwrap_err(), Failure::TooLarge);
    drop(stream);
    OpenOptions::new()
        .write(true)
        .open(&file.0)
        .unwrap()
        .set_len(FILE_LIMIT + 1)
        .unwrap();
    assert_eq!(
        GifStream::open(&file.0, &cancel).err(),
        Some(Failure::TooLarge)
    );
}

#[test]
fn exact_pass_ends_normally_and_pixels_can_limit_the_pass_before_frame_count() {
    let cancel = AtomicBool::new(false);
    let file = FileInput::new(&gif(MAX_FRAMES));
    let mut stream = GifStream::open(&file.0, &cancel).unwrap();
    for _ in 0..MAX_FRAMES {
        assert!(stream.next_frame().unwrap().is_some());
    }
    assert!(stream.next_frame().unwrap().is_none());

    // Skip the first 246 full canvases. The next valid patch is beyond
    // the pixel budget even though the frame count is below 1,000.
    let mut data = gif(1);
    data[6..8].copy_from_slice(&1920_u16.to_le_bytes());
    data[8..10].copy_from_slice(&1080_u16.to_le_bytes());
    let file = FileInput::new(&data);
    let mut stream = GifStream::open(&file.0, &cancel).unwrap();
    assert_eq!(stream.limit, 246);
    stream.count = 246;
    assert_eq!(stream.next_frame().unwrap_err(), Failure::GifPassLimit);
}

#[test]
fn cancel_while_paused_and_stop_a_long_pass_without_collecting_frames() {
    let file = FileInput::new(&gif(MAX_FRAMES + 1));
    let cancel = AtomicBool::new(true);
    assert_eq!(
        GifStream::open(&file.0, &cancel).err(),
        Some(Failure::Cancelled)
    );
    cancel.store(false, Ordering::Relaxed);
    let mut stream = GifStream::open(&file.0, &cancel).unwrap();
    assert!(stream.budget.remaining.get() > 0);
    for _ in 0..MAX_FRAMES {
        assert!(stream.next_frame().unwrap().is_some());
    }
    assert_eq!(stream.next_frame().unwrap_err(), Failure::GifPassLimit);
    let mut stream = GifStream::open(&file.0, &cancel).unwrap();
    // Time between requests, even a long pause, is not charged to the next step.
    stream.budget.started.set(Instant::now() - STEP_TIMEOUT);
    assert!(stream.next_frame().unwrap().is_some());
    cancel.store(true, Ordering::Relaxed);
    assert_eq!(stream.next_frame().unwrap_err(), Failure::Cancelled);
}
