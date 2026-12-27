// SPDX-License-Identifier: AGPL-3.0-only
//! Keep subpixel motion local to one zoom gesture. Preferences stay integer.
use super::*;
use gpui::{Modifiers, ScrollSource, TouchPhase};

// X11 and Wayland can send only Moved, with no explicit gesture boundary.
const GAP: Duration = Duration::from_millis(200);

pub(in crate::app) struct WheelZoom {
    at: Instant,
    value: f64,
    source: ScrollSource,
    modifiers: Modifiers,
    pixels: bool,
}

pub(super) fn target(
    pending: &mut Option<WheelZoom>,
    current: u32,
    event: &ScrollEvent,
    delta: f32,
    now: Instant,
) -> u32 {
    let phase = event.touch_phase;
    if delta == 0. && phase == TouchPhase::Moved {
        return current;
    }
    let previous = pending.take();
    if phase == TouchPhase::Cancelled || !delta.is_finite() {
        return current;
    }
    let pixels = event.delta.precise();
    // X11 reports smooth finger movement in lines too. Only accumulate
    // subpixel line deltas; wheel notches retain their original rounding.
    let smooth = pixels || delta.abs() < 1.;
    let zoom = previous
        .filter(|last| {
            smooth
                && phase != TouchPhase::Started
                && last.pixels == pixels
                && last.source == event.source
                && last.modifiers == event.modifiers
                && last.value.round() as u32 == current
                && now.saturating_duration_since(last.at) < GAP
        })
        .map_or(f64::from(current), |last| last.value);
    let value = (zoom + f64::from(delta.clamp(-20., 20.))).clamp(128., 328.);
    if smooth && phase != TouchPhase::Ended && value.fract() != 0. {
        *pending = Some(WheelZoom {
            at: now,
            value,
            source: event.source,
            modifiers: event.modifiers,
            pixels,
        });
    }
    value.round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::ScrollDelta;

    fn pixels(dy: f32) -> ScrollEvent {
        ScrollEvent {
            delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
            modifiers: Modifiers {
                control: true,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn series(initial: u32, steps: &[f32]) -> u32 {
        let now = Instant::now();
        let mut remainder = None;
        steps.iter().fold(initial, |zoom, &step| {
            target(&mut remainder, zoom, &pixels(step), step, now)
        })
    }

    #[test]
    fn fine_steps_match_a_single_motion_in_both_directions() {
        for step in [-0.25, 0.25] {
            assert_eq!(series(200, &[step; 4]), series(200, &[step * 4.]));
            assert_eq!(series(200, &[step; 64]), series(200, &[step * 64.]));
        }
        assert_eq!(series(200, &[0.25, 0., 0.25, 0.25]), 201);
        assert_eq!(series(200, &[0.4, 0.4, -0.4, -0.4]), 200);
        assert_eq!(series(200, &[36., 180., -36.]), 220);
    }

    #[test]
    fn the_ends_do_not_accumulate_hidden_overshoot() {
        assert_eq!(series(327, &[1.4, 0.4, -0.75]), 327);
        assert_eq!(series(129, &[-1.4, -0.4, 0.75]), 129);
        assert_eq!(series(326, &[40.]), 328);
        assert_eq!(series(131, &[-40.]), 128);
    }

    #[test]
    fn separate_gestures_and_devices_never_share_rounding() {
        let now = Instant::now();
        let carry = || {
            let mut tail = None;
            assert_eq!(target(&mut tail, 200, &pixels(0.4), 0.4, now), 200);
            tail
        };
        assert_eq!(target(&mut carry(), 200, &pixels(0.4), 0.4, now + GAP), 200);
        for phase in [TouchPhase::Started, TouchPhase::Cancelled] {
            let e = ScrollEvent {
                touch_phase: phase,
                ..pixels(0.4)
            };
            assert_eq!(target(&mut carry(), 200, &e, 0.4, now), 200);
        }
        let mut tail = carry();
        let end = ScrollEvent {
            touch_phase: TouchPhase::Ended,
            ..pixels(0.)
        };
        assert_eq!(target(&mut tail, 200, &end, 0., now), 200);
        assert!(tail.is_none());
        let mut tail = carry();
        let end = ScrollEvent {
            touch_phase: TouchPhase::Ended,
            ..pixels(0.4)
        };
        assert_eq!(target(&mut tail, 200, &end, 0.4, now), 201);
        assert!(tail.is_none());
        let mut touch = pixels(0.4);
        touch.source = ScrollSource::Touch;
        assert_eq!(target(&mut carry(), 200, &touch, 0.4, now), 200);
        let mut modified = pixels(0.4);
        modified.modifiers.alt = true;
        assert_eq!(target(&mut carry(), 200, &modified, 0.4, now), 200);
        let mouse = ScrollEvent {
            delta: ScrollDelta::Lines(point(0., 1.)),
            ..pixels(0.)
        };
        let mut tail = carry();
        assert_eq!(target(&mut tail, 200, &mouse, 36., now), 220);
        assert!(tail.is_none());
        let line = ScrollEvent {
            delta: ScrollDelta::Lines(point(0., 0.01)),
            ..mouse
        };
        let mut tail = carry();
        assert_eq!(target(&mut tail, 200, &line, 0.36, now), 200);
        assert_eq!(target(&mut tail, 200, &line, 0.36, now), 201);
    }
}
