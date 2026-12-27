// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::app::shell::{WorkspaceTip, bytes};
use crate::layout::{CAPTION, LIST_PHOTO};
use gpui::{Role, SharedString, Stateful};

const HIT: f32 = 28.;
const FACE: f32 = 20.;
const ROW_GAP: f32 = 8.;
const RATING: f32 = 32.;
const SIZE: f32 = 72.;
const TAGS: f32 = 148.;
const CAPTION_GAP: f32 = 4.;
const STAR_WIDTH: f32 = 24.;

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

    // With captions off a rating still needs its own non-interactive space.
    // Keep both click targets clear, even in a short panorama or tall strip.
    fn rating(self, w: f32, h: f32) -> Option<Point<f32>> {
        let right = w - RATING - 5.;
        let bottom = h - 25.;
        let clear = self.inset + self.hit + 2.;
        if self.stacked && right >= 0. && h >= clear * 2. + 20. {
            Some(point(right, (h - 20.) / 2.))
        } else if !self.stacked && right >= 0. && bottom >= self.inset + self.hit {
            Some(point(right, bottom.max(clear)))
        } else if !self.stacked && w >= clear * 2. + RATING && bottom >= 0. {
            Some(point((w - RATING) / 2., bottom))
        } else {
            None
        }
    }
}

// Keep at least 70px for the name. The decision only depends on layout,
// never hover, selection, rating or favorite state.
fn inline_heart(width: f32, captions: bool) -> bool {
    captions && width >= 2. + 70. + CAPTION_GAP + HIT
}

fn metadata(width: f32, ext: &str, w: u32, h: u32) -> String {
    if width >= 128. {
        format!("{}  ·  {w} × {h}", ext.to_ascii_uppercase())
    } else if width >= 84. {
        format!("{w} × {h}")
    } else if width >= 64. && w < 10000 && h < 10000 {
        format!("{w}×{h}")
    } else {
        ext.to_ascii_uppercase()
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
        .gap(px(2.))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .child(icon("star", 13., color))
        .child(rating.to_string())
}

impl Viewer {
    fn caption(
        &self,
        id: usize,
        title: SharedString,
        width: f32,
        current: bool,
        heart: Option<Stateful<Div>>,
    ) -> Div {
        let t = self.theme;
        let item = self.catalog.asset(id);
        let list = self.view == View::List;
        let text_width = width
            - if list { 0. } else { 2. }
            - if heart.is_some() {
                HIT + CAPTION_GAP
            } else {
                0.
            };
        let rating =
            !list && self.prefs.show_ratings && item.rating > 0 && text_width >= STAR_WIDTH;
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .child(
                div()
                    .truncate()
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .font_weight(if current {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if current { t.accent } else { t.ink }))
                    .child(title),
            )
            .when(self.captions, |d| {
                let (w, h) = (item.entry.width, item.entry.height);
                let budget = if rating {
                    text_width - STAR_WIDTH - CAPTION_GAP
                } else {
                    text_width
                };
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(CAPTION_GAP))
                        .h(px(17.))
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .text_color(rgb(t.muted))
                        .when(budget >= 30., |d| {
                            d.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(metadata(budget, &item.ext, w, h)),
                            )
                        })
                        .when(rating, |d| d.child(stars(item.rating, t.gold))),
                )
            });
        div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(CAPTION_GAP))
            .when(!list, |d| {
                d.w_full().h(px(CAPTION)).flex_none().pt(px(4.)).px(px(1.))
            })
            .child(text)
            .children(heart)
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
        .aria_toggled(selected.into())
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
        selected: bool,
        overlay: Option<Corners>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let id = self.catalog.visible[index];
        let liked = self.catalog.liked(id);
        let current = selected && index == self.catalog.selected;
        let label = if liked { UNLIKE } else { LIKE };
        // A click on any member affects the selection. F always acts on
        // the cursor, which may have a different favorite state.
        let hint: SharedString = if selected && self.selection.len() > 1 {
            format!("{label}（已选 {} 项）", self.selection.len()).into()
        } else if current {
            format!("{label}    F").into()
        } else {
            label.into()
        };
        let button = self
            .button_base(("heart", id), "收藏", cx, move |s, _, _, cx| {
                if s.catalog.visible.get(index) == Some(&id) {
                    s.favorite(index, cx);
                    // A quick favorite on a scrolled page must not jump to an old selection.
                    s.reveal = false;
                }
            })
            .aria_toggled(liked.into())
            .aria_description(hint.clone())
            .when(current, |d| d.aria_keyshortcuts("F"))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .rounded(px(6.))
            .workspace_tip(self, hint);
        if let Some(corners) = overlay {
            let face = FACE.min(corners.hit);
            let color = if liked { 0xff90a2 } else { 0xffffff };
            button
                .size(px(corners.hit))
                .absolute()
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
                        .bg(rgba(0x15171bad))
                        .group_hover("favorite-photo", |d| d.bg(rgba(0x111217ee)))
                        .child(icon("heart", 14_f32.min(face), color)),
                )
        } else {
            button
                .size(px(HIT))
                .when(!liked && !current, |d| {
                    d.opacity(0.72).group_hover("tile", |d| d.opacity(1.))
                })
                .hover(|s| s.bg(rgb(t.hover)))
                .active(|s| s.bg(rgb(t.active)))
                .child(icon("heart", 16., if liked { t.red } else { t.muted }))
        }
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
        let title = SharedString::from(item.entry.title.clone());
        let mut card = div()
            .id(("tile", id))
            .role(Role::Button)
            .aria_label(title.clone())
            .aria_selected(selected)
            .when(
                current || (self.prefs.show_ratings && item.rating > 0),
                |d| {
                    if self.prefs.show_ratings && item.rating > 0 {
                        let prefix = if current { "当前素材，" } else { "" };
                        d.aria_description(format!("{prefix}评分 {} 星", item.rating))
                    } else {
                        d.aria_description("当前素材")
                    }
                },
            )
            .group("tile")
            .absolute()
            .left(px(tile.x + INSET))
            .top(px(tile.y))
            .w(px(tile.w))
            .h(px(tile.h))
            .cursor_pointer()
            .active(|d| d.opacity(0.94))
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
        let inline = !list && inline_heart(w, self.captions);
        let heart = self.favorite_card(index, selected, (!list && !inline).then_some(corners), cx);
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
                        .child(self.caption(id, title, columns.caption, current, None))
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
                        .group_hover("tile", |d| d.border_color(rgb(t.edge)))
                });
            let (photo_heart, caption_heart) = if inline {
                (None, Some(heart))
            } else {
                (Some(heart), None)
            };
            let badge = if self.prefs.show_ratings && !self.captions && item.rating > 0 {
                corners.rating(w, h)
            } else {
                None
            };
            let frame = div()
                .relative()
                .flex_none()
                .w(px(w))
                .h(px(h))
                .child(photo)
                .child(ring)
                .child(check)
                .children(photo_heart)
                .when_some(badge, |d, at| {
                    d.child(
                        stars(item.rating, 0xffcf77)
                            .absolute()
                            .left(px(at.x))
                            .top(px(at.y))
                            .w(px(RATING))
                            .h(px(20.))
                            .justify_center()
                            .rounded(px(4.))
                            .bg(rgba(0x15171bbb))
                            .text_color(rgb(0xffffff)),
                    )
                });
            card = card
                .flex()
                .flex_col()
                .child(frame)
                .when(self.prefs.show_palette, |d| {
                    d.child(self.color_strip(id, true, cx))
                })
                .when(self.captions, |d| {
                    d.child(self.caption(id, title, w, current, caption_heart))
                });
        }
        card.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_action_reserves_a_fixed_hit_target_without_squeezing_the_title() {
        assert!(!inline_heart(103.99, true));
        assert!(inline_heart(104., true));
        for w in 24..=400 {
            let w = w as f32;
            assert!(!inline_heart(w, false));
            if inline_heart(w, true) {
                let title = w - 2. - CAPTION_GAP - HIT;
                assert!(title >= 70.);
                assert!(title - STAR_WIDTH - CAPTION_GAP >= 30.);
            }
        }
        assert_eq!(metadata(140., "png", 960, 720), "PNG  ·  960 × 720");
        assert_eq!(metadata(104., "png", 960, 720), "960 × 720");
        assert_eq!(metadata(66., "webp", 1280, 1024), "1280×1024");
        assert_eq!(metadata(66., "webp", 10000, 1024), "WEBP");
        assert_eq!(metadata(42., "png", 960, 720), "PNG");
    }

    #[test]
    fn image_only_rating_never_covers_a_selection_or_favorite_target() {
        // Typical masonry panorama, grid, portrait and justified narrow strip.
        for (w, h) in [(128., 51.), (188., 147.), (192., 328.), (46., 110.)] {
            assert!(Corners::photo(w, h).rating(w, h).is_some());
        }
        for w in 22..=155 {
            for h in 18..=128 {
                let (w, h) = (w as f32, h as f32);
                let c = Corners::photo(w, h);
                let Some(at) = c.rating(w, h) else { continue };
                let badge = Bounds::new(at, size(RATING, 20.));
                assert!(at.x >= 0. && at.y >= 0.);
                assert!(badge.right() <= w && badge.bottom() <= h);
                let hit = size(c.hit, c.hit);
                let select = point(c.inset, c.inset);
                let favorite = point(
                    w - c.inset - c.hit,
                    if c.stacked {
                        h - c.inset - c.hit
                    } else {
                        c.inset
                    },
                );
                for origin in [select, favorite] {
                    assert!(!badge.intersects(&Bounds::new(origin, hit)), "{w} × {h}");
                }
            }
        }
    }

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
                    // The rating badge starts at most 25 pixels above the bottom edge.
                    assert!(!corners.stacked && corners.hit + corners.inset <= h - 25.);
                    assert!(corners.rating(w, h).is_some());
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
