// SPDX-License-Identifier: AGPL-3.0-only
use super::shell::WorkspaceTip;
use super::*;
use crate::{frame::Frame, media::Job};
use gpui::{
    AnyElement, CursorStyle, Div, FontWeight, MouseUpEvent, ObjectFit, Role, SharedString, Size,
    div, img, rgb,
};
use qitu_view::{decode, organizer::MediaSource};

mod pan;
use pan::Pan;

const MIN_SCALE: f32 = 0.3;
const MAX_SCALE: f32 = 5.;
const PADDING: f32 = 16.;
const HEAD: f32 = 44.;
const ROW_GAP: f32 = 10.;
const GUTTER: f32 = 12.;
const CAPTION: f32 = 30.;
const PAN_TIP: &str =
    "滚轮围绕指针同步缩放。放大后拖动两张图，先按住 Shift 再拖动可只移动一张。按 0 适应窗口。";

fn panes(viewport: Size<f32>, title: f32) -> [Bounds<f32>; 2] {
    let width = ((viewport.width - PADDING * 2. - GUTTER) / 2.).max(1.);
    let height = (viewport.height - PADDING * 2. - HEAD - ROW_GAP - CAPTION).max(1.);
    let y = title + PADDING + HEAD + ROW_GAP;
    [PADDING, PADDING + width + GUTTER].map(|x| Bounds::new(point(x, y), size(width, height)))
}

fn logical(p: Point<Pixels>) -> Point<f32> {
    point(p.x.into(), p.y.into())
}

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
                let next = (scale * 1.25_f32.powf(steps)).clamp(MIN_SCALE, MAX_SCALE);
                // Tiny reciprocal trackpad steps can otherwise leave a phantom
                // draggable sliver at 1.00× after zooming out.
                Some(if (next - 1.).abs() <= 8. * f32::EPSILON {
                    1.
                } else {
                    next
                })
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
    pan: Pan,
    swapped: bool,
    _job: Job,
}

impl Comparison {
    // Only the presentation order changes. Async results still target their original slots.
    fn order(&self) -> [usize; 2] {
        if self.swapped { [1, 0] } else { [0, 1] }
    }

    fn swap(&mut self) {
        self.pan.end();
        self.swapped = !self.swapped;
    }

    fn cursor(&self, frames: &[Bounds<f32>; 2], p: Point<f32>) -> Option<(usize, Point<f32>)> {
        self.order().into_iter().enumerate().find_map(|(side, i)| {
            let local = frames[side].localize(&p)?;
            matches!(self.frames[i], Load::Ready(..)).then_some((i, local))
        })
    }
    fn photo(
        &self,
        i: usize,
        pane: Size<f32>,
        background: Option<crate::frame::Backdrop>,
        cx: &mut Context<Viewer>,
    ) -> Div {
        let image = match &self.frames[i] {
            Load::Ready(image, ..) => image,
            Load::Pending => return div().child("正在载入…"),
            Load::Failed(error) => return div().child(error.text()),
        };
        let rect = self.pan.bounds(i);
        let preview = image.clone().draw(rect, background);
        if self.pan.scale <= 1. {
            return preview;
        }
        // Empty letterbox space keeps the normal cursor and uses centered zoom.
        let hit = rect.intersect(&Bounds::new(Point::default(), pane));
        preview.child(
            div()
                .absolute()
                .left(px(hit.origin.x))
                .top(px(hit.origin.y))
                .w(px(hit.size.width))
                .h(px(hit.size.height))
                .cursor(CursorStyle::OpenHand)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        if let Some(pair) = &mut s.comparison
                            && pair.pan.begin(i, logical(e.position), e.modifiers.shift)
                        {
                            s.focus.focus(w, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }),
                ),
        )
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
                            Ok(picture) => Frame::from_picture(picture, false, &read)
                                .map_or(Load::Pending, |(frame, width, height)| {
                                    Load::Ready(frame, width, height)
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
            pan: Pan::new(ids.map(|id| {
                let entry = self.catalog.entry(id);
                size(entry.width as f32, entry.height as f32)
            })),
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
            self.apply_compare(action, None, cx);
        }
    }

    fn apply_compare(
        &mut self,
        action: CompareAction,
        cursor: Option<(usize, Point<f32>)>,
        cx: &mut Context<Self>,
    ) {
        let Some(pair) = self.comparison.as_mut() else {
            return;
        };
        let Some(scale) = action.next_scale(pair.pan.scale) else {
            self.close_compare(cx);
            return;
        };
        if pair.pan.zoom(scale, cursor) {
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
                        s.apply_compare(
                            CompareAction::Zoom(if larger { 1. } else { -1. }),
                            None,
                            cx,
                        );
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
                    .aria_description(PAN_TIP)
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
                    s.apply_compare(CompareAction::Fit, None, cx);
                })
                .size(px(32.))
                .aria_keyshortcuts("0")
                .workspace_tip(self, "适应窗口    0"),
            )
    }

    fn drag_comparison(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pair) = self.comparison.as_mut().filter(|pair| pair.pan.dragging()) else {
            return;
        };
        let moved = if event.pressed_button == Some(MouseButton::Left) && window.is_window_active()
        {
            pair.pan.drag_to(logical(event.position))
        } else {
            pair.pan.end()
        };
        if moved {
            cx.notify();
        }
    }

    fn release_comparison(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pair) = &mut self.comparison
            && pair.pan.dragging()
        {
            if window.is_window_active() {
                pair.pan.drag_to(logical(event.position));
            }
            pair.pan.end();
            cx.notify();
        }
    }

    pub(super) fn comparison(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let viewport = f32::from(window.viewport_size().width);
        let frames = panes(
            size(viewport, crate::platform::content_height(window)),
            crate::platform::title_height(window),
        );
        let Size { width, height } = frames[0].size;
        if let Some(pair) = &mut self.comparison {
            pair.pan.resize(frames[0].size);
            if !window.is_window_active() {
                pair.pan.end();
            }
        }
        let Some(pair) = &self.comparison else {
            return div().into_any_element();
        };
        let sides = pair.order().map(|i| {
            let id = pair.ids[i];
            let entry = self.catalog.entry(id);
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
                        .child(pair.photo(i, frames[0].size, self.preview_background(), cx)),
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
            .h(px(HEAD))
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
            .child(self.compare_zoom(pair.pan.scale, cx))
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
                                .id("compare-help")
                                .workspace_tip(self, PAN_TIP)
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(t.muted))
                                .child(if viewport >= 1080. {
                                    "滚轮缩放  ·  同步拖动  ·  Shift 单图  ·  Esc 返回"
                                } else if viewport >= 900. {
                                    "滚轮缩放  ·  同步拖动  ·  Shift 单图"
                                } else if viewport >= 760. {
                                    "同步拖动  ·  Shift 单图"
                                } else {
                                    "Shift 拖动单图"
                                }),
                        )
                    })
                    .child(
                        self.button("swap", "交换左右", cx, |s, _, _, _| {
                            if let Some(pair) = &mut s.comparison {
                                pair.swap();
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
            .relative()
            .p(px(PADDING))
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .on_scroll(cx.listener(move |s, e: &ScrollEvent, _, cx| {
                let cursor = s
                    .comparison
                    .as_ref()
                    .and_then(|pair| pair.cursor(&frames, logical(e.position)));
                s.apply_compare(CompareAction::wheel(e), cursor, cx);
                cx.stop_propagation();
            }))
            // Keep drag ownership on the surface even across the gutter or the other image.
            .on_mouse_move(cx.listener(Self::drag_comparison))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_comparison))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_comparison))
            .child(head)
            .child(div().flex_1().flex().gap(px(GUTTER)).children(sides))
            .when(pair.pan.dragging(), |d| {
                d.child(div().absolute().inset_0().cursor(CursorStyle::ClosedHand))
            })
            .into_any_element()
    }

    pub(super) fn hover_at(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let cursor = logical(p);
        let local = cursor - self.canvas.origin;
        let hit = (local.y >= 0. && local.y < self.canvas.size.height)
            .then(|| self.layout.hit(local.x, local.y + self.scroll))
            .flatten();
        if self.hover.track(hit, cursor.x) {
            cx.notify();
        }
    }

    pub(super) fn peek_panel(&mut self, window: &Window) -> Option<Div> {
        let index = self.hover.index?;
        let id = *self.catalog.visible.get(index)?;
        let tile = self.layout.tiles.get(index)?;
        let Load::Ready(frame, ..) = self.images.thumbnail(id)? else {
            return None;
        };
        let item = self.catalog.entry(id);
        let t = self.theme;
        let viewport = size(
            window.viewport_size().width.into(),
            crate::platform::content_height(window),
        );
        let origin = self.canvas.origin
            + point(
                tile.x,
                tile.y - self.scroll - crate::platform::title_height(window),
            );
        let (position, image) = self.hover.place(
            viewport,
            Bounds::new(origin, size(tile.w, tile.h)),
            size(item.width as f32, item.height as f32),
            self.view,
        );
        let thumb = frame.thumbnail();
        let background = ImageBackground::selected(&self.prefs).thumbnail(&thumb, false, 8.);
        Some(
            div()
                .absolute()
                .left(px(position.x))
                .top(px(position.y))
                .w(px(image.width + PEEK_TRIM))
                .p(px(8.))
                .rounded(px(12.))
                .bg(rgb(t.bg))
                .border_1()
                .border_color(rgb(t.edge))
                .shadow_xl()
                .child(
                    div()
                        .relative()
                        .w(px(image.width))
                        .h(px(image.height))
                        .children(background)
                        .child(
                            img(thumb)
                                .size_full()
                                .rounded(px(8.))
                                .object_fit(ObjectFit::Contain),
                        ),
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

const PEEK_TRIM: f32 = 18.; // Two 8 px insets and the border.
const PEEK_EDGE: f32 = 12.;
const PEEK_GAP: f32 = 16.;
const PEEK_BAND: f32 = 8.;

struct Dock {
    mid: f32,
    left: bool,
}

impl Dock {
    fn track(&mut self, x: f32) -> bool {
        let next = if self.left {
            x >= self.mid - PEEK_BAND
        } else {
            x > self.mid + PEEK_BAND
        };
        std::mem::replace(&mut self.left, next) != next
    }
}

#[derive(Default)]
pub(super) struct Peek {
    index: Option<usize>,
    cursor_x: f32,
    dock: Option<Dock>,
}

impl Peek {
    fn track(&mut self, index: Option<usize>, x: f32) -> bool {
        self.cursor_x = x;
        let changed = std::mem::replace(&mut self.index, index) != index;
        // Moving across a wide list row only repaints when switching sides.
        let switched = index.is_some() && self.dock.as_mut().is_some_and(|d| d.track(x));
        changed || switched
    }

    fn place(
        &mut self,
        viewport: Size<f32>,
        tile: Bounds<f32>,
        source: Size<f32>,
        view: View,
    ) -> (Point<f32>, Size<f32>) {
        let mid = viewport.width / 2.;
        let limit = (mid - PEEK_BAND - PEEK_GAP - PEEK_TRIM - PEEK_EDGE).max(1.);
        let width = (viewport.width * 0.42).min(510.).min(limit);
        let scale =
            (width / source.width.max(1.)).min(viewport.height * 0.68 / source.height.max(1.));
        let image = source.map(|n| (n * scale).max(1.));
        let panel = image.width + PEEK_TRIM;
        let after = tile.right() + PEEK_GAP;
        let before = tile.left() - PEEK_GAP - panel;
        let right = viewport.width - panel - PEEK_EDGE;
        let previous = self.dock.take();
        let x = if view != View::List && after <= right {
            after
        } else if view != View::List && before >= PEEK_EDGE {
            before
        } else {
            // Full rows and oversized cards have no clear side. Keep the
            // previous dock through gaps and small movements near the middle.
            let mut dock = previous.unwrap_or(Dock {
                mid,
                left: self.cursor_x > mid,
            });
            dock.mid = mid;
            dock.track(self.cursor_x);
            let edge = if dock.left { PEEK_EDGE } else { right };
            self.dock = Some(dock);
            edge
        };
        let y = (tile.center().y - image.height / 2.).clamp(
            PEEK_EDGE,
            (viewport.height - image.height - 62.).max(PEEK_EDGE),
        );
        (point(x, y), image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::ScrollDelta;

    #[test]
    fn list_peek_moves_away_from_the_pointer_without_chasing_every_pixel() {
        let mut peek = Peek::default();
        let viewport = size(720., 480.);
        let row = Bounds::new(point(16., 96.), size(434., 56.));
        let show = |peek: &mut Peek| peek.place(viewport, row, size(960., 720.), View::List);
        assert!(peek.track(Some(0), 85.));
        let (right, photo) = show(&mut peek);
        assert!(photo.width > 300. && right.x > 380.);
        for x in 86..=368 {
            assert!(!peek.track(Some(0), x as f32));
        }
        assert!(peek.track(Some(0), 369.));
        // Several events may arrive before the next frame or thumbnail.
        assert!(!peek.track(Some(0), 370.));
        let (left, _) = show(&mut peek);
        assert_eq!(left.x, PEEK_EDGE);
        for x in [426., 361., 354., 367., 352.] {
            assert!(!peek.track(Some(0), x));
        }
        // Passing across the row gutter must hide the preview without losing its side.
        assert!(peek.track(None, 355.));
        assert!(!peek.track(None, 356.));
        assert!(peek.track(Some(1), 358.));
        assert_eq!(show(&mut peek).0, left);
        assert!(peek.track(Some(1), 351.));
        assert_eq!(show(&mut peek).0, right);
    }

    #[test]
    fn peek_keeps_list_fields_clear_and_captions_inside_short_windows() {
        let mut peek = Peek::default();
        for viewport in [size(720., 446.), size(720., 480.), size(1360., 890.)] {
            let mid = viewport.width / 2.;
            for (index, x) in [84., mid - 1., mid + 5., viewport.width - 24., mid, 110.]
                .into_iter()
                .enumerate()
            {
                assert!(peek.track(Some(index), x));
                for y in [64., viewport.height - 50.] {
                    let row = Bounds::new(point(16., y), size(viewport.width - 32., 56.));
                    for source in [size(960., 720.), size(720., 920.), size(4096., 200.)] {
                        let (p, image) = peek.place(viewport, row, source, View::List);
                        let right = p.x + image.width + PEEK_TRIM;
                        assert!(p.x >= PEEK_EDGE && right <= viewport.width - PEEK_EDGE + 0.001);
                        assert!(p.x >= x + PEEK_GAP || right <= x - PEEK_GAP);
                        assert!(p.y >= PEEK_EDGE && p.y + image.height + 44. < viewport.height);
                    }
                }
            }
        }
    }

    #[test]
    fn peek_stays_beside_normal_cards_and_docks_only_when_neither_side_fits() {
        let mut peek = Peek::default();
        let viewport = size(1360., 890.);
        let source = size(960., 720.);
        for view in [View::Grid, View::Justified, View::Masonry] {
            let first = Bounds::new(point(236., 96.), size(204., 200.));
            let last = Bounds::new(point(886., 96.), first.size);
            peek.track(Some(0), 284.);
            let (p, _) = peek.place(viewport, first, source, view);
            assert_eq!(p.x, first.right() + PEEK_GAP);
            peek.track(Some(3), 900.);
            let (p, image) = peek.place(viewport, last, source, view);
            assert!(p.x + image.width + PEEK_TRIM <= last.left() - PEEK_GAP);
            assert!(peek.dock.is_none());
            let wide = Bounds::new(point(16., 96.), size(434., 344.));
            peek.track(Some(0), 406.);
            let (p, image) = peek.place(size(720., 480.), wide, source, view);
            assert!(p.x + image.width + PEEK_TRIM < 406.);
        }
    }

    #[test]
    fn swapping_keeps_decode_slots_and_the_relative_scale_for_both_shapes() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let mut pair = Comparison {
            ids: [8, 15],
            frames: [Load::Pending, Load::Pending],
            pan: Pan::new([size(800., 400.), size(400., 800.)]),
            swapped: false,
            _job: Job::new(cancelled.clone(), gpui::Task::ready(())),
        };
        pair.pan.resize(size(320., 200.));
        let bounds = |pair: &Comparison| pair.order().map(|i| pair.pan.bounds(i));
        let [wide, tall] = bounds(&pair);
        assert_eq!(wide.size, size(320., 160.));
        assert_eq!(tall.size, size(100., 200.));
        let scale = CompareAction::Zoom(1.).next_scale(pair.pan.scale).unwrap();
        pair.pan.zoom(scale, None);
        pair.swap();
        let [tall, wide] = bounds(&pair);
        assert_eq!(tall, Bounds::new(point(97.5, -25.), size(125., 250.)));
        assert_eq!(wide, Bounds::new(point(-40., 0.), size(400., 200.)));
        pair.pan.begin(1, point(120., 130.), true);
        pair.pan.drag_to(point(170., 143.));
        let [moved, fixed] = bounds(&pair);
        assert_eq!(fixed, wide);
        assert_ne!(moved, tall);
        pair.swap();
        assert!(!pair.pan.dragging());
        assert_eq!(bounds(&pair), [fixed, moved]);
        assert_eq!(pair.ids, [8, 15]);
        assert!(!cancelled.load(Ordering::Relaxed));
        drop(pair);
        assert!(cancelled.load(Ordering::Relaxed));
    }

    #[test]
    fn window_coordinates_account_for_the_title_bar_gutter_and_swapped_images() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let ready = Frame::new(image::RgbaImage::new(1, 1), false, &cancelled).unwrap();
        let mut pair = Comparison {
            ids: [3, 4],
            frames: [Load::Pending, Load::Ready(ready, 1, 1)],
            pan: Pan::new([size(280., 180.), size(100., 180.)]),
            swapped: false,
            _job: Job::new(cancelled, gpui::Task::ready(())),
        };
        for bar in [0., 34.] {
            let screens = panes(size(720., 480. - bar), bar);
            assert_eq!(screens[0].size, size(338., 364. - bar));
            let active = point(385., 120. + bar);
            let other = point(35., 120. + bar);
            let hit = Some((1, point(19., 50.)));
            assert_eq!(pair.cursor(&screens, active), hit);
            for p in [
                other,
                point(360., 300.),
                point(385., 35. + bar),
                point(385., 448.),
            ] {
                assert_eq!(pair.cursor(&screens, p), None);
            }
            pair.swap();
            assert_eq!(pair.cursor(&screens, other), hit);
            assert_eq!(pair.cursor(&screens, active), None);
            pair.swap();
        }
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
        let back = CompareAction::Zoom(-1.).next_scale(1.25 + f32::EPSILON);
        assert_eq!(back, Some(1.));
    }
}
