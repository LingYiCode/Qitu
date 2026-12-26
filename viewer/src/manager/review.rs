// SPDX-License-Identifier: AGPL-3.0-only
use super::shell::WorkspaceTip;
use super::*;
use crate::{frame::Frame, media::Job};
use gpui::{AnyElement, Div, FontWeight, ObjectFit, Role, SharedString, Size, div, img, rgb};
use qitu_view::{decode, organizer::MediaSource};

const MIN_SCALE: f32 = 0.3;
const MAX_SCALE: f32 = 5.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum CompareAction {
    Zoom(f32),
    Fit,
    Close,
}

impl CompareAction {
    fn key(key: &str, held: bool) -> Option<Self> {
        match key {
            "+" | "=" => Some(Self::Zoom(1.)),
            "-" => Some(Self::Zoom(-1.)),
            "0" => Some(Self::Fit),
            "escape" | "c" | "space" if !held => Some(Self::Close),
            _ => None,
        }
    }

    fn wheel(event: &ScrollEvent) -> Self {
        let delta = f32::from(event.delta.pixel_delta(px(24.)).y);
        Self::Zoom((delta / 72.).clamp(-2., 2.))
    }

    // Each image has a different fit factor. Only the multiplier is shared.
    fn next_scale(self, scale: f32) -> Option<f32> {
        match self {
            Self::Zoom(steps) if steps.is_finite() && steps != 0. => {
                Some((scale * 1.25_f32.powf(steps)).clamp(MIN_SCALE, MAX_SCALE))
            }
            Self::Zoom(_) => Some(scale),
            Self::Fit => Some(1.),
            Self::Close => None,
        }
    }
}

pub(super) struct Comparison {
    ids: [usize; 2],
    frames: [Load; 2],
    scale: f32,
    swapped: bool,
    _job: Job,
}

impl Comparison {
    // Only the presentation order changes. Async results still target their original slots.
    fn order(&self) -> [usize; 2] {
        if self.swapped { [1, 0] } else { [0, 1] }
    }

    fn image_bounds(&self, pane: Size<f32>, source: Size<f32>) -> Bounds<f32> {
        let fit = (pane.width / source.width.max(1.)).min(pane.height / source.height.max(1.));
        let zoom = fit * self.scale;
        let (w, h) = (source.width * zoom, source.height * zoom);
        Bounds {
            origin: point((pane.width - w) / 2., (pane.height - h) / 2.),
            size: size(w, h),
        }
    }
}

impl Viewer {
    pub(super) fn compare(&mut self, cx: &mut Context<Self>) {
        if self.selection.len() != 2 {
            self.message("按住 Ctrl 选择两张图片，再按 C 对比。", cx);
            return;
        }
        let mut selected = self
            .catalog
            .visible
            .iter()
            .copied()
            .filter(|id| self.selection.contains(id));
        let (Some(first), Some(second)) = (selected.next(), selected.next()) else {
            return;
        };
        self.compare_ids([first, second], cx);
    }

    pub(super) fn compare_ids(&mut self, ids: [usize; 2], cx: &mut Context<Self>) {
        self.notice = None;
        const EDGE: u32 = 1600;
        let paths = ids.map(|id| self.catalog.entry(id).paths_for(EDGE));
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let executor = cx.background_executor().clone();
        self.images.prioritize(&ids);
        let task = cx.spawn(async move |weak, cx| {
            // Decode sequentially. Each side holds at most one 1600 px preview.
            for (i, (path, thumb)) in paths.into_iter().enumerate() {
                if token.load(Ordering::Relaxed) {
                    break;
                }
                let read = token.clone();
                let result = executor
                    .spawn(async move {
                        match decode::load(&path, thumb.as_deref(), EDGE, &read) {
                            Ok(picture) => Frame::new(picture.bgra, false, &read)
                                .map_or(Load::Pending, |frame| {
                                    Load::Ready(frame, picture.width, picture.height)
                                }),
                            Err(error) => Load::Failed(error),
                        }
                    })
                    .await;
                let _ = weak.update(cx, |s, cx| {
                    if let Some(pair) = &mut s.comparison
                        && !token.load(Ordering::Relaxed)
                    {
                        pair.frames[i] = result;
                        cx.notify();
                    }
                });
            }
        });
        self.peeking = false;
        self.comparison = Some(Comparison {
            ids,
            frames: [Load::Pending, Load::Pending],
            scale: 1.,
            swapped: false,
            _job: Job::new(cancel, task),
        });
        cx.notify();
    }

    pub(super) fn close_compare(&mut self, cx: &mut Context<Self>) {
        if let Some(pair) = self.comparison.take() {
            for frame in pair.frames {
                if let Load::Ready(image, ..) = frame {
                    image.release(cx, None);
                }
            }
            cx.notify();
        }
    }

    pub(super) fn compare_key(&mut self, key: &str, held: bool, cx: &mut Context<Self>) {
        if let Some(action) = CompareAction::key(key, held) {
            self.apply_compare(action, cx);
        }
    }

    fn apply_compare(&mut self, action: CompareAction, cx: &mut Context<Self>) {
        let Some(pair) = self.comparison.as_mut() else {
            return;
        };
        let Some(scale) = action.next_scale(pair.scale) else {
            self.close_compare(cx);
            return;
        };
        if pair.scale != scale {
            pair.scale = scale;
            cx.notify();
        }
    }

    fn compare_zoom(&self, scale: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let step = |larger: bool, cx: &mut Context<Self>| {
            let (symbol, name, key, tip, disabled, limit) = if larger {
                (
                    "larger",
                    "同步放大",
                    "+ =",
                    "同步放大    + / =",
                    scale >= MAX_SCALE,
                    "已放大至上限",
                )
            } else {
                (
                    "smaller",
                    "同步缩小",
                    "-",
                    "同步缩小    -",
                    scale <= MIN_SCALE,
                    "已缩小至下限",
                )
            };
            let button = div()
                .id(symbol)
                .role(Role::Button)
                .aria_label(name)
                .aria_keyshortcuts(key)
                .size(px(32.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .child(icon(symbol, 16., t.ink));
            if disabled {
                button
                    .aria_description(limit)
                    .opacity(0.4)
                    .cursor_default()
                    .workspace_tip(self, limit)
            } else {
                button
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(t.hover)))
                    .active(|d| d.bg(rgb(t.active)))
                    .workspace_tip(self, tip)
                    .on_click(cx.listener(move |s, _: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        s.focus.focus(window, cx);
                        s.apply_compare(CompareAction::Zoom(if larger { 1. } else { -1. }), cx);
                    }))
            }
        };
        let value = format!("{scale:.2}×");
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(38.))
            .px(px(2.))
            .bg(rgb(t.bar))
            .border_1()
            .border_color(rgb(t.line))
            .rounded(px(9.))
            .child(step(false, cx))
            .child(
                div()
                    .id("compare-scale")
                    .role(Role::Label)
                    // AccessKit exposes a Label's value as its UIA and AT-SPI name.
                    .aria_value(format!("适配倍率 {value}"))
                    .workspace_tip(self, "两张图分别适应窗口时为 1.00×")
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .w(px(112.))
                    .whitespace_nowrap()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(t.muted))
                            .child("适配倍率"),
                    )
                    .child(
                        div()
                            .w(px(44.))
                            .text_center()
                            .font_weight(FontWeight::MEDIUM)
                            .child(value),
                    ),
            )
            .child(step(true, cx))
            .child(div().mx(px(4.)).w(px(1.)).h(px(16.)).bg(rgb(t.edge)))
            .child(
                self.tool("fit", "适应窗口", scale == 1., cx, |s, _, cx| {
                    s.apply_compare(CompareAction::Fit, cx);
                })
                .size(px(32.))
                .aria_keyshortcuts("0")
                .workspace_tip(self, "适应窗口    0"),
            )
    }

    pub(super) fn comparison(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let pair = self.comparison.as_ref().unwrap();
        let viewport = f32::from(window.viewport_size().width);
        let width = (viewport - 44.) / 2.;
        let height = (crate::platform::content_height(window) - 116.).max(1.);
        let sides = pair.order().map(|i| {
            let id = pair.ids[i];
            let entry = self.catalog.entry(id);
            let preview = match &pair.frames[i] {
                Load::Ready(image, ..) => image.clone().draw(pair.image_bounds(
                    size(width, height),
                    size(entry.width as f32, entry.height as f32),
                )),
                Load::Pending => div().child("正在载入…"),
                Load::Failed(error) => div().child(error.text()),
            };
            let title = SharedString::from(entry.title.clone());
            div()
                .w(px(width))
                .flex_none()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .gap(px(9.))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(height))
                        .flex_none()
                        .overflow_hidden()
                        .rounded(px(9.))
                        .bg(rgb(t.bar))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(preview),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            div()
                                .id(("compare-title", i))
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .workspace_tip(self, title.clone())
                                .child(title),
                        )
                        .child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .text_color(rgb(t.muted))
                                .child(format!(
                                    "{}{} × {}",
                                    if entry.thumbnail_only() {
                                        "仅缩略图 · 原件 "
                                    } else {
                                        ""
                                    },
                                    entry.width,
                                    entry.height
                                )),
                        ),
                )
        });
        let head = div()
            .h(px(44.))
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.))
            .whitespace_nowrap()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        self.tool("close", "退出对比", false, cx, |s, _, cx| {
                            s.close_compare(cx)
                        })
                        .size(px(32.))
                        .aria_keyshortcuts("Escape C Space")
                        .workspace_tip(self, "退出对比    Esc / C / 空格"),
                    )
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .child("并排对比"),
                    ),
            )
            .child(self.compare_zoom(pair.scale, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(px(12.))
                    .when(viewport >= 720., |d| {
                        d.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(t.muted))
                                .child(if viewport >= 900. {
                                    "滚轮同步缩放  ·  Esc 返回"
                                } else {
                                    "Esc 返回"
                                }),
                        )
                    })
                    .child(
                        self.button("swap", "交换左右", cx, |s, _, _, _| {
                            if let Some(pair) = &mut s.comparison {
                                pair.swapped = !pair.swapped;
                            }
                        })
                        .h(px(32.))
                        .px(px(10.))
                        .bg(rgb(t.soft))
                        .child("交换左右"),
                    ),
            );
        div()
            .size_full()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                s.apply_compare(CompareAction::wheel(e), cx);
            }))
            .child(head)
            .child(div().flex_1().flex().gap(px(12.)).children(sides))
            .into_any_element()
    }

    pub(super) fn hover_at(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let x = f32::from(p.x) - self.canvas.origin.x;
        let y = f32::from(p.y) - self.canvas.origin.y;
        let hit = (y >= 0. && y < self.canvas.size.height)
            .then(|| self.layout.hit(x, y + self.scroll))
            .flatten();
        if self.hover != hit {
            self.hover = hit;
            cx.notify();
        }
    }

    pub(super) fn peek_panel(&self, window: &Window) -> Option<Div> {
        let index = self.hover?;
        let id = *self.catalog.visible.get(index)?;
        let tile = self.layout.tiles.get(index)?;
        let Load::Ready(frame, ..) = self.images.thumbnail(id)? else {
            return None;
        };
        let item = self.catalog.entry(id);
        let t = self.theme;
        let vw = f32::from(window.viewport_size().width);
        let vh = crate::platform::content_height(window);
        let scale = ((vw * 0.42).min(510.) / item.width.max(1) as f32)
            .min((vh * 0.68) / item.height.max(1) as f32);
        let w = (item.width as f32 * scale).max(1.);
        let h = (item.height as f32 * scale).max(1.);
        let x = self.canvas.origin.x + tile.x;
        let y = self.canvas.origin.y + tile.y - self.scroll - crate::platform::title_height(window);
        let left = if x + tile.w + w + 48. < vw {
            x + tile.w + 16.
        } else {
            x - w - 32.
        };
        Some(
            div()
                .absolute()
                .left(px(left.clamp(12., (vw - w - 28.).max(12.))))
                .top(px(
                    (y + (tile.h - h) / 2.).clamp(12., (vh - h - 62.).max(12.))
                ))
                .w(px(w + 18.))
                .p(px(8.))
                .rounded(px(12.))
                .bg(rgb(t.bg))
                .border_1()
                .border_color(rgb(t.edge))
                .shadow_xl()
                .child(
                    img(frame.thumbnail())
                        .w(px(w))
                        .h(px(h))
                        .rounded(px(8.))
                        .object_fit(ObjectFit::Contain),
                )
                .child(div().mt(px(6.)).truncate().text_size(px(12.)).child(
                    if item.thumbnail_only() {
                        format!("仅缩略图 · {}", item.title)
                    } else {
                        item.title.clone()
                    },
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::ScrollDelta;

    #[test]
    fn swapping_keeps_decode_slots_and_the_relative_scale_for_both_shapes() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let mut pair = Comparison {
            ids: [8, 15],
            frames: [Load::Pending, Load::Pending],
            scale: 1.,
            swapped: false,
            _job: Job::new(cancelled.clone(), gpui::Task::ready(())),
        };
        let pane = size(320., 200.);
        let sources = [size(800., 400.), size(400., 800.)];
        let bounds = |pair: &Comparison| pair.order().map(|i| pair.image_bounds(pane, sources[i]));
        let [wide, tall] = bounds(&pair);
        assert_eq!(wide.size, size(320., 160.));
        assert_eq!(tall.size, size(100., 200.));
        pair.scale = CompareAction::Zoom(1.).next_scale(pair.scale).unwrap();
        pair.swapped = true;
        let [tall, wide] = bounds(&pair);
        assert_eq!(tall, Bounds::new(point(97.5, -25.), size(125., 250.)));
        assert_eq!(wide, Bounds::new(point(-40., 0.), size(400., 200.)));
        assert_eq!(pair.ids, [8, 15]);
        assert!(!cancelled.load(Ordering::Relaxed));
        drop(pair);
        assert!(cancelled.load(Ordering::Relaxed));
    }

    #[test]
    fn compare_keys_repeat_zoom_but_never_repeat_exit() {
        for key in ["+", "="] {
            let initial = CompareAction::key(key, false).unwrap();
            let repeat = CompareAction::key(key, true).unwrap();
            assert_eq!(initial.next_scale(1.), Some(1.25));
            assert_eq!(repeat.next_scale(1.25), Some(1.5625));
        }
        let minus = CompareAction::key("-", true).unwrap();
        assert_eq!(minus.next_scale(1.25), Some(1.));
        for key in ["c", "escape", "space"] {
            assert_eq!(CompareAction::key(key, false).unwrap().next_scale(2.), None);
            assert_eq!(CompareAction::key(key, true), None);
        }
        for key in ["1", "f", "t", "delete"] {
            assert_eq!(CompareAction::key(key, false), None);
        }
    }

    #[test]
    fn zoom_is_bounded_and_zero_restores_relative_fit() {
        let mut scale = 1.;
        for (step, limit) in [(1., MAX_SCALE), (-1., MIN_SCALE)] {
            for _ in 0..32 {
                scale = CompareAction::Zoom(step).next_scale(scale).unwrap();
            }
            assert_eq!(scale, limit);
            assert_eq!(CompareAction::Zoom(step).next_scale(scale), Some(limit));
            assert_eq!(
                CompareAction::key("0", false).unwrap().next_scale(scale),
                Some(1.)
            );
        }
        assert_eq!(CompareAction::Fit.next_scale(1.), Some(1.));
    }

    #[test]
    fn wheel_and_trackpad_share_zoom_steps_without_horizontal_drift() {
        let wheel = |delta| {
            CompareAction::wheel(&ScrollEvent {
                delta,
                ..Default::default()
            })
        };
        assert_eq!(
            wheel(ScrollDelta::Lines(point(0., 3.))),
            CompareAction::Zoom(1.)
        );
        for (pixels, step) in [
            (0., 0.),
            (18., 0.25),
            (-36., -0.5),
            (720., 2.),
            (-720., -2.),
        ] {
            let action = wheel(ScrollDelta::Pixels(point(px(35.), px(pixels))));
            assert_eq!(action, CompareAction::Zoom(step));
        }
        assert_eq!(CompareAction::Zoom(f32::NAN).next_scale(1.25), Some(1.25));
    }
}
