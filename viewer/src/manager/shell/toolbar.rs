// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

const SLIDER_BUTTON: f32 = 28.;
const THUMB_RADIUS: f32 = 6.;
const TRACK_MIN: f32 = 44.;
const SEARCH_MIN: f32 = 108.;
const TOP_BUTTON: f32 = 32.;
const HISTORY_SIZE: f32 = 30.;
const HISTORY: f32 = 2. * HISTORY_SIZE + 2. * TOOL_GAP;
const END_INSET: f32 = 12.;
const IMPORT_ARROW: f32 = 28.;
const TOOL_SIZE: f32 = 28.;
const TOOL_GAP: f32 = 8.;
const VIEWS_WIDTH: f32 = TOOL_SIZE * 4. + 4.;
const FIELD_WIDTH: f32 = 80.;
const DEMO_OPEN: &str = "打开已有库";
const RETURN_PERSONAL: &str = "返回我的素材库";
const DEMO_ROOMY: f32 = 560.;

fn demo_labels(width: f32, linked: bool) -> (&'static str, &'static str) {
    let notice = if width >= DEMO_ROOMY {
        "示例库中的改动不会保存"
    } else {
        "示例改动不保存"
    };
    let personal = if linked {
        RETURN_PERSONAL
    } else {
        "使用个人库"
    };
    (notice, personal)
}

struct GalleryTools {
    field_width: f32,
    summary_width: f32,
    parent_width: f32,
}

impl GalleryTools {
    fn new(width: f32, filtered: bool) -> Self {
        let full_width = if filtered { 560. } else { 496. };
        let field_width = if width >= full_width {
            FIELD_WIDTH
        } else if filtered && width < 444. {
            TOOL_SIZE
        } else {
            54.
        };
        let summary_width = (width - 478.).clamp(28., 156.);
        let filter = if filtered {
            summary_width + 28. + TOOL_GAP
        } else {
            0.
        };
        let order = TOOL_SIZE + 1. + field_width;
        let scope = width - 2. * INSET - VIEWS_WIDTH - 2. * TOOL_GAP - order - filter;
        // Keep four Chinese characters and a six-digit count beside the
        // crumb. Below two readable characters, use a folder icon instead.
        let parent_width = (scope - 60. - 48. - 2. * TOOL_GAP - 24.).clamp(0., 156.);
        Self {
            field_width,
            summary_width,
            parent_width,
        }
    }
}

#[derive(Clone, Copy)]
struct TopLayout {
    brand: f32,
    slider: f32,
    track: f32,
    filter: f32,
    search: f32,
    import: f32,
    tools: f32,
}

impl TopLayout {
    // All positions are in logical window pixels. Drawing and dragging use the
    // same track, including when a narrow window swaps one panel for another.
    fn new(width: f32, left: f32) -> Self {
        let brand = if left > 0. { left } else { 126. };
        let available = width - brand;
        let filter = if width >= 900. && available >= 628. {
            64.
        } else {
            TOP_BUTTON
        };
        let import = if width >= 800. && available >= 576. {
            96.
        } else {
            64.
        };
        let fixed = filter + import + TOP_BUTTON + 3. * TOOL_GAP + END_INSET;
        // Aim at the same point as the preview. The inspector width does not
        // affect this row. Compact the track before moving it past history.
        let center = width * 0.5;
        let min = brand + HISTORY;
        let reserve = (SEARCH_MIN + (width - 720.) * 0.13)
            .round()
            .clamp(SEARCH_MIN, 144.);
        let half = (center - min).min(center - fixed - reserve - TOOL_GAP);
        let preferred = (72. + (width - 720.) * 0.16).round().clamp(72., 144.);
        let track = (2. * (half - SLIDER_BUTTON)).clamp(TRACK_MIN, preferred);
        let span = track + SLIDER_BUTTON * 2.;
        let slider = (center - span * 0.5).max(min);
        let budget = width - fixed - slider - span - TOOL_GAP;
        let search = (width * 0.23).round().min(budget).clamp(SEARCH_MIN, 292.);
        let tools = width - fixed - search;
        Self {
            brand,
            slider,
            track,
            filter,
            search,
            import,
            tools,
        }
    }

    fn density(self, x: f32) -> f32 {
        let start = self.slider + SLIDER_BUTTON + THUMB_RADIUS;
        let progress = ((x - start) / (self.track - 2. * THUMB_RADIUS)).clamp(0., 1.);
        128. + progress * 200.
    }

    fn import_end(self) -> f32 {
        self.tools + self.filter + self.search + self.import + 2. * TOOL_GAP
    }

    fn knob(self, value: u32) -> f32 {
        (value.clamp(128, 328) - 128) as f32 / 200. * (self.track - 2. * THUMB_RADIUS)
    }
}

impl Viewer {
    fn title(&self, folder: Option<usize>) -> String {
        let q = &self.query;
        let lib = self.catalog.library();
        if !q.tag_path.is_empty() {
            let path = &q.tag_path;
            return if q.text.is_empty() {
                format!("{path}（含下级）")
            } else {
                format!("{path}（含下级） · 搜索结果")
            };
        }
        if !q.text.is_empty() {
            return "搜索结果".into();
        }
        if q.trash {
            return "回收站".into();
        }
        if q.recent {
            return "最近添加".into();
        }
        if q.favorite {
            return "我的收藏".into();
        }
        if q.unfiled {
            return "未分类".into();
        }
        if q.untagged {
            return "无标签".into();
        }
        if !q.similar.is_empty() {
            return "相似素材".into();
        }
        if !q.tags.is_empty() {
            return q.tags.join("、");
        }
        if let Some(index) = folder {
            return lib.folders[index].name.clone();
        }
        if !q.smart.is_empty()
            && let Some(f) = lib.smart.iter().find(|f| f.id == q.smart)
        {
            return f.name.clone();
        }
        "全部素材".into()
    }

    fn scope_heading(&mut self, tools: &GalleryTools, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let lib = self.catalog.library();
        let location = self
            .navigation
            .locate_folder(&lib.folders, &self.query.folder);
        let title = self.title(location.map(|(index, _)| index));
        let parent = location.and_then(|(index, parent)| {
            if self.query.text.is_empty()
                && self.query.tags.is_empty()
                && self.query.tag_path.is_empty()
            {
                parent
            } else {
                Some(index)
            }
        });
        let hint = match parent {
            Some(i) => format!("{} / {title}", lib.folders[i].name),
            None => title.clone(),
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(TOOL_GAP))
            .when_some(parent, |d, i| {
                let name = &lib.folders[i].name;
                let label = format!("返回文件夹「{name}」");
                let show_name = tools.parent_width >= 44.;
                d.child(
                    self.button("parent-folder", label.clone(), cx, move |s, _, _, cx| {
                        let id = s.catalog.library().folders[i].id.clone();
                        s.browse(|q| q.folder = id, cx)
                    })
                    .workspace_tip(self, label)
                    .h(px(TOOL_SIZE))
                    .px(px(4.))
                    .gap(px(4.))
                    .rounded(px(5.))
                    .text_color(rgb(t.muted))
                    .when(show_name, |d| {
                        d.child(
                            div()
                                .max_w(px(tools.parent_width))
                                .truncate()
                                .child(name.clone()),
                        )
                        .child(icon("chevron-right", 12., t.muted))
                    })
                    .when(!show_name, |d| d.child(icon("folder-open", 16., t.muted))),
                )
            })
            .when(!self.query.tag_path.is_empty(), |d| {
                d.child(icon("tag-tree", 16., t.accent))
            })
            .child(
                div()
                    .id("scope-title")
                    .min_w_0()
                    .truncate()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .workspace_tip(self, hint)
                    .child(title),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(self.catalog.visible.len().to_string()),
            )
    }

    // AccessKit sends Expand/Collapse directly, bypassing the pointer hit test
    // and the button's click handler. Recheck the live workspace first.
    fn main_menu_access(&mut self, collapse: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_window_active()
            || window.has_active_prompt()
            || self.pending_pickers > 0
            || self.work.is_some()
            || self.catalog.library.is_none()
            || self.entry.is_some()
            || self.preview
            || self.preview_motion.active()
            || self.comparison.is_some()
            || self.duplicates.is_some()
            || self.panel_drag.is_some()
            || cx.has_active_drag()
        {
            return;
        }
        if collapse {
            if self.menu_open(Menu::Main) {
                self.popup = None;
                self.focus.focus(window, cx);
                cx.notify();
            }
        } else if self.popup.is_none() && self.commit_input(window, cx) {
            self.show_menu(Menu::Main, Point::default(), window, cx);
        }
    }

    fn brand(&self, layout: TopLayout, sidebar: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let expanded = self.menu_open(Menu::Main);
        let viewer = cx.weak_entity();
        let action = if expanded {
            gpui::AccessibleAction::Collapse
        } else {
            gpui::AccessibleAction::Expand
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .w(px(layout.brand))
            .h_full()
            .px(px(8.))
            .border_r_1()
            .border_color(rgb(t.line))
            .child(
                self.button("app-menu", "主菜单", cx, |s, e, w, cx| {
                    s.show_menu(Menu::Main, e.position(), w, cx);
                })
                .aria_keyshortcuts("F10")
                .aria_expanded(expanded)
                .on_a11y_action(action, move |_, window, cx| {
                    let _ = viewer.update(cx, |s, cx| s.main_menu_access(expanded, window, cx));
                })
                .workspace_tip(self, "主菜单    F10")
                .px(px(7.))
                .h(px(32.))
                .rounded(px(6.))
                .when(expanded, |d| d.bg(rgb(t.hover)))
                .gap(px(8.))
                .child(icon("menu", 17., t.ink))
                .when(sidebar, |d| d.child(icon("logo", 23., t.accent)))
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("栖图"),
                ),
            )
            .child(div().flex_1())
            .child(
                self.tool("left-panel", "侧栏", sidebar, cx, |s, w, cx| {
                    s.toggle_sidebar(w, cx)
                })
                .size(px(TOP_BUTTON))
                .rounded(px(6.))
                .when(sidebar, |d| d.bg(rgb(t.soft)))
                .aria_expanded(sidebar)
                .workspace_tip(
                    self,
                    if sidebar {
                        "隐藏侧栏"
                    } else {
                        "显示侧栏"
                    },
                ),
            )
    }

    fn history_button(&self, forward: bool, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let (symbol, label, shortcut, available) = if forward {
            ("next", "前进", "Alt+Right", !self.forward.is_empty())
        } else {
            ("previous", "后退", "Alt+Left", !self.history.is_empty())
        };
        if !available {
            return crate::platform::aria_disabled(div().id(symbol))
                .role(Role::Button)
                .aria_label(label)
                .aria_keyshortcuts(shortcut)
                .size(px(HISTORY_SIZE))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(symbol, 16., t.muted))
                .opacity(0.4)
                .into_any_element();
        }
        self.tool(symbol, label, false, cx, move |s, _, cx| {
            s.history(forward, cx)
        })
        .size(px(HISTORY_SIZE))
        .aria_keyshortcuts(shortcut)
        .workspace_tip(
            self,
            if forward {
                "前进    Alt + 右方向键"
            } else {
                "后退    Alt + 左方向键"
            },
        )
        .into_any_element()
    }

    pub(super) fn zoom_at(&mut self, x: Pixels, window: &Window, cx: &mut Context<Self>) {
        let width = f32::from(window.viewport_size().width);
        let value = TopLayout::new(width, self.sides(width).0).density(x.into());
        if value.round() as u32 != self.prefs.zoom {
            self.set_density(value, None);
            cx.notify();
        }
    }

    pub(super) fn finish_zoom(&mut self, cx: &mut Context<Self>) {
        if self.slider {
            self.slider = false;
            self.persist(cx);
            cx.notify();
        }
    }

    fn density_slider(&self, layout: TopLayout, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let knob = layout.knob(self.prefs.zoom);
        let step = |delta: f32, cx: &mut Context<Self>| {
            let (symbol, label, shortcut, at_limit) = if delta > 0. {
                ("larger", "放大缩略图", "+", self.prefs.zoom >= 328)
            } else {
                ("smaller", "缩小缩略图", "-", self.prefs.zoom <= 128)
            };
            self.tool(symbol, label, false, cx, move |s, _, cx| {
                let before = s.prefs.zoom;
                s.resize(delta);
                if s.prefs.zoom != before {
                    s.persist(cx);
                }
            })
            .size(px(SLIDER_BUTTON))
            .aria_keyshortcuts(shortcut)
            .when(at_limit, crate::platform::aria_disabled)
            .workspace_tip(self, format!("{label}    {shortcut}"))
        };
        let track = div()
            .id("density")
            .role(Role::Slider)
            .aria_label("缩略图大小")
            .aria_numeric_value(self.prefs.zoom as f64)
            .aria_min_numeric_value(128.)
            .aria_max_numeric_value(328.)
            .aria_numeric_value_step(1.)
            .workspace_tip(self, format!("缩略图大小    {} 像素", self.prefs.zoom))
            .group("density")
            .relative()
            .flex_none()
            .w(px(layout.track))
            .h(px(TOP_BUTTON))
            .cursor_pointer()
            .child(
                div()
                    .absolute()
                    .top(px(14.))
                    .w_full()
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(rgb(t.edge))
                    .child(
                        div()
                            .h_full()
                            .w(px(knob + THUMB_RADIUS))
                            .rounded(px(2.))
                            .bg(rgb(t.accent)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top(px(6.))
                    .left(px(knob - 4.))
                    .size(px(20.))
                    .rounded_full()
                    .when(self.slider, |s| s.bg(rgba((t.accent << 8) | 0x36)))
                    .group_hover("density", |s| s.bg(rgba((t.accent << 8) | 0x26))),
            )
            .child(
                div()
                    .absolute()
                    .top(px(10.))
                    .left(px(knob))
                    .size(px(2. * THUMB_RADIUS))
                    .rounded_full()
                    .bg(rgb(if self.slider { t.accent } else { t.ink }))
                    .group_hover("density", |s| s.bg(rgb(t.accent))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    if !s.commit_input(w, cx) {
                        return;
                    }
                    s.focus.focus(w, cx);
                    s.slider = true;
                    s.zoom_at(e.position.x, w, cx);
                    cx.notify();
                }),
            );
        div()
            .absolute()
            .left(px(layout.slider))
            .top(px(8.))
            .flex()
            .items_center()
            .h(px(TOP_BUTTON))
            .child(step(-1., cx))
            .child(track)
            .child(step(1., cx))
    }

    fn search(&self, width: f32, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let focused = self.field(Field::Search).read(cx).is_focused(window);
        let empty = self.query.text.is_empty();
        div()
            .id("search-box")
            .flex_none()
            .w(px(width))
            .h(px(TOP_BUTTON))
            .flex()
            .items_center()
            .px(px(3.))
            .rounded(px(6.))
            .bg(rgb(t.bg))
            .border_1()
            .border_color(rgb(if focused {
                t.accent
            } else if empty {
                t.line
            } else {
                t.edge
            }))
            .when(!focused, |d| d.hover(move |s| s.border_color(rgb(t.edge))))
            .gap(px(4.))
            .child(
                self.button("search-focus", "搜索素材", cx, |s, _, w, cx| {
                    s.focus_input(Field::Search, w, cx)
                })
                .size(px(24.))
                .rounded(px(4.))
                .aria_keyshortcuts("Control+K")
                .workspace_tip(self, "搜索名称、标签、备注    Ctrl+K")
                .child(icon(
                    "search",
                    16.,
                    if focused || !empty { t.accent } else { t.muted },
                )),
            )
            .child(div().flex_1().min_w_0().child(self.field(Field::Search)))
            .when(empty && !focused && width >= 244., |d| {
                d.child(
                    div()
                        .flex_none()
                        .px(px(5.))
                        .h(px(20.))
                        .flex()
                        .items_center()
                        .rounded(px(4.))
                        .bg(rgb(t.soft))
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child("Ctrl+K"),
                )
            })
            .when(!empty, |d| {
                d.child(
                    self.tool("close", "清空搜索", false, cx, |s, w, cx| {
                        s.query.text.clear();
                        s.rebuild(None, false, cx);
                        s.focus_input(Field::Search, w, cx);
                    })
                    .size(px(24.))
                    .rounded(px(4.))
                    .workspace_tip(self, "清空搜索    Esc"),
                )
            })
    }

    fn import_button(&self, layout: TopLayout, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let expanded = self.menu_open(Menu::Import);
        let anchor = point(px(layout.import_end()), px(TOP - 4.));
        div()
            .flex_none()
            .h(px(TOP_BUTTON))
            .w(px(layout.import))
            .flex()
            .items_center()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(rgb(t.primary))
            .text_color(rgb(0xffffff))
            .child(
                self.button_base("add", "导入文件", cx, |s, _, _, cx| {
                    s.choose(Picker::Files, cx)
                })
                .aria_keyshortcuts("Control+O")
                .workspace_tip(self, "导入文件    Ctrl+O")
                .h_full()
                .w(px(layout.import - IMPORT_ARROW - 1.))
                .gap(px(5.))
                .rounded(px(0.))
                .rounded_l(px(6.))
                .hover(|s| s.bg(rgba(0xffffff1a)))
                .active(|s| s.bg(rgba(0x00000030)))
                .child(icon("import", 16., 0xffffff))
                .when(layout.import > 64., |d| d.child("导入")),
            )
            .child(div().flex_none().w(px(1.)).h(px(18.)).bg(rgba(0xffffff66)))
            .child(
                self.button_base("imports", "更多导入选项", cx, move |s, _, w, cx| {
                    s.show_menu(Menu::Import, anchor, w, cx)
                })
                .h_full()
                .w(px(IMPORT_ARROW))
                .rounded(px(0.))
                .rounded_r(px(6.))
                .aria_expanded(expanded)
                .workspace_tip(self, "导入文件夹或 Eagle 资源库")
                .hover(|s| s.bg(rgba(0xffffff1a)))
                .active(|s| s.bg(rgba(0x00000030)))
                .when(expanded, |s| s.bg(rgba(0x00000025)))
                .child(icon(if expanded { "up" } else { "down" }, 13., 0xffffff)),
            )
    }

    pub(in crate::app) fn show_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let width = f32::from(window.viewport_size().width);
        let layout = TopLayout::new(width, self.sides(width).0);
        self.show_menu(
            Menu::Filter,
            point(px(layout.tools), px(TOP - 4.)),
            window,
            cx,
        );
    }

    pub(super) fn top(&self, width: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let (left, right) = self.sides(width);
        let layout = TopLayout::new(width, left);
        let expanded = self.menu_open(Menu::Filter);
        let active = self.query.has_media_filters();
        let fg = if active {
            t.accent
        } else if expanded {
            t.ink
        } else {
            t.muted
        };
        let filter = self
            .button("filter", "筛选", cx, |s, _, w, cx| s.show_filter(w, cx))
            .aria_keyshortcuts("Control+Shift+F")
            .h(px(TOP_BUTTON))
            .w(px(layout.filter))
            .gap(px(5.))
            .rounded(px(6.))
            .border_1()
            .border_color(rgba(0))
            .aria_expanded(expanded)
            .aria_selected(active)
            .workspace_tip(
                self,
                if active {
                    "筛选已生效，点击调整条件    Ctrl+Shift+F"
                } else {
                    "按标签、方向、评分、颜色或格式筛选    Ctrl+Shift+F"
                },
            )
            .text_color(rgb(fg))
            .when(expanded, |d| d.bg(rgb(t.hover)).border_color(rgb(t.edge)))
            .when(active, |d| {
                d.bg(rgb(t.active)).aria_description("筛选已生效")
            })
            .child(icon("funnel", 16., fg))
            .when(layout.filter > TOP_BUTTON, |d| d.child("筛选"));
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(TOP))
            .flex()
            .items_center()
            .bg(rgb(t.bar))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(self.brand(layout, left > 0., cx))
            .child(
                div()
                    .flex()
                    .pl(px(TOOL_GAP))
                    .child(self.history_button(false, cx))
                    .child(self.history_button(true, cx)),
            )
            .when(self.view != View::List, |d| {
                d.child(self.density_slider(layout, cx))
            })
            .child(
                div()
                    .absolute()
                    .top(px(8.))
                    .left(px(layout.tools))
                    .flex()
                    .items_center()
                    .gap(px(TOOL_GAP))
                    .child(filter)
                    .child(self.search(layout.search, window, cx))
                    .child(self.import_button(layout, cx))
                    .child(
                        self.tool("right-panel", "显示详情", right > 0., cx, |s, _, cx| {
                            s.toggle_details(cx)
                        })
                        .size(px(TOP_BUTTON))
                        .rounded(px(6.))
                        .when(right > 0., |d| d.bg(rgb(t.soft)))
                        .aria_expanded(right > 0.)
                        .aria_keyshortcuts("I")
                        .workspace_tip(
                            self,
                            if right > 0. {
                                "隐藏详情    I"
                            } else {
                                "显示详情    I"
                            },
                        ),
                    ),
            )
    }

    pub(in crate::app) fn set_order(
        &mut self,
        sort: Sort,
        descending: bool,
        cx: &mut Context<Self>,
    ) {
        if self.query.sort != sort || self.query.descending != descending {
            self.query.sort = sort;
            self.query.descending = descending;
            self.rebuild(self.catalog.current(), true, cx);
        }
    }

    fn order_controls(&self, tools: &GalleryTools, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let q = &self.query;
        let (arrow, direction, reverse) = if q.descending {
            ("desc", "降序", "升序")
        } else {
            ("asc", "升序", "降序")
        };
        let expanded = self
            .popup
            .as_ref()
            .is_some_and(|p| p.menu == Menu::Sort && p.anchor.y <= px(TOP + TOOLBAR));
        let ink = if expanded { t.ink } else { t.muted };
        let field = sort_name(q.sort);
        let order = self
            .button(
                "reverse-sort",
                format!("切换为{reverse}"),
                cx,
                |s, _, _, cx| s.set_order(s.query.sort, !s.query.descending, cx),
            )
            .size(px(TOOL_SIZE))
            .rounded(px(5.))
            .workspace_tip(self, format!("按{field}{direction}排列，点击改为{reverse}"))
            .child(icon(arrow, 16., t.muted));
        let sort = self
            .button("sort", "排序与显示", cx, |s, _, w, cx| {
                let width = f32::from(w.viewport_size().width);
                let right = s.sides(width).1;
                let anchor = point(
                    px(width - right - INSET - VIEWS_WIDTH - TOOL_GAP),
                    px(TOP + TOOLBAR - 4.),
                );
                s.show_menu(Menu::Sort, anchor, w, cx)
            })
            .aria_expanded(expanded)
            .h(px(TOOL_SIZE))
            .w(px(tools.field_width))
            .gap(px(4.))
            .rounded(px(5.))
            .text_color(rgb(ink))
            .when(expanded, |d| d.bg(rgb(t.hover)))
            .workspace_tip(self, format!("排序与显示    {field}{direction}"))
            .when(tools.field_width > TOOL_SIZE, |d| {
                d.child(if tools.field_width == FIELD_WIDTH {
                    field
                } else {
                    "排序"
                })
            })
            .child(icon(if expanded { "up" } else { "down" }, 12., ink));
        div()
            .flex_none()
            .flex()
            .items_center()
            .child(order)
            .child(div().flex_none().w(px(1.)).h(px(14.)).bg(rgb(t.edge)))
            .child(sort)
    }

    pub(super) fn toolbar(&mut self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let filtered = self.query.has_media_filters();
        let tools = GalleryTools::new(width, filtered);
        let views = [
            (View::Grid, "网格"),
            (View::Justified, "自适应"),
            (View::Masonry, "瀑布流"),
            (View::List, "列表"),
        ];
        // The canvas owns the visual position only. Keyboard shortcuts and
        // changes from the settings window always update it immediately.
        let indicator = self.navigation.layout_indicator.clone();
        let selected = views
            .iter()
            .position(|(v, _)| *v == self.view)
            .unwrap_or_default();
        if !self.motion || self.navigation.layout_target != Some(self.view) {
            self.navigation.layout_target = None;
            indicator.select(selected, false, Instant::now());
        }
        let highlight = gpui::canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let (position, moving) = indicator.paint(Instant::now());
                let origin = bounds.origin + point(px(2. + position * TOOL_SIZE), px(2.));
                let tile = Bounds::new(origin, size(px(TOOL_SIZE), px(TOOL_SIZE)));
                window.paint_quad(gpui::fill(tile, rgb(t.active)).corner_radii(px(5.)));
                if moving {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .inset_0();
        let modes = div()
            .relative()
            .flex_none()
            .flex()
            .p(px(2.))
            .rounded(px(7.))
            .bg(rgb(t.bar))
            .w(px(VIEWS_WIDTH))
            .items_center()
            .child(highlight)
            .children(views.into_iter().enumerate().map(|(index, (mode, label))| {
                let active = self.view == mode;
                self.button_base(mode.key(), label, cx, move |s, event, _, cx| {
                    if s.view == mode {
                        return;
                    }
                    let animate = s.motion && !matches!(event, ClickEvent::Keyboard(_));
                    s.navigation.layout_target = animate.then_some(mode);
                    s.navigation
                        .layout_indicator
                        .select(index, animate, Instant::now());
                    s.set_view(mode, cx)
                })
                .aria_selected(active)
                .workspace_tip(self, label)
                .size(px(TOOL_SIZE))
                .rounded(px(5.))
                .when(!active, |d| {
                    d.hover(move |d| d.bg(rgba((t.hover << 8) | 0x88)))
                })
                .active(|d| d.opacity(0.72))
                .child(icon(
                    mode.key(),
                    16.,
                    if active { t.accent } else { t.muted },
                ))
            }));
        div()
            .w_full()
            .h(px(TOOLBAR))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(TOOL_GAP))
            .px(px(INSET))
            .child(self.scope_heading(&tools, cx))
            .when(filtered, |d| {
                let (summary, tag) = self.filter_summary();
                // Fit all three characters in a compact badge without taking
                // width from the current folder, count or sort controls.
                let compact = tag.filter(|_| tools.summary_width < 52.);
                let (padding, gap) = if compact.is_some() {
                    (2., 2.)
                } else {
                    (6., 4.)
                };
                d.child(
                    self.button(
                        "clear-filters",
                        if self.menu_open(Menu::Filter) {
                            "当前筛选"
                        } else {
                            "清除筛选"
                        },
                        cx,
                        |s, _, _, cx| s.clear_filters(cx),
                    )
                    .h(px(24.))
                    .px(px(padding))
                    .gap(px(gap))
                    .rounded(px(4.))
                    .bg(rgb(t.active))
                    .text_color(rgb(t.accent))
                    .text_size(px(12.))
                    .workspace_tip(self, format!("{summary}，点击清除筛选"))
                    .aria_description(summary.clone())
                    .child(
                        div()
                            .max_w(px(tools.summary_width + 16. - padding * 2. - gap))
                            .truncate()
                            .child(if let Some(tag) = compact {
                                tag.to_owned()
                            } else if tools.summary_width < 52. && summary.chars().count() > 2 {
                                "筛选".to_owned()
                            } else {
                                summary
                            }),
                    )
                    .child(icon("close", 12., t.accent)),
                )
            })
            .child(self.order_controls(&tools, cx))
            .child(modes)
    }

    fn demo_actions(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let roomy = width >= DEMO_ROOMY;
        let linked = self.prefs.root.is_some();
        let (notice, personal) = demo_labels(width, linked);
        let open_hint = "打开已有的栖图素材库。选择 Eagle 库后会先询问是否迁入。";
        let personal_hint = if linked {
            "回到上次使用的素材库，示例改动不会带入。"
        } else {
            "打开默认数据目录中的 Qitu.library。若尚无个人库，会在此新建。"
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(if roomy { 8. } else { 4. }))
            .when(roomy, |d| d.child(icon("info", 14., t.muted)))
            .child(div().min_w_0().truncate().child(notice))
            .child(
                self.button(
                    "demo-open",
                    "从示例库打开已有库",
                    cx,
                    |s, _, _, cx| s.choose(Picker::Open, cx),
                )
                .aria_description(open_hint)
                .workspace_tip(self, open_hint)
                .h(px(24.))
                .px(px(6.))
                .gap(px(4.))
                .rounded(px(5.))
                .bg(rgb(t.active))
                .text_color(rgb(t.accent))
                .child(icon("folder-open", 14., t.accent))
                .child(DEMO_OPEN),
            )
            .child(
                self.button("personal", RETURN_PERSONAL, cx, |s, _, _, cx| {
                    s.personal(Vec::new(), cx)
                })
                .aria_description(personal_hint)
                .workspace_tip(self, personal_hint)
                .h(px(24.))
                .px(px(4.))
                .gap(px(4.))
                .rounded(px(5.))
                .text_color(rgb(t.ink))
                .child(personal)
                .when(roomy, |d| d.child(icon("next", 12., t.muted))),
            )
    }

    pub(super) fn bottom(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let lib = self.catalog.library();
        let status = if self.selection.is_empty() {
            format!("{} 项素材", self.catalog.visible.len())
        } else {
            format!(
                "已选 {} / {} 项",
                self.selection.len(),
                self.catalog.visible.len()
            )
        };
        let sample = self.demo.is_some();
        div()
            .flex_none()
            .h(px(BOTTOM))
            .w_full()
            .border_t_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.bar))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(INSET))
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .when(sample, |d| d.child(self.demo_actions(width, cx)))
            .when(!sample, |d| {
                d.child(icon("done", 14., t.green))
                    .child(
                        self.button("status-library", "管理素材库", cx, |s, e, w, cx| {
                            s.pointer_menu(Menu::Library, e.position(), w, cx)
                        })
                        .workspace_tip(self, lib.root.display().to_string())
                        .h(px(24.))
                        .max_w(px(width * 0.45))
                        .px(px(4.))
                        .child(div().min_w_0().truncate().child(lib.name.clone())),
                    )
                    .child(div().flex_1())
            })
            .when(lib.can_undo(), |d| {
                d.child(
                    self.tool("undo", "撤销上一步", false, cx, |s, _, cx| s.undo(cx))
                        .size(px(24.))
                        .workspace_tip(self, "撤销上一步    Ctrl+Z"),
                )
            })
            .child(div().flex_none().child(status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_footer_keeps_both_destinations_beside_undo_and_selection() {
        // Allow 104 logical pixels for the 16-item demo's "已选 16 / 16 项".
        let fixed = INSET * 2. + 2. * 8. + 24. + 104.;
        let text = |s: &str| s.chars().count() as f32 * 12.;
        for width in [456., 500., 559., 560., 720., 1140.] {
            for linked in [false, true] {
                let (notice, personal) = demo_labels(width, linked);
                assert_eq!(personal == RETURN_PERSONAL, linked);
                let buttons = 12. + 14. + 4. + text(DEMO_OPEN) + 8. + text(personal);
                let extras = if width >= DEMO_ROOMY {
                    14. + 3. * 8. + 12. + 4.
                } else {
                    2. * 4.
                };
                assert!(fixed + text(notice) + buttons + extras <= width);
            }
        }
    }

    #[test]
    fn gallery_controls_leave_room_for_scope_and_six_digit_count() {
        for width in 408..=1600 {
            let width = width as f32;
            for filtered in [false, true] {
                let tools = GalleryTools::new(width, filtered);
                let filter = if filtered {
                    tools.summary_width + 2. * 6. + 4. + 12. + TOOL_GAP
                } else {
                    0.
                };
                let order = TOOL_SIZE + 1. + tools.field_width;
                let left = width - 2. * INSET - VIEWS_WIDTH - order - filter - 2. * TOOL_GAP;
                let crumb = if tools.parent_width >= 44. {
                    tools.parent_width
                } else {
                    0.
                };
                assert!(left - crumb - 24. - TOOL_GAP >= 30. + TOOL_GAP + 48.);
                assert!(
                    left >= 60. + TOOL_GAP + 48.,
                    "width={width}, filtered={filtered}"
                );
            }
        }
    }

    #[test]
    fn toolbar_keeps_window_center_until_history_needs_the_space() {
        for width in 720..=2048 {
            let width = width as f32;
            for (left, right) in [
                (0., 0.),
                (SIDEBAR, 0.),
                (0., DETAILS),
                (SIDEBAR, DETAILS),
                (420., 0.),
                (420., 480.),
                (188., 228.),
                (0., 480.),
            ] {
                let (left, _) = super::super::panels::fit(width, left, right);
                let g = TopLayout::new(width, left);
                assert!(g.search >= SEARCH_MIN);
                assert!(g.track >= TRACK_MIN);
                assert!(g.slider >= g.brand + HISTORY);
                assert!(g.slider + 2. * SLIDER_BUTTON + g.track + TOOL_GAP <= g.tools);
                assert_eq!(g.import_end() + TOOL_GAP + TOP_BUTTON + END_INSET, width);
                let first = g.brand + HISTORY + SLIDER_BUTTON + TRACK_MIN / 2.;
                let middle = g.slider + SLIDER_BUTTON + g.track / 2.;
                assert_eq!(
                    middle,
                    (width / 2.).max(first),
                    "width {width}, left {left}"
                );
            }
        }
    }

    #[test]
    fn slider_matches_pointer_at_every_density_and_panel_width() {
        for width in [720., 840., 860., 900., 1024., 1120., 1360., 1920.] {
            for left in [0., SIDEBAR, 420.] {
                let (left, _) = super::super::panels::fit(width, left, 0.);
                let g = TopLayout::new(width, left);
                for value in 128..=328 {
                    let x = g.slider + SLIDER_BUTTON + g.knob(value) + THUMB_RADIUS;
                    assert_eq!(g.density(x).round() as u32, value);
                }
                assert_eq!(g.density(0.), 128.);
                assert_eq!(g.density(width), 328.);
            }
        }
    }
}
