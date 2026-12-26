// SPDX-License-Identifier: AGPL-3.0-only
//! Timing belongs to the displayed frame, including time remaining across a pause.
use qitu_view::decode::Failure;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Toggle,
    Step,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Playing,
    Stepping,
    Paused,
    Ended,
    Limited,
    Single,
    Failed(Failure),
}

impl Mode {
    pub fn can_replay(self) -> bool {
        matches!(self, Self::Ended | Self::Limited)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Tick {
    Decode,
    Hold,
    Wait(Duration),
    Show,
}

pub(super) struct Clock {
    pub number: usize,
    pub mode: Mode,
    since: Instant,
    delay: Duration,
}

impl Clock {
    pub fn new(command: Command, now: Instant) -> Self {
        Self {
            number: 1,
            mode: match command {
                Command::Toggle => Mode::Playing,
                Command::Step => Mode::Stepping,
            },
            since: now,
            delay: Duration::ZERO,
        }
    }

    pub fn pause(&mut self, now: Instant) {
        if matches!(self.mode, Mode::Playing | Mode::Stepping) {
            self.delay = self.remaining(now);
            self.mode = Mode::Paused;
        }
    }

    pub fn command(&mut self, command: Command, now: Instant) {
        match (self.mode, command) {
            (Mode::Playing, Command::Toggle) => self.pause(now),
            (Mode::Paused | Mode::Stepping, Command::Toggle) => {
                self.since = now;
                self.mode = Mode::Playing;
            }
            (Mode::Playing | Mode::Paused, Command::Step) => self.mode = Mode::Stepping,
            _ => {}
        }
    }

    fn remaining(&self, now: Instant) -> Duration {
        self.delay
            .saturating_sub(now.saturating_duration_since(self.since))
    }

    pub fn tick(&self, buffered: bool, now: Instant) -> Tick {
        match self.mode {
            Mode::Playing | Mode::Stepping if !buffered => Tick::Decode,
            Mode::Playing => {
                let remaining = self.remaining(now);
                if remaining.is_zero() {
                    Tick::Show
                } else {
                    Tick::Wait(remaining)
                }
            }
            Mode::Stepping => Tick::Show,
            _ => Tick::Hold,
        }
    }

    pub fn display(&mut self, number: usize, delay: Duration, now: Instant) {
        self.since = now;
        self.delay = delay;
        self.number = number;
        // The first frame is already on screen. A single step should reach #2.
        if number > 1 && self.mode == Mode::Stepping {
            self.mode = Mode::Paused;
        }
    }

    pub fn finish(&mut self, result: Result<(), Failure>) {
        self.mode = match result {
            Err(Failure::GifPassLimit) => Mode::Limited,
            Err(error) => Mode::Failed(error),
            Ok(()) if self.number == 1 => Mode::Single,
            Ok(()) => Mode::Ended,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn pause_during_decode_holds_the_result_and_resumes_the_remaining_delay() {
        let now = Instant::now();
        let mut clock = Clock::new(Command::Toggle, now);
        clock.display(1, ms(110), now);
        assert_eq!(clock.tick(false, now), Tick::Decode);
        clock.pause(now + ms(35));
        clock.pause(now + ms(120));
        assert_eq!(clock.tick(true, now + ms(180)), Tick::Hold);
        assert_eq!(clock.tick(false, now + ms(180)), Tick::Hold);
        clock.command(Command::Toggle, now + ms(200));
        assert_eq!(clock.tick(true, now + ms(200)), Tick::Wait(ms(75)));
        assert_eq!(clock.tick(true, now + ms(275)), Tick::Show);
    }

    #[test]
    fn step_skips_only_the_static_cover_and_stops_on_each_next_frame() {
        let now = Instant::now();
        let mut clock = Clock::new(Command::Step, now);
        clock.display(1, ms(600), now);
        assert_eq!(clock.tick(false, now), Tick::Decode);
        assert_eq!(clock.tick(true, now), Tick::Show);
        clock.display(2, ms(300), now);
        assert_eq!(clock.tick(false, now), Tick::Hold);
        clock.command(Command::Toggle, now);
        clock.command(Command::Step, now);
        assert_eq!(clock.tick(true, now), Tick::Show);
        clock.display(3, ms(60), now);
        assert_eq!(clock.mode, Mode::Paused);
        clock.command(Command::Step, now);
        clock.finish(Ok(()));
        assert_eq!(clock.mode, Mode::Ended);
        assert_eq!(clock.number, 3);
        assert_eq!(clock.tick(false, now), Tick::Hold);
    }

    #[test]
    fn a_pass_limit_keeps_the_last_frame_even_when_paused_during_lookahead() {
        let now = Instant::now();
        for pause in [false, true] {
            let mut clock = Clock::new(Command::Toggle, now);
            clock.display(246, ms(500), now);
            assert_eq!(clock.tick(false, now), Tick::Decode);
            if pause {
                clock.pause(now + ms(10));
            }
            clock.finish(Err(Failure::GifPassLimit));
            assert_eq!(clock.mode, Mode::Limited);
            assert_eq!(clock.number, 246);
            assert_eq!(clock.tick(false, now), Tick::Hold);
            assert!(clock.mode.can_replay());
        }
        assert!(Mode::Ended.can_replay());
        for reason in [Failure::Corrupt, Failure::TooLarge] {
            let mut clock = Clock::new(Command::Step, now);
            clock.display(2, ms(50), now);
            clock.finish(Err(reason));
            assert_eq!(clock.mode, Mode::Failed(reason));
            assert!(!clock.mode.can_replay());
        }
    }

    #[test]
    fn a_paused_start_single_frame_or_error_cannot_schedule_another_decode() {
        let now = Instant::now();
        let mut clock = Clock::new(Command::Step, now);
        clock.pause(now);
        clock.display(1, ms(900), now);
        assert_eq!(clock.tick(false, now), Tick::Hold);
        clock.finish(Ok(()));
        assert_eq!(clock.mode, Mode::Single);
        clock.command(Command::Toggle, now);
        assert_eq!(clock.tick(false, now), Tick::Hold);
        clock.finish(Err(Failure::TooLarge));
        assert_eq!(clock.mode, Mode::Failed(Failure::TooLarge));
        assert_eq!(clock.tick(true, now), Tick::Hold);
    }
}
