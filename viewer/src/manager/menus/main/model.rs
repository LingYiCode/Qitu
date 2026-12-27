// SPDX-License-Identifier: AGPL-3.0-only

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Group(usize),
    Command(usize, usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Cursor {
    pub expanded: Option<usize>,
    pub hot: Option<Row>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    Focus(Row),
    Activate(Row),
    Close,
    Ignore,
}

impl Cursor {
    pub fn key(
        self,
        key: &str,
        held: bool,
        modified: bool,
        groups: &[bool],
        commands: usize,
        enabled: impl Fn(usize) -> bool,
    ) -> Option<Action> {
        use Action::*;
        use Row::*;
        if modified {
            return Some(Ignore);
        }
        if held
            && matches!(
                key,
                "enter" | "space" | "right" | "left" | "escape" | "f10" | "tab"
            )
        {
            return Some(Ignore);
        }
        let disabled = self.expanded.is_some() && !(0..commands).any(&enabled);
        match key {
            "f10" | "tab" => return Some(Close),
            "left" | "escape" => {
                return Some(match self.expanded {
                    Some(group) => Focus(Group(group)),
                    None if key == "escape" => Close,
                    None => Ignore,
                });
            }
            "enter" | "space" | "right" => {
                return Some(match self.hot {
                    Some(row @ Group(i))
                        if (key != "right" || groups[i])
                            && !(disabled && self.expanded == Some(i)) =>
                    {
                        Activate(row)
                    }
                    Some(row @ Command(group, i))
                        if key != "right"
                            && self.expanded == Some(group)
                            && i < commands
                            && enabled(i) =>
                    {
                        Activate(row)
                    }
                    _ => Ignore,
                });
            }
            "up" | "down" | "home" | "end" => {}
            _ => return None,
        }
        // Keep navigation on the parents when all actions are unavailable or
        // the pointer has reached a new group before its submenu opens.
        let branch = self
            .expanded
            .filter(|&open| !disabled && !matches!(self.hot, Some(Group(i)) if i != open));
        let count = if branch.is_some() {
            commands
        } else {
            groups.len()
        };
        let current = match self.hot {
            Some(Group(i)) if branch.is_none() => Some(i),
            Some(Command(_, i)) if branch.is_some() => Some(i),
            _ if disabled => self.expanded,
            _ => None,
        };
        let reverse = matches!(key, "up" | "end");
        let start = match (key, current) {
            ("up", Some(i)) => i,
            ("down", Some(i)) => i + 1,
            _ => 0,
        };
        Some(
            (0..count)
                .map(|n| {
                    if reverse {
                        (start + count - 1 - n) % count
                    } else {
                        (start + n) % count
                    }
                })
                .find(|&i| branch.is_none() || enabled(i))
                .map_or(Ignore, |i| {
                    Focus(branch.map_or(Group(i), |group| Command(group, i)))
                }),
        )
    }
}

const INSET: f32 = 8.;
const FRAME: f32 = 14.;
const SEAM: f32 = 4.;
pub(super) const GAP: f32 = 9.;

#[derive(Clone, Copy, Debug)]
pub(super) struct Panel {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub row: f32,
}

impl Panel {
    pub fn place(
        viewport: (f32, f32),
        parent: Option<Self>,
        top: f32,
        count: usize,
        dividers: usize,
    ) -> Self {
        let (w, h) = viewport;
        let room = (h - 2. * INSET).max(1.);
        let frame = FRAME + GAP * dividers as f32;
        let row = ((room - frame) / count.max(1) as f32)
            .floor()
            .clamp(26., if parent.is_some() { 32. } else { 34. });
        let height = (frame + row * count as f32).min(room);
        let x = parent.map_or(INSET, |p| p.x + p.width + SEAM);
        let width = if parent.is_some() {
            (w - INSET - x).clamp(1., 272.)
        } else {
            ((w - INSET * 2.) * 0.45).floor().clamp(1., 224.)
        };
        Self {
            x,
            y: top.clamp(INSET, INSET + (room - height)),
            width,
            height,
            row,
        }
    }

    pub fn bridge(self) -> (f32, f32) {
        (self.x - SEAM, SEAM)
    }

    // Use the actual clamped near edge. A slow diagonal can cross several
    // groups, including when the submenu is higher than its parent row.
    pub fn aims_at(self, origin: (f32, f32), point: (f32, f32)) -> bool {
        let dx = self.x - origin.0;
        if dx <= 0. || point.0 <= origin.0 || point.0 > self.x {
            return false;
        }
        let fraction = (point.0 - origin.0) / dx;
        let top = origin.1 + fraction * (self.y - origin.1);
        let bottom = top + fraction * self.height;
        point.1 >= top - 5. && point.1 <= bottom + 5.
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, Cursor, Panel, Row::*};

    const BRANCHES: &[bool] = &[true, false, true];
    const ROOT: Cursor = Cursor {
        expanded: None,
        hot: None,
    };
    const CHILD: Cursor = Cursor {
        expanded: Some(2),
        hot: Some(Command(2, 1)),
    };

    fn key(cursor: Cursor, key: &str) -> Option<super::Action> {
        cursor.key(key, false, false, BRANCHES, 5, |i| matches!(i, 1 | 3))
    }

    #[test]
    fn pointer_open_and_disabled_rows_never_activate_a_default() {
        for k in ["enter", "space"] {
            assert_eq!(key(ROOT, k), Some(Ignore));
            for hot in [
                None,
                Some(Command(2, 2)),
                Some(Command(1, 1)),
                Some(Command(2, 8)),
            ] {
                assert_eq!(key(Cursor { hot, ..CHILD }, k), Some(Ignore));
            }
            assert_eq!(key(CHILD, k), Some(Activate(Command(2, 1))));
        }
        assert_eq!(key(ROOT, "up"), Some(Focus(Group(2))));
        assert_eq!(key(ROOT, "down"), Some(Focus(Group(0))));
    }

    #[test]
    fn right_enters_branches_but_never_executes_direct_items() {
        let branch = Cursor {
            hot: Some(Group(2)),
            ..ROOT
        };
        let direct = Cursor {
            hot: Some(Group(1)),
            ..ROOT
        };
        assert_eq!(key(branch, "right"), Some(Activate(Group(2))));
        assert_eq!(key(direct, "right"), Some(Ignore));
        assert_eq!(key(CHILD, "right"), Some(Ignore));
        for k in ["enter", "space"] {
            assert_eq!(key(direct, k), Some(Activate(Group(1))));
        }
        assert_eq!(key(branch, "down"), Some(Focus(Group(0))));
    }

    #[test]
    fn submenu_wraps_skips_disabled_and_restores_the_parent() {
        for k in ["up", "down", "end"] {
            assert_eq!(key(CHILD, k), Some(Focus(Command(2, 3))));
        }
        assert_eq!(key(CHILD, "home"), Some(Focus(Command(2, 1))));
        for k in ["escape", "left"] {
            assert_eq!(key(CHILD, k), Some(Focus(Group(2))));
        }
        assert_eq!(key(ROOT, "escape"), Some(Close));
        for k in ["tab", "f10"] {
            assert_eq!(key(CHILD, k), Some(Close));
        }
    }

    #[test]
    fn empty_or_all_disabled_children_never_trap_keyboard_focus() {
        for count in [0, 5] {
            for hot in [None, Some(Group(2)), Some(Command(2, 1))] {
                let cursor = Cursor { hot, ..CHILD };
                let press = |key| cursor.key(key, false, false, BRANCHES, count, |_| false);
                assert_eq!(press("up"), Some(Focus(Group(1))));
                assert_eq!(press("down"), Some(Focus(Group(0))));
                assert_eq!(press("home"), Some(Focus(Group(0))));
                assert_eq!(press("end"), Some(Focus(Group(2))));
                for key in ["left", "escape"] {
                    assert_eq!(press(key), Some(Focus(Group(2))));
                }
                for key in ["enter", "space", "right"] {
                    assert_eq!(press(key), Some(Ignore));
                }
            }
        }
    }

    #[test]
    fn holding_enter_or_pressing_modified_arrows_does_not_repeat_an_action() {
        for k in ["escape", "enter", "space", "f10", "tab", "right"] {
            assert_eq!(
                CHILD.key(k, true, false, BRANCHES, 5, |_| true),
                Some(Ignore)
            );
        }
        for k in ["up", "down", "left", "right", "enter", "space"] {
            assert_eq!(
                CHILD.key(k, false, true, BRANCHES, 5, |_| true),
                Some(Ignore)
            );
        }
    }

    #[test]
    fn panels_stay_inside_small_and_decorated_windows() {
        for viewport in [
            (1360., 890.),
            (720., 480.),
            (720., 446.),
            (576., 350.),
            (456., 238.),
        ] {
            let root = Panel::place(viewport, None, 44., 8, 2);
            for top in [root.y, root.y + root.height - root.row, -90.] {
                let child = Panel::place(viewport, Some(root), top, 10, 2);
                assert_eq!(root.x + root.width + 4., child.x);
                assert!(child.x + child.width <= viewport.0 - 8.);
                for panel in [root, child] {
                    assert!(panel.y >= 8. && panel.y + panel.height <= viewport.1 - 8.);
                    assert!(panel.row >= 26.);
                }
                if viewport.1 >= 446. {
                    assert_eq!((root.width, child.width), (224., 272.));
                    assert_eq!((root.row, child.row), (34., 32.));
                }
            }
        }
    }

    #[test]
    fn pointer_bridge_fills_the_gap_even_with_fractional_scaling() {
        for size in [(456., 238.), (576., 350.), (720., 446.), (1360., 890.)] {
            let root = Panel::place(size, None, 44., 8, 2);
            let child = Panel::place(size, Some(root), 309., 10, 2);
            let (left, width) = child.bridge();
            for scale in [1_f32, 1.25, 1.5, 1.75, 2.] {
                let pixel = |x: f32| (x * scale).round();
                assert_eq!(pixel(left), pixel(root.x + root.width));
                assert_eq!(pixel(left + width), pixel(child.x));
                assert!(pixel(width) >= 4.);
            }
        }
    }

    #[test]
    fn the_triangle_accepts_slow_diagonals_in_both_vertical_directions() {
        let size = (720., 446.);
        let root = Panel::place(size, None, 44., 8, 2);
        for (source_y, target_y) in [(68., 360.), (323., 123.)] {
            let panel = Panel::place(size, Some(root), source_y - 24., 10, 2);
            let origin = (55., source_y);
            for x in 56..231 {
                let delta = (x as f32 - origin.0) / (panel.x - origin.0);
                let y = source_y + (target_y - source_y) * delta;
                assert!(panel.aims_at(origin, (x as f32, y)));
            }
            assert!(!panel.aims_at(origin, (53., source_y)));
            assert!(!panel.aims_at(origin, (58., source_y + 30.)));
        }
    }
}
