// SPDX-License-Identifier: AGPL-3.0-only
//! Fullscreen toolbars float over a fixed image viewport. GPUI keeps their
//! hover state only for the lifetime of this view, including during GIF playback.
use super::*;
use gpui::{Animation, AnimationExt, App, Div, ease_out_quint, rgba};
use std::time::Duration;

pub(super) fn viewport(content: Size<f32>, title: f32, immersive: bool) -> Bounds<f32> {
    if immersive {
        Bounds::new(
            point(0., title),
            size(content.width.max(1.), content.height.max(1.)),
        )
    } else {
        bars::viewport(content, title)
    }
}

pub(super) fn dock(
    top: bool,
    bar: Div,
    motion: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let state = window.use_keyed_state(("preview-dock-state", usize::from(top)), cx, |_, _| false);
    let open = *state.read(cx);
    let hover = state.clone();
    let name = if top {
        "显示全屏工具栏"
    } else {
        "显示翻页和播放控件"
    };
    // Use the same hover target for the thin trigger and the larger toolbar.
    // It stays open while crossing the gap to a button. No per-move invalidation.
    let edge = div()
        .id(("preview-dock", usize::from(top)))
        .absolute()
        .left_0()
        .right_0()
        .when_else(top, |d| d.top_0(), |d| d.bottom_0())
        .occlude()
        .on_scroll(|_, _, cx| cx.stop_propagation())
        .on_hover(move |inside, _, cx| {
            if *inside != *hover.read(cx) {
                hover.update(cx, |shown, cx| {
                    *shown = *inside;
                    cx.notify();
                });
            }
        });
    if !open {
        return edge
            .child(
                div()
                    .id(("reveal-preview-dock", usize::from(top)))
                    .role(Role::Button)
                    .aria_label(name)
                    .aria_description("将指针移至屏幕边缘显示工具，按 Esc 退出全屏")
                    .w_full()
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(
                        div()
                            .w(px(44.))
                            .h(px(5.))
                            .rounded_full()
                            .bg(rgba(0xffffff91))
                            .border_1()
                            .border_color(rgba(0x10131c88)),
                    )
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        state.update(cx, |shown, cx| {
                            *shown = true;
                            cx.notify();
                        });
                    }),
            )
            .into_any_element();
    }
    let panel = div()
        .w_full()
        .px(px(bars::PAD))
        .py(px(8.))
        .bg(rgba((bars::CANVAS << 8) | 0xf0))
        .child(bar);
    if motion {
        edge.child(panel.with_animation(
            ("reveal-preview", usize::from(top)),
            Animation::new(Duration::from_millis(110)).with_easing(ease_out_quint()),
            |d, t| d.opacity(0.65 + 0.35 * t),
        ))
        .into_any_element()
    } else {
        edge.child(panel).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_keeps_a_fixed_image_and_pointer_origin() {
        for title in [0., 34.] {
            for screen in [size(720., 480.), size(1536., 864.), size(1000.5, 725.5)] {
                let content = size(screen.width, screen.height - title);
                let full = viewport(content, title, true);
                assert_eq!(full.origin, point(0., title));
                assert_eq!(full.size, content);
                let regular = viewport(content, title, false);
                assert_eq!(regular, bars::viewport(content, title));
                assert_eq!(regular.center(), full.center());
                let image = Bounds::new(Point::default(), content);
                for corner in [
                    Point::default(),
                    point(content.width - 1., content.height - 1.),
                ] {
                    let pos = (full.origin + corner).map(px);
                    let pan = anchored_pan(full, Some(image), pos, Point::default(), 2.);
                    let clamped = clamp_pan(pan, content * 2., content, 2.);
                    assert_eq!(corner * 2. - content.center() + clamped, corner);
                }
            }
        }
    }
}
