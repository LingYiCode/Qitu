// SPDX-License-Identifier: AGPL-3.0-only
//! One explicit playback in the main preview. The normal image cache owns the cover.
use super::{
    gif_worker::{GifFrame, GifWorker},
    *,
};
use crate::media::Limit;
use async_channel::Sender;
use clock::{Clock, Mode, Tick};
use gpui::{FutureExt, Task};
use qitu_view::organizer::MediaSource;

mod clock;
mod view;
pub(super) use clock::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Source {
    library: u64,
    asset: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ticket {
    source: Source,
    run: u64,
}

#[derive(Debug, PartialEq, Eq)]
enum TicketState {
    Current,
    LeftPreview,
    Replaced,
}

impl Ticket {
    fn state(self, current: Option<Source>, active: Self) -> TicketState {
        if self != active {
            TicketState::Replaced
        } else if current != Some(self.source) {
            TicketState::LeftPreview
        } else {
            TicketState::Current
        }
    }
}

#[derive(Default)]
pub(super) struct Player {
    ready: Option<Source>,
    active: Option<Box<Playback>>,
    run: u64,
    limit: Option<Limit>,
}

struct Playback {
    ticket: Ticket,
    clock: Clock,
    frame: Option<GifFrame>,
    wake: Sender<()>,
    _task: Task<()>,
}

impl Playback {
    fn release(&mut self, cx: &mut App) {
        if let Some(previous) = self.frame.take() {
            previous.image.release(cx, None);
        }
    }

    fn tick(&mut self, pending: &mut Option<GifFrame>, cx: &mut Context<Viewer>) -> Tick {
        let now = Instant::now();
        // Use only the duration of frame 1. Replacing the already visible
        // preview with a second copy would upload the same pixels twice.
        if let Some(cover) = pending.take_if(|frame| frame.number == 1) {
            self.clock.display(1, cover.delay, now);
        }
        let action = self.clock.tick(pending.is_some(), now);
        if action != Tick::Show {
            return action;
        }
        let frame = pending.take().expect("only a buffered frame can be shown");
        self.clock.display(frame.number, frame.delay, now);
        self.release(cx);
        self.frame = Some(frame);
        cx.notify();
        self.clock.tick(false, now)
    }
}

impl Player {
    pub(super) fn clear(&mut self, cx: &mut App) {
        self.ready = None;
        if let Some(mut playback) = self.active.take() {
            playback.release(cx);
        }
    }

    pub(super) fn pause(&mut self) {
        if let Some(active) = self.active.as_mut()
            && matches!(active.clock.mode, Mode::Playing | Mode::Stepping)
        {
            active.clock.pause(Instant::now());
            let _ = active.wake.try_send(());
        }
    }
}

impl Viewer {
    fn gif_source(&self) -> Option<Source> {
        if !self.preview
            || self.work.is_some()
            || self.comparison.is_some()
            || self.duplicates.is_some()
            || !self.annotations.idle()
        {
            return None;
        }
        let id = self.catalog.current()?;
        let asset = self.catalog.library.as_ref()?.assets.get(id)?;
        asset.ext.eq_ignore_ascii_case("gif").then_some(Source {
            library: self.catalog.session,
            asset: id,
        })
    }

    pub(super) fn sync_gif(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.gif.ready.is_some() && self.gif_source() != self.gif.ready {
            self.gif.clear(cx);
        } else if self.popup.is_some() || !window.is_window_active() || !window.is_visible() {
            self.gif.pause();
        }
    }

    pub(super) fn gif_frame(&self) -> Option<Load> {
        let frame = self.gif.active.as_ref()?.frame.as_ref()?;
        Some(Load::Ready(frame.image.clone(), frame.width, frame.height))
    }

    fn playback(&mut self, ticket: Ticket, cx: &mut Context<Self>) -> Option<&mut Playback> {
        let active = self.gif.active.as_ref()?.ticket;
        match ticket.state(self.gif_source(), active) {
            TicketState::Current => self.gif.active.as_deref_mut(),
            TicketState::Replaced => None,
            TicketState::LeftPreview => {
                // Navigation and a return to the same GIF may precede the next
                // render. Retire this task now so it cannot look resumable.
                self.gif.clear(cx);
                cx.notify();
                None
            }
        }
    }

    pub(super) fn gif_command(
        &mut self,
        command: Command,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.gif.ready else { return };
        if self.gif_source() != Some(source)
            || self.popup.is_some()
            || !window.is_window_active()
            || !window.is_visible()
        {
            return;
        }
        if let Some(active) = &mut self.gif.active {
            if !active.clock.mode.can_replay() {
                active.clock.command(command, Instant::now());
                let _ = active.wake.try_send(());
                cx.notify();
                return;
            }
            active.release(cx);
            if command == Command::Step {
                self.gif.active = None;
                cx.notify();
                return;
            }
        }
        self.gif.run = self.gif.run.wrapping_add(1);
        let ticket = Ticket {
            source,
            run: self.gif.run,
        };
        let path = self.catalog.entry(source.asset).paths().0;
        let limit = self.gif.limit.get_or_insert_with(|| Limit::new(1)).clone();
        let (wake, signals) = async_channel::bounded(1);
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |weak, cx| {
            let result = async {
                let mut worker = GifWorker::start(path, limit).await?;
                let mut pending = None;
                loop {
                    let tick = weak.update(cx, |s, cx| {
                        s.playback(ticket, cx).map(|p| p.tick(&mut pending, cx))
                    });
                    let Ok(Some(tick)) = tick else { break };
                    match tick {
                        Tick::Decode => {
                            pending = worker.next().await?;
                            if pending.is_none() {
                                break;
                            }
                        }
                        Tick::Hold => {
                            if signals.recv().await.is_err() {
                                break;
                            }
                        }
                        Tick::Wait(delay) => {
                            let _ = signals.recv().with_timeout(delay, &executor).await;
                        }
                        Tick::Show => unreachable!("playback presents buffered frames in tick"),
                    }
                }
                Ok(())
            }
            .await;
            let _ = weak.update(cx, |s, cx| {
                if let Some(p) = s.playback(ticket, cx) {
                    p.clock.finish(result);
                    if !p.clock.mode.can_replay() {
                        p.release(cx);
                    }
                    cx.notify();
                }
            });
        });
        self.gif.active = Some(Box::new(Playback {
            ticket,
            clock: Clock::new(command, Instant::now()),
            frame: None,
            wake,
            _task: task,
        }));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_departing_task_can_clear_a_preview_between_renders() {
        use TicketState::*;
        let source = Source {
            library: 1,
            asset: 2,
        };
        let old = Ticket { source, run: 1 };
        let reopened = Ticket { run: 2, ..old };
        assert_eq!(old.state(Some(source), old), Current);
        assert_eq!(old.state(Some(source), reopened), Replaced);
        for next in [
            None,
            Some(Source {
                library: 2,
                ..source
            }),
            Some(Source { asset: 1, ..source }),
        ] {
            assert_eq!(old.state(next, old), LeftPreview);
            assert_eq!(old.state(next, reopened), Replaced);
        }
        assert_eq!(reopened.state(Some(source), reopened), Current);
    }
}
