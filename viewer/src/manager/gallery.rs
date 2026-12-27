// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::layout::{LayoutOptions, Tile};
use gpui::{AnyElement, Div, FontWeight, ObjectFit, Size, div, img, rgb, rgba};
use qitu_view::decode::thumbnail_edge;

mod cards;
mod drag;
mod transition;
mod wheel;
pub(super) use drag::DragAssets;
pub(super) use transition::Transition;
use transition::{visible_tiles, zoom_pin};
pub(super) use wheel::WheelZoom;

const HEADROOM: f32 = 4.;
const TAIL: f32 = 8.;
const OVERSCAN: f32 = 64.;

impl Viewer {
    pub(super) fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        if self.view == view {
            return;
        }
        self.transition = (!self.layout.tiles.is_empty()
            && transition::can_animate(self.motion, self.view, view))
        .then(|| {
            Transition::start(
                &self.layout,
                self.scroll,
                self.canvas.size.height,
                self.transition.as_ref(),
            )
        });
        self.wheel_zoom = None;
        self.view = view;
        self.prefs.layout = view.key().into();
        self.persist(cx);
    }

    pub(super) fn set_density(&mut self, target: f32, pin: Option<(usize, f32, f32)>) {
        self.wheel_zoom = None;
        let target = target.clamp(128., 328.).round() as u32;
        if target == self.prefs.zoom || self.view == View::List {
            return;
        }
        self.pin = pin;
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
        if self.layout.needs_reflow(count, width, options) {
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
            // Keyboard navigation should reveal the selected tile immediately,
            // including jumps to a different page during a layout change.
            self.transition = None;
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
        let area = size(w, h);
        self.draw_thumbnail(id, area, area, cover, window, cx)
    }

    fn draw_thumbnail(
        &mut self,
        id: usize,
        area: Size<f32>,
        target: Size<f32>,
        cover: bool,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Div {
        let (w, h) = (area.width, area.height);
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
        let item = self.catalog.entry(id);
        let edge = thumbnail_edge(
            item.width,
            item.height,
            target.width,
            target.height,
            cover,
            window.scale_factor(),
        );
        // The departing workspace is a backdrop, not a second decode queue.
        let load = if self.preview {
            self.images.thumbnail(id).unwrap_or(Load::Pending)
        } else {
            self.images.request_thumbnail(id, edge)
        };
        match load {
            Load::Ready(frame, ..) => {
                let image = frame.thumbnail();
                base.children(ImageBackground::selected(&self.prefs).thumbnail(&image, cover, 4.))
                    .child(
                        img(image)
                            .size_full()
                            .aspect_ratio(w / h.max(1.))
                            .rounded(px(4.))
                            .object_fit(if cover {
                                ObjectFit::Cover
                            } else {
                                ObjectFit::Contain
                            }),
                    )
            }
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
        let (symbol, label, body, action) = if q.has_media_filters() {
            (
                "funnel",
                "没有匹配的素材",
                "清除筛选后保留当前范围和搜索词。",
                "清除当前筛选",
            )
        } else if !q.tag_path.is_empty() && !q.text.is_empty() {
            (
                "find",
                "没有匹配的素材",
                "清空搜索后继续查看此标签及其下级。",
                "清空搜索",
            )
        } else if !q.tag_path.is_empty() {
            (
                "tag-tree",
                "此标签及下级暂无素材",
                "选择其他标签，或返回全部素材。",
                "查看全部素材",
            )
        } else if !q.text.is_empty()
            || !q.tags.is_empty()
            || !q.similar.is_empty()
            || !q.smart.is_empty()
        {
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
                    "清除当前筛选" => s.clear_filters(cx),
                    "清空搜索" => {
                        s.query.text.clear();
                        s.rebuild(None, false, cx);
                    }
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
                    if s.commit_input(w, cx) {
                        s.pointer_menu(Menu::Sort, e.position, w, cx);
                    }
                    cx.stop_propagation();
                }),
            );
        if self.catalog.visible.is_empty() {
            self.images.prioritize(&[]);
            self.images.trim(window, cx);
            return surface.child(self.blank(cx)).into_any_element();
        }
        let scroll = self.scroll;
        if !self.preview_motion.active()
            && let Some(animation) = self.transition.as_mut()
        {
            if self.motion && animation.advance(Instant::now()) {
                window.request_animation_frame();
            } else {
                self.transition = None;
            }
        }
        let tiles = visible_tiles(&self.layout, scroll, height, self.transition.as_ref());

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
        let surface = surface.children(tiles.iter().map(|&(index, mut tile)| {
            tile.y += HEADROOM;
            self.card(index, tile, window, cx)
        }));
        // Keep only the moving frame's existing visible tiles with its event handler.
        // Several wheel events can arrive before the next paint.
        let painted = self.transition.is_some().then_some(tiles);
        let origin = self.canvas.origin;
        surface
            .on_scroll(cx.listener(move |s, e: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                let delta = f32::from(e.delta.pixel_delta(px(36.)).y);
                let mut carry = s.wheel_zoom.take();
                if e.modifiers.alt || e.modifiers.control {
                    if s.view == View::List || s.slider {
                        return;
                    }
                    let before = s.prefs.zoom;
                    let target = wheel::target(&mut carry, before, e, delta, Instant::now());
                    if target != before {
                        let cursor = point(
                            f32::from(e.position.x) - origin.x,
                            f32::from(e.position.y) - origin.y,
                        );
                        let pin = zoom_pin(&s.layout, scroll, cursor, painted.as_deref());
                        s.set_density(target as f32, pin);
                        s.persist(cx);
                    }
                    s.wheel_zoom = carry;
                    if target == before && (!s.peeking || delta == 0.) {
                        return;
                    }
                } else {
                    if delta == 0. {
                        return;
                    }
                    s.pin = None;
                    s.scroll = (s.scroll - delta).max(0.);
                    s.transition = None;
                }
                s.peeking = false;
                s.reveal = false;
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
            .when(max_scroll > 0., |d| d.child(thumb))
            .into_any_element()
    }
}
