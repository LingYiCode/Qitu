// SPDX-License-Identifier: AGPL-3.0-only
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
        let t = (elapsed.as_secs_f32() / TRAVEL.as_secs_f32()).min(1.);
        let to = f32::from(self.to);
        to + (self.from - to) * (1. - t).powi(3)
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
    fn workspace_shortcuts_require_the_exact_modifiers() {
        assert_eq!(shortcut(",", true, false), Some(Shortcut::Preferences));
        assert_eq!(shortcut("f10", false, false), Some(Shortcut::MainMenu));
        assert_eq!(shortcut(",", false, false), None);
        assert_eq!(shortcut(",", true, true), None);
        assert_eq!(shortcut("f10", true, false), None);
        assert_eq!(shortcut("f10", false, true), None);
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
