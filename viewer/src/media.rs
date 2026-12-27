// SPDX-License-Identifier: AGPL-3.0-only
//! Decode off the UI thread. Reclaim both the CPU buffer and GPUI's GPU allocation.
#[path = "thumbs.rs"]
mod thumbs;

use crate::{app::Viewer, frame::Frame};
use gpui::{App, Context, FutureExt, Task, Window};
use qitu_view::{
    decode::{self, Failure, LARGE_THUMB_EDGE, THUMB_EDGE},
    organizer::MediaSource,
};
use std::{
    collections::HashMap,
    path::Path,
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

fn slot_edge(edge: u32) -> u32 {
    if edge == LARGE_THUMB_EDGE {
        THUMB_EDGE
    } else {
        edge
    }
}

fn read_thumbnail(
    path: &Path,
    thumb: Option<&Path>,
    large: bool,
    resizing: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<decode::Picture, Failure> {
    if resizing {
        // Never touch the original for a resolution change.
        let size = if large { LARGE_THUMB_EDGE } else { THUMB_EDGE };
        return decode::load(thumb.ok_or(Failure::Missing)?, None, size, cancel);
    }
    if large && let Some(thumb) = thumb {
        return decode::large_thumbnail(thumb, Some(path), cancel);
    }
    decode::load(path, thumb, THUMB_EDGE, cancel)
}

struct Slot {
    last_used: u64,
    state: Load,
    job: Option<Job>,
    // The displayed tier does not change until the replacement is ready.
    large: bool,
    resize_failed: bool,
}

impl Slot {
    fn resize_to(&mut self, large: bool) -> bool {
        let Load::Ready(_, w, h) = self.state else {
            return false;
        };
        if large == self.large {
            // The user reversed a zoom gesture. Keep the displayed frame.
            self.job = None;
            return false;
        }
        self.job.is_none() && !self.resize_failed && w.max(h) > THUMB_EDGE
    }

    fn owns(&self, token: &Arc<AtomicBool>) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| Arc::ptr_eq(&job.cancel, token))
    }

    fn publish(&mut self, result: Load, large: bool) -> Option<Arc<Frame>> {
        self.job = None;
        // Retry a failed resize only after this entry has left the cache.
        if matches!(self.state, Load::Ready(..)) && matches!(result, Load::Failed(_)) {
            self.resize_failed = true;
            return None;
        }
        self.large = large;
        match std::mem::replace(&mut self.state, result) {
            Load::Ready(previous, ..) => Some(previous),
            _ => None,
        }
    }

    // One slot already pays for a 256² buffer. Limit cold high-DPI pixels
    // more tightly: each additional plane is kept in RAM and on the GPU.
    // A 512×128 panorama has no surplus and costs a single ordinary slot.
    fn extra_units(&self) -> usize {
        const UNIT: usize = (THUMB_EDGE * THUMB_EDGE * 4) as usize;
        if self.large
            && let Load::Ready(frame, ..) = &self.state
        {
            return frame
                .thumbnail()
                .as_bytes(0)
                .map_or(0, |bytes| 2 * (bytes.len().saturating_sub(1) / UNIT));
        }
        0
    }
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
    // The manager paints gallery cards before the inspector. Preserve visual
    // order while coalescing both consumers' requests in the visibility map.
    requested: Vec<usize>,
    // Only inactive items compete for spare space. Refresh this sum when
    // the viewport changes rather than walking every slot on every cache hit.
    cold_extra: usize,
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
            requested: Vec::new(),
            cold_extra: 0,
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
            self.requested.clear();
            self.cold_extra = 0;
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
    // The manager keeps the visible grid for a few frames while opening.
    // Cancel background reads without evicting the pixels still on screen.
    #[allow(dead_code)]
    pub(crate) fn prepare_preview_motion(&mut self, id: usize, opening: bool) {
        if opening {
            self.thumbnails.request(id, 0);
        }
        self.slots.retain(|&(item, edge), slot| {
            if opening && item == id || !opening && edge == THUMB_EDGE {
                return true;
            }
            if matches!(slot.state, Load::Pending) {
                return false;
            }
            slot.job = None;
            true
        });
    }
    pub fn prioritize(&mut self, visible: &[usize]) {
        self.requested.clear();
        self.thumbnails.update(visible);
        self.prune();
    }

    fn prune(&mut self) {
        self.cold_extra = 0;
        // Discard stale queued work on a jump. Completed thumbnails are still useful on return.
        self.slots.retain(|&(id, edge), slot| {
            if edge != THUMB_EDGE {
                return true;
            }
            if let Some(edge) = self.thumbnails.edge(id) {
                if edge == 0 && matches!(slot.state, Load::Ready(..)) {
                    // Preview placeholders never compete with the original.
                    slot.job = None;
                }
                return true;
            }
            if matches!(slot.state, Load::Pending) {
                return false;
            }
            slot.job = None;
            self.cold_extra += slot.extra_units();
            true
        });
    }

    pub(crate) fn trim(&mut self, window: &mut Window, cx: &mut App) {
        self.trim_thumbnails(|image| image.release(cx, Some(window)));
    }

    fn trim_thumbnails(&mut self, mut release: impl FnMut(Arc<Frame>)) {
        let units = self.slots.len() + self.cold_extra;
        let mut reclaim = self.thumbnails.reclaim(units);
        if reclaim == 0 {
            return;
        }
        let slots = self
            .slots
            .iter()
            .filter_map(|(&(id, edge), slot)| (edge == THUMB_EDGE).then_some((slot.last_used, id)));
        for (_, id) in self.thumbnails.evict(units, slots) {
            if let Some(slot) = self.slots.remove(&(id, THUMB_EDGE)) {
                let extra = slot.extra_units();
                self.cold_extra = self.cold_extra.saturating_sub(extra);
                if let Load::Ready(image, ..) = slot.state {
                    release(image);
                }
                reclaim = reclaim.saturating_sub(1 + extra);
                if reclaim == 0 {
                    break;
                }
            }
        }
    }

    // Only the manager has multiple thumbnail consumers. QituView and the
    // full-screen preview keep their immediate, single-consumer get() path.
    #[allow(dead_code)]
    pub(crate) fn request_thumbnail(&mut self, id: usize, edge: u32) -> Load {
        if self.requested.is_empty() {
            self.thumbnails.update(&[]);
        }
        if self.thumbnails.request(id, edge) {
            self.requested.push(id);
        }
        if let Some(slot) = self.slots.get_mut(&(id, THUMB_EDGE)) {
            self.tick += 1;
            slot.last_used = self.tick;
            slot.state.clone()
        } else {
            Load::Pending
        }
    }

    #[allow(dead_code)]
    pub(crate) fn load_requested<S: MediaSource>(
        &mut self,
        entry: impl Fn(usize) -> S,
        window: &mut Window,
        cx: &mut Context<Viewer>,
    ) {
        if self.requested.is_empty() {
            return;
        }
        self.prune();
        for i in 0..self.requested.len() {
            let id = self.requested[i];
            let edge = self.thumbnails.edge(id).expect("requested thumbnail");
            let item = entry(id);
            if let Some(slot) = self.slots.get_mut(&(id, THUMB_EDGE))
                && !slot.resize_to(edge == LARGE_THUMB_EDGE && item.has_thumbnail())
            {
                continue;
            }
            self.start(id, item, edge, false, window, cx);
        }
        self.requested.clear();
        self.trim(window, cx);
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
        // Full-screen placeholders and QituView can reuse either thumbnail
        // tier; only the manager's merged requests may change resolution.
        if let Some(slot) = self.slots.get_mut(&(id, slot_edge(edge))) {
            self.tick += 1;
            slot.last_used = self.tick;
            let state = slot.state.clone();
            self.trim(window, cx);
            return state;
        }
        self.start(id, entry, edge, settling, window, cx)
    }

    fn start(
        &mut self,
        id: usize,
        entry: impl MediaSource,
        edge: u32,
        settling: bool,
        window: &mut Window,
        cx: &mut Context<Viewer>,
    ) -> Load {
        self.tick += 1;
        let large = edge == LARGE_THUMB_EDGE && entry.has_thumbnail();
        let edge = slot_edge(edge);
        let key = (id, edge);
        let preview = edge != THUMB_EDGE;
        let (state, displayed_large) =
            self.slots.get(&key).map_or((Load::Pending, large), |slot| {
                (slot.state.clone(), slot.large)
            });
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
        let resizing = matches!(state, Load::Ready(..));
        let limit = self.decoder.clone();
        let executor = cx.background_executor().clone();
        let held = if settling {
            self.held.as_ref().filter(|hold| hold.id == id).cloned()
        } else {
            None
        };
        let task = cx.spawn(async move |weak, cx| {
            if resizing {
                // Keep the current pixels during a wheel burst. Dropping the
                // job cancels this timer without occupying the decode permit.
                executor.timer(std::time::Duration::from_millis(85)).await;
            } else if settling {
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
                    let decoded = if preview {
                        decode::load(&path, thumb.as_deref(), edge, &read)
                    } else {
                        read_thumbnail(&path, thumb.as_deref(), large, resizing, &read)
                    };
                    match decoded {
                        Ok(picture) => {
                            match Frame::from_picture(picture, edge == decode::PREVIEW_EDGE, &read)
                            {
                                Some((frame, width, height)) => Load::Ready(frame, width, height),
                                None => Load::Failed(Failure::Cancelled),
                            }
                        }
                        Err(error) => Load::Failed(error),
                    }
                })
                .await;
            let _ = weak.update(cx, |viewer, cx| {
                if let Some(slot) = viewer.images.slots.get_mut(&key)
                    && slot.owns(&token)
                {
                    if let Some(old) = slot.publish(result, large) {
                        old.release(cx, None);
                    }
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
                state: state.clone(),
                job: Some(Job::new(cancel, task)),
                large: displayed_large,
                resize_failed: false,
            },
        );
        self.trim(window, cx);
        state
    }
}

#[cfg(test)]
#[path = "media/tests.rs"]
mod tests;
