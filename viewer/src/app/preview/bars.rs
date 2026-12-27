// SPDX-License-Identifier: AGPL-3.0-only
//! Common geometry and controls for single-image and side-by-side viewing.
use super::*;
use crate::assets::workspace::Theme;
use gpui::{Div, FontWeight, SharedString, Stateful};
use std::ops::RangeInclusive;

pub(in crate::app) const CANVAS: u32 = 0x161822;
pub(in crate::app) const INK: Theme = Theme::new(true);
pub(in crate::app) const PAD: f32 = 16.;
pub(in crate::app) const GAP: f32 = 12.;
pub(in crate::app) const BAR: f32 = 40.;
const HIT: f32 = 32.;
const ZOOM_WIDTH: f32 = 224.;

pub(in crate::app) fn viewport(content: Size<f32>, title: f32) -> Bounds<f32> {
    let rim = PAD + BAR + GAP;
    Bounds::new(
        point(PAD, title + rim),
        size(
            (content.width - 2. * PAD).max(1.),
            (content.height - 2. * rim).max(1.),
        ),
    )
}

// The zoom cluster owns its width. Neither a long title nor an extra
// annotation action can displace it or crowd the opposite side.
pub(in crate::app) fn compact(width: f32) -> bool {
    (width - ZOOM_WIDTH) * 0.5 - GAP < 332.
}

fn adjacent(index: usize, count: usize, next: bool) -> Option<usize> {
    let to = if next {
        index.checked_add(1)?
    } else {
        index.checked_sub(1)?
    };
    (to < count).then_some(to)
}

pub(in crate::app) fn bar(left: Div, middle: Div, right: Div) -> Div {
    let side = |d: Div| d.flex_1().min_w_0().flex().items_center().overflow_hidden();
    div()
        .h(px(BAR))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(GAP))
        .whitespace_nowrap()
        .child(side(left))
        .child(middle.flex_none())
        .child(side(right).justify_end())
}

pub(in crate::app) fn divider() -> Div {
    div().w(px(1.)).h(px(16.)).flex_none().bg(rgb(INK.edge))
}

pub(in crate::app) fn heading(back: Stateful<Div>, title: &'static str) -> Div {
    div()
        .gap(px(10.))
        .child(back.child(icon("previous", INK.ink)))
        .child(
            div()
                .flex_none()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
}

pub(in crate::app) enum Zoom {
    Step(f32),
    Fit,
}

impl Viewer {
    pub(in crate::app) fn preview_button(
        &self,
        id: &'static str,
        name: &'static str,
        keys: &'static str,
        tip: impl Into<SharedString>,
        disabled: Option<&'static str>,
    ) -> Stateful<Div> {
        let button = div()
            .id(id)
            .role(Role::Button)
            .aria_label(name)
            .aria_keyshortcuts(keys)
            .size(px(HIT))
            .flex_none()
            .rounded(px(7.))
            .flex()
            .items_center()
            .justify_center();
        if let Some(reason) = disabled {
            self.preview_tip(
                crate::platform::aria_disabled(button)
                    .aria_description(reason)
                    .opacity(0.35)
                    .cursor_default(),
                reason,
            )
        } else {
            self.preview_tip(
                button
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(INK.hover)))
                    .active(|s| s.bg(rgb(INK.active))),
                tip,
            )
        }
    }

    pub(in crate::app) fn zoom_tools(
        &self,
        scale: f32,
        limits: RangeInclusive<f32>,
        linked: bool,
        reading: Stateful<Div>,
        apply: fn(&mut Self, Zoom, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        let step = |grow: bool, cx: &mut Context<Self>| {
            let (id, label, key, disabled) = if grow {
                (
                    "larger",
                    if linked { "同步放大" } else { "放大" },
                    "+ =",
                    (scale >= *limits.end()).then_some("已放大至上限"),
                )
            } else {
                (
                    "smaller",
                    if linked { "同步缩小" } else { "缩小" },
                    "-",
                    (scale <= *limits.start()).then_some("已缩小至下限"),
                )
            };
            let tip = format!("{label}    {}", if grow { "+ / =" } else { "-" });
            let button = self
                .preview_button(id, label, key, tip, disabled)
                .child(icon(id, INK.ink));
            // Do not register a click action on disabled controls.
            button.when(disabled.is_none(), |d| {
                d.on_click(cx.listener(move |s, _, _, cx| {
                    cx.stop_propagation();
                    apply(s, Zoom::Step(if grow { 1. } else { -1. }), cx);
                    cx.notify();
                }))
            })
        };
        div()
            .w(px(ZOOM_WIDTH))
            .h(px(38.))
            .px(px(2.))
            .rounded(px(9.))
            .border_1()
            .border_color(rgb(INK.line))
            .bg(rgb(INK.bar))
            .flex()
            .items_center()
            .child(step(false, cx))
            .child(
                reading
                    .flex_1()
                    .min_w_0()
                    .h(px(HIT))
                    .flex()
                    .items_center()
                    .justify_center(),
            )
            .child(step(true, cx))
            .child(divider().mx(px(4.)))
            .child(
                self.preview_button("fit", "适应窗口", "0", "适应窗口    0", None)
                    .child(icon("fit", INK.muted))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        apply(s, Zoom::Fit, cx);
                        cx.notify();
                    })),
            )
    }

    pub(super) fn single_zoom(
        &self,
        label: String,
        thumbnail_only: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let hint = if self.actual {
            "恢复适应窗口    0"
        } else if thumbnail_only {
            "查看缩略图实际像素    1"
        } else {
            "查看实际像素    1"
        };
        let reading = self
            .preview_button("actual", "切换实际像素与适应窗口", "1 0", hint, None)
            .aria_value(label.clone())
            .aria_toggled(self.actual.into())
            .font_weight(FontWeight::MEDIUM)
            .child(label)
            .on_click(cx.listener(|s, _, _, cx| {
                let actual = !s.actual;
                s.reset_zoom();
                s.actual = actual;
                cx.notify();
            }));
        self.zoom_tools(
            self.zoom,
            0.1..=12.,
            false,
            reading,
            |s, action, _| match action {
                Zoom::Step(delta) => s.resize(delta),
                Zoom::Fit => s.reset_zoom(),
            },
            cx,
        )
    }

    pub(super) fn pager(&self, cx: &mut Context<Self>) -> Div {
        let index = self.catalog.selected;
        let count = self.catalog.visible.len();
        let turn = |next: bool, cx: &mut Context<Self>| {
            let (id, label, key, limit) = if next {
                ("next", "下一张", "ArrowRight", "已是最后一张")
            } else {
                ("previous", "上一张", "ArrowLeft", "已是第一张")
            };
            let disabled = adjacent(index, count, next).is_none().then_some(limit);
            let hint = if next {
                "下一张    右方向键"
            } else {
                "上一张    左方向键"
            };
            self.preview_button(id, label, key, hint, disabled)
                .child(icon(id, INK.ink))
                .when(disabled.is_none(), |d| {
                    d.on_click(cx.listener(navigate(move |s, _| {
                        if let Some(i) = adjacent(s.catalog.selected, s.catalog.visible.len(), next)
                        {
                            s.select(i);
                        }
                    })))
                })
        };
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(turn(false, cx))
            .child(
                div()
                    .id("preview-counter")
                    .role(Role::Label)
                    .aria_value(format!("第 {} 张，共 {count} 张", index + 1))
                    .w(px(if count < 1000 { 76. } else { 132. }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_color(rgb(INK.ink))
                            .font_weight(FontWeight::MEDIUM)
                            .child((index + 1).to_string()),
                    )
                    .child("/")
                    .child(count.to_string()),
            )
            .child(turn(true, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_and_dpi_independent_viewport_keeps_matching_margins() {
        for (w, h) in [(720., 480.), (1360., 820.), (1049.5, 615.5)] {
            for title in [0., 34.] {
                let rect = viewport(size(w, h - title), title);
                assert_eq!(rect.origin, point(16., title + 68.));
                assert_eq!(rect.right(), w - 16.);
                assert_eq!(rect.bottom(), h - 68.);
                assert_eq!(rect.center(), point(w * 0.5, (h + title) * 0.5));
            }
        }
    }

    #[test]
    fn narrow_toolbars_keep_room_for_mark_visibility_and_a_title() {
        for w in 720..=1600 {
            let content = w as f32 - 2. * PAD;
            let side = (content - ZOOM_WIDTH) * 0.5 - GAP;
            let action = if compact(content) { HIT } else { 92. };
            let all = HIT + 6. + 70. + 5. + action + 6. + action;
            assert!(all <= side && side >= 210.);
            assert_eq!(PAD + side + GAP + ZOOM_WIDTH * 0.5, w as f32 * 0.5);
        }
    }

    #[test]
    fn paging_never_wraps_or_resets_the_current_image_at_an_endpoint() {
        for count in [1, 2, 18, 200_000] {
            assert_eq!(adjacent(0, count, false), None);
            assert_eq!(adjacent(count - 1, count, true), None);
        }
        assert_eq!(adjacent(0, 2, true), Some(1));
        assert_eq!(adjacent(1, 2, false), Some(0));
        assert_eq!(adjacent(0, 0, true), None);
    }
}
