// SPDX-License-Identifier: AGPL-3.0-only
//! Device-independent gallery geometry shared by rendering, hit tests and keyboard navigation.
use std::ops::Range;

pub const CAPTION: f32 = 40.;
pub const PALETTE: f32 = 12.;
pub const LIST_PHOTO: f32 = 48.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    Grid,
    Justified,
    #[default]
    Masonry,
    List,
}

impl View {
    pub fn parse(key: &str) -> Self {
        match key {
            "grid" => Self::Grid,
            "justified" => Self::Justified,
            "list" => Self::List,
            _ => Self::Masonry,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Justified => "justified",
            Self::Masonry => "masonry",
            Self::List => "list",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutOptions {
    pub mode: View,
    pub density: f32,
    pub gap: f32,
    pub captions: bool,
    pub palette: bool,
}

impl LayoutOptions {
    // In a fixed-column layout a slider step often doesn't cross a column boundary.
    // Use the actual column count in the cache key to avoid rescanning the catalog.
    fn key(self, width: f32) -> Self {
        let gap = self.gap.clamp(4., 24.);
        let density = self.density.max(1.);
        Self {
            gap,
            density: match self.mode {
                View::Grid | View::Masonry => ((width + gap) / (density + gap)).floor().max(1.),
                View::Justified => density,
                View::List => 1.,
            },
            ..self
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Tile {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Default)]
pub struct Layout {
    pub tiles: Vec<Tile>,
    pub width: f32,
    pub height: f32,
    pub caption: f32,
    key: Option<LayoutOptions>,
    tallest: f32,
    pending_reuse: bool,
}

impl Layout {
    pub fn build(
        count: usize,
        width: f32,
        options: LayoutOptions,
        aspect: impl Fn(usize) -> f32,
    ) -> Self {
        let mut layout = Self::default();
        layout.reflow(count, width, options, aspect);
        layout
    }

    pub fn matches(&self, count: usize, width: f32, options: LayoutOptions) -> bool {
        self.tiles.len() == count
            && self.width == width.max(1.)
            && self.key == Some(options.key(self.width))
    }

    // IDs and dimensions are stable within an open library. Opening or
    // reloading starts with an empty previous slice, even for the same path.
    pub fn update_rows(&mut self, previous: &[usize], next: &[usize]) {
        if !previous.is_empty() && self.tiles.len() == next.len() && previous == next {
            self.pending_reuse = true;
        } else {
            *self = Self::default();
        }
    }

    // The viewport and display options are final only at measurement time.
    // A rebuild used to discard all tiles: don't anchor to them if the layout
    // also changed. An ordinary resize still needs the previous anchor.
    pub fn needs_reflow(&mut self, count: usize, width: f32, options: LayoutOptions) -> bool {
        let changed = !self.matches(count, width, options);
        if std::mem::take(&mut self.pending_reuse) && changed {
            *self = Self::default();
        }
        changed
    }

    pub fn reflow(
        &mut self,
        count: usize,
        width: f32,
        options: LayoutOptions,
        aspect: impl Fn(usize) -> f32,
    ) {
        let width = width.max(1.);
        let key = options.key(width);
        let gap = key.gap;
        let palette = if options.palette { PALETTE } else { 0. };
        // Resizing and zooming reuse the same array, even for a six-figure library.
        self.tiles.clear();
        self.tiles.reserve(count);
        self.key = Some(key);
        self.width = width;
        self.height = 0.;
        self.tallest = 0.;
        self.caption = if options.mode == View::List {
            0.
        } else {
            palette + if options.captions { CAPTION } else { 0. }
        };
        match options.mode {
            View::List => {
                let h = LIST_PHOTO + 8. + palette;
                for i in 0..count {
                    self.push(0., i as f32 * (h + gap), width, h);
                }
            }
            View::Justified => self.justified(count, key.density * 0.88, gap, aspect),
            View::Grid | View::Masonry => {
                let columns = key.density as usize;
                let w = (width + gap) / columns as f32 - gap;
                let mut heights = vec![0.; columns];
                for i in 0..count {
                    let (column, ratio) = if options.mode == View::Grid {
                        (i % columns, 0.78)
                    } else {
                        let mut column = 0;
                        for j in 1..columns {
                            if heights[j] < heights[column] {
                                column = j;
                            }
                        }
                        (column, aspect(i).recip().clamp(0.4, 1.9))
                    };
                    let h = (w * ratio).round().max(1.) + self.caption;
                    self.push((w + gap) * column as f32, heights[column], w, h);
                    heights[column] += h + gap;
                }
            }
        }
    }

    fn push(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.tiles.push(Tile { x, y, w, h });
        self.height = self.height.max(y + h);
        self.tallest = self.tallest.max(h);
    }

    fn justified(&mut self, count: usize, target: f32, gap: f32, aspect: impl Fn(usize) -> f32) {
        let ratio = |i| aspect(i).clamp(0.44, 3.4);
        let mut start = 0;
        let mut y = 0.;
        while start < count {
            let mut end = start + 1;
            let mut sum = ratio(start);
            let mut room = self.width;
            while end < count && room / sum > target && room > gap + 1. {
                let next = ratio(end);
                let height = (room - gap) / (sum + next);
                if target - height >= room / sum - target {
                    break;
                }
                room -= gap;
                sum += next;
                end += 1;
            }
            let mut height = room / sum;
            if end == count && height > target * 1.12 {
                height = target;
            }
            let h = height.round().max(1.) + self.caption;
            let mut x = 0.;
            for i in start..end {
                let width = ratio(i) * height;
                self.push(x, y, width, h);
                x += width + gap;
            }
            start = end;
            y += h + gap;
        }
    }

    // The shortest column's top is monotonically increasing in masonry, as are row tops.
    pub fn range(&self, top: f32, height: f32) -> Range<usize> {
        let from = self
            .tiles
            .partition_point(|tile| tile.y < top - self.tallest);
        let to = self.tiles.partition_point(|tile| tile.y <= top + height);
        from..to
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.range(y, 0.).find(|&i| {
            let t = self.tiles[i];
            x >= t.x && x < t.x + t.w && y < t.y + t.h
        })
    }

    // Pin the visible selection or the first visible tile, never an offscreen selection.
    // Store a fraction within the tile so a large change of scale preserves the same spot.
    pub fn anchor(
        &self,
        top: f32,
        height: f32,
        selected: Option<usize>,
    ) -> Option<(usize, f32, f32)> {
        if top <= 0. {
            return None;
        }
        let visible = |&i: &usize| {
            self.tiles
                .get(i)
                .is_some_and(|tile| tile.y < top + height && tile.y + tile.h > top)
        };
        let index = selected
            .filter(visible)
            .or_else(|| self.range(top, height).find(visible))?;
        let tile = self.tiles[index];
        let at = ((tile.y + tile.h * 0.5) - top).clamp(0., height);
        Some((index, (top + at - tile.y) / tile.h, at))
    }

    pub fn neighbor(&self, current: usize, down: bool) -> usize {
        let (Some(from), Some(key)) = (self.tiles.get(current), self.key) else {
            return current;
        };
        let mid = from.x + from.w / 2.;
        let edge = if down {
            from.y + from.h + key.gap
        } else {
            from.y - key.gap
        };
        let mut distance = f32::INFINITY;
        let mut best = current;
        for i in self.range(edge - 1., 2.) {
            let t = self.tiles[i];
            if (down && t.y <= from.y) || (!down && t.y + t.h > from.y) || t.y + t.h < edge - 1. {
                continue;
            }
            let dx = (t.x + t.w / 2. - mid).abs();
            if dx < distance {
                distance = dx;
                best = i;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODES: [View; 4] = [View::Grid, View::Masonry, View::Justified, View::List];

    fn options(mode: View, gap: f32) -> LayoutOptions {
        LayoutOptions {
            mode,
            density: 188.,
            gap,
            captions: true,
            palette: false,
        }
    }

    #[test]
    fn all_modes_are_bounded_and_skip_hidden_rows() {
        for mode in MODES {
            assert_eq!(View::parse(mode.key()), mode);
            let g = Layout::build(100_000, 814., options(mode, 12.), |i| {
                0.19 + (i % 37) as f32 * 0.085
            });
            assert_eq!(g.tiles.len(), 100_000);
            for (i, t) in g.tiles.iter().enumerate() {
                assert!(t.w > 0. && t.h > 0. && t.x >= 0. && t.x + t.w <= 814.1);
                assert!(i == 0 || t.y >= g.tiles[i - 1].y);
            }
            let top = g.height / 2.;
            let indices = g.range(top, 700.);
            assert!(indices.start > 10_000 && indices.len() < 100);
            for (i, t) in g.tiles.iter().enumerate() {
                if t.y + t.h >= top && t.y <= top + 700. {
                    assert!(indices.contains(&i));
                }
            }
        }
    }

    #[test]
    fn unchanged_rows_preserve_geometry_until_a_regular_resize() {
        let ids: Vec<_> = (0..128).collect();
        for mode in MODES {
            let style = options(mode, 12.);
            let mut g = Layout::build(ids.len(), 814., style, |i| 0.4 + (i % 11) as f32 * 0.13);
            let tiles = g.tiles.clone();
            let top = tiles[64].y;
            let anchor = g.anchor(top, 512., Some(64)).unwrap();
            // Several edits may arrive before the next paint.
            g.update_rows(&ids, &ids.clone());
            g.update_rows(&ids, &ids);
            assert!(!g.needs_reflow(ids.len(), 814., style));
            assert_eq!(g.tiles, tiles);
            assert_eq!(g.hit(tiles[64].x + 1., top + 1.), Some(64));
            assert!(g.needs_reflow(ids.len(), 819., style));
            assert_eq!(g.anchor(top, 512., Some(64)), Some(anchor));
        }
    }

    #[test]
    fn changed_order_count_or_library_release_old_geometry() {
        let style = options(View::Masonry, 12.);
        let ids = [0, 1, 2, 3, 4, 5];
        let mut first = Layout::default();
        first.update_rows(&ids, &ids);
        assert!(first.needs_reflow(ids.len(), 814., style));
        for (previous, next) in [
            (&ids[..], &[0, 1, 3, 2, 4, 5][..]),
            (&ids, &[0, 1, 2, 3, 4, 6]),
            (&ids, &ids[..5]),
            (&ids, &[0, 1, 2, 3, 4, 5, 6]),
            (&ids, &[]),
            (&[], &ids),
        ] {
            let mut g = Layout::build(ids.len(), 814., style, |_| 1.);
            g.update_rows(&ids, &ids);
            g.update_rows(previous, next);
            assert!(g.tiles.is_empty());
            assert!(g.needs_reflow(next.len(), 814., style));
            assert!(g.anchor(12., 512., Some(0)).is_none());
        }
    }

    #[test]
    fn simultaneous_query_and_display_changes_do_not_reuse_an_old_anchor() {
        let ids: Vec<_> = (0..128).collect();
        let style = options(View::Masonry, 12.);
        for (width, next) in [
            (836., style),
            (
                814.,
                LayoutOptions {
                    mode: View::Grid,
                    ..style
                },
            ),
            (
                814.,
                LayoutOptions {
                    density: 275.,
                    ..style
                },
            ),
            (814., LayoutOptions { gap: 8., ..style }),
            (
                814.,
                LayoutOptions {
                    captions: false,
                    ..style
                },
            ),
            (
                814.,
                LayoutOptions {
                    palette: true,
                    ..style
                },
            ),
        ] {
            let mut g = Layout::build(ids.len(), 814., style, |_| 1.);
            g.update_rows(&ids, &ids);
            assert!(g.needs_reflow(ids.len(), width, next));
            assert!(g.anchor(128., 512., None).is_none());
            g.reflow(ids.len(), width, next, |_| 1.);
            assert!(g.matches(ids.len(), width, next));
            assert!(g.anchor(128., 512., None).is_some());
        }
    }

    #[test]
    #[ignore = "cargo test --release --locked --bin Qitu benchmark_rebuild_layout -- --ignored --nocapture"]
    fn benchmark_rebuild_layout() {
        use std::{hint::black_box, time::Instant};
        const COUNT: usize = 100_000;
        let ids: Vec<_> = (0..COUNT).map(|i| i * 397 % COUNT).collect();
        let next = ids.clone();
        let sizes: Vec<_> = (0..COUNT as u32)
            .map(|i| (300 + i * 997 % 4800, 280 + i * 41 % 3200))
            .collect();
        let aspect = |i: usize| {
            let (w, h) = sizes[next[i]];
            w.max(1) as f32 / h.max(1) as f32
        };
        for mode in MODES {
            let style = options(mode, 12.);
            let mut g = Layout::build(COUNT, 1024., style, aspect);
            let expected = g.tiles.clone();
            let mut samples = [Vec::new(), Vec::new()];
            for turn in 0..21 {
                for k in [turn % 2, 1 - turn % 2] {
                    // Measure identical query results through the gallery layout
                    // step. Exclude the search, rendering and equality oracle.
                    let start = Instant::now();
                    let reflow = if k == 0 {
                        g = Layout::default();
                        !g.matches(COUNT, 1024., style)
                    } else {
                        g.update_rows(black_box(&ids), black_box(&next));
                        g.needs_reflow(COUNT, 1024., style)
                    };
                    if reflow {
                        g.reflow(COUNT, 1024., style, aspect);
                    }
                    black_box(&g);
                    samples[k].push(start.elapsed());
                    assert!(g.tiles == expected);
                }
            }
            for times in &mut samples {
                times.sort_unstable();
            }
            println!(
                "10 万项 {mode:?} 相同结果 · 21 轮交替布局中位数 重排 {:.2?} 复用 {:.2?}",
                samples[0][10], samples[1][10]
            );
        }
    }

    #[test]
    fn arrows_and_hit_tests_follow_the_shortest_column() {
        for gap in [4., 12., 24.] {
            let g = Layout::build(14, 832., options(View::Masonry, gap), |i| {
                if i == 1 { 2. } else { 0.8 }
            });
            let right = g.tiles[0].w;
            assert_eq!(g.hit(right + gap + 1., 4.), Some(1));
            assert_eq!(g.hit(right + gap / 2., 4.), None);
            assert_eq!(g.neighbor(1, true), 4);
            assert_eq!(g.neighbor(4, false), 1);
            assert_eq!(g.neighbor(0, false), 0);
        }
    }

    #[test]
    fn palette_captions_and_gaps_affect_extent_navigation_and_hits() {
        for mode in MODES {
            for gap in [4., 24.] {
                let mut style = options(mode, gap);
                style.captions = false;
                let mut g = Layout::build(32, 941., style, |_| 1.2);
                let image = g.tiles[0].h;
                style.palette = true;
                assert!(!g.matches(32, 941., style));
                g.reflow(32, 941., style, |_| 1.2);
                assert_eq!(g.tiles[0].h, image + PALETTE);
                assert_eq!(g.hit(1., image + PALETTE - 1.), Some(0));
                style.captions = true;
                g.reflow(32, 941., style, |_| 1.2);
                let first = g.tiles[0];
                assert_eq!(
                    first.h,
                    image + PALETTE + if mode == View::List { 0. } else { CAPTION }
                );
                assert_eq!(g.hit(1., first.h), None);
                assert_eq!(g.hit(1., first.h + gap - 1.), None);
                let next = g.neighbor(0, true);
                assert!(next > 0);
                assert_eq!(g.neighbor(next, false), 0);
                assert_eq!(g.hit(1., first.h + gap), Some(next));
                if mode != View::List {
                    assert_eq!(g.hit(first.w + gap / 2., 1.), None);
                    assert_eq!(g.hit(first.w + gap, 1.), Some(1));
                }
            }
        }
    }

    #[test]
    fn reflow_reuses_storage_and_preserves_a_visible_anchor() {
        let mut style = options(View::Masonry, 12.);
        let mut g = Layout::build(100_000, 954., style, |_| 1.1);
        let allocation = g.tiles.as_ptr();
        assert!(g.matches(100_000, 954., style));
        style.density += 1.;
        assert!(g.matches(100_000, 954., style));
        assert!(!g.matches(100_000, 950., style));
        assert!(!g.matches(99_999, 954., style));
        let top = g.height / 2.;
        assert!(g.anchor(0., 500., Some(12)).is_none());
        let anchor = g.anchor(top, 500., Some(0)).unwrap();
        assert!(anchor.0 > 10_000);
        let selected = anchor.0 + 4;
        let (id, fraction, at) = g.anchor(top, 500., Some(selected)).unwrap();
        assert_eq!(id, selected);
        style.gap = 24.;
        assert!(!g.matches(100_000, 954., style));
        g.reflow(100_000, 1230., style, |_| 1.1);
        assert_eq!(allocation, g.tiles.as_ptr());
        let tile = g.tiles[id];
        let scroll = tile.y + fraction * tile.h - at;
        assert_eq!(g.hit(tile.x + 4., scroll + at), Some(id));
    }

    #[test]
    fn empty_and_partial_rows_need_no_special_view_state() {
        assert_eq!(
            Layout::build(0, 0., options(View::Masonry, 12.), |_| 1.).range(0., 500.),
            0..0
        );
        let g = Layout::build(1, 900., options(View::Justified, 12.), |_| 0.5);
        assert!(g.tiles[0].w < 90.);
        assert_eq!(g.height, g.tiles[0].h);
        for mode in MODES {
            let g = Layout::build(32, 152., options(mode, 24.), |i| {
                if i % 2 == 0 { 0.01 } else { 24. }
            });
            assert!(
                g.tiles
                    .iter()
                    .all(|t| t.x >= 0. && t.x + t.w <= 152.01 && t.h > g.caption)
            );
            assert_eq!(g.hit(152.1, 1.), None);
            assert_eq!(g.hit(1., g.height), None);
        }
    }
}
