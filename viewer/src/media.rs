// SPDX-License-Identifier: AGPL-3.0-only
//! Decode off the UI thread. Reclaim both the CPU buffer and GPUI's GPU allocation.
#[path = "thumbs.rs"]
mod thumbs;

use crate::{app::Viewer, frame::Frame};
use gpui::{App, Context, FutureExt, Task, Window};
use qitu_view::{
    decode::{self, Failure, THUMB_EDGE},
    organizer::MediaSource,
};
use std::{
    collections::HashMap,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct Job {
    pub cancel: Arc<AtomicBool>,
    _task: Task<()>,
}
impl Job {
    pub fn new(cancel: Arc<AtomicBool>, task: Task<()>) -> Self {
        Self {
            cancel,
            _task: task,
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub struct Limit(async_channel::Sender<()>, async_channel::Receiver<()>);
impl Limit {
    pub fn new(n: usize) -> Self {
        let (tx, rx) = async_channel::bounded(n);
        Self(tx, rx)
    }
    pub async fn enter(self) -> Permit {
        // Keep the permit in the worker until even a cancelled decode has actually stopped.
        self.0.send(()).await.expect("the receiver is held by self");
        Permit(self.1)
    }
}

pub struct Permit(async_channel::Receiver<()>);
impl Drop for Permit {
    fn drop(&mut self) {
        let _ = self.0.try_recv();
    }
}

#[derive(Clone)]
pub enum Load {
    Pending,
    Ready(Arc<Frame>, u32, u32),
    Failed(Failure),
}

struct Slot {
    last_used: u64,
    state: Load,
    job: Job,
}

// A release can precede the next render. Keep the signal with its exact selection
// so replacing the held key cannot wake an earlier picture.
struct HeldArrow {
    key: String,
    id: usize,
    wake: async_channel::Sender<()>,
    wait: async_channel::Receiver<()>,
}

pub struct Images {
    held: Option<Rc<HeldArrow>>,
    slots: HashMap<(usize, u32), Slot>,
    thumbnails: thumbs::Thumbnails,
    upgrading: Option<(usize, Load)>,
    tick: u64,
    decoder: Limit,
}

impl Images {
    pub fn new() -> Self {
        Self {
            held: None,
            slots: HashMap::new(),
            thumbnails: thumbs::Thumbnails::default(),
            tick: 0,
            upgrading: None,
            decoder: Limit::new(1),
        }
    }

    pub fn hold_arrow(&mut self, key: &str, id: usize) {
        let (wake, wait) = async_channel::bounded(1);
        self.held = Some(Rc::new(HeldArrow {
            key: key.to_owned(),
            id,
            wake,
            wait,
        }));
    }

    pub fn release_arrow(&self, key: &str, id: usize) {
        if let Some(held) = &self.held
            && held.id == id
            && held.key == key
        {
            held.wake.close();
        }
    }

    pub fn reset_hold(&mut self) {
        self.held = None;
    }

    fn finish_upgrade(&mut self, cx: &mut App) {
        if let Some((_, Load::Ready(image, ..))) = self.upgrading.take() {
            image.release(cx, None);
        }
    }
    pub fn clear(&mut self, previews_only: bool, cx: &mut App) {
        self.finish_upgrade(cx);
        if !previews_only {
            self.thumbnails = thumbs::Thumbnails::default();
            self.reset_hold();
        }
        self.slots.retain(|&(_, edge), slot| {
            if previews_only && edge == THUMB_EDGE {
                return true;
            }
            if let Load::Ready(image, ..) = &slot.state {
                image.release(cx, None);
            }
            false
        });
    }

    pub fn thumbnail(&self, id: usize) -> Option<Load> {
        self.slots
            .get(&(id, THUMB_EDGE))
            .map(|slot| slot.state.clone())
    }
    pub fn placeholder(&self, id: usize) -> Option<Load> {
        self.upgrading
            .as_ref()
            .filter(|(previous, _)| *previous == id)
            .map(|(_, state)| state.clone())
            .or_else(|| self.thumbnail(id))
    }
    pub fn prioritize(&mut self, visible: &[usize]) {
        self.thumbnails.update(visible);
        // Discard stale queued work on a jump. Completed thumbnails are still useful on return.
        self.slots.retain(|&(id, edge), slot| {
            edge != THUMB_EDGE
                || !matches!(slot.state, Load::Pending)
                || self.thumbnails.visible(id)
        });
    }

    fn trim(&mut self, window: &mut Window, cx: &mut App) {
        let slots = self
            .slots
            .iter()
            .filter_map(|(&(id, edge), slot)| (edge == THUMB_EDGE).then_some((slot.last_used, id)));
        for (_, id) in self.thumbnails.evict(self.slots.len(), slots) {
            if let Some(slot) = self.slots.remove(&(id, THUMB_EDGE))
                && let Load::Ready(image, ..) = slot.state
            {
                image.release(cx, Some(window));
            }
        }
    }

    pub fn get(
        &mut self,
        id: usize,
        entry: impl MediaSource,
        edge: u32,
        settling: bool,
        window: &mut Window,
        cx: &mut Context<Viewer>,
    ) -> Load {
        self.tick += 1;
        let key = (id, edge);
        let preview = edge != THUMB_EDGE;
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.last_used = self.tick;
            let state = slot.state.clone();
            self.trim(window, cx);
            return state;
        }
        // Keep only a smaller same-item preview while a sharper one is requested.
        // Zooming out must immediately release the full-size tiles.
        if preview && self.upgrading.as_ref().is_some_and(|(old, _)| *old != id) {
            self.finish_upgrade(cx);
        }
        if preview {
            let victim = self
                .slots
                .iter()
                .filter(|((_, size), _)| *size != THUMB_EDGE)
                .min_by_key(|(_, slot)| slot.last_used)
                .map(|(key, _)| *key);
            if let Some(old) = victim
                && old.0 == id
                && let Load::Ready(_, w, h) = self.slots[&old].state
                && w.max(h) <= old.1.min(edge)
            {
                // The previous decode already contains every pixel of this small image.
                return self.slots[&old].state.clone();
            }
            if let Some(key) = victim
                && let Some(slot) = self.slots.remove(&key)
                && let Load::Ready(image, w, h) = slot.state
            {
                if key.0 == id && key.1 < edge {
                    self.finish_upgrade(cx);
                    self.upgrading = Some((id, Load::Ready(image, w, h)));
                } else {
                    image.release(cx, Some(window));
                }
            }
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let (path, thumb) = entry.paths_for(edge);
        let limit = self.decoder.clone();
        let executor = cx.background_executor().clone();
        let held = if settling {
            self.held.as_ref().filter(|hold| hold.id == id).cloned()
        } else {
            None
        };
        let task = cx.spawn(async move |weak, cx| {
            if settling {
                let delay = std::time::Duration::from_millis(105);
                if let Some(held) = held {
                    let _ = held.wait.recv().with_timeout(delay, &executor).await;
                } else {
                    executor.timer(delay).await;
                }
            }
            let permit = limit.enter().await;
            let read = token.clone();
            let result = executor
                .spawn(async move {
                    let _permit = permit;
                    match decode::load(&path, thumb.as_deref(), edge, &read) {
                        Ok(picture) => {
                            match Frame::new(picture.bgra, edge == decode::PREVIEW_EDGE, &read) {
                                Some(frame) => Load::Ready(frame, picture.width, picture.height),
                                None => Load::Failed(Failure::Cancelled),
                            }
                        }
                        Err(error) => Load::Failed(error),
                    }
                })
                .await;
            let _ = weak.update(cx, |viewer, cx| {
                if let Some(slot) = viewer.images.slots.get_mut(&key)
                    && Arc::ptr_eq(&slot.job.cancel, &token)
                {
                    slot.state = result;
                    if preview {
                        viewer.images.finish_upgrade(cx);
                    }
                    cx.notify();
                }
            });
        });
        self.slots.insert(
            key,
            Slot {
                last_used: self.tick,
                state: Load::Pending,
                job: Job::new(cancel, task),
            },
        );
        self.trim(window, cx);
        Load::Pending
    }
}
