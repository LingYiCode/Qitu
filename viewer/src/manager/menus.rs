// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{Animation, AnimationExt, AnyElement, Div, FontWeight, div, ease_out_quint, rgb, rgba};

mod main;

impl Viewer {
    pub(super) fn has_filters(&self) -> bool {
        self.query.rating != 0 || !self.query.ext.is_empty() || !self.query.color.is_empty()
    }

    pub(super) fn clear_filters(&mut self, cx: &mut Context<Self>) {
        let mut next = self.query.clone();
        next.rating = 0;
        next.ext.clear();
        next.color.clear();
        self.change_query(next, cx);
    }

    pub(super) fn folder_menu(
        &mut self,
        folder: FolderRef,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if self.work.is_none() && self.commit_input(cx) {
            self.show_menu(Menu::Manage(folder), event.position, window, cx);
        }
    }

    pub(super) fn show_menu(
        &mut self,
        menu: Menu,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.peeking = false;
        self.navigation.main_index =
            (menu == Menu::Main && anchor == Point::default()).then_some(0);
        self.notice = None;
        self.popup = Some(Popup {
            menu,
            anchor,
            quick: Default::default(),
        });
        if matches!(
            menu,
            Menu::Quick
                | Menu::Folder
                | Menu::AddFolder
                | Menu::Smart
                | Menu::Assign
                | Menu::Child(_)
                | Menu::Rename(_)
        ) {
            let name = if let Menu::Rename(i) = menu {
                self.catalog.library().folders[i].name.as_str()
            } else {
                ""
            };
            self.set_field(Field::Prompt, name, cx);
            self.focus_input(Field::Prompt, window, cx);
            if !name.is_empty() {
                self.field(Field::Prompt)
                    .update(cx, |f, cx| f.select_all(cx));
            }
            self.update_quick(cx);
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn submit_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = &self.popup {
            self.submit(p.menu, window, cx);
        }
    }

    fn submit(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.field(Field::Prompt).read(cx).text().trim().to_owned();
        if self.catalog.library.is_none() {
            return;
        }
        if matches!(menu, Menu::Quick | Menu::Assign) {
            if !self.submit_quick(menu, value, cx) {
                return;
            }
        } else {
            if value.is_empty() {
                self.popup = Some(Popup {
                    menu,
                    anchor: Point::default(),
                    quick: Default::default(),
                });
                self.focus_input(Field::Prompt, window, cx);
                self.message("请输入文件夹名称", cx);
                return;
            }
            self.create(menu, value, cx);
        }
        self.popup = None;
        self.focus.focus(window, cx);
    }

    fn item(
        &self,
        label: impl Into<String>,
        symbol: &'static str,
        checked: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let t = self.theme;
        let text = label.into();
        self.button(text.clone(), text.clone(), cx, move |s, _, w, cx| {
            action(s, w, cx)
        })
        .h(px(30.))
        .rounded(px(5.))
        .w_full()
        .gap(px(8.))
        .px(px(9.))
        .when(checked, |d| d.bg(rgb(t.active)).text_color(rgb(t.accent)))
        .when(!symbol.is_empty(), |d| d.child(icon(symbol, 15., t.muted)))
        .child(div().flex_1().truncate().child(text))
        .when(checked, |d| d.child(icon("check", 15., t.accent)))
        .into_any_element()
    }

    fn menu(&self, menu: Menu, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let q = &self.query;
        let section = |label: &str| {
            div()
                .text_color(rgb(t.muted))
                .text_size(px(12.))
                .px(px(9.))
                .py(px(6.))
                .truncate()
                .child(label.to_owned())
        };
        let divider = || div().h(px(1.)).w_full().my(px(5.)).bg(rgb(t.line));
        let d = div().p(px(6.));
        match menu {
            Menu::Main => self.main_menu(cx),
            Menu::Manage(folder) => {
                let (_, name) = folder.info(self.catalog.library());
                let mut d = d.child(section(name));
                if let FolderRef::Folder(i) = folder {
                    d = d
                        .child(self.item(
                            "新建子文件夹…",
                            "larger",
                            false,
                            cx,
                            move |s, w, cx| s.show_menu(Menu::Child(i), Point::default(), w, cx),
                        ))
                        .child(self.item("重命名…", "edit", false, cx, move |s, w, cx| {
                            s.show_menu(Menu::Rename(i), Point::default(), w, cx)
                        }))
                        .child(divider());
                }
                d.child(self.item(
                    if matches!(folder, FolderRef::Smart(_)) {
                        "删除智能文件夹…"
                    } else {
                        "删除文件夹…"
                    },
                    "trash",
                    false,
                    cx,
                    move |s, w, cx| s.show_menu(Menu::Remove(folder), Point::default(), w, cx),
                ))
            }
            Menu::Library => d
                .child(section("素材库"))
                .child(self.item(
                    "我的素材库",
                    "library",
                    self.demo.is_none(),
                    cx,
                    |s, _, cx| s.personal(Vec::new(), cx),
                ))
                .child(self.item(
                    "打开已有素材库…",
                    "folder",
                    false,
                    cx,
                    |s, _, cx| s.choose(Picker::Open, cx),
                ))
                .child(self.item("新建素材库…", "larger", false, cx, |s, _, cx| {
                    s.choose(Picker::Create, cx)
                }))
                .child(divider())
                .child(self.item(
                    "浏览示例库",
                    "picture",
                    self.demo.is_some(),
                    cx,
                    |s, _, cx| s.open(Destination::Demo, Vec::new(), cx),
                )),
            Menu::Import => d
                .child(self.item("导入文件…", "picture", false, cx, |s, _, cx| {
                    s.choose(Picker::Files, cx)
                }))
                .child(self.item("导入文件夹…", "folder", false, cx, |s, _, cx| {
                    s.choose(Picker::Folder, cx)
                }))
                .child(self.item(
                    "从 Eagle 资源库迁入…",
                    "library",
                    false,
                    cx,
                    |s, _, cx| s.choose(Picker::Eagle, cx),
                )),
            Menu::Sort => {
                let rows = [
                    Sort::Created,
                    Sort::Modified,
                    Sort::Name,
                    Sort::Size,
                    Sort::Rating,
                    Sort::Area,
                ]
                .map(|sort| {
                    self.item(
                        super::shell::sort_name(sort),
                        "",
                        sort == q.sort,
                        cx,
                        move |s, _, cx| {
                            s.query.sort = sort;
                            s.rebuild(s.catalog.current(), true, cx);
                        },
                    )
                });
                d.child(section("排序方式"))
                    .children(rows)
                    .child(divider())
                    .child(self.item("升序", "asc", !q.descending, cx, |s, _, cx| {
                        s.query.descending = false;
                        s.rebuild(s.catalog.current(), true, cx);
                    }))
                    .child(self.item("降序", "desc", q.descending, cx, |s, _, cx| {
                        s.query.descending = true;
                        s.rebuild(s.catalog.current(), true, cx);
                    }))
                    .child(divider())
                    .child(self.item(
                        "显示名称和尺寸",
                        "",
                        self.captions,
                        cx,
                        |s, _, cx| {
                            s.toggle_captions(cx);
                        },
                    ))
            }
            Menu::Filter => {
                let types = self
                    .formats
                    .iter()
                    .cloned()
                    .map(|ext| {
                        self.item(
                            ext.to_ascii_uppercase(),
                            "",
                            q.ext == ext,
                            cx,
                            move |s, _, cx| {
                                let mut query = s.query.clone();
                                query.ext = if query.ext == ext {
                                    String::new()
                                } else {
                                    ext.clone()
                                };
                                s.change_query(query, cx);
                            },
                        )
                    })
                    .collect::<Vec<_>>();
                let stars = (1..=5u8)
                    .map(|n| {
                        self.button(
                            ("filter-star", n as usize),
                            format!("至少 {n} 星"),
                            cx,
                            move |s, _, _, cx| {
                                let mut query = s.query.clone();
                                query.rating = if query.rating == n { 0 } else { n };
                                s.change_query(query, cx);
                            },
                        )
                        .w(px(34.))
                        .h(px(30.))
                        .child(icon(
                            "star",
                            18.,
                            if n <= q.rating { t.gold } else { t.muted },
                        ))
                    })
                    .collect::<Vec<_>>();
                d.child(section("最低评分"))
                    .child(div().flex().px(px(6.)).children(stars))
                    .child(divider())
                    .child(section("文件格式"))
                    .children(types)
                    .child(divider())
                    .child(self.item(
                        "保存为智能文件夹…",
                        "smart",
                        false,
                        cx,
                        |s, w, cx| s.show_menu(Menu::Smart, Point::default(), w, cx),
                    ))
                    .when(self.has_filters(), |d| {
                        d.child(self.item("清除筛选", "close", false, cx, |s, _, cx| {
                            s.clear_filters(cx)
                        }))
                    })
            }
            Menu::Context => {
                let selected = self.catalog.current().map(|id| self.catalog.asset(id));
                let liked = selected.is_some_and(|a| a.entry.favorite);
                let trash = self.query.trash;
                d.child(self.item("预览图片", "picture", false, cx, |s, _, cx| {
                    s.show_preview(true, cx)
                }))
                .child(self.item(
                    if liked { UNLIKE } else { LIKE },
                    "heart",
                    false,
                    cx,
                    move |s, _, cx| s.edit(Edit::Favorite(!liked), cx),
                ))
                .child(self.item("加入文件夹…", "folder", false, cx, |s, w, cx| {
                    s.show_menu(Menu::Assign, Point::default(), w, cx)
                }))
                .child(self.item("查找相似素材", "find", false, cx, |s, _, cx| {
                    s.similar(cx)
                }))
                .child(divider())
                .child(self.item("导出原文件…", "download", false, cx, |s, _, cx| {
                    s.choose(Picker::Export, cx)
                }))
                .child(self.item(
                    if trash {
                        "恢复素材"
                    } else {
                        "移入回收站"
                    },
                    if trash { "undo" } else { "trash" },
                    false,
                    cx,
                    move |s, _, cx| s.edit(Edit::Trash(!trash), cx),
                ))
            }
            _ => d,
        }
    }

    fn dialog(&self, menu: Menu, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let title = match menu {
            Menu::Quick => "快速切换",
            Menu::Folder => "新建文件夹",
            Menu::AddFolder => "新建文件夹并加入所选素材",
            Menu::Rename(_) => "重命名文件夹",
            Menu::Child(_) => "新建子文件夹",
            Menu::Remove(FolderRef::Folder(_)) => "删除文件夹？",
            Menu::Remove(FolderRef::Smart(_)) => "删除智能文件夹？",
            Menu::Smart => "保存为智能文件夹",
            Menu::Assign => "加入文件夹",
            _ => "栖图 · 快捷键与关于",
        };
        let head = div()
            .flex()
            .items_center()
            .h(px(36.))
            .mb(px(10.))
            .child(
                div()
                    .flex_1()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(self.tool("close", "关闭", false, cx, |_, _, _| {}));
        let d = div().p(px(19.)).child(head);
        if let Menu::Remove(folder) = menu {
            let (_, name) = folder.info(self.catalog.library());
            let note = match folder {
                FolderRef::Folder(_) => {
                    "会一并删除子文件夹和以它们为范围的智能文件夹。所有素材均会保留，可用 Ctrl+Z 撤销。"
                }
                FolderRef::Smart(_) => {
                    "仅删除已保存的筛选条件。所有素材均会保留，可用 Ctrl+Z 撤销。"
                }
            };
            return d
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.to_owned()),
                )
                .child(div().mt(px(6.)).text_color(rgb(t.muted)).child(note))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .justify_end()
                        .mt(px(18.))
                        .child(
                            self.button("cancel-folder", "取消", cx, |_, _, _, _| {})
                                .px(px(16.))
                                .h(px(33.))
                                .bg(rgb(t.soft))
                                .child("取消"),
                        )
                        .child(
                            self.button("remove-folder", "确认删除", cx, move |s, _, _, cx| {
                                s.remove_folder(folder, cx)
                            })
                            .px(px(16.))
                            .h(px(33.))
                            .bg(rgb(t.red))
                            .text_color(rgb(t.bg))
                            .child("确认删除"),
                        ),
                );
        }
        if menu == Menu::Help {
            let keys = [
                ("F10  /  Ctrl+,", "打开主菜单、设置"),
                ("Tab  /  I", "切换两侧面板、切换素材详情"),
                ("Ctrl+O  /  Ctrl+Shift+O", "导入图片或文件夹，也可直接拖入"),
                ("Ctrl+K  /  斜杠  /  J", "搜索素材或快速切换文件夹、标签"),
                ("F2  /  T", "修改名称、添加标签"),
                ("Z  /  C", "按住速览，选两张后对比"),
                ("Ctrl+A  /  Shift  /  Ctrl", "全选、范围选择、逐项多选"),
                ("双击  /  空格", "预览选中图片，方向键切换"),
                ("F  /  0–5", "切换收藏、设置评分，0 清除评分"),
                ("Delete  /  Ctrl+Z", "回收或恢复素材、撤销上一步编辑"),
                ("F5  /  Esc", "预览全屏、退出全屏或返回图库"),
                ("预览 0  /  1", "适应窗口、原图像素（长边上限 4096）"),
                ("预览 C  /  Enter", "框选图片区域，输入说明后保存标注"),
                ("Alt+滚轮  /  +  /  -", "调整缩略图大小"),
                ("Enter  /  Esc", "保存文本或取消编辑"),
            ];
            return d
                .children(keys.map(|(left, right)| {
                    div()
                        .flex()
                        .py(px(2.5))
                        .child(div().w(px(182.)).text_color(rgb(t.accent)).child(left))
                        .child(right)
                }))
                .child(
                    div()
                        .mt(px(9.))
                        .p(px(9.))
                        .rounded(px(8.))
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .bg(rgb(t.soft))
                        .child(div().child(format!(
                            "栖图 {} · Rust / GPUI · AGPL-3.0-only",
                            env!("CARGO_PKG_VERSION")
                        )))
                        .child(
                            div()
                                .mt(px(4.))
                                .child("源码与许可见便携包内 Qitu-source.zip 和 LICENSE。"),
                        ),
                );
        }
        let d = d.child(self.line_editor(Field::Prompt));
        if matches!(menu, Menu::Quick | Menu::Assign) {
            return d
                .child(self.quick_list(menu, cx))
                .when(menu == Menu::Assign, |d| {
                    d.child(self.item("新建文件夹…", "larger", false, cx, |s, w, cx| {
                        s.show_menu(Menu::AddFolder, Point::default(), w, cx)
                    }))
                });
        }
        let action = if matches!(menu, Menu::Rename(_)) {
            "保存"
        } else {
            "创建"
        };
        d.child(
            div()
                .text_color(rgb(t.muted))
                .mt(px(10.))
                .text_size(px(12.))
                .truncate()
                .child(match menu {
                    Menu::Smart => "保存当前筛选条件，素材匹配时自动显示。".to_owned(),
                    Menu::Child(i) => {
                        format!("上级文件夹 · {}", self.catalog.library().folders[i].name)
                    }
                    _ => "文件夹用于归类，不会移动原文件。".to_owned(),
                }),
        )
        .child(
            div().flex().justify_end().mt(px(15.)).child(
                self.button("save", action, cx, move |s, _, w, cx| s.submit(menu, w, cx))
                    .px(px(16.))
                    .h(px(33.))
                    .bg(rgb(t.primary))
                    .text_color(rgb(0xffffff))
                    .child(action),
            ),
        )
    }

    pub(super) fn overlay(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.popup.as_ref().unwrap();
        let t = self.theme;
        let w = f32::from(window.viewport_size().width);
        let h = f32::from(window.viewport_size().height);
        let modal = matches!(
            p.menu,
            Menu::Help
                | Menu::Folder
                | Menu::AddFolder
                | Menu::Smart
                | Menu::Quick
                | Menu::Assign
                | Menu::Rename(_)
                | Menu::Child(_)
                | Menu::Remove(_)
        );
        let (width, height) = match p.menu {
            Menu::Main => (488., 342.),
            Menu::Sort => (196., 346.),
            Menu::Filter => (212., 418.),
            Menu::Library => (220., 190.),
            Menu::Import => (224., 130.),
            Menu::Context => (196., 230.),
            Menu::Manage(FolderRef::Folder(_)) => (208., 158.),
            Menu::Manage(FolderRef::Smart(_)) => (208., 85.),
            Menu::Remove(_) => (408., 242.),
            Menu::Help => (556., 556.),
            Menu::Quick | Menu::Assign => (440., 480.),
            _ => (390., 212.),
        };
        let height = f32::min(height, h - 36.);
        let mut panel = div()
            .id(if p.menu == Menu::Main {
                "main-menu"
            } else {
                "menu-content"
            })
            .occlude()
            .w(px(width))
            .max_h(px(height))
            .overflow_y_scroll()
            .rounded(px(if modal { 10. } else { 7. }))
            .bg(rgb(if self.prefs.dark { t.soft } else { t.bg }))
            .border_1()
            .border_color(rgb(t.edge))
            .shadow_xl();
        if modal {
            panel = panel.child(self.dialog(p.menu, cx));
        } else {
            let ax = f32::from(p.anchor.x);
            let py = f32::from(p.anchor.y);
            let (x, y) = match p.menu {
                Menu::Main => (8., TOP - 4.),
                Menu::Import => (ax - width, py),
                Menu::Filter => (ax, py),
                Menu::Sort if py <= TOP + TOOLBAR => (ax - width, py),
                Menu::Library if py <= TOP + TOOLBAR => (ax, py),
                _ => (
                    if ax + width > w - 8. { ax - width } else { ax },
                    if py + height > h - 8. {
                        py - height
                    } else {
                        py
                    },
                ),
            };
            let x = x.clamp(8., (w - width - 8.).max(8.));
            let y = y.clamp(8., (h - height - 8.).max(8.));
            panel = panel
                .absolute()
                .left(px(x))
                .top(px(y))
                .child(self.menu(p.menu, cx));
        }
        let layer = div()
            .absolute()
            .size_full()
            .left_0()
            .top_0()
            .flex()
            .items_center()
            .justify_center()
            .when(modal, |d| d.bg(rgba(0x080c185f)))
            .child(
                div()
                    .absolute()
                    .size_full()
                    .occlude()
                    .on_any_mouse_down(cx.listener(|s, _, w, cx| {
                        s.popup = None;
                        s.focus.focus(w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    })),
            );
        if self.motion && p.anchor != Point::default() {
            layer
                .child(panel.with_animation(
                    "popup",
                    Animation::new(Duration::from_millis(128)).with_easing(ease_out_quint()),
                    |d, p| d.opacity(0.55 + 0.45 * p),
                ))
                .into_any_element()
        } else {
            layer.child(panel).into_any_element()
        }
    }
}
