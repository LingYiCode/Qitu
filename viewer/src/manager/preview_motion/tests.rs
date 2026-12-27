// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

fn item() -> Target {
    Target {
        session: 7,
        id: 42,
        view: View::Masonry,
        density: 188,
        sidebar: true,
        details: true,
        captions: false,
    }
}

fn screen() -> Screen {
    Screen {
        size: size(px(1280.), px(800.)),
        dpi: 1.25,
        top: 0.,
    }
}

#[test]
fn both_directions_advance_without_overshoot_then_stop_requesting_frames() {
    let now = Instant::now();
    for (opening, duration, end) in [(true, 205, 1.), (false, 155, 0.)] {
        let mut flight = Flight::start(item(), opening, None, now);
        for ms in 1..duration {
            let old = flight.shown();
            assert!(flight.advance(now + Duration::from_millis(ms)));
            assert!((0.0..=1.0).contains(&flight.shown()));
            assert_eq!(flight.shown() > old, opening);
        }
        assert!(!flight.advance(now + Duration::from_millis(duration)));
        assert_eq!(flight.shown(), end);
    }
}

#[test]
fn rapid_space_and_escape_start_from_the_last_painted_position() {
    let mut now = Instant::now();
    let mut flight = Flight::start(item(), true, None, now);
    flight.scene = Some((screen(), 123.));
    for ms in [50, 20, 48, 16, 50, 25] {
        now += Duration::from_millis(ms);
        assert!(flight.advance(now));
        let painted = flight.shown();
        now += Duration::from_millis(17);
        flight = Flight::start(item(), !flight.opening, Some(flight), now);
        assert_eq!(flight.shown(), painted);
        assert_eq!(flight.scene.unwrap().1, 123.);
        assert!(flight.advance(now));
        assert!((flight.shown() - painted).abs() < 1e-6);
    }
    // Escape before the first paint needs no animation at all.
    let pending = Flight::start(item(), true, None, now);
    assert!(!Flight::start(item(), false, Some(pending), now).advance(now));
}

#[test]
fn card_crop_follows_a_partly_scrolled_cover_or_contain_image() {
    let tile = Bounds::new(point(100., 60.), size(100., 100.));
    let gallery = Bounds::new(point(0., 90.), size(500., 300.));
    let native = size(DevicePixels(200), DevicePixels(100));
    let cover = Crop::tile(tile, gallery, native, true).unwrap();
    assert_eq!(cover.image, Bounds::new(point(50., 60.), size(200., 100.)));
    assert_eq!(cover.clip, Bounds::new(point(100., 90.), size(100., 70.)));
    let contain = Crop::tile(tile, gallery, native, false).unwrap();
    assert_eq!(
        contain.image,
        Bounds::new(point(100., 85.), size(100., 50.))
    );
    assert_eq!(contain.clip, Bounds::new(point(100., 90.), size(100., 45.)));
    assert!(Crop::tile(tile, Bounds::default(), native, true).is_none());
    assert!(Crop::tile(tile, gallery, Size::default(), true).is_none());
}

#[test]
fn library_selection_layout_scroll_or_display_change_invalidates_the_flight() {
    let now = Instant::now();
    let mut flight = Flight::start(item(), false, None, now);
    flight.scene = Some((screen(), 45.));
    let mut motion = Motion::default();
    assert!(!motion.advance(Some(item()), false, screen(), 45., now));
    motion.flight = Some(flight);
    assert!(motion.advance(Some(item()), false, screen(), 45., now));
    assert!(!motion.advance(None, false, screen(), 45., now));
    assert!(!motion.advance(Some(item()), true, screen(), 45., now));
    for changed in [
        Target {
            session: 8,
            ..item()
        },
        Target { id: 40, ..item() },
        Target {
            view: View::List,
            ..item()
        },
        Target {
            density: 240,
            ..item()
        },
        Target {
            sidebar: false,
            ..item()
        },
    ] {
        assert!(!motion.advance(Some(changed), false, screen(), 45., now));
    }
    assert!(!motion.advance(Some(item()), false, screen(), 90., now));
    let next = Screen {
        dpi: 2.,
        ..screen()
    };
    assert!(!motion.advance(Some(item()), false, next, 45., now));
    let wider = Screen {
        size: size(px(1400.), px(800.)),
        ..screen()
    };
    assert!(!motion.advance(Some(item()), false, wider, 45., now));
}

#[test]
fn uncropping_a_zoomed_photo_interpolates_the_clip_and_keeps_its_pixels_aligned() {
    let tile = Crop {
        image: Bounds::new(point(30., 20.), size(160., 80.)),
        clip: Bounds::new(point(70., 25.), size(80., 75.)),
    };
    let large = Crop {
        image: Bounds::new(point(-200., -100.), size(2000., 1000.)),
        clip: Bounds::new(point(16., 74.), size(1248., 664.)),
    };
    assert_eq!(large.at(tile, 0.), tile);
    assert_eq!(large.at(tile, 1.), large);
    let middle = large.at(tile, 0.5);
    assert_eq!(
        middle.image,
        Bounds::new(point(-85., -40.), size(1080., 540.))
    );
    assert_eq!(
        middle.clip,
        Bounds::new(point(43., 49.5), size(664., 369.5))
    );
    let fallback = large.inset();
    assert_eq!(fallback.clip.center(), large.clip.center());
    assert_eq!(fallback.image.size, large.image.size * 0.96);
    let now = Instant::now();
    let mut exit = Flight::start(item(), false, None, now);
    exit.origin = Some(tile);
    let turn = now + Duration::from_millis(40);
    assert!(exit.advance(turn));
    let painted = exit.place(large);
    let fit = Crop {
        image: large.clip,
        clip: large.clip,
    };
    let mut enter = Flight::start(item(), true, Some(exit), turn);
    assert_eq!(enter.place(fit), painted);
    assert!(enter.advance(turn + Duration::from_millis(20)));
    let again = enter.place(fit);
    assert_ne!(again, painted);
    assert_eq!(
        Flight::start(item(), false, Some(enter), turn).place(fit),
        again
    );
}
