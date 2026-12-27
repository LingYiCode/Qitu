// SPDX-License-Identifier: AGPL-3.0-only
use super::Viewer;
use crate::{
    assets::{LIKED, icon},
    media::Load,
};
use gpui::{
    AnyElement, Bounds, Context, CursorStyle, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, Role, ScrollDelta, ScrollEvent, Size, Window, div, point, prelude::*, px, rgb, size,
};
use qitu_view::decode::{PREVIEW_EDGE, THUMB_EDGE};
use qitu_view::organizer::MediaSource;
use std::sync::Arc;

#[path = "preview/bars.rs"]
pub(super) mod bars;
#[path = "preview/edges.rs"]
mod edges;

#[derive(Default)]
pub(super) struct Chrome {
    pub(super) toggle: Option<AnyElement>,
    pub(super) fullscreen: bool,
    pub(super) immersive: bool,
}

// Keep geometry, not another decoded picture. Only the manager uses this
// handoff to draw the same texture above the gallery during a transition.
pub(super) type Presented = (
    std::sync::Weak<crate::frame::Frame>,
    Bounds<f32>,
    Bounds<f32>,
);

// A horizontal trackpad gesture must not leave 1:1 mode via resize(0).
pub(super) fn wheel_steps(delta: ScrollDelta) -> Option<f32> {
    let y = f32::from(delta.pixel_delta(px(24.)).y);
    (y.is_finite() && y != 0.).then(|| (y / 72.).clamp(-2., 2.))
}

pub(super) fn anchored_pan(
    viewport: Bounds<f32>,
    photo: Option<Bounds<f32>>,
    cursor: Point<Pixels>,
    pan: Point<f32>,
    ratio: f32,
) -> Point<f32> {
    // The rendered image and its annotation layer share viewport-local bounds.
    // Keep the pan itself unsnapped so fractional wheel steps accumulate.
    let local = cursor.map(f32::from) - viewport.origin;
    let anchor = if photo.is_some_and(|rect| rect.contains(&local)) {
        local - viewport.size.center()
    } else {
        Point::default()
    };
    anchor + (pan - anchor) * ratio
}

pub(super) fn clamp_pan(
    pan: Point<f32>,
    photo: Size<f32>,
    viewport: Size<f32>,
    zoom: f32,
) -> Point<f32> {
    if zoom <= 1. {
        return Point::default();
    }
    // On a short axis the anchor can use the existing margins without cropping
    // either edge. On a long axis the image must still cover the viewport.
    let axis = |value: f32, span: f32, area: f32| {
        let limit = (span - area).abs() / 2.;
        value.clamp(-limit, limit)
    };
    point(
        axis(pan.x, photo.width, viewport.width),
        axis(pan.y, photo.height, viewport.height),
    )
}

// Favorites can also move to another picture in a filtered library.
fn navigate(
    action: impl Fn(&mut Viewer, &mut Context<Viewer>) + 'static,
) -> impl Fn(&mut Viewer, &gpui::ClickEvent, &mut Window, &mut Context<Viewer>) {
    move |viewer, _, window, cx| {
        cx.stop_propagation();
        if !viewer.protect_annotation(Some(window), cx) {
            action(viewer, cx);
            cx.notify();
        }
    }
}

impl Viewer {
    pub(super) fn stage(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        moving: bool,
    ) -> (AnyElement, Option<Presented>) {
        let index = self.catalog.selected;
        let id = self.catalog.visible[index];
        let item = self.catalog.entry(id);
        let thumbnail_only = item.thumbnail_only();
        let liked = self.catalog.liked(id);
        let chrome = self.preview_chrome(window, cx);
        let viewport = edges::viewport(
            size(
                window.viewport_size().width.into(),
                crate::platform::content_height(window),
            ),
            crate::platform::title_height(window),
            chrome.immersive,
        );
        let toolbar_width = f32::from(window.viewport_size().width) - 2. * bars::PAD;
        let Size { width, height } = viewport.size;
        let viewport_top = viewport.origin.y;
        let dpi = window.scale_factor();
        let mut dimensions = String::new();
        let mut label = if self.actual { "1:1" } else { "适应" }.to_string();
        let fit = |w: u32, h: u32| (width / w as f32).min(height / h as f32);
        let settling = self.rapid && !self.actual && self.zoom == 1.;
        let adjacent = if self.backwards {
            index.saturating_sub(1)
        } else {
            index + 1
        };
        let ahead = if settling {
            self.catalog.visible.get(adjacent).copied().unwrap_or(id)
        } else {
            id
        };
        if !moving {
            self.images.prioritize(&[id, ahead]);
        }
        // This also gives a directly opened file a fallback when returning from 1:1.
        self.images.get(id, item, THUMB_EDGE, false, window, cx);
        let (w, h) = match self.images.thumbnail(id) {
            Some(Load::Ready(_, w, h)) if !item.has_thumbnail() => (w, h),
            _ => (item.width, item.height),
        };
        let span = if w > 0 && h > 0 {
            fit(w, h) * w.max(h) as f32
        } else {
            width.max(height)
        };
        let pixels = (span * dpi * self.zoom.max(1.)).ceil() as u32;
        // Tiny wheel movements should not enqueue the full original.
        let edge = if self.actual || self.zoom > 1. && pixels > 2560 {
            PREVIEW_EDGE
        } else {
            pixels.next_multiple_of(320).clamp(1280, 2560)
        };
        let frame = self.gif_frame();
        let result = frame.unwrap_or_else(|| self.images.get(id, item, edge, settling, window, cx));
        let pending = matches!(result, Load::Pending);
        if pending && ahead != id && matches!(self.images.thumbnail(id), Some(Load::Ready(..))) {
            // During a key repeat, prepare just the next thumbnail in the current direction.
            self.images.get(
                ahead,
                self.catalog.entry(ahead),
                THUMB_EDGE,
                false,
                window,
                cx,
            );
        }
        let result = if pending && let Some(frame @ Load::Ready(..)) = self.images.placeholder(id) {
            frame
        } else {
            result
        };
        let ready = !pending && !thumbnail_only && matches!(result, Load::Ready(..));
        let mut photo_bounds = None;
        let mut presented = None;
        let content = match result {
            Load::Ready(image, w, h) => {
                let is_thumbnail = pending
                    && matches!(self.images.thumbnail(id),Some(Load::Ready(ref thumbnail,..)) if Arc::ptr_eq(&image,thumbnail));
                let (w, h) = if is_thumbnail && item.width > 0 && item.height > 0 {
                    (item.width, item.height)
                } else {
                    (w, h)
                };
                let limit = (PREVIEW_EDGE as f32 / w.max(h) as f32).min(1.);
                if self.actual {
                    self.zoom = limit / (fit(w, h) * dpi);
                }
                let scale = fit(w, h) * self.zoom;
                dimensions = if pending {
                    "正在读取图片…".into()
                } else if thumbnail_only {
                    format!("仅缩略图 · 原件 {} × {} px", item.width, item.height)
                } else if limit < 1. && (self.actual || self.zoom > 1.) {
                    format!("{w} × {h} px   ·   预览上限 {PREVIEW_EDGE} px")
                } else {
                    format!("{w} × {h} px")
                };
                if self.zoom != 1. || self.actual {
                    label = format!("{:.0}%", scale * dpi * 100.);
                }
                let (pw, ph) = (w as f32 * scale, h as f32 * scale);
                self.pan = clamp_pan(self.pan, size(pw, ph), viewport.size, self.zoom);
                if self.zoom <= 1. {
                    self.drag = None;
                }
                let left = (((width - pw) / 2. + self.pan.x + viewport.origin.x) * dpi).round()
                    / dpi
                    - viewport.origin.x;
                let top = (((height - ph) / 2. + self.pan.y + viewport_top) * dpi).round() / dpi
                    - viewport_top;
                let bounds = Bounds {
                    origin: point(left, top),
                    size: size(pw, ph),
                };
                photo_bounds = Some(bounds);
                let screen = Bounds::new(viewport.origin + bounds.origin, bounds.size);
                presented = Some((Arc::downgrade(&image), screen, viewport));
                if moving {
                    div().into_any_element()
                } else {
                    image
                        .draw(bounds, self.preview_background())
                        .into_any_element()
                }
            }
            Load::Pending => div()
                .text_color(rgb(0xa8adc3))
                .child("正在读取图片…")
                .into_any_element(),
            Load::Failed(reason) => div()
                .flex()
                .items_center()
                .gap(px(12.))
                .text_color(rgb(0xd0d3e4))
                .child(icon("picture", 0xa8adc3))
                .child(reason.text())
                .into_any_element(),
        };
        let back = self
            .preview_button(
                "back-to-gallery",
                "返回图库",
                if chrome.fullscreen { "Space" } else { "Escape" },
                if chrome.fullscreen {
                    "返回图库    空格"
                } else {
                    "返回图库    Esc"
                },
                None,
            )
            .on_click(cx.listener(navigate(|s, cx| s.show_preview(false, cx))));
        let title = gpui::SharedString::from(item.title.clone());
        let left = bars::heading(back, "预览").child(bars::divider()).child(
            self.preview_tip(
                div()
                    .id("preview-title")
                    .role(Role::Label)
                    .aria_value(title.clone())
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(title.clone()),
                title,
            ),
        );
        let like = if liked { super::UNLIKE } else { super::LIKE };
        let favorite = self
            .preview_button("heart", like, "F", format!("{like}    F"), None)
            .aria_toggled(liked.into())
            .when(liked, |d| d.bg(rgb(0x382530)))
            .child(icon("heart", if liked { LIKED } else { bars::INK.ink }))
            .on_click(cx.listener(navigate(|s, cx| s.favorite(s.catalog.selected, cx))));
        let (tools, annotations) = self.preview_annotations(
            if moving { None } else { photo_bounds },
            viewport,
            window,
            cx,
        );
        let header = bars::bar(
            left,
            self.single_zoom(label, thumbnail_only, cx),
            div()
                .gap(px(if chrome.toggle.is_some() { 4. } else { 6. }))
                .child(favorite)
                .children(tools)
                .children(self.background_tool(bars::compact(toolbar_width), cx))
                .children(chrome.toggle),
        );
        let stage = div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .when(self.zoom > 1., |d| {
                d.cursor(if self.drag.is_some() {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
            })
            .on_scroll(cx.listener(move |s, event: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                let Some(steps) = wheel_steps(event.delta) else {
                    return;
                };
                let before = s.zoom;
                s.resize(steps);
                if (s.zoom - 1.).abs() <= 8. * f32::EPSILON {
                    s.zoom = 1.;
                }
                s.pan = anchored_pan(
                    viewport,
                    photo_bounds,
                    event.position,
                    s.pan,
                    s.zoom / before,
                );
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        if s.zoom == 1. && !s.actual {
                            s.zoom = 2.;
                            s.pan = anchored_pan(viewport, photo_bounds, e.position, s.pan, s.zoom);
                        } else {
                            s.reset_zoom();
                        }
                    } else if s.zoom > 1. {
                        s.drag = Some(e.position);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if let Some(prior) = s.drag {
                    if e.pressed_button == Some(MouseButton::Left) {
                        // Drag only along overflowing axes, retaining any zoom anchor on the other.
                        if photo_bounds.is_some_and(|b| b.size.width > width) {
                            s.pan.x += f32::from(e.position.x - prior.x);
                        }
                        if photo_bounds.is_some_and(|b| b.size.height > height) {
                            s.pan.y += f32::from(e.position.y - prior.y);
                        }
                        s.drag = Some(e.position);
                    } else {
                        s.drag = None;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.drag = None;
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.drag = None;
                    cx.notify();
                }),
            )
            .child(content)
            .children(annotations);
        let right = self.gif_footer(ready, cx).unwrap_or_else(|| {
            div()
                .truncate()
                .text_right()
                .child(if chrome.fullscreen {
                    "滚轮缩放    ·    Esc 退出全屏"
                } else if bars::compact(width) {
                    "滚轮缩放    ·    Esc 返回"
                } else {
                    super::PREVIEW_HINT
                })
                .into_any_element()
        });
        let dimensions = gpui::SharedString::from(dimensions);
        let footer = bars::bar(
            div().child(
                self.preview_tip(
                    div()
                        .id("preview-dimensions")
                        .min_w_0()
                        .truncate()
                        .role(Role::Label)
                        .aria_value(dimensions.clone())
                        .child(dimensions.clone()),
                    dimensions,
                ),
            ),
            self.pager(cx),
            div().child(right),
        )
        .text_size(px(13.))
        .text_color(rgb(bars::INK.muted));
        let surface = div()
            // A press can begin in the moving layer and end in the steady one.
            .id("preview-stage")
            .size_full()
            .bg(rgb(bars::CANVAS))
            .flex()
            .flex_col()
            .text_color(rgb(bars::INK.ink));
        let surface = if chrome.immersive {
            surface
                .relative()
                .child(stage)
                .when(self.drag.is_none(), |d| {
                    d.child(edges::dock(true, header, self.motion, window, cx))
                        .child(edges::dock(false, footer, self.motion, window, cx))
                })
        } else {
            surface
                .p(px(bars::PAD))
                .gap(px(bars::GAP))
                .child(header)
                .child(stage)
                .child(footer)
        };
        (surface.into_any_element(), presented)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_or_invalid_scroll_never_requests_a_resize() {
        assert_eq!(wheel_steps(ScrollDelta::Lines(point(3., 0.))), None);
        for y in [0., f32::NAN, f32::INFINITY] {
            assert_eq!(
                wheel_steps(ScrollDelta::Pixels(point(px(32.), px(y)))),
                None
            );
        }
        assert_eq!(wheel_steps(ScrollDelta::Lines(point(0., 3.))), Some(1.));
        assert_eq!(
            wheel_steps(ScrollDelta::Pixels(point(px(12.), px(-18.)))),
            Some(-0.25)
        );
    }

    #[test]
    fn double_zoom_keeps_the_same_image_point_and_annotation_at_all_four_corners() {
        let viewport = bars::viewport(size(720., 480.), 0.);
        let photo = Bounds::new(Point::default(), viewport.size);
        let large = photo.size * 2.;
        for x in [0., 687.] {
            for y in [0., 343.] {
                let local = point(x, y);
                let cursor = (viewport.origin + local).map(px);
                let shift = anchored_pan(viewport, Some(photo), cursor, Point::default(), 2.);
                let pan = clamp_pan(shift, large, viewport.size, 2.);
                let origin = viewport.size.center() + pan - large.center();
                assert_eq!(origin + local * 2., local);
                let enlarged = Bounds::new(origin, large);
                let back = anchored_pan(viewport, Some(enlarged), cursor, pan, 0.5);
                assert_eq!(back, Point::default());
            }
        }
    }

    #[test]
    fn portrait_uses_spare_width_but_never_crops_a_second_axis() {
        // The O in the 720 × 920 demo poster lies near the top edge.
        for top in [68., 102.] {
            let viewport = Bounds::new(point(16., top), size(688., 344.));
            let photo = Bounds::new(point(209.5, 0.), size(269., 344.));
            let project = |x, y| {
                let cursor = point(px(x), px(top + y));
                let shift = anchored_pan(viewport, Some(photo), cursor, Point::default(), 2.);
                clamp_pan(shift, photo.size * 2., viewport.size, 2.)
            };
            assert_eq!(project(291., 37.), point(69., 135.));
            assert_eq!(project(307., 37.), point(53., 135.));
            assert_eq!(project(226., 1.), point(75., 171.));
            assert_eq!(project(493., 343.), point(-75., -171.));
            assert_eq!(project(40., 12.), Point::default());
        }
    }

    #[test]
    fn zoom_after_a_drag_preserves_the_anchor_and_fit_discards_both_offsets() {
        let viewport = bars::viewport(size(720., 480.), 0.);
        let drag = clamp_pan(point(42., -60.), size(800., 688.), viewport.size, 2.);
        let photo = Bounds::new(point(-14., -232.), size(800., 688.));
        let cursor = point(px(180.), px(125.));
        let next = anchored_pan(viewport, Some(photo), cursor, drag, 1.25);
        let anchor = cursor.map(f32::from) - viewport.center();
        assert_eq!(next - anchor, (drag - anchor) * 1.25);
        for zoom in [1., 0.8, 0.1] {
            assert_eq!(
                clamp_pan(next, size(400., 344.) * zoom, viewport.size, zoom),
                Point::default()
            );
        }
    }
}
