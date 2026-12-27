// SPDX-License-Identifier: AGPL-3.0-only
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    Preferences,
    MainMenu,
}

pub(crate) fn shortcut(key: &str, control: bool, other_modifier: bool) -> Option<Shortcut> {
    match (key, control, other_modifier) {
        (",", true, false) => Some(Shortcut::Preferences),
        ("f10", false, false) => Some(Shortcut::MainMenu),
        _ => None,
    }
}

const TRAVEL: Duration = Duration::from_millis(135);

fn ease_out(from: f32, to: f32, elapsed: Duration) -> f32 {
    let progress = (elapsed.as_secs_f32() / TRAVEL.as_secs_f32()).min(1.);
    to + (from - to) * (1. - progress).powi(3)
}

/// Only the incoming content changes opacity. Rapid clicks reuse the same
/// ramp, so there is no accumulated delay or old layer intercepting input.
#[derive(Default)]
pub(super) struct PageFade(Option<Instant>);

impl PageFade {
    pub(super) fn select(&mut self, animate: bool, now: Instant) {
        if animate {
            self.0.get_or_insert(now);
        } else {
            self.0 = None;
        }
    }

    pub(super) fn paint(&mut self, now: Instant) -> (f32, bool) {
        if let Some(start) = self.0 {
            let elapsed = now.saturating_duration_since(start);
            if elapsed < TRAVEL {
                return (ease_out(0.78, 1., elapsed), true);
            }
            self.0 = None;
        }
        (1., false)
    }
}

pub(super) fn radio_key(key: &str, current: usize, count: usize) -> Option<usize> {
    match key {
        "left" | "up" => Some((current + count - 1) % count),
        "right" | "down" => Some((current + 1) % count),
        "home" => Some(0),
        "end" => Some(count - 1),
        _ => None,
    }
}

#[derive(Clone, Copy, Default)]
struct Segment {
    shown: f32,
    from: f32,
    to: f32,
    start: Option<Instant>,
}

/// Segment units survive resizes. Only the canvas advances the displayed
/// position, so a second click between frames starts exactly where we painted.
#[derive(Clone, Default)]
pub(in crate::app) struct Indicator(Rc<Cell<Segment>>);

impl Indicator {
    pub(in crate::app) fn select(&self, index: usize, animate: bool, now: Instant) {
        let to = index as f32;
        let current = self.0.get();
        if animate && current.to == to {
            return;
        }
        let from = if animate { current.shown } else { to };
        self.0.set(Segment {
            shown: from,
            from,
            to,
            start: (from != to).then_some(now),
        });
    }

    pub(in crate::app) fn paint(&self, now: Instant) -> (f32, bool) {
        let mut segment = self.0.get();
        if let Some(start) = segment.start {
            let elapsed = now.saturating_duration_since(start);
            segment.shown = ease_out(segment.from, segment.to, elapsed);
            if elapsed >= TRAVEL {
                segment.start = None;
            }
            self.0.set(segment);
        }
        (segment.shown, segment.start.is_some())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Slide {
    id: &'static str,
    from: f32,
    to: bool,
    start: Instant,
}

impl Slide {
    fn position(self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.start);
        ease_out(self.from, f32::from(self.to), elapsed)
    }
}

#[derive(Default)]
pub(crate) struct Switches(Vec<Slide>);

impl Switches {
    pub(crate) fn toggle(&mut self, id: &'static str, on: bool, animate: bool, now: Instant) {
        let from = self.position(id, on, now);
        self.0.retain(|s| s.id != id);
        if animate {
            self.0.push(Slide {
                id,
                from,
                to: !on,
                start: now,
            });
        }
    }

    pub(crate) fn position(&self, id: &str, on: bool, now: Instant) -> f32 {
        self.0
            .iter()
            .find(|s| s.id == id && s.to == on)
            .map_or(f32::from(on), |s| s.position(now))
    }

    pub(crate) fn running(&mut self, now: Instant) -> bool {
        self.0
            .retain(|s| now.saturating_duration_since(s.start) < TRAVEL);
        !self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_navigation_does_not_flash_and_keyboard_or_reduced_motion_finishes_immediately() {
        let mut fade = PageFade::default();
        let start = Instant::now();
        assert_eq!(fade.paint(start), (1., false));
        fade.select(true, start);
        let first = fade.paint(start).0;
        let click = start + TRAVEL / 3;
        let shown = fade.paint(click).0;
        assert!(first > 0.7 && first < shown && shown < 1.);
        fade.select(true, click);
        assert_eq!(fade.paint(click), (shown, true));
        assert_eq!(fade.paint(start + TRAVEL), (1., false));
        fade.select(true, start + TRAVEL);
        assert!(fade.paint(start + TRAVEL).1);
        fade.select(false, start + TRAVEL);
        assert_eq!(fade.paint(start + TRAVEL), (1., false));
    }

    #[test]
    fn workspace_shortcuts_require_the_exact_modifiers() {
        assert_eq!(shortcut(",", true, false), Some(Shortcut::Preferences));
        assert_eq!(shortcut("f10", false, false), Some(Shortcut::MainMenu));
        assert_eq!(shortcut(",", false, false), None);
        assert_eq!(shortcut(",", true, true), None);
        assert_eq!(shortcut("f10", true, false), None);
        assert_eq!(shortcut("f10", false, true), None);
    }

    #[test]
    fn layout_and_theme_keys_stop_at_group_boundaries_and_let_tab_exit() {
        for n in [super::super::THEMES.len(), super::super::VIEWS.len()] {
            for key in ["up", "left"] {
                assert_eq!(radio_key(key, 0, n), Some(n - 1));
            }
            for key in ["down", "right"] {
                assert_eq!(radio_key(key, n - 1, n), Some(0));
            }
            assert_eq!(radio_key("home", n - 1, n), Some(0));
            assert_eq!(radio_key("end", 0, n), Some(n - 1));
            for key in ["tab", "escape", "enter", "space"] {
                assert_eq!(radio_key(key, 0, n), None);
            }
        }
    }

    #[test]
    fn indicator_retargets_from_the_last_painted_frame_even_after_a_stall() {
        let start = Instant::now();
        for percent in [30, 70] {
            let indicator = Indicator::default();
            let canvas = indicator.clone();
            indicator.select(3, true, start);
            let (shown, running) = canvas.paint(start + TRAVEL * percent / 100);
            assert!(running && (0. ..3.).contains(&shown));
            let click = start + TRAVEL;
            indicator.select(1, true, click);
            assert_eq!(canvas.paint(click), (shown, true));
            indicator.select(0, true, click);
            assert_eq!(canvas.paint(click), (shown, true));
            assert_eq!(canvas.paint(click + TRAVEL), (0., false));
        }
    }

    #[test]
    fn repeated_clicks_do_not_restart_the_same_move() {
        let start = Instant::now();
        let indicator = Indicator::default();
        indicator.select(2, true, start);
        assert_eq!(indicator.paint(start + TRAVEL / 2), (1.75, true));
        indicator.select(2, true, start + TRAVEL / 2);
        assert_eq!(indicator.paint(start + TRAVEL), (2., false));
    }

    #[test]
    fn keyboard_and_reduced_motion_cancel_an_in_flight_selection() {
        let start = Instant::now();
        let indicator = Indicator::default();
        indicator.select(3, true, start);
        let key = start + TRAVEL / 3;
        assert!(indicator.paint(key).1);
        indicator.select(1, false, key);
        assert_eq!(indicator.paint(key), (1., false));
        assert_eq!(indicator.paint(start + TRAVEL), (1., false));
    }

    #[test]
    fn switch_reverses_from_current_position_and_goes_idle() {
        let mut switches = Switches::default();
        let start = Instant::now();
        switches.toggle("rating", false, true, start);
        let middle = start + TRAVEL / 2;
        assert_eq!(switches.position("rating", true, start), 0.);
        assert_eq!(switches.position("rating", true, middle), 0.875);
        switches.toggle("rating", true, true, middle);
        assert_eq!(switches.position("rating", false, middle), 0.875);
        assert!(switches.running(middle));
        assert!(!switches.running(middle + TRAVEL));
        assert_eq!(switches.position("rating", false, middle + TRAVEL), 0.);
    }

    #[test]
    fn keyboard_or_reduced_motion_stops_the_active_switch_immediately() {
        let mut switches = Switches::default();
        let now = Instant::now();
        switches.toggle("counts", true, true, now);
        switches.toggle("counts", false, false, now + TRAVEL / 3);
        assert!(!switches.running(now + TRAVEL / 3));
        assert_eq!(switches.position("counts", true, now + TRAVEL / 3), 1.);
    }
}
