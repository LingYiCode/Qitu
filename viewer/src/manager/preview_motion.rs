// SPDX-License-Identifier: AGPL-3.0-only
//! The gallery and preview share one moving image. Only its clip and fitted
//! rectangle move; a higher-resolution decode never restarts the clock.
use super::*;
use gpui::{AnyElement, DevicePixels, Div, ObjectFit, Size, div, rgb};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Crop {
    image: Bounds<f32>,
    clip: Bounds<f32>,
}

impl Crop {
    fn tile(
        area: Bounds<f32>,
        gallery: Bounds<f32>,
        native: Size<DevicePixels>,
        cover: bool,
    ) -> Option<Self> {
        if area.is_empty() || native.width.0 <= 0 || native.height.0 <= 0 {
            return None;
        }
        let fit = if cover {
            ObjectFit::Cover
        } else {
            ObjectFit::Contain
        };
        let image = fit.get_bounds(area.map(px), native).map(f32::from);
        let clip = area.intersect(&gallery).intersect(&image);
        (!clip.is_empty()).then_some(Self { image, clip })
    }

    // No visible card (for example a selected item offscreen).
    fn inset(self) -> Self {
        let center = self.clip.center();
        let shrink =
            |b: Bounds<f32>| Bounds::new(center + (b.origin - center) * 0.96, b.size * 0.96);
        Self {
            image: shrink(self.image),
            clip: shrink(self.clip),
        }
    }

    fn at(self, source: Self, progress: f32) -> Self {
        let lerp = |a: Bounds<f32>, b: Bounds<f32>| {
            Bounds::new(
                a.origin + (b.origin - a.origin) * progress,
                a.size + (b.size - a.size) * progress,
            )
        };
        Self {
            image: lerp(source.image, self.image),
            clip: lerp(source.clip, self.clip),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    session: u64,
    id: usize,
    view: View,
    density: u32,
    sidebar: bool,
    details: bool,
    captions: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Screen {
    size: Size<Pixels>,
    dpi: f32,
    top: f32,
}

impl Screen {
    fn current(window: &Window) -> Self {
        Self {
            size: window.viewport_size(),
            dpi: window.scale_factor(),
            top: crate::platform::title_height(window),
        }
    }
}

struct Flight {
    target: Target,
    opening: bool,
    began: Instant,
    from: f32,
    phase: f32,
    origin: Option<Crop>,
    turn: Option<Crop>,
    painted: Option<Crop>,
    scene: Option<(Screen, f32)>,
}

impl Flight {
    fn start(target: Target, opening: bool, previous: Option<Self>, now: Instant) -> Self {
        let prior = previous.filter(|p| p.target == target);
        // Reverse from the frame that actually reached the screen. Reading
        // the old clock here would jump ahead between two paint events.
        let from = prior
            .as_ref()
            .map_or(if opening { 0. } else { 1. }, Self::shown);
        let turn = prior.as_ref().and_then(|p| p.painted);
        Self {
            target,
            opening,
            began: now,
            from,
            phase: 0.,
            origin: prior.as_ref().and_then(|p| p.origin),
            turn,
            painted: turn,
            scene: prior.and_then(|p| p.scene),
        }
    }

    fn shown(&self) -> f32 {
        let end = if self.opening { 1. } else { 0. };
        self.from + (end - self.from) * self.phase
    }

    fn place(&mut self, preview: Crop) -> Crop {
        let tile = self.origin.unwrap_or_else(|| preview.inset());
        let (begin, end) = if self.opening {
            (tile, preview)
        } else {
            (preview, tile)
        };
        // Reopening while closing a zoomed photo resets the final fit. The
        // old on-screen crop, not that new fit, must be the point of reversal.
        let painted = end.at(self.turn.unwrap_or(begin), self.phase);
        self.painted = Some(painted);
        painted
    }

    fn advance(&mut self, now: Instant) -> bool {
        let (end, seconds) = if self.opening {
            (1., 0.205)
        } else {
            (0., 0.155)
        };
        let duration = seconds * (end - self.from).abs().sqrt();
        let elapsed = now.saturating_duration_since(self.began).as_secs_f32();
        if elapsed >= duration {
            self.phase = 1.;
            return false;
        }
        let remaining = 1. - elapsed / duration;
        self.phase = 1. - remaining * remaining;
        true
    }
}

#[derive(Default)]
pub(super) struct Motion {
    flight: Option<Flight>,
    last: Option<(Target, Screen, preview::Presented)>,
}

impl Motion {
    pub(super) fn active(&self) -> bool {
        self.flight.is_some()
    }

    fn advance(
        &mut self,
        target: Option<Target>,
        opening: bool,
        screen: Screen,
        scroll: f32,
        now: Instant,
    ) -> bool {
        self.flight.as_mut().is_some_and(|flight| {
            Some(flight.target) == target
                && flight.opening == opening
                && flight.scene.is_none_or(|scene| scene == (screen, scroll))
                && flight.advance(now)
        })
    }
}

impl Viewer {
    fn preview_target(&self) -> Option<Target> {
        Some(Target {
            id: self.catalog.current()?,
            session: self.catalog.session,
            view: self.view,
            density: self.prefs.zoom,
            sidebar: self.sidebar,
            details: self.details,
            captions: self.captions,
        })
    }

    pub(super) fn begin_preview_motion(&mut self, opening: bool) {
        let target = self.preview_target().filter(|_| {
            self.motion
                && self.preview != opening
                && self.work.is_none()
                && self.annotations.idle()
                && self.gif_frame().is_none()
        });
        let Some(target) = target else {
            self.preview_motion = Motion::default();
            return;
        };
        self.images.prepare_preview_motion(target.id, opening);
        let previous = self.preview_motion.flight.take();
        self.preview_motion.flight = Some(Flight::start(target, opening, previous, Instant::now()));
    }

    pub(super) fn advance_preview_motion(
        &mut self,
        active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.preview_motion.active() {
            return false;
        }
        let target = self.preview_target();
        let screen = Screen::current(window);
        let allowed = active
            && self.motion
            && self.annotations.idle()
            && self.popup.is_none()
            && !window.is_fullscreen()
            && self.gif_frame().is_none()
            && !self.actual
            && self.zoom == 1.
            && self.drag.is_none()
            && self.last_move.is_none()
            && self.panel_drag.is_none()
            && !self.slider
            && (self.preview
                || self
                    .preview_motion
                    .last
                    .as_ref()
                    .is_none_or(|(id, seen, _)| Some(*id) == target && *seen == screen));
        if allowed
            && self.preview_motion.advance(
                target,
                self.preview,
                screen,
                self.scroll,
                Instant::now(),
            )
        {
            window.request_animation_frame();
            return true;
        }
        self.preview_motion = Motion::default();
        if self.preview {
            // Do not resurrect a suspended layout animation on return.
            self.transition = None;
        } else {
            self.images.clear(true, cx);
        }
        false
    }

    // Called by the selected card with its painted box (including any
    // partially scrolled row), not the tile's final layout destination.
    pub(super) fn preview_origin(
        &mut self,
        id: usize,
        area: Bounds<f32>,
        gallery: Bounds<f32>,
        cover: bool,
    ) -> bool {
        let Some(flight) = &mut self.preview_motion.flight else {
            return false;
        };
        if flight.target.id != id || (!flight.opening && self.preview_motion.last.is_none()) {
            return false;
        }
        if flight.scene.is_none()
            && let Some(Load::Ready(frame, ..)) = self.images.thumbnail(id)
        {
            flight.origin = Crop::tile(area, gallery, frame.thumbnail().size(0), cover);
        }
        flight.origin.is_some()
    }

    pub(super) fn render_preview(
        &mut self,
        moving: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (surface, photo) = self.stage(window, cx, moving);
        self.preview_motion.last = self
            .preview_target()
            .zip(photo)
            .map(|(target, photo)| (target, Screen::current(window), photo));
        surface
    }

    pub(super) fn preview_over_gallery(
        &mut self,
        gallery: Div,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let screen = Screen::current(window);
        let stage = self.preview.then(|| self.render_preview(true, window, cx));
        let Some(flight) = &mut self.preview_motion.flight else {
            return gallery.into_any_element();
        };
        flight.scene = Some((screen, self.scroll));
        let progress = flight.shown();
        let origin = flight.origin;
        let target = flight.target;
        let layer = div().absolute().inset_0().opacity(progress);
        // Only an open preview intercepts input. On return the gallery is
        // interactive immediately, even while the last image is moving.
        let layer = if let Some(stage) = stage {
            layer.occlude().child(stage)
        } else {
            layer.bg(rgb(0x161822))
        };
        let mut stack = div().relative().size_full().child(gallery).child(layer);
        if let Some((key, seen, (image, bounds, viewport))) = &self.preview_motion.last
            && *key == target
            && *seen == screen
            && let Some(frame) = image.upgrade().or_else(|| {
                // A thumbnail resolution swap can retire the old placeholder.
                match self.images.thumbnail(key.id) {
                    Some(Load::Ready(frame, ..)) => Some(frame),
                    _ => None,
                }
            })
        {
            let target = Crop {
                image: *bounds,
                clip: viewport.intersect(bounds),
            };
            let Crop { image, clip } = flight.place(target);
            let local = Bounds::new(image.origin - clip.origin, image.size);
            let opacity = if origin.is_some() { 1. } else { progress };
            let photo = div()
                .absolute()
                .left(px(clip.origin.x))
                .top(px(clip.origin.y - screen.top))
                .w(px(clip.size.width))
                .h(px(clip.size.height))
                .overflow_hidden()
                .opacity(opacity)
                .child(frame.draw(local, self.preview_background()));
            stack = stack.child(photo);
        }
        stack.into_any_element()
    }
}
