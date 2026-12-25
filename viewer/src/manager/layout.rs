// SPDX-License-Identifier: AGPL-3.0-only
//! Gallery geometry in device-independent pixels. Only visible tiles become GPUI elements.
use std::ops::Range;

pub const CAPTION: f32 = 43.;
const GAP: f32 = 16.;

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

#[derive(Clone, Copy, Default, Debug)]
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
    tallest: f32,
}

impl Layout {
    pub fn build(
        count: usize,
        width: f32,
        density: f32,
        mode: View,
        labels: bool,
        aspect: impl Fn(usize) -> f32,
    ) -> Self {
        let width = width.max(1.);
        let mut this = Self {
            width,
            tiles: Vec::with_capacity(count),
            caption: if labels && mode != View::List {
                CAPTION
            } else {
                0.
            },
            ..Default::default()
        };
        if mode == View::List {
            for i in 0..count {
                this.push(0., i as f32 * 68., width, 68.);
            }
        } else if mode == View::Justified {
            this.justified(count, density * 0.88, aspect);
        } else {
            let columns = (((width + GAP) / (density + GAP)).floor() as usize).max(1);
            let w = (width + GAP) / columns as f32 - GAP;
            let mut heights = vec![0.; columns];
            for i in 0..count {
                let (column, ratio) = if mode == View::Grid {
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
                let h = (w * ratio).round().max(1.) + this.caption;
                this.push((w + GAP) * column as f32, heights[column], w, h);
                heights[column] += h + GAP;
            }
        }
        this
    }

    fn push(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.tiles.push(Tile { x, y, w, h });
        self.height = self.height.max(y + h);
        self.tallest = self.tallest.max(h);
    }

    fn justified(&mut self, count: usize, target: f32, aspect: impl Fn(usize) -> f32) {
        let ratio = |i| aspect(i).clamp(0.44, 3.4);
        let mut start = 0;
        let mut y = 0.;
        while start < count {
            let mut end = start + 1;
            let mut sum = ratio(start);
            let mut room = self.width;
            while end < count && room / sum > target && room > GAP + 1. {
                let next = ratio(end);
                let height = (room - GAP) / (sum + next);
                if target - height >= room / sum - target {
                    break;
                }
                room -= GAP;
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
                x += width + GAP;
            }
            start = end;
            y += h + GAP;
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

    pub fn neighbor(&self, current: usize, down: bool) -> usize {
        let Some(from) = self.tiles.get(current) else {
            return current;
        };
        let mid = from.x + from.w / 2.;
        let edge = if down {
            from.y + from.h + GAP
        } else {
            from.y - GAP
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

    #[test]
    fn all_modes_are_bounded_and_skip_hidden_rows() {
        for mode in [View::Grid, View::Masonry, View::Justified, View::List] {
            assert_eq!(View::parse(mode.key()), mode);
            let g = Layout::build(100_000, 814., 188., mode, true, |i| {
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
    fn arrows_and_hit_tests_follow_the_shortest_column() {
        let g = Layout::build(14, 814., 188., View::Masonry, true, |i| {
            if i == 1 { 2. } else { 0.8 }
        });
        assert_eq!(g.hit(211., 4.), Some(1));
        assert_eq!(g.hit(197., 4.), None);
        assert_eq!(g.neighbor(1, true), 4);
        assert_eq!(g.neighbor(4, false), 1);
        assert_eq!(g.neighbor(0, false), 0);
    }

    #[test]
    fn empty_and_partial_rows_need_no_special_view_state() {
        assert_eq!(
            Layout::build(0, 0., 180., View::Masonry, false, |_| 1.).range(0., 500.),
            0..0
        );
        let g = Layout::build(1, 900., 180., View::Justified, true, |_| 0.5);
        assert!(g.tiles[0].w < 90.);
        assert_eq!(g.height, g.tiles[0].h);
    }
}
