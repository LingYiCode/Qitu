// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{
    Animation, AnimationExt, AnyElement, Div, ExternalPaths, FontWeight, div, ease_out_quint, rgb,
    rgba,
};

pub(super) fn bytes(n: u64) -> String {
    let mut value = n as f64;
    for label in ["B", "KB", "MB", "GB", "TB"] {
        if value < 1024. || label == "TB" {
            return if label == "B" {
                format!("{n} B")
            } else {
                format!("{value:.1} {label}")
            };
        }
        value /= 1024.;
    }
    unreachable!()
}

pub(super) fn sort_name(sort: Sort) -> &'static str {
    match sort {
        Sort::Created => "添加时间",
        Sort::Modified => "修改时间",
        Sort::Name => "名称",
        Sort::Size => "文件大小",
        Sort::Rating => "评分",
        Sort::Area => "像素面积",
    }
}

fn hint(key: &'static str, t: Theme) -> Div {
    div()
        .flex_none()
        .px(px(5.))
        .py(px(1.))
        .border_1()
        .border_color(rgb(t.edge))
        .rounded(px(5.))
        .text_color(rgb(t.muted))
        .bg(rgb(t.bg))
        .text_size(px(11.))
        .child(key)
}

impl Viewer {
    fn title(&self) -> String {
        let q = &self.query;
        let lib = self.catalog.library();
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
        if !q.color.is_empty() {
            return format!("颜色 {}", q.color);
        }
        if let Some(f) = lib.folders.iter().find(|f| f.id == q.folder) {
            return f.name.clone();
        }
        if let Some(f) = lib.smart.iter().find(|f| f.id == q.smart) {
            return f.name.clone();
        }
        "全部素材".into()
    }

    fn side(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let lib = self.catalog.library();
        let c = self.counts.as_ref().expect("loaded counts");
        let active = self.title();
        let nav = [
            ("library", "全部素材", c.all),
            ("recent", "最近添加", c.recent),
            ("heart", "我的收藏", c.favorite),
            ("archive", "未分类", c.unfiled),
            ("tag", "无标签", c.untagged),
            ("find", "相似图查重", 0),
        ];
        let sections = nav
            .into_iter()
            .enumerate()
            .map(|(i, (symbol, label, count))| {
                let selected = active == label;
                self.button(("scope", i), label, cx, move |s, _, _, cx| {
                    if i == 5 {
                        s.scan_duplicates(duplicates::Level::Balanced, cx);
                        return;
                    }
                    s.browse(
                        |q| match i {
                            1 => q.recent = true,
                            2 => q.favorite = true,
                            3 => q.unfiled = true,
                            4 => q.untagged = true,
                            _ => {}
                        },
                        cx,
                    )
                })
                .w_full()
                .h(px(34.))
                .mb(px(2.))
                .relative()
                .gap(px(10.))
                .px(px(11.))
                .when(selected, |d| {
                    d.bg(rgb(t.active)).text_color(rgb(t.accent)).child(
                        div()
                            .absolute()
                            .left_0()
                            .w(px(3.))
                            .h(px(17.))
                            .rounded(px(2.))
                            .bg(rgb(t.primary)),
                    )
                })
                .child(icon(symbol, 16., if selected { t.accent } else { t.muted }))
                .child(div().flex_1().child(label))
                .when(i != 5, |d| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(t.muted))
                            .child(count.to_string()),
                    )
                })
            })
            .collect::<Vec<_>>();
        let heading = |name: &'static str, menu: Menu, cx: &mut Context<Self>| {
            self.button(name, name, cx, move |s, e, w, cx| {
                s.show_menu(menu, e.position(), w, cx)
            })
            .h(px(34.))
            .w_full()
            .mt(px(14.))
            .px(px(6.))
            .gap(px(5.))
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .child(icon("down", 12., t.muted))
            .child(div().flex_1().child(name))
            .child(icon("larger", 15., t.muted))
        };
        let folders = self
            .catalog
            .folders
            .iter()
            .take(128)
            .map(|row| {
                let i = row.index;
                let f = &lib.folders[i];
                let id = f.id.clone();
                let count = c.folders.get(&id).copied().unwrap_or_default();
                let active = self.query.folder == id;
                self.button(("folder", i), f.name.clone(), cx, move |s, _, _, cx| {
                    s.browse(|q| q.folder = id.clone(), cx)
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e, w, cx| s.folder_menu(FolderRef::Folder(i), e, w, cx)),
                )
                .h(px(33.))
                .w_full()
                .pl(px(20. + 14. * row.depth.min(5) as f32))
                .pr(px(10.))
                .gap(px(8.))
                .when(active, |d| d.bg(rgb(t.active)).text_color(rgb(t.accent)))
                .child(icon("folder-line", 16., t.muted))
                .child(div().flex_1().truncate().child(f.name.clone()))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child(count.to_string()),
                )
            })
            .collect::<Vec<_>>();
        let smart = lib
            .smart
            .iter()
            .take(64)
            .enumerate()
            .map(|(i, f)| {
                let id = f.id.clone();
                let active = self.query.smart == id;
                self.button(("smart", i), f.name.clone(), cx, move |s, _, _, cx| {
                    s.browse(|q| q.smart = id.clone(), cx)
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e, w, cx| s.folder_menu(FolderRef::Smart(i), e, w, cx)),
                )
                .h(px(33.))
                .w_full()
                .px(px(20.))
                .gap(px(8.))
                .when(active, |d| d.bg(rgb(t.active)).text_color(rgb(t.accent)))
                .child(icon("smart", 16., t.muted))
                .child(div().flex_1().truncate().child(f.name.clone()))
            })
            .collect::<Vec<_>>();
        let tags = c
            .tags
            .keys()
            .take(100)
            .enumerate()
            .map(|(i, label)| {
                let name = label.clone();
                let selected = self.query.tags.contains(&name);
                self.button(("tag", i), name.clone(), cx, move |s, _, _, cx| {
                    s.browse(|q| q.tags = vec![name.clone()], cx)
                })
                .px(px(8.))
                .h(px(26.))
                .max_w(px(175.))
                .text_size(px(12.))
                .text_color(rgb(if selected { t.accent } else { t.muted }))
                .bg(rgb(if selected { t.active } else { t.hover }))
                .child(div().min_w_0().truncate().child(label.clone()))
            })
            .collect::<Vec<_>>();
        let top = div()
            .h(px(TOP))
            .px(px(10.))
            .flex_none()
            .flex()
            .gap(px(9.))
            .items_center()
            .child(icon("logo", 31., t.accent))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(19.))
                    .child("栖图"),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(rgb(t.muted))
                    .font_weight(FontWeight::BOLD)
                    .child("Qitu"),
            );
        let sample = self.demo.is_some();
        let location = self
            .button("locations", "切换素材库", cx, |s, e, w, cx| {
                s.show_menu(Menu::Library, e.position(), w, cx)
            })
            .w_full()
            .h(px(56.))
            .mt(px(6.))
            .mb(px(16.))
            .px(px(10.))
            .gap(px(10.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.bg))
            .child(
                div()
                    .size(px(31.))
                    .rounded(px(8.))
                    .bg(rgb(t.active))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("library", 18., t.accent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().truncate().child(if sample {
                        "示例素材库".to_string()
                    } else {
                        lib.name.clone()
                    }))
                    .child(
                        div()
                            .text_color(rgb(t.muted))
                            .text_size(px(11.))
                            .child(if sample {
                                "示例 · 临时存储"
                            } else {
                                "本机 · 原图已存储"
                            }),
                    ),
            )
            .child(icon("switch", 14., t.muted));
        let content = div()
            .id("side-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.side_scroll)
            .children(sections)
            .child(heading("文件夹", Menu::Folder, cx))
            .children(folders)
            .child(heading("智能文件夹", Menu::Smart, cx))
            .children(smart)
            .child(
                self.button("all-tags", "查找标签和文件夹", cx, |s, e, w, cx| {
                    s.show_menu(Menu::Quick, e.position(), w, cx)
                })
                .h(px(34.))
                .w_full()
                .mt(px(14.))
                .px(px(6.))
                .gap(px(5.))
                .text_size(px(12.))
                .text_color(rgb(t.muted))
                .child(icon("down", 12., t.muted))
                .child(div().flex_1().child(format!("标签 · {}", c.tags.len())))
                .child(icon("bars", 15., t.muted)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .px(px(6.))
                    .py(px(5.))
                    .gap(px(6.))
                    .children(tags),
            )
            .when(
                c.tags.len() > 100 || lib.folders.len() > 128 || lib.smart.len() > 64,
                |d| {
                    d.child(
                        self.button("more-tags", "查看全部", cx, |s, e, w, cx| {
                            s.show_menu(Menu::Quick, e.position(), w, cx)
                        })
                        .h(px(32.))
                        .w_full()
                        .text_color(rgb(t.accent))
                        .child("查找更多   J"),
                    )
                },
            );
        let trash = self
            .button("trash", "回收站", cx, |s, _, _, cx| {
                s.browse(|q| q.trash = true, cx)
            })
            .h(px(37.))
            .w_full()
            .px(px(11.))
            .gap(px(10.))
            .when(self.query.trash, |d| d.bg(rgb(t.active)))
            .child(icon("trash", 16., t.muted))
            .child(div().flex_1().child("回收站"))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(c.trash.to_string()),
            );
        let tools = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .h(px(38.))
            .child(self.tool(
                if self.prefs.dark { "sun" } else { "moon" },
                "切换主题",
                false,
                cx,
                |s, w, cx| s.toggle_theme(w, cx),
            ))
            .child(self.tool("keyboard", "快捷键", false, cx, |s, w, cx| {
                s.show_menu(Menu::Help, Point::default(), w, cx)
            }))
            .child(self.tool("help", "帮助与关于", false, cx, |s, w, cx| {
                s.show_menu(Menu::Help, Point::default(), w, cx)
            }))
            .child(div().flex_1())
            .child(
                self.button("license", "源码与许可", cx, |s, _, w, cx| {
                    s.show_menu(Menu::Help, Point::default(), w, cx)
                })
                .p(px(6.))
                .text_size(px(11.))
                .text_color(rgb(t.muted))
                .child("AGPLv3"),
            );
        div()
            .w(px(SIDEBAR))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(t.bar))
            .px(px(12.))
            .border_r_1()
            .border_color(rgb(t.line))
            .child(top)
            .child(location)
            .child(content)
            .child(
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .py(px(6.))
                    .child(trash)
                    .child(tools),
            )
    }

    fn top(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let search = div()
            .h(px(36.))
            .min_w_0()
            .flex_1()
            .max_w(px(504.))
            .flex()
            .items_center()
            .px(px(9.))
            .rounded(px(10.))
            .bg(rgb(t.bar))
            .border_1()
            .border_color(rgb(t.line))
            .gap(px(9.))
            .child(icon("search", 16., t.muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(rgb(t.ink))
                    .child(self.field(Field::Search)),
            )
            .when(self.query.text.is_empty() && width > 750., |d| {
                d.child(hint("Ctrl K", t))
            })
            .when(!self.query.text.is_empty(), |d| {
                d.child(self.tool("close", "清空搜索", false, cx, |s, _, cx| {
                    s.query.text.clear();
                    s.rebuild(None, false, cx);
                }))
            });
        let quick = self
            .button("switch", "快速切换", cx, |s, e, w, cx| {
                s.show_menu(Menu::Quick, e.position(), w, cx)
            })
            .h(px(32.))
            .px(px(8.))
            .gap(px(7.))
            .text_color(rgb(t.muted))
            .text_size(px(12.))
            .child(icon("quick", 16., t.muted))
            .when(width > 820., |d| d.child("快速切换").child(hint("J", t)));
        let add = div()
            .h(px(35.))
            .flex_none()
            .flex()
            .rounded(px(8.))
            .bg(rgb(t.primary))
            .text_color(rgb(0xffffff))
            .child(
                self.button("add", "导入文件", cx, |s, _, _, cx| {
                    s.choose(Picker::Files, cx)
                })
                .h_full()
                .px(px(13.))
                .gap(px(7.))
                .hover(|s| s.bg(rgb(0x7579ef)))
                .child(icon("larger", 17., 0xffffff))
                .when(width > 640., |d| d.child("导入")),
            )
            .child(div().w(px(1.)).bg(rgba(0xffffff4d)))
            .child(
                self.button("imports", "更多导入选项", cx, |s, e, w, cx| {
                    s.show_menu(Menu::Import, e.position(), w, cx)
                })
                .h_full()
                .w(px(30.))
                .hover(|s| s.bg(rgb(0x7579ef)))
                .child(icon("down", 14., 0xffffff)),
            );
        div()
            .w_full()
            .h(px(TOP))
            .px(px(if width > 700. { 26. } else { 12. }))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(self.tool("left-panel", "侧栏", false, cx, |s, w, _| {
                if f32::from(w.viewport_size().width) < 900. {
                    let show = s.sides(w.viewport_size().width.into()).0 == 0.;
                    s.sidebar = show;
                    s.details = !show;
                } else {
                    s.sidebar = !s.sidebar;
                }
            }))
            .when(width > 670., |d| {
                d.child(
                    div()
                        .flex()
                        .child(
                            self.tool("previous", "后退", false, cx, |s, _, cx| {
                                s.history(false, cx)
                            })
                            .opacity(if self.history.is_empty() { 0.4 } else { 1. }),
                        )
                        .child(
                            self.tool("next", "前进", false, cx, |s, _, cx| s.history(true, cx))
                                .opacity(if self.forward.is_empty() { 0.4 } else { 1. }),
                        ),
                )
            })
            .child(search)
            .child(quick)
            .child(div().flex_1().max_w(px((width - 940.).max(0.))))
            .child(add)
            .child(self.tool(
                "right-panel",
                "显示详情",
                self.details,
                cx,
                |s, _, _| s.details = !s.details,
            ))
    }

    fn toolbar(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let q = &self.query;
        let sort = self
            .button("sort", "排序与显示", cx, |s, e, w, cx| {
                s.show_menu(Menu::Sort, e.position(), w, cx)
            })
            .h(px(32.))
            .px(px(9.))
            .gap(px(6.))
            .bg(rgb(t.soft))
            .child(icon("sort", 15., t.muted))
            .when(width > 500., |d| d.child(sort_name(q.sort)))
            .child(icon("down", 12., t.muted));
        let filtered = q.rating > 0 || !q.color.is_empty() || !q.ext.is_empty();
        let filter = self
            .button("filter", "筛选", cx, |s, e, w, cx| {
                s.show_menu(Menu::Filter, e.position(), w, cx)
            })
            .h(px(32.))
            .px(px(6.))
            .gap(px(5.))
            .text_color(rgb(if filtered { t.accent } else { t.muted }))
            .when(filtered, |d| d.bg(rgb(t.active)))
            .child(icon(
                "filter",
                16.,
                if filtered { t.accent } else { t.muted },
            ))
            .when(width > 625., |d| d.child("筛选"));
        let buttons = [
            (View::Grid, "网格"),
            (View::Justified, "自适应"),
            (View::Masonry, "瀑布流"),
            (View::List, "列表"),
        ];
        let views = div()
            .flex()
            .items_center()
            .flex_none()
            .rounded(px(9.))
            .h(px(32.))
            .p(px(3.))
            .gap(px(1.))
            .bg(rgb(t.soft))
            .children(buttons.map(|(mode, label)| {
                let active = self.view == mode;
                self.button(mode.key(), label, cx, move |s, _, _, cx| {
                    s.set_view(mode, cx)
                })
                .w(px(30.))
                .h(px(26.))
                .when(active, |d| {
                    d.bg(rgb(t.bar)).border_1().border_color(rgb(t.edge))
                })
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
            .pt(px(6.))
            .gap(px(9.))
            .px(px(INSET))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .child(self.title()),
            )
            .child(
                div()
                    .flex_none()
                    .rounded(px(6.))
                    .px(px(7.))
                    .py(px(2.))
                    .bg(rgb(t.soft))
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(self.catalog.visible.len().to_string()),
            )
            .child(div().flex_1())
            .child(filter)
            .child(sort)
            .child(views)
    }

    fn zoom_at(&mut self, x: Pixels, window: &Window) {
        let start = f32::from(window.viewport_size().width) - 170.;
        self.set_density(128. + (f32::from(x) - start) * 200. / 114., None);
    }

    fn bottom(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let lib = self.catalog.library();
        let label = if self.demo.is_some() {
            "示例素材库"
        } else {
            &lib.name
        };
        let status = if self.selection.is_empty() {
            format!("{} 项素材", self.catalog.visible.len())
        } else {
            format!(
                "已选 {} / {} 项素材",
                self.selection.len(),
                self.catalog.visible.len()
            )
        };
        let knob = (self.prefs.zoom.clamp(128, 328) - 128) as f32 / 200.;
        let zoom = div()
            .id("density")
            .relative()
            .flex_none()
            .w(px(114.))
            .h(px(26.))
            .cursor_pointer()
            .child(
                div()
                    .absolute()
                    .top(px(12.))
                    .w_full()
                    .h(px(3.))
                    .rounded(px(2.))
                    .bg(rgb(t.edge)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(7.))
                    .left(px(100. * knob))
                    .size(px(13.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(rgb(t.muted))
                    .bg(rgb(t.bg)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    s.slider = true;
                    s.zoom_at(e.position.x, w);
                    cx.notify();
                }),
            );
        div()
            .flex_none()
            .h(px(BOTTOM))
            .w_full()
            .border_t_1()
            .border_color(rgb(t.line))
            .flex()
            .items_center()
            .px(px(22.))
            .gap(px(5.))
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .child(icon("done", 15., t.green))
            .child(div().min_w_0().truncate().child(label.to_owned()))
            .child(
                self.tool("undo", "撤销上一步", false, cx, |s, _, cx| s.undo(cx))
                    .opacity(if lib.can_undo() { 1. } else { 0.4 }),
            )
            .child(div().flex_1())
            .child(div().flex_none().child(status))
            .when(width > 580. && self.view != View::List, |d| {
                d.child(self.tool("smaller", "缩小缩略图", false, cx, |s, _, cx| {
                    s.resize(-1.);
                    s.persist(cx);
                }))
                .child(zoom)
                .child(self.tool(
                    "larger",
                    "放大缩略图",
                    false,
                    cx,
                    |s, _, cx| {
                        s.resize(1.);
                        s.persist(cx);
                    },
                ))
            })
    }

    fn workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let width = f32::from(window.viewport_size().width);
        let height = f32::from(window.viewport_size().height);
        let (left, right) = self.sides(width);
        let center = width - left - right;
        let sample = self.demo.is_some();
        let top = TOP + TOOLBAR + if sample { BANNER } else { 0. };
        self.canvas = Bounds {
            origin: point(left + INSET, top + 4.),
            size: size(
                (center - 2. * INSET).max(1.),
                (height - top - BOTTOM).max(1.),
            ),
        };
        let middle = div()
            .flex_1()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(self.toolbar(center, cx))
            .child(self.gallery(window, cx));
        let line = div()
            .w_full()
            .min_h_0()
            .flex_1()
            .flex()
            .child(middle)
            .when(right > 0., |d| d.child(self.inspector(window, cx)));
        let content = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.top(width - left, cx))
            .when(sample, |d| {
                d.child(
                    self.button("personal", "返回我的素材库", cx, |s, _, _, cx| {
                        s.personal(Vec::new(), cx)
                    })
                    .h(px(BANNER))
                    .w_full()
                    .rounded_none()
                    .bg(rgb(t.active))
                    .gap(px(9.))
                    .text_size(px(12.))
                    .text_color(rgb(t.accent))
                    .child("示例库 · 编辑仅在本次体验中生效")
                    .child("返回我的素材库")
                    .child(icon("next", 12., t.accent)),
                )
            })
            .child(line)
            .child(self.bottom(width - left, cx));
        div()
            .size_full()
            .flex()
            .when(left > 0., |d| d.child(self.side(cx)))
            .child(content)
    }

    fn loading(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let base = div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(18.))
            .items_center()
            .justify_center()
            .child(icon("logo", 48., t.accent));
        if let Some(work) = &self.work {
            let mut body = base.child(div().text_size(px(16.)).child(work.title));
            if let Some((n, total)) = work.progress {
                body = body
                    .child(
                        div()
                            .text_color(rgb(t.muted))
                            .child(format!("{n} / {total} 项")),
                    )
                    .child(
                        div()
                            .w(px(280.))
                            .rounded(px(3.))
                            .h(px(4.))
                            .bg(rgb(t.line))
                            .child(
                                div()
                                    .w(px(280. * (n as f32 / total.max(1) as f32).min(1.)))
                                    .h_full()
                                    .bg(rgb(t.primary)),
                            ),
                    );
            }
            body.when(work.cancel.is_some(), |d| {
                d.child(
                    self.button("stop", "取消操作", cx, |s, _, _, cx| s.cancel(cx))
                        .h(px(34.))
                        .px(px(15.))
                        .bg(rgb(t.soft))
                        .child("取消"),
                )
            })
        } else {
            base.child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("栖图"),
            )
            .child(
                div().max_w(px(550.)).text_color(rgb(t.muted)).child(
                    self.problem
                        .clone()
                        .unwrap_or_else(|| "打开已有素材库，或创建一个新库。".into()),
                ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(
                        self.button("open", "打开素材库", cx, |s, _, _, cx| {
                            s.choose(Picker::Open, cx)
                        })
                        .px(px(15.))
                        .h(px(36.))
                        .bg(rgb(t.primary))
                        .text_color(rgb(0xffffff))
                        .child("打开素材库"),
                    )
                    .child(
                        self.button("create", "新建素材库", cx, |s, _, _, cx| {
                            s.choose(Picker::Create, cx)
                        })
                        .px(px(15.))
                        .h(px(36.))
                        .bg(rgb(t.soft))
                        .child("新建素材库"),
                    )
                    .child(
                        self.button("demo", "浏览示例", cx, |s, _, _, cx| {
                            s.open(Destination::Demo, Vec::new(), cx)
                        })
                        .px(px(15.))
                        .h(px(36.))
                        .bg(rgb(t.soft))
                        .child("浏览示例"),
                    ),
            )
        }
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let active = self.work.is_none() && self.catalog.library.is_some();
        let content = if !active {
            self.loading(cx).into_any_element()
        } else if self.comparison.is_some() {
            self.comparison(window, cx)
        } else if self.duplicates.is_some() {
            self.review(window, cx).into_any_element()
        } else if self.preview && self.catalog.current().is_some() {
            self.stage(window, cx)
        } else {
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            self.workspace(window, cx).into_any_element()
        };
        let mut body = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family("Microsoft YaHei UI")
            .text_size(px(13.))
            .text_color(rgb(t.ink))
            .bg(rgb(t.bg))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::key_up))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, _, cx| s.dropped(paths.paths(), cx)))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if s.peeking {
                    s.hover_at(e.position, cx);
                }
                if s.slider && e.pressed_button == Some(MouseButton::Left) {
                    s.zoom_at(e.position.x, w);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if s.slider {
                        s.slider = false;
                        s.persist(cx);
                        cx.notify();
                    }
                }),
            )
            .child(content);
        if active
            && self.peeking
            && let Some(peek) = self.peek_panel(window)
        {
            body = body.child(peek);
        }
        if active && self.popup.is_some() {
            body = body.child(self.overlay(window, cx));
        }
        if let Some(text) = self.notice.clone() {
            let toast = div()
                .max_w(px(580.))
                .px(px(18.))
                .py(px(12.))
                .rounded(px(10.))
                .bg(rgb(t.soft))
                .border_1()
                .border_color(rgb(t.edge))
                .shadow_lg()
                .child(text);
            let toast: AnyElement = if self.motion {
                toast
                    .with_animation(
                        ("notice", self.notice_key),
                        Animation::new(Duration::from_millis(150)).with_easing(ease_out_quint()),
                        |d, t| d.opacity(t).mb(px(t * 6.)),
                    )
                    .into_any_element()
            } else {
                toast.into_any_element()
            };
            body = body.child(
                div()
                    .absolute()
                    .when(self.duplicates.is_some(), |d| d.top(px(76.)))
                    .when(self.duplicates.is_none(), |d| d.bottom(px(48.)))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(toast),
            );
        }
        body
    }
}
