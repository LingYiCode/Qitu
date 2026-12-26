// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{CursorStyle, Div, MouseUpEvent, Role, Size, Stateful, div, rgb};

const FOOT: f32 = 42.;
const THEME: Theme = Theme::new(true);

pub(super) struct Transform {
    zoom: f32,
    pan: Point<f32>,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            zoom: 1.,
            pan: Point::default(),
        }
    }
}

impl Transform {
    // All image coordinates are local to the stage. Only the cursor is window-relative.
    fn photo(&mut self, source: Size<f32>, area: Size<f32>) -> Bounds<f32> {
        let factor = (area.width / source.width).min(area.height / source.height) * self.zoom;
        let span = size(
            (source.width * factor).max(1.),
            (source.height * factor).max(1.),
        );
        self.pan = preview::clamp_pan(self.pan, span, area, self.zoom);
        Bounds::centered_at(area.center() + self.pan, span)
    }

    fn zoom(
        &mut self,
        steps: f32,
        source: Size<f32>,
        viewport: Bounds<f32>,
        cursor: Option<Point<Pixels>>,
    ) -> bool {
        if !steps.is_finite() {
            return false;
        }
        let mut next = (self.zoom * 1.25_f32.powf(steps)).clamp(0.25, 8.);
        if (next - 1.).abs() <= 8. * f32::EPSILON {
            next = 1.;
        }
        if next == self.zoom {
            return false;
        }
        let ratio = next / self.zoom;
        let photo = self.photo(source, viewport.size);
        self.pan = if let Some(pos) = cursor {
            preview::anchored_pan(viewport, Some(photo), pos, self.pan, ratio)
        } else {
            self.pan * ratio
        };
        self.zoom = next;
        self.photo(source, viewport.size);
        true
    }

    fn drag(&mut self, delta: Point<f32>, source: Size<f32>, area: Size<f32>) -> bool {
        let before = self.pan;
        let photo = self.photo(source, area);
        if photo.size.width > area.width {
            self.pan.x += delta.x;
        }
        if photo.size.height > area.height {
            self.pan.y += delta.y;
        }
        self.photo(source, area);
        before != self.pan
    }
}

fn viewport(window: &Window) -> Bounds<f32> {
    Bounds::new(
        point(0., crate::platform::title_height(window)),
        size(
            f32::from(window.viewport_size().width).max(1.),
            (crate::platform::content_height(window) - FOOT).max(1.),
        ),
    )
}

fn tool(symbol: &'static str, label: &'static str, hint: &'static str) -> Stateful<Div> {
    div()
        .id(symbol)
        .role(Role::Button)
        .aria_label(label)
        .tooltip(shell::tip(THEME, hint))
        .h(px(30.))
        .min_w(px(30.))
        .rounded(px(6.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|d| d.bg(rgb(THEME.hover)))
        .active(|d| d.bg(rgb(THEME.active)))
}

impl Reference {
    fn fit(&mut self, cx: &mut Context<Self>) {
        if self.transform.zoom != 1. || self.drag.is_some() {
            self.transform = Transform::default();
            self.drag = None;
            cx.notify();
        }
    }

    fn zoom(
        &mut self,
        delta: f32,
        cursor: Option<Point<Pixels>>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Load::Ready(_, width, height) = self.image
            && self.transform.zoom(
                delta,
                size(width as f32, height as f32),
                viewport(w),
                cursor,
            )
        {
            self.drag = None;
            cx.notify();
        }
    }

    fn move_image(&mut self, event: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(prior) = self.drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            cx.notify();
        } else if let Load::Ready(_, width, height) = self.image {
            self.drag = Some(event.position);
            if self.transform.drag(
                (event.position - prior).map(f32::from),
                size(width as f32, height as f32),
                viewport(w).size,
            ) {
                cx.notify();
            }
        }
    }

    fn release_drag(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    #[cfg(windows)]
    fn toggle_pin(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.pin_error = !crate::platform::set_topmost(window, !self.pinned);
        if !self.pin_error {
            self.pinned = !self.pinned;
        }
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let mods = e.keystroke.modifiers;
        if mods.alt || mods.control || mods.platform {
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" if !e.is_held => w.remove_window(),
            "0" => self.fit(cx),
            "b" if !e.is_held && !mods.shift => {
                self.background = self.background.next();
                cx.notify();
            }
            "+" | "=" => self.zoom(1., None, w, cx),
            "-" => self.zoom(-1., None, w, cx),
            #[cfg(windows)]
            "p" if !e.is_held && !mods.shift => self.toggle_pin(w, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn stage(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let canvas = div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x121317))
            .text_color(rgb(THEME.muted));
        let (frame, width, height) = match &self.image {
            Load::Pending => return canvas.child("正在读取参考图…"),
            Load::Failed(err) => return canvas.child(format!("无法打开参考图 · {}", err.text())),
            Load::Ready(frame, width, height) => (frame.clone(), *width, *height),
        };
        let photo = self
            .transform
            .photo(size(width as f32, height as f32), viewport(window).size);
        canvas
            .child(frame.draw(photo, self.background.backdrop()))
            .when(self.transform.zoom > 1., |d| {
                d.cursor(if self.drag.is_some() {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
            })
            .on_scroll(cx.listener(|s, e: &ScrollEvent, w, cx| {
                if let Some(steps) = preview::wheel_steps(e.delta) {
                    s.zoom(steps, Some(e.position), w, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    s.focus.focus(w, cx);
                    if e.click_count == 2 {
                        s.fit(cx);
                    } else if s.transform.zoom > 1. {
                        s.drag = Some(e.position);
                        cx.notify();
                    }
                }),
            )
            .when_some(self.note, |d, text| {
                d.child(
                    div()
                        .absolute()
                        .top(px(8.))
                        .left(px(8.))
                        .rounded(px(5.))
                        .px(px(8.))
                        .py(px(4.))
                        .bg(rgb(THEME.bar))
                        .text_color(rgb(THEME.ink))
                        .child(text),
                )
            })
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let bar = div()
            .flex_none()
            .w_full()
            .h(px(FOOT))
            .px(px(9.))
            .flex()
            .items_center()
            .gap(px(3.))
            .bg(rgb(THEME.bar));
        let bar = if !matches!(self.image, Load::Ready(..)) {
            bar.child(div().text_color(rgb(THEME.muted)).child("Esc 关闭参考窗"))
        } else {
            let zoom = |symbol, name, hint, steps, cx: &mut Context<Self>| {
                tool(symbol, name, hint)
                    .child(icon(symbol, 16., THEME.ink))
                    .on_click(cx.listener(move |s, _, w, cx| s.zoom(steps, None, w, cx)))
            };
            bar.child(zoom("smaller", "缩小", "缩小    −", -1., cx))
                .child(
                    div()
                        .id("multiplier")
                        .w(px(42.))
                        .text_center()
                        .flex_none()
                        .tooltip(shell::tip(THEME, "滚轮缩放，按 B 切换本窗图片底色"))
                        .child(format!("{:.2}×", self.transform.zoom)),
                )
                .child(zoom("larger", "放大", "放大    +", 1., cx))
                .child(
                    tool("fit", "适应窗口", "适应窗口    双击或 0")
                        .child(icon("fit", 16., THEME.ink))
                        .on_click(cx.listener(|s, _, _, cx| s.fit(cx))),
                )
        };
        let bar = bar.child(div().flex_1());
        #[cfg(windows)]
        let bar = {
            let (title, hint) = if self.pinned {
                ("已置顶", "取消置顶，恢复普通窗口    P")
            } else {
                ("置顶", "让参考图保持在其他窗口上方    P")
            };
            let color = if self.pinned { THEME.accent } else { THEME.ink };
            bar.child(
                tool("pin", "置顶参考窗", hint)
                    .role(Role::Switch)
                    .aria_toggled(self.pinned.into())
                    .aria_description(hint)
                    .w(px(76.))
                    .gap(px(5.))
                    .when(self.pinned, |d| d.bg(rgb(THEME.active)))
                    .child(icon("pin", 16., color))
                    .text_color(rgb(color))
                    .child(title)
                    .on_click(cx.listener(|s, _, w, cx| s.toggle_pin(w, cx))),
            )
            .when(self.pin_error, |bar| {
                bar.child(
                    div()
                        .absolute()
                        .bottom(px(FOOT + 8.))
                        .right(px(8.))
                        .rounded(px(5.))
                        .px(px(8.))
                        .py(px(4.))
                        .bg(rgb(THEME.bar))
                        .child("置顶切换失败，请重试"),
                )
            })
        };
        bar
    }
}

impl Render for Reference {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .track_focus(&self.focus)
            .font_family(crate::platform::UI_FONT)
            .text_size(px(12.))
            .text_color(rgb(THEME.ink))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::move_image))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_drag))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_drag))
            .child(self.stage(window, cx))
            .child(self.footer(cx));
        #[cfg(target_os = "linux")]
        let body =
            crate::platform::decorate(body, TITLE, true, window, cx, |_, w, _| w.remove_window());
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_anchor_accounts_for_title_bar_and_panning_stops_at_each_edge() {
        let mut t = Transform::default();
        let src = size(1600., 1200.);
        let stage = Bounds::new(point(0., 34.), size(320., 240.));
        let cursor = point(px(240.), px(94.));
        assert!(t.zoom(1., src, stage, Some(cursor)));
        let photo = t.photo(src, stage.size);
        assert_eq!(
            photo.origin + point(photo.size.width * 0.75, photo.size.height * 0.25),
            point(240., 60.)
        );
        assert!(t.drag(point(900., -900.), src, stage.size));
        assert_eq!(t.pan, point(40., -30.));
        assert!(!t.drag(point(3., -1.), src, stage.size));
        assert!(t.drag(point(-900., 900.), src, stage.size));
        assert_eq!(t.pan, point(-40., 30.));
        assert!(t.zoom(-1., src, stage, None));
        assert_eq!(t.photo(src, stage.size).origin, Point::default());
    }

    #[test]
    fn blank_margins_zoom_about_center_and_resize_never_exposes_a_gap() {
        let mut t = Transform::default();
        let src = size(16384., 1.);
        let stage = Bounds::new(point(0., 0.), size(300., 200.));
        assert!(t.zoom(20., src, stage, Some(point(px(10.), px(10.)))));
        assert_eq!(t.pan, Point::default());
        assert!(!t.zoom(1., src, stage, None));
        assert!(!t.drag(point(0., 50.), src, stage.size));
        assert!(t.drag(point(10000., 0.), src, stage.size));
        let small = t.photo(src, size(160., 180.));
        assert_eq!(small.left(), 0.);
        assert_eq!(small.size.height, 1.);
        assert!(t.zoom(-40., src, stage, None));
        assert_eq!(t.pan, Point::default());
        assert!(!t.zoom(f32::NAN, src, stage, None));
    }
}
