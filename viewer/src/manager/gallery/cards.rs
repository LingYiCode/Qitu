// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::app::shell::{WorkspaceTip, bytes};
use crate::layout::{CAPTION, LIST_PHOTO};
use gpui::{Role, Stateful};

const HIT: f32 = 28.;
const FACE: f32 = 22.;
const ROW_GAP: f32 = 8.;
const RATING: f32 = 32.;
const SIZE: f32 = 72.;
const TAGS: f32 = 148.;

#[derive(Clone, Copy)]
struct Corners {
    hit: f32,
    inset: f32,
    stacked: bool,
}

impl Corners {
    const ROW: Self = Self {
        hit: HIT,
        inset: 0.,
        stacked: false,
    };

    fn photo(w: f32, h: f32) -> Self {
        // Keep a two-pixel gap even on a narrow portrait or an intermediate frame.
        let stacked = w < 60. && h > w;
        let (span, cross) = if stacked { (h, w) } else { (w, h) };
        let inset = 3_f32.min(span / 8.).min(cross / 4.);
        let hit = (span / 2. - inset - 1.)
            .min(cross - 2. * inset)
            .clamp(0., HIT);
        Self {
            hit,
            inset,
            stacked,
        }
    }
}

struct Columns {
    caption: f32,
    size: bool,
    tags: bool,
}

impl Columns {
    fn fit(width: f32, ratings: bool) -> Self {
        // Reserve the two controls, photo, row border and padding before metadata.
        let mut caption = width - 2. * HIT - LIST_PHOTO - 2. * (1. + ROW_GAP) - 3. * ROW_GAP;
        if ratings {
            caption -= RATING + ROW_GAP;
        }
        let size = caption >= 120. + SIZE + ROW_GAP;
        if size {
            caption -= SIZE + ROW_GAP;
        }
        let tags = caption >= 148. + TAGS + ROW_GAP;
        if tags {
            caption -= TAGS + ROW_GAP;
        }
        Self {
            caption,
            size,
            tags,
        }
    }
}

// Only the painting rectangle follows the transition. Choose the decode
// resolution and the crop once for the destination photo, excluding text.
fn photo_boxes(
    tile: Tile,
    destination: Option<Tile>,
    caption: f32,
    list: bool,
) -> (Size<f32>, Size<f32>) {
    if list {
        let area = size(LIST_PHOTO, LIST_PHOTO);
        return (area, area);
    }
    let photo = |tile: Tile| size(tile.w.max(1.), (tile.h - caption).max(1.));
    let area = photo(tile);
    (area, destination.map_or(area, photo))
}

// Tiles have already been scrolled, and include the selection-ring headroom.
// In a list the thumbnail follows a bordered inset, checkbox and gap.
fn photo_bounds(gallery: Bounds<f32>, tile: Tile, area: Size<f32>, list: bool) -> Bounds<f32> {
    let mut origin = gallery.origin + point(tile.x, tile.y);
    if list {
        origin += point(1. + ROW_GAP * 2. + HIT, (tile.h - area.height) / 2.);
    }
    Bounds::new(origin, area)
}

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
    fn caption(&self, id: usize, width: f32, current: bool) -> Div {
        let t = self.theme;
        let item = self.catalog.asset(id);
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
                            .when(current, |d| {
                                d.text_color(rgb(t.accent))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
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
                let (w, h) = (item.entry.width, item.entry.height);
                let detail = if width < 128. {
                    format!("{w} × {h}")
                } else {
                    format!("{}  ·  {w} × {h}", item.ext.to_ascii_uppercase())
                };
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

    fn toggle_card(
        &self,
        index: usize,
        selected: bool,
        corners: Corners,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = self.catalog.visible[index];
        let list = self.view == View::List;
        let t = self.theme;
        let face = FACE.min(corners.hit);
        let mark = div()
            .size(px(face))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(if list { t.edge } else { 0xffffff }))
            .when(selected, |d| {
                d.bg(rgb(t.primary))
                    .child(icon("check", 15_f32.min(face), 0xffffff))
            })
            .when(!list && !selected, |d| d.bg(rgba(0x15171b91)))
            .group_hover("select-photo", |d| d.bg(rgb(t.primary)));
        self.button_base(("selected", id), "切换选中", cx, move |s, _, _, cx| {
            if s.catalog.visible.get(index) == Some(&id) {
                s.pick(index, false, true, cx);
                s.reveal = false;
            }
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .size(px(corners.hit))
        .group("select-photo")
        .when(!list, |d| {
            d.absolute().top(px(corners.inset)).left(px(corners.inset))
        })
        .when(!selected || (!list && self.selection.len() < 2), |d| {
            d.opacity(0.).group_hover("tile", |s| s.opacity(1.))
        })
        .active(|d| d.opacity(0.76))
        .child(mark)
        .workspace_tip(
            self,
            if selected {
                "取消选中"
            } else {
                "加入选择"
            },
        )
    }

    fn favorite_card(
        &self,
        index: usize,
        corners: Corners,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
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
        .size(px(corners.hit))
        .rounded(px(5.))
        .when(list, |d| {
            d.hover(|s| s.bg(rgb(t.hover)))
                .active(|s| s.bg(rgb(t.active)))
                .child(icon("heart", 16., color))
        })
        .when(!list, |d| {
            let face = FACE.min(corners.hit);
            d.absolute()
                .right(px(corners.inset))
                .when(!corners.stacked, |d| d.top(px(corners.inset)))
                .when(corners.stacked, |d| d.bottom(px(corners.inset)))
                .group("favorite-photo")
                .active(|d| d.opacity(0.78))
                .when(!liked, |d| {
                    d.opacity(0.).group_hover("tile", |d| d.opacity(1.))
                })
                .child(
                    div()
                        .size(px(face))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(5.))
                        .bg(rgba(0x15171bbe))
                        .group_hover("favorite-photo", |d| d.bg(rgba(0x111217ee)))
                        .child(icon("heart", 14_f32.min(face), color)),
                )
        })
        .workspace_tip(self, label)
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
        let current = selected && index == self.catalog.selected;
        let t = self.theme;
        let list = self.view == View::List;
        let destination = self.transition.as_ref().map(|_| self.layout.tiles[index]);
        let (area, target) = photo_boxes(tile, destination, self.layout.caption, list);
        let (w, h) = (area.width, area.height);
        let source = &self.catalog.asset(id).entry;
        let ratio =
            target.width / target.height * source.height.max(1) as f32 / source.width.max(1) as f32;
        let cover = !list && (self.view == View::Grid || (0.7..=1.43).contains(&ratio));
        let mut photo = self.draw_thumbnail(id, area, target, cover, window, cx);
        if current && self.preview_motion.active() {
            let gallery = Bounds::new(self.canvas.origin - point(0., HEADROOM), self.canvas.size);
            if self.preview_origin(id, photo_bounds(gallery, tile, area, list), gallery, cover) {
                // Only the overlay paints this picture. Keep the selection ring.
                photo = photo.opacity(0.);
            }
        }
        let item = self.catalog.asset(id);
        let mut card = div()
            .id(("tile", id))
            .role(Role::Button)
            .aria_label(item.entry.title.clone())
            .aria_selected(selected)
            .when(current, |d| d.aria_description("当前素材"))
            .group("tile")
            .absolute()
            .left(px(tile.x + INSET))
            .top(px(tile.y))
            .w(px(tile.w))
            .h(px(tile.h))
            .cursor_pointer()
            .active(|d| d.opacity(0.88))
            .when(item.removed == 0, |d| drag::draggable(d, id, cx))
            .capture_any_mouse_down(cx.listener(Self::begin_press))
            .on_click(cx.listener(move |s, e: &ClickEvent, window, cx| {
                cx.stop_propagation();
                if !s.prepare_click(e, window, cx) || s.catalog.visible.get(index) != Some(&id) {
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
                    if !s.commit_input(window, cx) || s.catalog.visible.get(index) != Some(&id) {
                        return;
                    }
                    if !s.selection.contains(&id) {
                        s.pick(index, false, false, cx);
                        s.reveal = false;
                    }
                    s.pointer_menu(Menu::Context, e.position, window, cx);
                }),
            );
        let corners = if list {
            Corners::ROW
        } else {
            Corners::photo(w, h)
        };
        let check = self.toggle_card(index, selected, corners, cx);
        let heart = self.favorite_card(index, corners, cx);
        if list {
            let columns = Columns::fit(tile.w, self.prefs.show_ratings);
            card = card
                .px(px(ROW_GAP))
                .flex()
                .gap(px(ROW_GAP))
                .items_center()
                .rounded(px(5.))
                .border_1()
                .border_color(rgba(0))
                .when(selected, |d| d.bg(rgb(t.active)))
                .when(current, |d| d.border_color(rgb(t.accent)))
                .when(!selected, |d| d.hover(|s| s.bg(rgb(t.soft))))
                .child(check)
                .child(photo)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(self.caption(id, columns.caption, current))
                        .when(self.prefs.show_palette, |d| {
                            d.child(self.color_strip(id, true, cx))
                        }),
                )
                .when(columns.tags, |d| {
                    d.child(
                        div()
                            .w(px(TAGS))
                            .flex_none()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(t.muted))
                            .child(item.tags[..item.tags.len().min(5)].join("、")),
                    )
                })
                .when(columns.size, |d| {
                    d.child(
                        div()
                            .w(px(SIZE))
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(rgb(t.muted))
                            .child(bytes(item.size)),
                    )
                })
                .when(self.prefs.show_ratings, |d| {
                    d.child(
                        div()
                            .w(px(RATING))
                            .flex_none()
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
                .border(px(if current { 2. } else { 1. }))
                .when(selected, |d| {
                    d.border_color(rgb(if current { t.accent } else { t.primary }))
                })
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
                .child(heart)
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
                                .bottom(px(5.))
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
                .when(self.captions, |d| d.child(self.caption(id, w, current)));
        }
        card.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_photo_tracks_sidebars_title_bar_and_partly_visible_list_rows() {
        let gallery = Bounds::new(point(228., 126.), size(730., 570.));
        let tile = Tile {
            x: 16.,
            y: -19.,
            w: 695.,
            h: 68.,
        };
        let row = size(LIST_PHOTO, LIST_PHOTO);
        let source = photo_bounds(gallery, tile, row, true);
        assert_eq!(source.origin.x, 289.);
        assert_eq!(source.center().y, 141.);
        assert_eq!(source.size, row);
        assert_eq!(
            photo_bounds(gallery, tile, size(175., 52.), false).origin,
            point(244., 107.)
        );
    }

    #[test]
    fn thumbnail_demand_is_stable_across_layout_frames_and_ignores_metadata() {
        let tile = |w, h| Tile {
            w,
            h,
            ..Default::default()
        };
        let caption = CAPTION + crate::layout::PALETTE;
        let target = tile(160., 120. + caption);
        for w in [348., 256., 180., 160.] {
            let frame = tile(w, 120. + caption);
            let (paint, request) = photo_boxes(frame, Some(target), caption, false);
            assert_eq!(paint, size(w, 120.));
            assert_eq!(request, size(160., 120.));
        }
        let (paint, request) = photo_boxes(tile(940., 68.), None, 0., true);
        assert_eq!(paint, size(LIST_PHOTO, LIST_PHOTO));
        assert_eq!(request, paint);
    }

    #[test]
    fn common_thumbnail_actions_gain_hit_area_without_moving_the_icons() {
        let wide = Corners::photo(180., 100.);
        let portrait = Corners::photo(46., 110.);
        assert!(!wide.stacked && portrait.stacked);
        for corner in [wide, portrait] {
            assert_eq!(corner.hit, 28.);
            assert_eq!(corner.inset + corner.hit / 2., 17.);
        }
    }

    #[test]
    fn thumbnail_actions_never_overlap_on_small_frames() {
        for w in [24., 38., 46., 54., 59.9, 60., 64., 128.] {
            for h in [24., 40., 56., 64., 130.] {
                let corners = Corners::photo(w, h);
                let (span, cross) = if corners.stacked { (h, w) } else { (w, h) };
                assert!(2. * (corners.hit + corners.inset) + 2. <= span);
                assert!(corners.hit + 2. * corners.inset <= cross);
                if w >= 60. && h >= 56. {
                    // The rating badge starts 25 pixels above the bottom edge.
                    assert!(!corners.stacked && corners.hit + corners.inset <= h - 25.);
                }
            }
        }
    }

    #[test]
    fn narrow_rows_reclaim_optional_columns_for_the_title() {
        let narrow = Columns::fit(376., true);
        assert!(!narrow.size && !narrow.tags);
        let compact = Columns::fit(376., false);
        assert!(compact.size && !compact.tags);
        let wide = Columns::fit(570., true);
        assert!(wide.size && wide.tags);
        for ratings in [true, false] {
            for width in 340..=720 {
                let row = Columns::fit(width as f32, ratings);
                assert!(row.caption >= 120.);
                if row.tags {
                    assert!(row.size && row.caption >= 148.);
                }
            }
        }
    }
}
