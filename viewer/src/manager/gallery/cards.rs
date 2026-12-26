// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::app::shell::{WorkspaceTip, bytes};
use crate::layout::{CAPTION, LIST_PHOTO};
use gpui::{Role, Stateful};

fn stars(rating: u8, color: u32) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(3.))
        .text_size(px(12.))
        .child(icon("star", 13., color))
        .child(rating.to_string())
}

impl Viewer {
    fn caption(&self, id: usize, width: f32, selected: bool) -> Div {
        let t = self.theme;
        let item = self.catalog.asset(id);
        let dimensions = format!("{} × {}", item.entry.width, item.entry.height);
        let detail = if width < 128. {
            dimensions
        } else {
            format!("{}  ·  {dimensions}", item.ext.to_ascii_uppercase())
        };
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .when(self.view != View::List, |d| {
                d.w_full().h(px(CAPTION)).flex_none().pt(px(4.)).px(px(1.))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(selected, |d| d.text_color(rgb(t.accent)))
                            .child(item.entry.title.clone()),
                    )
                    .when(
                        self.view != View::List
                            && self.prefs.show_ratings
                            && item.rating > 0
                            && width >= 88.,
                        |d| d.child(stars(item.rating, t.gold).text_color(rgb(t.muted))),
                    ),
            )
            .when(self.captions, |d| {
                d.child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .text_color(rgb(t.muted))
                        .child(detail),
                )
            })
    }

    fn toggle_card(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = self.catalog.visible[index];
        let selected = self.selection.contains(&id);
        let list = self.view == View::List;
        let t = self.theme;
        self.button_base(("selected", id), "切换选中", cx, move |s, _, _, cx| {
            if s.catalog.visible.get(index) == Some(&id) {
                s.pick(index, false, true, cx);
                s.reveal = false;
            }
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .size(px(22.))
        .rounded(px(5.))
        .border_1()
        .border_color(rgb(if list { t.edge } else { 0xffffff }))
        .when(selected, |d| {
            d.bg(rgb(t.primary)).child(icon("check", 15., 0xffffff))
        })
        .when(!list && !selected, |d| d.bg(rgba(0x15171b91)))
        .when(!list, |d| d.absolute().top(px(6.)).left(px(6.)))
        .when(!selected || (!list && self.selection.len() < 2), |d| {
            d.opacity(0.).group_hover("tile", |s| s.opacity(1.))
        })
        .hover(|d| d.bg(rgb(t.primary)))
        .active(|d| d.opacity(0.76))
        .workspace_tip(
            self,
            if selected {
                "取消选中"
            } else {
                "加入选择"
            },
        )
    }

    fn favorite_card(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let id = self.catalog.visible[index];
        let liked = self.catalog.liked(id);
        let list = self.view == View::List;
        let label = if liked { UNLIKE } else { LIKE };
        let color = match (list, liked) {
            (true, true) => t.red,
            (true, false) => t.muted,
            (false, true) => 0xff8298,
            (false, false) => 0xffffff,
        };
        self.button_base(("heart", id), label, cx, move |s, _, _, cx| {
            if s.catalog.visible.get(index) == Some(&id) {
                s.favorite(index, cx);
                // A quick favorite on a scrolled page must not jump to an old selection.
                s.reveal = false;
            }
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .size(px(if list { 28. } else { 22. }))
        .rounded(px(5.))
        .when(list, |d| {
            d.hover(|s| s.bg(rgb(t.hover)))
                .active(|s| s.bg(rgb(t.active)))
        })
        .when(!list, |d| {
            d.absolute()
                .right(px(6.))
                .bg(rgba(0x15171bbe))
                .hover(|d| d.bg(rgba(0x111217ee)))
                .active(|d| d.bg(rgba(0x101115f8)).opacity(0.78))
                .when(!liked, |d| {
                    d.opacity(0.).group_hover("tile", |d| d.opacity(1.))
                })
        })
        .workspace_tip(self, label)
        .child(icon("heart", if list { 16. } else { 14. }, color))
    }

    pub(super) fn card(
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
        let (w, h) = if list {
            (LIST_PHOTO, LIST_PHOTO)
        } else {
            (tile.w.max(1.), (tile.h - self.layout.caption).max(1.))
        };
        let source = &self.catalog.asset(id).entry;
        let ratio = w / h * source.height.max(1) as f32 / source.width.max(1) as f32;
        let cover = !list && (self.view == View::Grid || (0.7..=1.43).contains(&ratio));
        let photo = self.thumbnail(id, w, h, cover, window, cx);
        let item = self.catalog.asset(id);
        let mut card = div()
            .id(("tile", id))
            .role(Role::Button)
            .aria_label(item.entry.title.clone())
            .aria_selected(selected)
            .group("tile")
            .absolute()
            .left(px(tile.x + INSET))
            .top(px(tile.y))
            .w(px(tile.w))
            .h(px(tile.h))
            .cursor_pointer()
            .active(|d| d.opacity(0.88))
            .when(item.removed == 0, |d| drag::draggable(d, id, cx))
            .on_click(cx.listener(move |s, e: &ClickEvent, window, cx| {
                cx.stop_propagation();
                if s.work.is_some()
                    || !s.commit_input(cx)
                    || s.catalog.visible.get(index) != Some(&id)
                {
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
                    if s.work.is_some()
                        || !s.commit_input(cx)
                        || s.catalog.visible.get(index) != Some(&id)
                    {
                        return;
                    }
                    if !s.selection.contains(&id) {
                        s.pick(index, false, false, cx);
                        s.reveal = false;
                    }
                    s.pointer_menu(Menu::Context, e.position, window, cx);
                }),
            );
        let check = self.toggle_card(index, cx);
        let heart = self.favorite_card(index, cx);
        if list {
            card = card
                .px(px(8.))
                .flex()
                .gap(px(8.))
                .items_center()
                .rounded(px(5.))
                .border_1()
                .border_color(rgba(0))
                .when(selected, |d| {
                    d.bg(rgb(t.active)).border_color(rgb(t.accent))
                })
                .when(!selected, |d| d.hover(|s| s.bg(rgb(t.soft))))
                .child(check)
                .child(photo)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(self.caption(id, tile.w - 140., selected))
                        .when(self.prefs.show_palette, |d| {
                            d.child(self.color_strip(id, true, cx))
                        }),
                )
                .when(tile.w >= 570., |d| {
                    d.child(
                        div()
                            .w(px(148.))
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(t.muted))
                            .child(
                                item.tags
                                    .iter()
                                    .take(5)
                                    .cloned()
                                    .collect::<Vec<_>>()
                                    .join("、"),
                            ),
                    )
                })
                .when(tile.w >= 360., |d| {
                    d.child(
                        div()
                            .w(px(72.))
                            .text_size(px(12.))
                            .text_color(rgb(t.muted))
                            .child(bytes(item.size)),
                    )
                })
                .when(self.prefs.show_ratings, |d| {
                    d.child(
                        div()
                            .w(px(32.))
                            .text_color(rgb(t.muted))
                            .when(item.rating > 0, |d| d.child(stars(item.rating, t.gold))),
                    )
                })
                .child(heart);
        } else {
            // The border is decorative and outside the image. The clickable area remains
            // exactly the tile rectangle even at the minimum four-pixel spacing.
            let ring = div()
                .absolute()
                .left(px(-2.))
                .top(px(-2.))
                .w(px(w + 4.))
                .h(px(h + 4.))
                .rounded(px(6.))
                .border(px(if selected { 1.5 } else { 1. }))
                .when(selected, |d| d.border_color(rgb(t.accent)))
                .when(!selected, |d| {
                    d.border_color(rgba(0))
                        .group_hover("tile", |d| d.border_color(rgb(t.muted)))
                });
            let frame = div()
                .relative()
                .flex_none()
                .w(px(w))
                .h(px(h))
                .child(photo)
                .child(ring)
                .child(check)
                .child(
                    heart
                        .when(w >= 60., |d| d.top(px(6.)))
                        .when(w < 60., |d| d.bottom(px(6.))),
                )
                .when(
                    self.prefs.show_ratings
                        && (!self.captions || w < 88.)
                        && item.rating > 0
                        && w >= 60.
                        && h >= 56.,
                    |d| {
                        d.child(
                            stars(item.rating, 0xffcf77)
                                .absolute()
                                .right(px(6.))
                                .bottom(px(6.))
                                .h(px(20.))
                                .px(px(5.))
                                .rounded(px(4.))
                                .bg(rgba(0x15171bbb))
                                .text_color(rgb(0xffffff)),
                        )
                    },
                );
            card = card
                .flex()
                .flex_col()
                .child(frame)
                .when(self.prefs.show_palette, |d| {
                    d.child(self.color_strip(id, true, cx))
                })
                .when(self.captions, |d| d.child(self.caption(id, w, selected)));
        }
        card.into_any_element()
    }
}
