// SPDX-License-Identifier: AGPL-3.0-only
//! A layout switch only owns the tiles that were on screen, in catalog order.
use super::*;

const DURATION: Duration = Duration::from_millis(150);

pub(super) fn can_animate(motion: bool, from: View, to: View) -> bool {
    // List rows are text first and have no matching photo rectangle to interpolate.
    motion && from != View::List && to != View::List
}

pub(super) fn zoom_pin(
    layout: &Layout,
    scroll: f32,
    cursor: Point<f32>,
    painted: Option<&[(usize, Tile)]>,
) -> Option<(usize, f32, f32)> {
    let (index, tile) = if let Some(tiles) = painted {
        // Later cards paint on top. A gap in this frame must not hit a future card.
        tiles.iter().rev().copied().find(|(_, t)| {
            cursor.x >= t.x && cursor.x < t.x + t.w && cursor.y >= t.y && cursor.y < t.y + t.h
        })?
    } else {
        let index = layout.hit(cursor.x, scroll + cursor.y)?;
        let mut tile = layout.tiles[index];
        tile.y -= scroll;
        (index, tile)
    };
    if scroll <= 0. && tile.y <= 0. {
        return None;
    }
    Some((index, (cursor.y - tile.y) / tile.h, cursor.y))
}

pub(in crate::app) struct Transition {
    began: Option<Instant>,
    from: Vec<(usize, Tile)>,
    remaining: f32,
}

impl Transition {
    pub(super) fn start(
        layout: &Layout,
        scroll: f32,
        height: f32,
        previous: Option<&Self>,
    ) -> Self {
        Self {
            began: None,
            // Sample the last *painted* progress. A click between frames must not
            // advance the old clock or replace the displayed tiles by their targets.
            from: visible_tiles(layout, scroll, height, previous),
            remaining: 1.,
        }
    }

    pub(super) fn advance(&mut self, now: Instant) -> bool {
        let began = *self.began.get_or_insert(now);
        let elapsed = now.saturating_duration_since(began);
        let phase = (elapsed.as_secs_f32() / DURATION.as_secs_f32()).min(1.);
        self.remaining = (1. - phase).powi(3);
        elapsed < DURATION
    }
}

fn interpolate(from: Tile, to: Tile, remaining: f32) -> Tile {
    if remaining == 1. {
        return from;
    }
    let mix = |start: f32, end: f32| end + (start - end) * remaining;
    Tile {
        x: mix(from.x, to.x),
        y: mix(from.y, to.y),
        w: mix(from.w, to.w),
        h: mix(from.h, to.h),
    }
}

pub(super) fn visible_tiles(
    layout: &Layout,
    scroll: f32,
    height: f32,
    animation: Option<&Transition>,
) -> Vec<(usize, Tile)> {
    let range = layout.range(scroll - OVERSCAN, height + 2. * OVERSCAN);
    let mut tiles = Vec::with_capacity(range.len());
    let remaining = animation.map_or(0., |t| t.remaining);
    let mut append = |index: usize, from: Option<Tile>| {
        let Some(mut tile) = layout.tiles.get(index).copied() else {
            return;
        };
        tile.y -= scroll;
        if let Some(start) = from {
            tile = interpolate(start, tile, remaining);
        } else if remaining > 0. {
            // Rows newly entering the window have no recorded origin. Keep them
            // outside the old frame so they cannot abruptly cover a moving card.
            let edge = if tile.y + tile.h * 0.5 < height * 0.5 {
                -tile.h - OVERSCAN - 1.
            } else {
                height + OVERSCAN + 1.
            };
            tile.y += (edge - tile.y) * remaining;
        }
        if tile.y + tile.h >= -OVERSCAN && tile.y <= height + OVERSCAN {
            tiles.push((index, tile));
        }
    };

    // Merge the sorted source and destination indices. A tile can still be
    // moving out of the viewport when its final row is no longer visible.
    // Never walk the (possibly very large) gap between two ranges.
    let mut starts = animation
        .into_iter()
        .flat_map(|t| &t.from)
        .copied()
        .peekable();
    for i in range {
        while let Some((index, start)) = starts.next_if(|&(index, _)| index < i) {
            append(index, Some(start));
        }
        append(i, starts.next_if(|&(index, _)| index == i).map(|(_, t)| t));
    }
    for (index, start) in starts {
        append(index, Some(start));
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEIGHT: f32 = 540.;

    fn layout(mode: View, count: usize) -> Layout {
        Layout::build(
            count,
            850.,
            LayoutOptions {
                mode,
                density: 188.,
                gap: 12.,
                captions: true,
                palette: true,
            },
            |i| [1.33, 0.75, 1.25, 0.88, 0.65, 2.3][i % 6],
        )
    }

    fn frame(layout: &Layout, transition: &Transition) -> Vec<(usize, Tile)> {
        visible_tiles(layout, 0., HEIGHT, Some(transition))
    }

    fn assert_continuous(before: &[(usize, Tile)], after: &[(usize, Tile)]) {
        assert_eq!(before.len(), after.len());
        for ((id, tile), (new_id, next)) in before.iter().zip(after) {
            assert_eq!(id, new_id);
            assert_eq!(
                [tile.x, tile.y, tile.w, tile.h],
                [next.x, next.y, next.w, next.h]
            );
        }
    }

    #[test]
    fn wheel_zoom_uses_the_visible_photo_and_fraction_at_both_interruptions() {
        let masonry = layout(View::Masonry, 100_000);
        let grid = layout(View::Grid, 100_000);
        let index = 54_321;
        let old_scroll = masonry.tiles[index].y - 96.;
        let scroll = grid.tiles[index].y - 96.;
        let start = Instant::now();
        let mut transition = Transition::start(&masonry, old_scroll, HEIGHT, None);
        transition.advance(start);
        for ms in [45, 105] {
            transition.advance(start + Duration::from_millis(ms));
            let painted = visible_tiles(&grid, scroll, HEIGHT, Some(&transition));
            let &(_, tile) = painted.iter().find(|&&(i, _)| i == index).unwrap();
            let cursor = point(tile.x + tile.w * 0.5, tile.y + tile.h * 0.5);
            let (id, fraction, local) = zoom_pin(&grid, scroll, cursor, Some(&painted)).unwrap();
            assert_eq!(id, index);
            assert!((fraction - 0.5).abs() < 0.001);
            assert_eq!(local, cursor.y);
            assert_ne!(
                zoom_pin(&grid, scroll, cursor, None),
                Some((id, fraction, local))
            );
        }
    }

    #[test]
    fn moving_cards_hit_the_topmost_photo_and_leave_gaps_empty() {
        let grid = layout(View::Grid, 100);
        let back = Tile {
            x: 10.,
            y: 10.,
            w: 80.,
            h: 120.,
        };
        let front = Tile {
            x: 20.,
            y: 40.,
            ..back
        };
        let painted = [(1, back), (2, front)];
        let hit = |x, y| zoom_pin(&grid, 10., point(x, y), Some(&painted));
        assert_eq!(hit(20., 40.), Some((2, 0., 40.)));
        assert_eq!(hit(50., 100.), Some((2, 0.5, 100.)));
        assert_eq!(hit(10., 10.), Some((1, 0., 10.)));
        assert!(hit(100., 100.).is_none());
        assert!(hit(50., 160.).is_none());
        assert!(hit(2., 2.).is_none());
    }

    #[test]
    fn reduced_motion_and_list_changes_skip_interpolation() {
        assert!(can_animate(true, View::Grid, View::Masonry));
        assert!(!can_animate(false, View::Grid, View::Masonry));
        assert!(!can_animate(true, View::Grid, View::List));
        assert!(!can_animate(true, View::List, View::Justified));
        let grid = layout(View::Grid, 100);
        let tile = grid.tiles[0];
        let cursor = point(tile.w * 0.5, tile.h * 0.25);
        assert!(zoom_pin(&grid, 0., cursor, None).is_none());
        assert_eq!(
            zoom_pin(&grid, tile.h * 0.25, cursor, None),
            Some((0, 0.5, cursor.y))
        );
    }

    #[test]
    fn reversal_at_thirty_and_seventy_percent_preserves_the_last_frame() {
        let masonry = layout(View::Masonry, 100);
        let grid = layout(View::Grid, 100);
        let t = Instant::now();
        for millis in [45, 105] {
            let mut first = Transition::start(&masonry, 0., HEIGHT, None);
            assert!(first.advance(t));
            assert!(first.advance(t + Duration::from_millis(millis)));
            let shown = frame(&grid, &first);
            let h = shown[1].1.h;
            assert!(h < masonry.tiles[1].h && h > grid.tiles[1].h);
            let mut back = Transition::start(&grid, 0., HEIGHT, Some(&first));
            // A slow first frame must also start from the image the user saw.
            let next = t + Duration::from_millis(millis + 24);
            assert!(back.advance(next));
            assert_continuous(&shown, &frame(&masonry, &back));
            assert!(!back.advance(next + DURATION));
            assert_continuous(
                &visible_tiles(&masonry, 0., HEIGHT, None),
                &frame(&masonry, &back),
            );
        }
    }

    #[test]
    fn repeated_switches_before_paint_do_not_skip_ahead() {
        let masonry = layout(View::Masonry, 100);
        let grid = layout(View::Grid, 100);
        let original = visible_tiles(&masonry, 0., HEIGHT, None);
        let mut transition = None;
        let mut current = &masonry;
        for target in [&grid, &masonry, &grid, &masonry, &grid] {
            transition = Some(Transition::start(current, 0., HEIGHT, transition.as_ref()));
            current = target;
        }
        let mut last = transition.unwrap();
        let now = Instant::now();
        assert!(last.advance(now));
        assert_continuous(&original, &frame(current, &last));
        assert!(!last.advance(now + DURATION));
        assert_continuous(
            &visible_tiles(&grid, 0., HEIGHT, None),
            &frame(current, &last),
        );
    }

    #[test]
    fn three_rapid_switches_preserve_positions_sizes_and_catalog_indices() {
        let masonry = layout(View::Masonry, 100_000);
        let grid = layout(View::Grid, 100_000);
        let justified = layout(View::Justified, 100_000);
        let mut now = Instant::now();
        let mut current = &masonry;
        let mut transition = None;
        let selected = 54_321;
        let mut scroll = current.tiles[selected].y - 96.;
        for target in [&grid, &justified, &masonry] {
            let shown = visible_tiles(current, scroll, HEIGHT, transition.as_ref());
            let mut next = Transition::start(current, scroll, HEIGHT, transition.as_ref());
            scroll = target.tiles[selected].y - 96.;
            assert!(next.advance(now));
            let initial = visible_tiles(target, scroll, HEIGHT, Some(&next));
            assert_continuous(&shown, &initial);
            assert!(initial.len() < 100);
            assert!(initial.windows(2).all(|pair| pair[0].0 < pair[1].0));
            assert!(initial.iter().any(|&(id, _)| id == selected));
            now += Duration::from_millis(45);
            assert!(next.advance(now));
            transition = Some(next);
            current = target;
        }
        let mut final_switch = transition.unwrap();
        assert!(!final_switch.advance(now + DURATION));
        let end = visible_tiles(current, scroll, HEIGHT, Some(&final_switch));
        let expected = visible_tiles(&masonry, scroll, HEIGHT, None);
        assert_eq!(end.len(), expected.len());
        assert_continuous(&expected, &end);
    }
}
