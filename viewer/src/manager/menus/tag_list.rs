// SPDX-License-Identifier: AGPL-3.0-only
//! Shared list geometry and keyboard focus loop for tag and folder dialogs.
use super::*;
use gpui::{UniformList, UniformListScrollHandle, canvas, fill};

// Keep the scroll cue outside the rows' click targets, without shifting
// either column when a search reduces the list to one page.
pub(super) const SCROLL_GUTTER: f32 = 8.;

pub(super) fn cycle(order: &[&FocusHandle], back: bool, window: &mut Window, cx: &mut App) {
    let current = order.iter().position(|f| f.is_focused(window)).unwrap_or(0);
    let delta = if back { order.len() - 1 } else { 1 };
    order[(current + delta) % order.len()].focus(window, cx);
}

fn body() -> Div {
    div().relative().w_full().flex_1().min_h_0()
}

pub(super) fn empty(t: Theme, message: &'static str) -> Div {
    body()
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(t.muted))
        .child(message)
}

pub(super) fn rows(t: Theme, handle: &UniformListScrollHandle, list: UniformList) -> Div {
    let scroll = handle.0.borrow().base_handle.clone();
    let indicator = canvas(
        |_, _, _| (),
        move |area, (), window, _| {
            if let Some((top, length, _)) = scroll_thumb(&scroll) {
                let bar = Bounds {
                    origin: point(area.left(), area.top() + px(top)),
                    size: size(area.size.width, px(length)),
                };
                window.paint_quad(fill(bar, rgb(t.muted)).corner_radii(px(2.)));
            }
        },
    )
    .absolute()
    .right(px(2.))
    .top_0()
    .bottom_0()
    .w(px(4.));
    body()
        .child(
            list.size_full()
                .min_w_0()
                .pr(px(SCROLL_GUTTER))
                .track_scroll(handle),
        )
        .child(indicator)
}
