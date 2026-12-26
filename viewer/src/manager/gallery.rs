// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::layout::{LayoutOptions, Tile};
use gpui::{AnyElement, Div, FontWeight, ObjectFit, div, img, rgb, rgba};

mod cards;
mod drag;
pub(super) use drag::DragAssets;

const HEADROOM: f32 = 4.;
const TAIL: f32 = 8.;
const OVERSCAN: f32 = 64.;

pub(super) struct Transition {
    began: Instant,
    first: usize,
    visible: Vec<Tile>,
}

impl Viewer {
    pub(super) fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        if self.view == view {
            return;
        }
        // Only interpolate photos between compatible layouts. List rows are text first.
        self.transition = (self.motion
            && !self.layout.tiles.is_empty()
            && self.view != View::List
            && view != View::List)
            .then(|| {
                let range = self.layout.range(self.scroll, self.canvas.size.height);
                let first = range.start;
                let mut visible = self.layout.tiles[range].to_vec();
                for tile in &mut visible {
                    tile.y -= self.scroll;
                }
                Transition {
                    began: Instant::now(),
                    first,
                    visible,
                }
            });
        self.view = view;
        self.prefs.layout = view.key().into();
        self.persist(cx);
    }

    pub(super) fn set_density(&mut self, target: f32, cursor: Option<Point<Pixels>>) {
        let target = target.clamp(128., 328.).round() as u32;
        if target == self.prefs.zoom || self.view == View::List {
            return;
        }
        self.pin = cursor.and_then(|p| {
            let x = f32::from(p.x) - self.canvas.origin.x;
            let y = f32::from(p.y) - self.canvas.origin.y;
            let index = self.layout.hit(x, self.scroll + y)?;
            let tile = self.layout.tiles[index];
            if self.scroll <= 0. && tile.y <= 0. {
                return None;
            }
            Some((index, (self.scroll + y - tile.y) / tile.h, y))
        });
        self.prefs.zoom = target;
        self.transition = None;
    }

    fn measure(&mut self) {
        let width = self.canvas.size.width;
        let height = (self.canvas.size.height - HEADROOM).max(1.);
        let options = LayoutOptions {
            mode: self.view,
            density: self.prefs.zoom.clamp(128, 328) as f32,
            gap: self.prefs.gap as f32,
            captions: self.captions,
            palette: self.prefs.show_palette,
        };
        let count = self.catalog.visible.len();
        if !self.layout.matches(count, width, options) {
            if self.layout.width != width {
                self.transition = None;
            }
            if self.pin.is_none() && !self.reveal {
                let selected = (!self.selection.is_empty()).then_some(self.catalog.selected);
                self.pin = self.layout.anchor(self.scroll, height, selected);
            }
            let lib = self.catalog.library();
            self.layout.reflow(count, width, options, |i| {
                let e = &lib.assets[self.catalog.visible[i]].entry;
                e.width.max(1) as f32 / e.height.max(1) as f32
            });
        }
        if let Some((index, fraction, local)) = self.pin.take()
            && let Some(tile) = self.layout.tiles.get(index)
        {
            self.scroll = tile.y + fraction * tile.h - local;
        } else if self.reveal
            && let Some(t) = self.layout.tiles.get(self.catalog.selected)
        {
            if t.y < self.scroll {
                self.scroll = t.y;
            } else if t.y + t.h > self.scroll + height {
                self.scroll = (t.y + t.h - height + TAIL).min(t.y);
            }
        }
        self.reveal = false;
        self.scroll = self
            .scroll
            .clamp(0., (self.layout.height + TAIL - height).max(0.));
    }

    pub(super) fn thumbnail(
        &mut self,
        id: usize,
        w: f32,
        h: f32,
        cover: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let base = div()
            .w(px(w))
            .h(px(h))
            .flex_none()
            .overflow_hidden()
            .rounded(px(4.))
            .bg(rgb(t.soft))
            .flex()
            .items_center()
            .justify_center();
        match self
            .images
            .get(id, self.catalog.entry(id), THUMB_EDGE, false, window, cx)
        {
            Load::Ready(frame, ..) => base.child(
                img(frame.thumbnail())
                    .size_full()
                    .aspect_ratio(w / h.max(1.))
                    .rounded(px(4.))
                    .object_fit(if cover {
                        ObjectFit::Cover
                    } else {
                        ObjectFit::Contain
                    }),
            ),
            Load::Failed(reason) => base
                .text_size(px(12.))
                .text_color(rgb(t.muted))
                .px(px(8.))
                .when(w >= 100., |d| d.child(reason.text()))
                .when(w < 100., |d| d.child(icon("picture", 16., t.muted))),
            Load::Pending => base.child(icon("picture", 18., t.muted)),
        }
    }

    fn blank(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let q = &self.query;
        let counts = self.counts.as_ref().expect("loaded counts");
        let filtered = !q.text.is_empty()
            || !q.tags.is_empty()
            || q.rating > 0
            || !q.ext.is_empty()
            || !q.color.is_empty()
            || !q.similar.is_empty();
        let (symbol, label, body, action) = if filtered || !q.smart.is_empty() {
            (
                "find",
                "没有匹配的素材",
                "试试更短的关键词，或调整筛选条件。",
                "查看全部素材",
            )
        } else if q.trash {
            (
                "trash",
                "回收站为空",
                "移入回收站的素材会在这里显示。",
                "查看全部素材",
            )
        } else if q.favorite {
            (
                "heart",
                "还没有收藏",
                "选中喜欢的素材，按 F 加入收藏。",
                "查看全部素材",
            )
        } else if !q.folder.is_empty() {
            (
                "folder-line",
                "文件夹为空",
                "可从图库拖入素材，或直接导入图片。",
                "导入文件",
            )
        } else if q.unfiled {
            (
                "folder-line",
                "没有未分类的素材",
                "未加入文件夹的素材会在这里显示。",
                "查看全部素材",
            )
        } else if q.untagged {
            (
                "tag",
                "没有未加标签的素材",
                "未添加标签的素材会在这里显示。",
                "查看全部素材",
            )
        } else if q.recent {
            (
                "picture",
                "最近没有新增素材",
                "这里显示最近 7 天添加的素材。",
                "查看全部素材",
            )
        } else if counts.trash > 0 {
            (
                "trash",
                "图库为空",
                "可以导入新图片，或从回收站恢复素材。",
                "查看回收站",
            )
        } else {
            (
                "import",
                "拖放图片到这里",
                "图片会复制到当前素材库，原文件保留在原处。",
                "导入文件",
            )
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .px(px(20.))
            .text_center()
            .gap(px(8.))
            .child(icon(symbol, 32., t.muted))
            .child(
                div()
                    .mt(px(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(16.))
                    .child(label),
            )
            .child(div().text_color(rgb(t.muted)).child(body))
            .child(
                self.button("blank", action, cx, move |s, _, _, cx| match action {
                    "导入文件" => s.choose(Picker::Files, cx),
                    "查看回收站" => s.browse(|q| q.trash = true, cx),
                    _ => s.browse(|_| {}, cx),
                })
                .mt(px(8.))
                .h(px(32.))
                .rounded(px(5.))
                .px(px(16.))
                .bg(rgb(t.active))
                .text_color(rgb(t.accent))
                .child(action),
            )
    }

    pub(super) fn gallery(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.measure();
        let height = self.canvas.size.height;
        let surface = div()
            .relative()
            .overflow_hidden()
            .w_full()
            .h(px(height))
            .flex_none()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    if s.work.is_none() && s.commit_input(cx) {
                        s.pointer_menu(Menu::Sort, e.position, w, cx);
                    }
                    cx.stop_propagation();
                }),
            );
        if self.catalog.visible.is_empty() {
            self.images.prioritize(&[]);
            return surface.child(self.blank(cx)).into_any_element();
        }
        let scroll = self.scroll;
        let range = self.layout.range(scroll - OVERSCAN, height + 2. * OVERSCAN);
        let mut wanted = Vec::with_capacity(range.len() + 4);
        if self.sides(window.viewport_size().width.into()).1 > 0. {
            wanted.extend(self.samples());
        }
        // range() is conservative for very tall columns. Do not retain short offscreen
        // neighbors in the thumbnail cache just because another tile in the row is tall.
        wanted.extend(
            range
                .clone()
                .filter(|&i| {
                    let tile = self.layout.tiles[i];
                    tile.y + tile.h >= scroll - OVERSCAN
                })
                .map(|i| self.catalog.visible[i]),
        );
        self.images.prioritize(&wanted);
        let phase = self
            .transition
            .as_ref()
            .map_or(1., |t| (t.began.elapsed().as_secs_f32() / 0.15).min(1.));
        if phase < 1. {
            window.request_animation_frame();
        } else {
            self.transition = None;
        }
        let fraction = (1. - phase).powi(3);
        let cards = range
            .filter_map(|index| {
                let mut tile = self.layout.tiles[index];
                tile.y -= scroll;
                if tile.y + tile.h < -OVERSCAN {
                    return None;
                }
                if let Some(animation) = &self.transition
                    && let Some(i) = index.checked_sub(animation.first)
                    && let Some(from) = animation.visible.get(i)
                {
                    tile.x += (from.x - tile.x) * fraction;
                    tile.y += (from.y - tile.y) * fraction;
                    tile.w += (from.w - tile.w) * fraction;
                    tile.h += (from.h - tile.h) * fraction;
                }
                tile.y += HEADROOM;
                Some(self.card(index, tile, window, cx))
            })
            .collect::<Vec<_>>();

        let total = self.layout.height + HEADROOM + TAIL;
        let max_scroll = (total - height).max(0.);
        let knob = (height * height / total).clamp(24., height.max(24.));
        let travel = (height - knob).max(1.);
        let t = self.theme;
        let thumb = div()
            .id("gallery-scroll")
            .absolute()
            .right(px(2.))
            .top(px(travel * scroll / max_scroll.max(1.)))
            .h(px(knob))
            .w(px(10.))
            .px(px(2.))
            .group("scroll-thumb")
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    s.scroll_drag = Some(e.position.y.into());
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .size_full()
                    .rounded(px(3.))
                    .bg(rgb(t.edge))
                    .group_hover("scroll-thumb", |d| d.bg(rgb(t.muted))),
            );
        surface
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                s.peeking = false;
                let delta = f32::from(e.delta.pixel_delta(px(36.)).y);
                if e.modifiers.alt || e.modifiers.control {
                    let before = s.prefs.zoom;
                    s.set_density(before as f32 + delta.clamp(-20., 20.), Some(e.position));
                    if s.prefs.zoom != before {
                        s.persist(cx);
                    }
                } else {
                    s.pin = None;
                    s.scroll = (s.scroll - delta).max(0.);
                }
                s.transition = None;
                s.reveal = false;
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if let Some(last) = s.scroll_drag {
                    if e.pressed_button == Some(MouseButton::Left) {
                        s.scroll = (s.scroll
                            + (f32::from(e.position.y) - last) * max_scroll / travel)
                            .clamp(0., max_scroll);
                        s.scroll_drag = Some(e.position.y.into());
                        s.transition = None;
                        s.reveal = false;
                        cx.notify();
                    } else {
                        s.scroll_drag = None;
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.scroll_drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.scroll_drag = None),
            )
            .children(cards)
            .when(max_scroll > 0., |d| d.child(thumb))
            .into_any_element()
    }
}
