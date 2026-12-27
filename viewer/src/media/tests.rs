// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

fn image(width: u32, height: u32) -> Arc<Frame> {
    Frame::new(
        image::RgbaImage::new(width, height),
        false,
        &AtomicBool::new(false),
    )
    .unwrap()
}

fn slot(state: Load, large: bool) -> Slot {
    Slot {
        last_used: 0,
        state,
        job: None,
        large,
        resize_failed: false,
    }
}

fn start(slot: &mut Slot) -> Arc<AtomicBool> {
    let token = Arc::new(AtomicBool::new(false));
    slot.job = Some(Job::new(token.clone(), Task::ready(())));
    token
}

#[test]
fn zoom_round_trip_reads_the_same_thumbnail_without_reopening_the_original() {
    let file = std::env::temp_dir().join(format!("qitu-tier-{}.webp", uuid::Uuid::new_v4()));
    let missing = file.with_extension("absent");
    let pixels = image::RgbaImage::from_fn(512, 320, |x, y| {
        image::Rgba([
            x as u8,
            y as u8,
            (x ^ y) as u8,
            if x.is_multiple_of(2) { 255 } else { 120 },
        ])
    });
    pixels
        .write_to(
            &mut std::fs::File::create_new(&file).unwrap(),
            image::ImageFormat::WebP,
        )
        .unwrap();
    let token = Arc::new(AtomicBool::new(false));
    let first = read_thumbnail(&missing, Some(&file), false, false, &token).unwrap();
    let zoomed = read_thumbnail(&missing, Some(&file), true, true, &token).unwrap();
    let back = read_thumbnail(&missing, Some(&file), false, true, &token).unwrap();
    assert_eq!(zoomed.bgra.dimensions(), (512, 320));
    assert_eq!(first.bgra.dimensions(), (256, 160));
    assert_eq!(first.bgra, back.bgra);
    for large in [false, true] {
        // The original exists and decodes, but only a first miss may use it.
        assert!(read_thumbnail(&file, Some(&missing), large, false, &token).is_ok());
        assert_eq!(
            read_thumbnail(&file, Some(&missing), large, true, &token).unwrap_err(),
            Failure::Missing
        );
    }
    std::fs::remove_file(file).unwrap();
}

#[test]
fn both_tiers_keep_the_previous_pixels_until_a_successful_swap() {
    let low = image(256, 128);
    let high = image(512, 256);
    let mut s = slot(Load::Pending, false);
    assert!(!s.resize_to(true));
    assert!(
        s.publish(Load::Ready(low.clone(), 512, 256), false)
            .is_none()
    );
    assert!(!s.resize_to(false));
    assert!(s.resize_to(true));
    let token = start(&mut s);
    assert!(s.owns(&token));
    assert!(!s.resize_to(true));
    assert!(matches!(s.state, Load::Ready(ref f, ..) if Arc::ptr_eq(f,&low)));
    let old = s
        .publish(Load::Ready(high.clone(), 512, 256), true)
        .unwrap();
    assert!(!s.owns(&token));
    assert!(Arc::ptr_eq(&old, &low));
    assert!(!s.resize_to(true));
    assert!(s.resize_to(false));
    start(&mut s);
    assert!(matches!(s.state, Load::Ready(ref f, ..) if Arc::ptr_eq(f,&high)));
    assert_eq!(s.extra_units(), 2);
    let old = s
        .publish(Load::Ready(low.clone(), 512, 256), false)
        .unwrap();
    assert!(Arc::ptr_eq(&old, &high));
    assert!(matches!(s.state, Load::Ready(ref f, ..) if Arc::ptr_eq(f,&low)));
    assert_eq!(s.extra_units(), 0);
    assert!(!s.resize_to(false));
    assert!(!slot(Load::Ready(low, 256, 128), false).resize_to(true));
    assert_eq!(
        slot(Load::Ready(image(512, 128), 512, 128), true).extra_units(),
        0
    );
}

#[test]
fn failed_resizes_and_reversed_wheel_events_do_not_flicker_or_retry() {
    for large in [true, false] {
        let current = image(if large { 512 } else { 256 }, 64);
        let mut s = slot(Load::Ready(current.clone(), 512, 128), large);
        assert!(s.resize_to(!large));
        let token = start(&mut s);
        assert!(!s.resize_to(!large));
        assert!(s.owns(&token));
        assert!(!s.resize_to(large));
        assert!(token.load(Ordering::Relaxed));
        assert!(s.resize_to(!large));
        let retry = start(&mut s);
        assert!(!s.owns(&token));
        assert!(s.owns(&retry));
        assert!(s.publish(Load::Failed(Failure::Missing), !large).is_none());
        assert!(!s.owns(&retry));
        for target in [!large, large, !large] {
            assert!(!s.resize_to(target));
            assert!(matches!(s.state, Load::Ready(ref f, ..) if Arc::ptr_eq(f,&current)));
        }
    }
}

#[test]
fn gallery_and_inspector_requests_coalesce_in_paint_order_then_reset() {
    let mut images = Images::new();
    let high = image(512, 256);
    images.slots.insert(
        (2, THUMB_EDGE),
        slot(Load::Ready(high.clone(), 512, 256), true),
    );
    for (id, size) in [
        (2, THUMB_EDGE),
        (0, LARGE_THUMB_EDGE),
        (1, THUMB_EDGE),
        (2, LARGE_THUMB_EDGE),
        (0, THUMB_EDGE),
    ] {
        let result = images.request_thumbnail(id, size);
        if id == 2 {
            assert!(matches!(result, Load::Ready(ref f, ..) if Arc::ptr_eq(f,&high)));
        } else {
            assert!(matches!(result, Load::Pending));
        }
    }
    assert_eq!(images.requested, [2, 0, 1]);
    assert_eq!(images.thumbnails.edge(2), Some(LARGE_THUMB_EDGE));
    assert_eq!(images.thumbnails.edge(0), Some(LARGE_THUMB_EDGE));
    assert_eq!(images.thumbnails.edge(1), Some(THUMB_EDGE));
    images.requested.clear();
    images.request_thumbnail(2, THUMB_EDGE);
    assert_eq!(images.thumbnails.edge(2), Some(THUMB_EDGE));
    assert!(!images.thumbnails.visible(0));
    assert!(
        images
            .slots
            .get_mut(&(2, THUMB_EDGE))
            .unwrap()
            .resize_to(false)
    );
    images.prioritize(&[]);
    assert!(images.requested.is_empty());
    assert!(!images.thumbnails.visible(2));
}

#[test]
fn preview_placeholder_cancels_a_downgrade_and_reuses_the_ready_pixels() {
    let mut images = Images::new();
    let high = image(512, 256);
    let mut current = slot(Load::Ready(high.clone(), 512, 256), true);
    let pending = start(&mut current);
    images
        .slots
        .insert((4, slot_edge(LARGE_THUMB_EDGE)), current);
    images.prioritize(&[4, 5]);
    assert!(pending.load(Ordering::Relaxed));
    assert!(matches!(images.placeholder(4), Some(Load::Ready(f, ..)) if Arc::ptr_eq(&f,&high)));
    let mut replacement = slot(Load::Pending, false);
    start(&mut replacement);
    assert!(!replacement.owns(&pending));
    assert_eq!(slot_edge(1280), 1280);
}

#[test]
fn preview_motion_keeps_visible_pixels_and_only_the_requested_decode() {
    let mut images = Images::new();
    images.prioritize(&[3, 5]);
    let card = image(128, 128);
    let mut other = slot(Load::Ready(card.clone(), 512, 512), false);
    let resize = start(&mut other);
    let mut pending = slot(Load::Pending, false);
    let offscreen = start(&mut pending);
    let mut preview = slot(Load::Pending, false);
    let original = start(&mut preview);
    images.slots.insert((3, THUMB_EDGE), other);
    images.slots.insert((5, THUMB_EDGE), pending);
    images.slots.insert((7, 1280), preview);
    images.prepare_preview_motion(7, true);
    assert!(images.thumbnails.visible(7));
    assert!(resize.load(Ordering::Relaxed));
    assert!(offscreen.load(Ordering::Relaxed));
    assert!(images.thumbnail(5).is_none());
    assert!(matches!(images.thumbnail(3), Some(Load::Ready(f, ..)) if Arc::ptr_eq(&f, &card)));
    assert!(!original.load(Ordering::Relaxed));

    images.prepare_preview_motion(7, false);
    assert!(original.load(Ordering::Relaxed));
    assert!(!images.slots.contains_key(&(7, 1280)));
    let full = image(160, 160);
    images
        .slots
        .insert((7, 1280), slot(Load::Ready(full.clone(), 160, 160), false));
    images.prepare_preview_motion(7, false);
    images.prepare_preview_motion(7, true);
    assert!(matches!(&images.slots[&(7, 1280)].state, Load::Ready(f, ..) if Arc::ptr_eq(f, &full)));
}

#[test]
fn jumping_cancels_stale_jobs_without_losing_the_placeholder_or_preview() {
    let mut images = Images::new();
    let low = image(256, 128);
    let mut upgrade = slot(Load::Ready(low.clone(), 512, 256), false);
    let old_token = start(&mut upgrade);
    let mut first = slot(Load::Pending, true);
    let first_token = start(&mut first);
    let mut preview = slot(Load::Pending, false);
    let preview_token = start(&mut preview);
    images.slots.insert((7, THUMB_EDGE), upgrade);
    images.slots.insert((8, THUMB_EDGE), first);
    images.slots.insert((7, 1280), preview);
    images.request_thumbnail(7, LARGE_THUMB_EDGE);
    images.request_thumbnail(8, LARGE_THUMB_EDGE);
    images.request_thumbnail(7, THUMB_EDGE);
    images.prune();
    assert!(!old_token.load(Ordering::Relaxed));
    assert!(matches!(images.thumbnail(7), Some(Load::Ready(f, ..)) if Arc::ptr_eq(&f,&low)));
    images.prioritize(&[9, 10]);
    assert!(old_token.load(Ordering::Relaxed));
    assert!(first_token.load(Ordering::Relaxed));
    assert!(!preview_token.load(Ordering::Relaxed));
    assert!(images.thumbnail(8).is_none());
    assert!(matches!(images.placeholder(7), Some(Load::Ready(f, ..)) if Arc::ptr_eq(&f,&low)));
    let previous = images.slots.get_mut(&(7, THUMB_EDGE)).unwrap();
    assert!(previous.resize_to(true));
    let new_token = start(previous);
    assert!(previous.owns(&new_token));
    assert!(!previous.owns(&old_token));
}

#[test]
fn trim_charges_inactive_pixels_and_preserves_visible_and_recent_thumbnails() {
    let mut images = Images::new();
    let high = image(512, 512);
    for id in 0..64 {
        let mut item = slot(Load::Ready(high.clone(), 512, 512), true);
        item.last_used = id as u64;
        images.slots.insert((id, THUMB_EDGE), item);
    }
    images.prioritize(&[0, 1, 2, 3]);
    assert_eq!(images.cold_extra, 6 * 60);
    let mut releases = 0;
    images.trim_thumbnails(|_| releases += 1);
    assert_eq!(releases, 55);
    assert_eq!(images.slots.len() + images.cold_extra, 39);
    assert!(images.thumbnail(0).is_some());
    assert!(images.thumbnail(4).is_none());
    assert!(images.thumbnail(63).is_some());
    images.prioritize(&(0..64).collect::<Vec<_>>());
    assert_eq!(images.cold_extra, 0);
    images.trim_thumbnails(|_| panic!("evicted a visible image"));
    images.prioritize(&[]);
    images.trim_thumbnails(|_| releases += 1);
    assert_eq!(
        (releases, images.slots.len(), images.cold_extra),
        (59, 5, 30)
    );
}
