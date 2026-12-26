// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::CursorStyle;

const MIN_CENTER: f32 = 408.;
const MIN_TOOLS: f32 = 456.;
const LIVE_REFLOW_LIMIT: usize = 8_192;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Left,
    Right,
}

impl Panel {
    fn get(self, widths: (f32, f32)) -> f32 {
        match self {
            Self::Left => widths.0,
            Self::Right => widths.1,
        }
    }

    fn clamp(self, width: u32) -> u32 {
        match self {
            Self::Left => Preferences::sidebar_pixels(width),
            Self::Right => Preferences::details_pixels(width),
        }
    }

    fn save(self, width: u32, prefs: &mut Preferences) -> bool {
        let saved = match self {
            Self::Left => &mut prefs.sidebar_width,
            Self::Right => &mut prefs.details_width,
        };
        let next = self.clamp(width);
        std::mem::replace(saved, next) != next
    }
}

// Give each panel half the extra width. When one needs less, the other can
// borrow its spare room. A small window never overwrites a wider preference.
pub(super) fn fit(width: f32, left: f32, right: f32) -> (f32, f32) {
    let width = width.floor();
    if right == 0. {
        return if width >= MIN_TOOLS + Preferences::sidebar_pixels(0) as f32 {
            (left.min(width - MIN_TOOLS), 0.)
        } else {
            (0., 0.)
        };
    }
    if width < DETAILS + 280. {
        return (0., 0.);
    }
    let budget = (width - MIN_CENTER).max(Preferences::details_pixels(0) as f32);
    if width < BOTH_PANELS || left == 0. {
        return (0., right.min(budget));
    }
    let shared = ((budget + SIDEBAR - DETAILS) * 0.5).floor();
    let left = left.min(budget - right.min(budget - shared));
    (left, right.min(budget - left))
}

#[derive(Clone, Copy)]
pub(in crate::app) struct PanelDrag {
    panel: Panel,
    start_x: f32,
    start_width: u32,
    width: u32,
    max: u32,
    anchor: Option<(usize, f32, f32)>,
    pub(super) preview_width: Option<f32>,
}

impl PanelDrag {
    fn new(
        panel: Panel,
        x: f32,
        width: u32,
        max: u32,
        layout: &Layout,
        anchor: Option<(usize, f32, f32)>,
    ) -> Self {
        Self {
            panel,
            start_x: x,
            start_width: width,
            width,
            max,
            anchor,
            preview_width: (layout.tiles.len() > LIVE_REFLOW_LIMIT).then_some(layout.width),
        }
    }

    fn move_to(&mut self, x: f32) -> bool {
        let delta = match self.panel {
            Panel::Left => x - self.start_x,
            Panel::Right => self.start_x - x,
        };
        let width = (self.start_width as f32 + delta).round() as u32;
        let next = self.panel.clamp(width).min(self.max);
        std::mem::replace(&mut self.width, next) != next
    }

    fn finish(self, commit: bool, prefs: &mut Preferences) -> bool {
        // A click on a temporarily constrained edge must not save that constraint.
        commit && self.width != self.start_width && self.panel.save(self.width, prefs)
    }
}

impl Viewer {
    fn fit_panels(&self, width: f32, preview: Option<(Panel, u32)>) -> (f32, f32) {
        let mut left = self.prefs.sidebar_width;
        let mut right = self.prefs.details_width;
        match preview {
            Some((Panel::Left, value)) => left = value,
            Some((Panel::Right, value)) => right = value,
            None => {}
        }
        fit(
            width,
            if self.sidebar { left as f32 } else { 0. },
            if self.details { right as f32 } else { 0. },
        )
    }

    pub(in crate::app) fn sides(&self, width: f32) -> (f32, f32) {
        self.fit_panels(width, self.panel_drag.map(|d| (d.panel, d.width)))
    }

    fn start_panel_drag(
        &mut self,
        panel: Panel,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if self.panel_drag.is_some()
            || cx.has_active_drag()
            || self.popup.is_some()
            || self.work.is_some()
            || !self.commit_input(cx)
            || self.work.is_some()
        {
            return;
        }
        self.focus.focus(window, cx);
        self.peeking = false;
        if e.click_count == 2 {
            let width = panel.get((SIDEBAR, DETAILS)) as u32;
            if panel.save(width, &mut self.prefs) {
                self.persist(cx);
            }
            return;
        }
        let viewport = f32::from(window.viewport_size().width);
        let width = panel.get(self.sides(viewport)) as u32;
        let max = panel.get(self.fit_panels(viewport, Some((panel, panel.clamp(u32::MAX))))) as u32;
        if width == 0 || max == 0 {
            return;
        }
        let selected = (!self.selection.is_empty()).then_some(self.catalog.selected);
        let anchor = self
            .layout
            .anchor(self.scroll, self.canvas.size.height - 4., selected);
        self.panel_drag = Some(PanelDrag::new(
            panel,
            e.position.x.into(),
            width,
            max,
            &self.layout,
            anchor,
        ));
        cx.notify();
    }

    pub(super) fn move_panel(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if let Some(drag) = &mut self.panel_drag
            && drag.move_to(x.into())
        {
            self.pin = drag.anchor;
            self.transition = None;
            cx.notify();
        }
    }

    pub(in crate::app) fn finish_panel_drag(&mut self, commit: bool, cx: &mut Context<Self>) {
        let Some(drag) = self.panel_drag.take() else {
            return;
        };
        self.pin = drag.anchor;
        if drag.finish(commit, &mut self.prefs) {
            self.persist(cx);
        } else {
            cx.notify();
        }
    }

    fn divider(&self, panel: Panel, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, label) = match panel {
            Panel::Left => ("resize-sidebar", "调整左侧栏宽度"),
            Panel::Right => ("resize-inspector", "调整检查器宽度"),
        };
        let t = self.theme;
        let active = self.panel_drag.is_some_and(|d| d.panel == panel);
        div()
            .id(id)
            .role(Role::Splitter)
            .aria_label(label)
            .aria_value(format!("{width} 像素"))
            .aria_description("拖动调整宽度，双击恢复默认，按 Esc 取消拖动")
            .absolute()
            .top(px(TOP))
            // The gallery scrollbar ends two pixels before the inspector.
            .when(panel == Panel::Left, |d| {
                d.left(px(width - 5.)).bottom_0().pl(px(4.))
            })
            .when(panel == Panel::Right, |d| {
                d.right(px(width - 7.)).bottom(px(BOTTOM)).pl(px(2.))
            })
            .w(px(9.))
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .group(id)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e, w, cx| s.start_panel_drag(panel, e, w, cx)),
            )
            .when(self.panel_drag.is_none() && self.popup.is_none(), |d| {
                d.tooltip(tip(t, format!("{label}，双击恢复默认")))
            })
            .child(
                div()
                    .h_full()
                    .w(px(if active { 2. } else { 1. }))
                    .when(active, |d| d.bg(rgb(t.accent)))
                    .group_hover(id, |d| d.bg(rgb(t.accent))),
            )
    }

    pub(super) fn panel_edges(
        &self,
        body: Div,
        left: f32,
        right: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        body.when(left > 0., |d| d.child(self.divider(Panel::Left, left, cx)))
            .when(right > 0., |d| {
                d.child(self.divider(Panel::Right, right, cx))
            })
            .when(self.panel_drag.is_some(), |d| {
                d.child(
                    // Cover the workspace only for this gesture. No GPUI asset drag is
                    // started, so folder drops and external file drops stay independent.
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .cursor(CursorStyle::ResizeLeftRight)
                        .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                            if e.pressed_button == Some(MouseButton::Left) {
                                s.move_panel(e.position.x, cx);
                            } else {
                                s.finish_panel_drag(true, cx);
                            }
                            cx.stop_propagation();
                        })),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutOptions;

    #[test]
    fn narrow_windows_protect_the_gallery_and_recover_saved_widths() {
        for width in [900., 1024., 1360., 1920.] {
            assert_eq!(fit(width, SIDEBAR, DETAILS), (220., 254.));
        }
        for width in [720., 840., 899.75] {
            assert_eq!(fit(width, SIDEBAR, DETAILS), (0., 254.));
            assert_eq!(fit(width, SIDEBAR, 0.), (220., 0.));
        }
        assert_eq!(fit(720., 420., 0.), (264., 0.));
        assert_eq!(fit(720., 0., 480.), (0., 312.));
        assert_eq!(fit(900., 420., 480.), (229., 263.));
        assert_eq!(fit(900., 188., 480.), (188., 304.));
        assert_eq!(fit(900., 420., 228.), (264., 228.));
        assert_eq!(fit(1360., 420., 480.), (420., 480.));
        assert_eq!(fit(720., 0., 0.), (0., 0.));
        for window in 720..=1440 {
            let width = window as f32;
            for left in [0., 188., SIDEBAR, 420.] {
                for right in [0., 228., DETAILS, 480.] {
                    let (a, b) = fit(width, left, right);
                    assert!(width - a - b >= MIN_CENTER);
                    assert!(width - a >= MIN_TOOLS);
                    // Grabbing either constrained edge cannot move its opposite.
                    assert_eq!(fit(width, a, right), (a, b));
                    assert_eq!(fit(width, left, b), (a, b));
                }
            }
        }
    }

    #[test]
    fn dragging_tracks_the_grab_point_and_escape_or_click_keeps_the_preference() {
        let mut prefs = Preferences {
            sidebar_width: 390,
            ..Preferences::default()
        };
        let before = prefs.clone();
        let layout = Layout::default();
        let mut drag = PanelDrag::new(Panel::Left, 232.25, 229, 229, &layout, None);
        assert_eq!(drag.preview_width, None);
        assert!(!drag.move_to(232.49));
        assert!(!drag.move_to(3000.));
        assert!(!drag.finish(true, &mut prefs));
        assert!(drag.move_to(214.25));
        assert_eq!(drag.width, 211);
        assert!(drag.move_to(-100.));
        assert_eq!(drag.width, 188);
        assert!(!drag.finish(false, &mut prefs));
        assert_eq!(prefs, before);

        let mut right = PanelDrag::new(Panel::Right, 1109., 254, 480, &layout, None);
        assert!(right.move_to(1600.));
        assert_eq!(right.width, 228);
        assert!(right.move_to(0.));
        assert_eq!(right.width, 480);
        assert!(right.move_to(1020.));
        assert_eq!(right.width, 343);
        assert_eq!(prefs, before);
        assert!(right.finish(true, &mut prefs));
        assert_eq!(prefs.details_width, 343);
        assert!(Panel::Right.save(DETAILS as u32, &mut prefs));
        assert_eq!(prefs, before);
    }

    #[test]
    fn large_catalogs_keep_the_cached_tile_geometry_until_release() {
        let options = LayoutOptions {
            mode: View::Masonry,
            density: 188.,
            gap: 12.,
            captions: true,
            palette: false,
        };
        let layout = Layout::build(100_000, 854., options, |_| 1.5);
        let mut drag = PanelDrag::new(Panel::Left, 220., 220, 420, &layout, None);
        for x in 221..=397 {
            assert!(drag.move_to(x as f32));
            assert!(layout.matches(100_000, drag.preview_width.unwrap(), options));
        }
        let mut prefs = Preferences::default();
        assert!(drag.finish(true, &mut prefs));
        assert_eq!(prefs.sidebar_width, 397);
        let final_width = 1360. - prefs.sidebar_width as f32 - DETAILS - 2. * INSET;
        assert!(!layout.matches(100_000, final_width, options));
    }
}
