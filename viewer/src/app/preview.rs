// SPDX-License-Identifier: AGPL-3.0-only
use super::Viewer;
use crate::{
    assets::{LIKED, icon},
    media::Load,
};
use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, Context, CursorStyle, MouseButton, MouseDownEvent,
    MouseMoveEvent, Role, ScrollEvent, Window, div, ease_in_out, point, prelude::*, px, rgb, size,
};
use qitu_view::decode::{PREVIEW_EDGE, THUMB_EDGE};
use qitu_view::organizer::MediaSource;
use std::time::Duration;

fn tool(
    name: &'static str,
    label: &'static str,
    liked: bool,
    action: fn(&mut Viewer, &mut Context<Viewer>),
    cx: &mut Context<Viewer>,
) -> impl IntoElement + use<> {
    div()
        .id(name)
        .role(Role::Button)
        .aria_label(label)
        .size(px(34.))
        .flex_none()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x343748)))
        .active(|s| s.bg(rgb(0x42465c)))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(name, if liked { LIKED } else { 0xf3f4fc }))
        .on_click(cx.listener(move |s, _, _, cx| {
            action(s, cx);
            cx.notify();
        }))
}

impl Viewer {
    pub(super) fn stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let index = self.catalog.selected;
        let id = self.catalog.visible[index];
        let item = self.catalog.entry(id);
        let thumbnail_only = item.thumbnail_only();
        let liked = self.catalog.liked(id);
        let width = (f32::from(window.viewport_size().width) - 32.).max(1.);
        let height = (crate::platform::content_height(window) - 136.).max(1.);
        let viewport_top = 74. + crate::platform::title_height(window);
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
        self.images.prioritize(&[id, ahead]);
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
        let result = self.images.get(id, item, edge, settling, window, cx);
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
        let mut photo_bounds = None;
        let content = match result {
            Load::Ready(image, w, h) => {
                let is_thumbnail = pending
                    && matches!(self.images.thumbnail(id),Some(Load::Ready(ref thumbnail,..)) if std::sync::Arc::ptr_eq(&image,thumbnail));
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
                let clamp = |v: f32, size: f32, area: f32| {
                    let max = ((size - area) / 2.).max(0.);
                    v.clamp(-max, max)
                };
                self.pan.x = clamp(self.pan.x, pw, width);
                self.pan.y = clamp(self.pan.y, ph, height);
                let left = (((width - pw) / 2. + self.pan.x + 16.) * dpi).round() / dpi - 16.;
                let top = (((height - ph) / 2. + self.pan.y + viewport_top) * dpi).round() / dpi
                    - viewport_top;
                let bounds = Bounds {
                    origin: point(left, top),
                    size: size(pw, ph),
                };
                photo_bounds = Some(bounds);
                let photo = image.draw(bounds);
                if self.motion && !self.rapid && !pending {
                    photo
                        .with_animation(
                            ("picture", id),
                            Animation::new(Duration::from_millis(120)).with_easing(ease_in_out),
                            |d, t| d.opacity(0.5 + 0.5 * t),
                        )
                        .into_any_element()
                } else {
                    photo.into_any_element()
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
        let header = div()
            .w_full()
            .h(px(46.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(tool(
                "close",
                "返回图库 Esc",
                false,
                |s, cx| s.show_preview(false, cx),
                cx,
            ))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(item.title.clone()),
            )
            .child(format!("{} / {}", index + 1, self.catalog.visible.len()))
            .child(tool(
                "heart",
                if liked { super::UNLIKE } else { super::LIKE },
                liked,
                |s, cx| s.favorite(s.catalog.selected, cx),
                cx,
            ));
        let viewport = Bounds {
            origin: point(16., viewport_top),
            size: size(width, height),
        };
        let (tools, annotations) = self.preview_annotations(photo_bounds, viewport, window, cx);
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
                let delta = (f32::from(event.delta.pixel_delta(px(24.)).y) / 72.).clamp(-2., 2.);
                let before = s.zoom;
                s.resize(delta);
                let ratio = s.zoom / before;
                let x = f32::from(event.position.x) - 16. - width / 2.;
                let y = f32::from(event.position.y) - viewport_top - height / 2.;
                s.pan = point(x + (s.pan.x - x) * ratio, y + (s.pan.y - y) * ratio);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        if s.zoom == 1. && !s.actual {
                            s.zoom = 2.;
                        } else {
                            s.reset_zoom();
                        }
                    } else if s.zoom > 1. {
                        s.drag = Some(e.position);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if let Some(prior) = s.drag {
                    if e.pressed_button == Some(MouseButton::Left) {
                        s.pan.x += f32::from(e.position.x - prior.x);
                        s.pan.y += f32::from(e.position.y - prior.y);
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
        let footer = div()
            .flex_none()
            .h(px(34.))
            .w_full()
            .flex()
            .gap(px(7.))
            .items_center()
            .text_size(px(13.))
            .text_color(rgb(0xbfc5db))
            .child(div().flex_1().child(dimensions))
            .child(tool(
                "previous",
                "上一张",
                false,
                |s, _| s.select(s.catalog.selected.saturating_sub(1)),
                cx,
            ))
            .child(tool("smaller", "缩小", false, |s, _| s.resize(-1.), cx))
            .child(
                div()
                    .id("actual")
                    .role(Role::Button)
                    .aria_label(if thumbnail_only {
                        "切换缩略图像素与适应窗口"
                    } else {
                        "切换原图像素与适应窗口"
                    })
                    .w(px(64.))
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x343748)))
                    .child(label)
                    .on_click(cx.listener(|s, _, _, cx| {
                        let actual = !s.actual;
                        s.reset_zoom();
                        s.actual = actual;
                        cx.notify();
                    })),
            )
            .child(tool("larger", "放大", false, |s, _| s.resize(1.), cx))
            .child(tool("fit", "适应窗口 0", false, |s, _| s.reset_zoom(), cx))
            .child(tool(
                "next",
                "下一张",
                false,
                |s, _| s.select(s.catalog.selected + 1),
                cx,
            ))
            .child(div().flex_1().text_right().child(if width >= 880. {
                super::PREVIEW_HINT
            } else {
                "Esc 返回"
            }));
        div()
            .size_full()
            .bg(rgb(0x161822))
            .flex()
            .flex_col()
            .text_color(rgb(0xf3f4fc))
            .p(px(16.))
            .gap(px(12.))
            .child(header.children(tools))
            .child(stage)
            .child(footer)
            .into_any_element()
    }
}
