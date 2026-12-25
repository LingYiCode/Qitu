// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::layout::Tile;
use gpui::{AnyElement, Div, FontWeight, ObjectFit, Role, div, img, rgb, rgba};

pub(super) struct Transition {
    began: Instant,
    visible: Vec<(usize, Tile)>,
}

impl Viewer {
    pub(super) fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        if self.view == view {
            return;
        }
        // Capture visible geometry only. Never animate a scroll, a resize, or a change of results.
        let start = self.scroll;
        let visible = self
            .layout
            .range(start, self.canvas.size.height)
            .map(|i| {
                let mut tile = self.layout.tiles[i];
                tile.y -= start;
                (i, tile)
            })
            .collect();
        self.transition = self.motion.then(|| Transition {
            began: Instant::now(),
            visible,
        });
        self.view = view;
        self.prefs.layout = view.key().into();
        self.layout = Layout::default();
        self.reveal = true;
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
        self.layout = Layout::default();
        self.transition = None;
    }

    fn measure(&mut self) {
        let width = self.canvas.size.width;
        let height = self.canvas.size.height;
        if self.layout.width != width {
            let lib = self.catalog.library();
            self.layout = Layout::build(
                self.catalog.visible.len(),
                width,
                self.prefs.zoom.clamp(128, 328) as f32,
                self.view,
                self.captions,
                |i| {
                    let e = &lib.assets[self.catalog.visible[i]].entry;
                    e.width.max(1) as f32 / e.height.max(1) as f32
                },
            );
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
                self.scroll = (t.y + t.h - height + 6.).min(t.y);
            }
        }
        self.reveal = false;
        self.scroll = self
            .scroll
            .clamp(0., (self.layout.height + 12. - height).max(0.));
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
            .rounded(px(8.))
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
                    .rounded(px(8.))
                    .object_fit(if cover {
                        ObjectFit::Cover
                    } else {
                        ObjectFit::Contain
                    }),
            ),
            Load::Failed(reason) => base
                .text_size(px(11.))
                .text_color(rgb(t.muted))
                .px(px(8.))
                .when(w >= 100., |d| d.child(reason.text()))
                .when(w < 100., |d| d.child(icon("picture", 16., t.muted))),
            Load::Pending => base.child(icon("picture", 20., t.muted)),
        }
    }

    fn card(
        &mut self,
        index: usize,
        tile: Tile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = self.catalog.visible[index];
        let selected = self.selection.contains(&id);
        let t = self.theme;
        let list = self.view == View::List;
        let w = if list { 52. } else { tile.w.max(1.) };
        let h = if list {
            52.
        } else {
            (tile.h - self.layout.caption).max(1.)
        };
        let photo = self.thumbnail(id, w, h, !list, window, cx);
        let item = self.catalog.asset(id);
        let liked = item.entry.favorite;
        let detail = format!(
            "{}  ·  {} × {}",
            item.ext.to_ascii_uppercase(),
            item.entry.width,
            item.entry.height
        );
        let name = item.entry.title.clone();
        let rating = item.rating;
        let caption = div()
            .flex()
            .flex_col()
            .min_w_0()
            .text_size(px(13.))
            .gap(px(1.))
            .child(
                div()
                    .truncate()
                    .when(selected, |d| d.text_color(rgb(t.accent)))
                    .child(name.clone()),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(rgb(t.muted))
                    .child(detail),
            );
        let heart = self
            .button(
                ("heart", id),
                if liked { UNLIKE } else { LIKE },
                cx,
                move |s, _, _, cx| s.favorite(index, cx),
            )
            .size(px(25.))
            .bg(rgb(if list { t.soft } else { 0xffffff }))
            .hover(|d| d.bg(rgb(0xffe7ed)))
            .child(icon("heart", 16., if liked { 0xfd2459 } else { 0x616c84 }));
        let mut card = div()
            .id(("tile", id))
            .role(Role::Button)
            .aria_label(name)
            .group("tile")
            .absolute()
            .cursor_pointer()
            .on_click(cx.listener(move |s, e: &ClickEvent, window, cx| {
                cx.stop_propagation();
                if s.work.is_some() || !s.commit_input(cx) {
                    return;
                }
                s.focus.focus(window, cx);
                s.popup = None;
                let mods = e.modifiers();
                s.pick(index, mods.shift, mods.control, cx);
                s.reveal = false;
                if e.click_count() >= 2 && !mods.control && !mods.shift {
                    s.show_preview(true, cx);
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if s.work.is_some() || !s.commit_input(cx) {
                        return;
                    }
                    if !s.selection.contains(&id) {
                        s.pick(index, false, false, cx);
                    }
                    s.show_menu(Menu::Context, e.position, window, cx);
                }),
            );
        if list {
            card = card
                .left(px(INSET))
                .top(px(tile.y))
                .w(px(tile.w))
                .h(px(67.))
                .px(px(8.))
                .flex()
                .gap(px(12.))
                .items_center()
                .border_b_1()
                .border_color(rgb(t.line))
                .rounded(px(7.))
                .when(selected, |d| d.bg(rgb(t.active)))
                .when(!selected, |d| d.hover(|s| s.bg(rgb(t.soft))))
                .child(photo)
                .child(caption.flex_1())
                .when(tile.w > 540., |d| {
                    d.child(
                        div()
                            .w(px(155.))
                            .truncate()
                            .text_color(rgb(t.muted))
                            .child(item.tags.join(" · ")),
                    )
                })
                .child(
                    div()
                        .w(px(75.))
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child(super::shell::bytes(item.size)),
                )
                .child(
                    div()
                        .w(px(36.))
                        .flex()
                        .gap(px(4.))
                        .items_center()
                        .text_color(rgb(t.gold))
                        .child(icon("star", 14., t.gold))
                        .child(rating.to_string()),
                )
                .child(heart);
        } else {
            let check = self
                .button(("selected", id), "切换选中", cx, move |s, _, _, cx| {
                    s.pick(index, false, true, cx)
                })
                .absolute()
                .top(px(11.))
                .left(px(11.))
                .size(px(19.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(0xffffff))
                .when(selected, |d| {
                    d.bg(rgb(t.primary)).child(icon("check", 14., 0xffffff))
                })
                .when(!selected, |d| {
                    d.bg(rgba(0x24263477))
                        .opacity(0.)
                        .group_hover("tile", |s| s.opacity(1.))
                });
            let frame = div()
                .relative()
                .flex_none()
                .size_full()
                .rounded(px(12.))
                .w(px(w + 8.))
                .h(px(h + 8.))
                .p(px(2.))
                .border_2()
                .when(selected, |d| d.border_color(rgb(0x767afe)))
                .when(!selected, |d| {
                    d.border_color(rgba(0))
                        .group_hover("tile", |d| d.border_color(rgb(t.edge)))
                })
                .child(photo)
                .child(check)
                .child(
                    heart
                        .absolute()
                        .top(px(10.))
                        .right(px(10.))
                        .when(!liked && !selected, |d| {
                            d.opacity(0.).group_hover("tile", |s| s.opacity(1.))
                        }),
                )
                .when(rating > 0, |d| {
                    d.child(
                        div()
                            .absolute()
                            .right(px(10.))
                            .bottom(px(10.))
                            .h(px(20.))
                            .flex()
                            .gap(px(3.))
                            .items_center()
                            .rounded(px(5.))
                            .bg(rgba(0x101625bd))
                            .px(px(5.))
                            .text_size(px(11.))
                            .text_color(rgb(0xffffff))
                            .child(icon("star", 12., 0xffc345))
                            .child(rating.to_string()),
                    )
                });
            card = card
                .left(px(tile.x + INSET - 4.))
                .top(px(tile.y - 4.))
                .w(px(w + 8.))
                .flex()
                .flex_col()
                .child(frame)
                .when(self.captions, |d| {
                    d.child(caption.w(px(w)).ml(px(5.)).mt(px(1.)))
                });
        }
        card.into_any_element()
    }

    fn blank(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let empty = self.catalog.library().assets.is_empty();
        let (label, body) = if empty {
            (
                "拖放图片到这里",
                "素材会复制到当前资料库，原文件保留在原处。",
            )
        } else if self.query.trash {
            ("回收站为空", "移入回收站的素材会在这里显示。")
        } else {
            ("没有匹配的素材", "试试更短的关键词，或调整当前筛选。")
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(14.))
            .child(
                div()
                    .size(px(60.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(16.))
                    .bg(rgb(t.active))
                    .child(icon("picture", 30., t.accent)),
            )
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(20.))
                    .child(label),
            )
            .child(div().text_color(rgb(t.muted)).child(body))
            .child(
                self.button("blank", label, cx, move |s, _, _, cx| {
                    if empty {
                        s.choose(Picker::Files, cx)
                    } else {
                        s.browse(|_| {}, cx)
                    }
                })
                .h(px(34.))
                .px(px(14.))
                .bg(rgb(t.primary))
                .text_color(rgb(0xffffff))
                .child(if empty {
                    "导入文件"
                } else {
                    "查看全部素材"
                }),
            )
    }

    pub(super) fn gallery(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.measure();
        if self.catalog.visible.is_empty() {
            return self.blank(cx).into_any_element();
        }
        let height = self.canvas.size.height;
        let scroll = self.scroll;
        let range = self.layout.range(scroll - 80., height + 160.);
        let mut wanted = self.catalog.visible[range.clone()].to_vec();
        if let Some(id) = self.catalog.current() {
            wanted.push(id);
        }
        self.images.prioritize(&wanted);
        let phase = self
            .transition
            .as_ref()
            .map_or(1., |a| (a.began.elapsed().as_secs_f32() / 0.17).min(1.));
        if phase < 1. {
            window.request_animation_frame();
        } else {
            self.transition = None;
        }
        let cards = range
            .filter_map(|index| {
                let mut tile = self.layout.tiles[index];
                tile.y -= scroll;
                if tile.y + tile.h < -80. {
                    return None;
                }
                if let Some(animation) = &self.transition
                    && let Some((_, from)) = animation.visible.iter().find(|v| v.0 == index)
                {
                    let fraction = (1. - phase).powi(3);
                    tile.x += (from.x - tile.x) * fraction;
                    tile.y += (from.y - tile.y) * fraction;
                    tile.w += (from.w - tile.w) * fraction;
                    tile.h += (from.h - tile.h) * fraction;
                }
                tile.y += 4.;
                Some(self.card(index, tile, window, cx))
            })
            .collect::<Vec<_>>();
        let total = self.layout.height + 12.;
        let max_scroll = (total - height).max(0.);
        let knob = (height * height / total).clamp(24., height.max(24.));
        let travel = (height - knob).max(1.);
        let thumb = div()
            .id("gallery-scroll")
            .absolute()
            .right(px(3.))
            .top(px(travel * scroll / max_scroll.max(1.)))
            .h(px(knob))
            .w(px(6.))
            .rounded(px(4.))
            .bg(rgb(self.theme.edge))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0x778299)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    s.scroll_drag = Some(e.position.y.into());
                    cx.stop_propagation();
                }),
            );
        div()
            .relative()
            .overflow_hidden()
            .w_full()
            .h(px(height))
            .flex_none()
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                s.peeking = false;
                let delta = f32::from(e.delta.pixel_delta(px(36.)).y);
                if e.modifiers.alt || e.modifiers.control {
                    s.set_density(
                        s.prefs.zoom as f32 + delta.clamp(-20., 20.),
                        Some(e.position),
                    );
                    s.persist(cx);
                } else {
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
                        s.scroll += (f32::from(e.position.y) - last) * max_scroll / travel;
                        s.scroll_drag = Some(e.position.y.into());
                        s.transition = None;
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
