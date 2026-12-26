// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::{frame::Frame, media::Job};
use gpui::{AnyElement, Div, FontWeight, ObjectFit, div, img, rgb};
use qitu_view::{decode, organizer::MediaSource};

pub(super) struct Comparison {
    ids: [usize; 2],
    frames: [Load; 2],
    scale: f32,
    swapped: bool,
    _job: Job,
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

    pub(super) fn comparison(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let pair = self.comparison.as_ref().unwrap();
        let width = (f32::from(window.viewport_size().width) - 44.) / 2.;
        let height = (crate::platform::content_height(window) - 116.).max(1.);
        let panes = if pair.swapped { [1, 0] } else { [0, 1] };
        let sides = panes.map(|i| {
            let id = pair.ids[i];
            let entry = self.catalog.entry(id);
            let zoom = (width / entry.width.max(1) as f32).min(height / entry.height.max(1) as f32)
                * pair.scale;
            let w = entry.width as f32 * zoom;
            let h = entry.height as f32 * zoom;
            let preview = match &pair.frames[i] {
                Load::Ready(image, ..) => image.clone().draw(Bounds {
                    origin: point((width - w) / 2., (height - h) / 2.),
                    size: size(w, h),
                }),
                Load::Pending => div().child("正在载入…"),
                Load::Failed(error) => div().child(error.text()),
            };
            div()
                .w(px(width))
                .h_full()
                .flex()
                .flex_col()
                .gap(px(9.))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(height))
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
                        .flex()
                        .gap(px(8.))
                        .items_center()
                        .child(div().flex_1().truncate().child(entry.title.clone()))
                        .child(div().text_color(rgb(t.muted)).child(format!(
                            "{}{} × {}",
                            if entry.thumbnail_only() {
                                "仅缩略图 · 原件 "
                            } else {
                                ""
                            },
                            entry.width,
                            entry.height
                        ))),
                )
        });
        let head = div()
            .h(px(44.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(self.tool("close", "退出对比", false, cx, |s, _, cx| {
                s.close_compare(cx)
            }))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(16.))
                    .child("并排对比"),
            )
            .child(
                div()
                    .text_color(rgb(t.muted))
                    .child("滚轮同步缩放  ·  Esc 返回"),
            )
            .child(
                self.button("swap", "交换左右", cx, |s, _, _, _| {
                    if let Some(pair) = &mut s.comparison {
                        pair.swapped = !pair.swapped;
                    }
                })
                .h(px(31.))
                .px(px(10.))
                .bg(rgb(t.soft))
                .child("交换左右"),
            )
            .child(self.tool("fit", "适应窗口", false, cx, |s, _, _| {
                if let Some(pair) = &mut s.comparison {
                    pair.scale = 1.;
                }
            }));
        div()
            .size_full()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                if let Some(pair) = &mut s.comparison {
                    let delta = (f32::from(e.delta.pixel_delta(px(24.)).y) / 72.).clamp(-2., 2.);
                    pair.scale = (pair.scale * 1.25f32.powf(delta)).clamp(0.3, 5.);
                    cx.notify();
                }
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
