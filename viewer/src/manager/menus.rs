// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{
    Animation, AnimationExt, AnyElement, ClipboardItem, Div, FontWeight, div, ease_out_quint, rgb,
    rgba,
};

mod filter;
mod folder_target;
mod main;
mod move_folder;
mod note;
mod tag_batch;
mod tag_list;
mod tag_paths;
mod tag_scope;

pub(super) use folder_target::FolderTarget;
pub(super) use main::MainMenu;
pub(super) use move_folder::FolderMove;
pub(super) use tag_batch::TagBatch;
pub(super) use tag_paths::TagPaths;
pub(super) use tag_scope::TagScope;

const HELP_HEIGHT: f32 = 824.;
const SHORTCUT_ROW: f32 = 24.;
// Panel border, padding, heading with gap and the fixed action strip.
const HELP_FRAME: f32 = 2. + 2. * 16. + (36. + 8.) + (8. + 1. + 8. + 32.);
pub(super) const SOURCE_URL: &str = concat!(
    "https://github.com/LingYiCode/Qitu/releases/download/v",
    env!("CARGO_PKG_VERSION"),
    "/Qitu-source.zip"
);

fn help_height(available: f32) -> f32 {
    let limit = available.min(HELP_HEIGHT);
    let rows = ((limit - HELP_FRAME) / SHORTCUT_ROW).floor();
    if rows >= 1. {
        HELP_FRAME + rows * SHORTCUT_ROW
    } else {
        limit
    }
}

fn scroll_offset(
    key: &str,
    offset: Pixels,
    height: Pixels,
    max: Pixels,
    shortcuts: bool,
) -> Option<Pixels> {
    let (start, line, page) = if shortcuts {
        // A mouse wheel or touchpad can leave us between rows. Resume keyboard
        // navigation on a whole row, retaining one line across page turns.
        let row = px(SHORTCUT_ROW);
        (
            (offset / row).round() * row,
            row,
            ((height / row).round() - 1.).max(1.) * row,
        )
    } else {
        // Folder confirmation uses variable-height path details.
        (offset, px(22.), height * 0.85)
    };
    let y = match key {
        "up" => start + line,
        "down" => start - line,
        "pageup" => start + page,
        "pagedown" => start - page,
        "home" => px(0.),
        "end" => -max,
        _ => return None,
    };
    Some(y.clamp(-max, px(0.)))
}

impl Popup {
    fn new(menu: Menu, anchor: Point<Pixels>) -> Self {
        Self {
            menu,
            main: (menu == Menu::Main).then(|| Box::new(MainMenu::new(anchor == Point::default()))),
            anchor,
            quick: Default::default(),
            help_scroll: (menu == Menu::Help).then(ScrollHandle::new),
            note_buttons: None,
            tag_batch: None,
            tag_scope: None,
            tag_paths: None,
            folder_move: None,
            folder_target: None,
        }
    }

    pub(super) fn scroll_content(&self, key: &str) -> bool {
        let Some(scroll) = self
            .help_scroll
            .clone()
            .or_else(|| self.folder_target.as_ref()?.scroll())
        else {
            return false;
        };
        let Some(y) = scroll_offset(
            key,
            scroll.offset().y,
            scroll.bounds().size.height,
            scroll.max_offset().y,
            self.help_scroll.is_some(),
        ) else {
            return false;
        };
        scroll.set_offset(point(px(0.), y));
        true
    }
}

fn shortcut_group(t: Theme, title: &'static str, rows: &[(&'static str, &'static str)]) -> Div {
    div()
        .child(
            div()
                .id(title)
                .role(gpui::Role::Label)
                .aria_value(title)
                .flex()
                .items_center()
                .gap(px(10.))
                .h(px(SHORTCUT_ROW))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title)
                .child(div().flex_1().h(px(1.)).bg(rgb(t.line))),
        )
        .children(rows.iter().map(|&(key, action)| {
            div()
                .id(key)
                .role(gpui::Role::Label)
                .aria_value(format!("{key}，{action}"))
                .flex()
                .items_center()
                .min_h(px(SHORTCUT_ROW))
                .child(
                    div()
                        .flex_none()
                        .w(px(182.))
                        .text_color(rgb(t.accent))
                        .child(key),
                )
                .child(div().flex_1().min_w_0().child(action))
        }))
}

impl Viewer {
    pub(super) fn menu_open(&self, menu: Menu) -> bool {
        self.popup.as_ref().is_some_and(|p| p.menu == menu)
    }

    pub(super) fn folder_menu(
        &mut self,
        folder: FolderRef,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if self.commit_input(window, cx) {
            self.pointer_menu(Menu::Manage(folder), event.position, window, cx);
        }
    }

    // Mouse events use window coordinates, while the menu is inside the
    // workspace below an optional client-drawn title bar.
    pub(super) fn pointer_menu(
        &mut self,
        menu: Menu,
        mut anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        anchor.y -= px(crate::platform::title_height(window));
        self.show_menu(menu, anchor, window, cx);
    }

    pub(super) fn show_menu(
        &mut self,
        menu: Menu,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if menu == Menu::Smart
            && !self.query.tag_path.is_empty()
            && let Err(reason) = self.catalog.library().filters_for_save(&self.query)
        {
            self.popup = None;
            self.focus.focus(window, cx);
            return self.message(reason, cx);
        }
        self.gif.pause();
        self.peeking = false;
        self.notice = None;
        let mut popup = Popup::new(menu, anchor);
        if let Menu::Manage(FolderRef::Folder(i)) | Menu::Remove(FolderRef::Folder(i)) = menu {
            popup.folder_target = Some(Box::new(FolderTarget::new(
                &self.catalog,
                i,
                matches!(menu, Menu::Remove(_)),
            )));
        }
        self.popup = Some(popup);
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
        if !self.commit_input(window, cx) {
            return;
        }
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
                self.popup = Some(Popup::new(menu, Point::default()));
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

    fn menu(&self, popup: &Popup, cx: &mut Context<Self>) -> Div {
        let menu = popup.menu;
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
            Menu::Manage(folder) => {
                let (_, name) = folder.info(self.catalog.library());
                let mut d = d.child(
                    popup
                        .folder_target
                        .as_ref()
                        .map_or_else(|| section(name), |target| target.heading(t)),
                );
                if let FolderRef::Folder(i) = folder {
                    d = d
                        .child(self.item(
                            "新建子文件夹…",
                            "larger",
                            false,
                            cx,
                            move |s, w, cx| s.show_menu(Menu::Child(i), Point::default(), w, cx),
                        ))
                        .child(self.item(
                            "移动到…",
                            "folder-open",
                            false,
                            cx,
                            move |s, w, cx| s.open_folder_move(i, w, cx),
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
                            s.set_order(sort, s.query.descending, cx);
                        },
                    )
                });
                d.child(section("排序方式"))
                    .children(rows)
                    .child(divider())
                    .child(self.item("升序", "asc", !q.descending, cx, |s, _, cx| {
                        s.set_order(s.query.sort, false, cx);
                    }))
                    .child(self.item("降序", "desc", q.descending, cx, |s, _, cx| {
                        s.set_order(s.query.sort, true, cx);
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
            Menu::Filter => self.filter_menu(cx),
            Menu::Context => {
                let Some(item) = self.catalog.selected_asset(&self.selection) else {
                    return d;
                };
                let liked = item.entry.favorite;
                let trash = item.removed != 0;
                d.child(self.item("预览图片", "picture", false, cx, |s, _, cx| {
                    s.show_preview(true, cx)
                }))
                .when(
                    self.catalog.reference_index(&self.selection).is_some(),
                    |d| {
                        d.child(
                            self.button("reference", "打开参考窗", cx, |s, _, w, cx| {
                                s.open_reference(w, cx)
                            })
                            .h(px(30.))
                            .rounded(px(5.))
                            .w_full()
                            .gap(px(8.))
                            .px(px(9.))
                            .child(icon("pin", 15., t.muted))
                            .child(div().flex_1().child("打开参考窗"))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(t.muted))
                                    .child("Ctrl+R"),
                            ),
                        )
                    },
                )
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

    fn dialog(&self, popup: &Popup, height: f32, cx: &mut Context<Self>) -> Div {
        let menu = popup.menu;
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
            _ => "快捷键帮助",
        };
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(36.))
            .mb(px(if menu == Menu::Help { 8. } else { 10. }))
            .child(
                div()
                    .id("dialog-heading")
                    .when(menu == Menu::Help, |d| {
                        d.role(gpui::Role::Label).aria_value(title)
                    })
                    .flex_1()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .when(matches!(menu, Menu::Quick | Menu::Assign), |d| {
                d.child(
                    div()
                        .mr(px(10.))
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child("可搜上级名称    ↑ ↓ 选择    Enter 确认"),
                )
            })
            .when(menu == Menu::Help, |d| {
                d.child(
                    div()
                        .mr(px(10.))
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child("↑ ↓ 滚动  ·  PgUp / PgDn 翻页"),
                )
            })
            .child(self.tool("close", "关闭", false, cx, |_, _, _| {}));
        let d = div()
            .p(px(if menu == Menu::Help { 16. } else { 19. }))
            .child(head);
        if let Menu::Remove(folder) = menu {
            let (_, name) = folder.info(self.catalog.library());
            let target = popup.folder_target.as_deref();
            let expected = target.map(FolderTarget::identity);
            let note = match folder {
                FolderRef::Folder(_) => {
                    "会一并删除子文件夹和以它们为范围的智能文件夹。所有素材均会保留，可用 Ctrl+Z 撤销。"
                }
                FolderRef::Smart(_) => {
                    "仅删除已保存的筛选条件。所有素材均会保留，可用 Ctrl+Z 撤销。"
                }
            };
            return d
                .child(target.map_or_else(
                    || {
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.to_owned())
                    },
                    |target| target.confirm(t, cx),
                ))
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
                            self.button("remove-folder", "确认删除", cx, move |s, e, _, cx| {
                                if e.click_count() <= 1
                                    && folder_target::same_folder(
                                        &s.catalog,
                                        folder,
                                        expected.as_ref(),
                                    )
                                {
                                    s.remove_folder(folder, cx)
                                }
                            })
                            .when_some(target, |d, target| d.aria_description(target.context()))
                            .px(px(16.))
                            .h(px(33.))
                            .bg(rgb(t.red))
                            .text_color(rgb(t.bg))
                            .child("确认删除"),
                        ),
                );
        }
        if let Some(scroll) = &popup.help_scroll {
            // Keep the close button and source link reachable on short screens.
            let keys = div()
                .id("help-shortcuts")
                .role(gpui::Role::ScrollView)
                .aria_label("快捷键列表")
                .aria_description("按上下方向键滚动，Page Up 和 Page Down 翻页，Home 和 End 跳至首尾，Esc 关闭帮助。")
                .track_scroll(scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(shortcut_group(
                    t,
                    "工作区",
                    &[
                        ("F10  /  Ctrl+,", "主菜单（→ 展开子菜单）、偏好设置"),
                        ("Tab  /  I", "切换两侧面板、切换素材详情"),
                        ("Ctrl+O  /  Ctrl+Shift+O", "导入图片或文件夹，也可直接拖入"),
                        ("Ctrl+K  /  斜杠  /  J", "搜索素材、快速切换文件夹或标签"),
                        ("Alt+滚轮  /  Ctrl+滚轮", "调整缩略图大小"),
                        ("按住 Z", "滑过图片速览，松开即收起"),
                    ],
                ))
                .child(shortcut_group(
                    t,
                    "筛选与整理",
                    &[
                        ("Ctrl+Shift+M", "将当前普通文件夹移至其他位置"),
                        ("Ctrl+Shift+J", "按层级浏览标签，← / → 切换层级"),
                        ("Ctrl+Shift+F", "在当前范围按标签、标签状态等条件筛选"),
                        ("Ctrl+Shift+T", "多选后批量移除标签，搜索时 Enter 只切换勾选"),
                        ("Alt+←  /  Alt+→", "后退或前进，保存筛选后可返回原目录"),
                        ("Ctrl+A / Shift / Ctrl", "全选、范围选择、逐项多选"),
                        ("F2  /  T", "修改名称、添加标签"),
                        ("Ctrl+M", "展开备注，Enter 换行，Ctrl+Enter 保存"),
                        ("Shift+Enter", "在侧栏备注中换行"),
                        ("标签框 →", "在输入末尾补全首项，也可点选其他建议"),
                        ("Enter  /  Esc", "保存文本或取消编辑"),
                        ("F  /  0–5", "切换收藏、设置评分，0 清除评分"),
                        ("Delete  /  Ctrl+Z", "回收或恢复素材、撤销上一步编辑"),
                    ],
                ))
                .child(shortcut_group(
                    t,
                    "单图预览",
                    &[
                        ("双击缩略图  /  空格", "打开大图，方向键切换图片"),
                        ("Ctrl+R", "为单张素材打开参考窗，最多同时 3 张"),
                        ("滚轮  /  双击大图", "围绕指针缩放、放大至两倍或还原"),
                        ("0  /  1", "适应窗口、原图像素（长边上限 4096）"),
                        ("B", "预览或对比时切换图片底色，参考窗内独立切换"),
                        ("P  /  N", "播放或暂停 GIF、前进一帧"),
                        ("C  /  Enter", "框选图片区域，输入说明后保存标注"),
                        ("F5  /  Esc", "切换全屏、退出全屏或返回图库"),
                    ],
                ))
                .child(shortcut_group(
                    t,
                    "并排对比",
                    &[
                        ("选中两张后按 C", "并排查看，按 Esc 返回"),
                        ("滚轮  /  +  /  =  /  −", "两图同步缩放，滚轮以指针为中心"),
                        ("拖动  /  Shift+拖动", "放大后同步移动、只移动一张"),
                        ("0", "让两张图片各自适应窗格"),
                    ],
                ));
            let actions = div()
                .flex_none()
                .tab_group()
                .mt(px(8.))
                .pt(px(8.))
                .border_t_1()
                .border_color(rgb(t.line))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    self.button("all-shortcuts", "全部快捷键", cx, |s, _, w, cx| {
                        s.open_shortcuts(w, cx);
                    })
                    .tab_index(0)
                    .border_1()
                    .border_color(rgba(0))
                    .focus_visible(move |d| d.border_color(rgb(t.accent)))
                    .h(px(32.))
                    .px(px(8.))
                    .gap(px(6.))
                    .child(icon("keyboard", 16., t.muted))
                    .child("全部快捷键"),
                )
                .child(div().flex_1())
                .child(
                    self.button("help-about", "关于栖图", cx, |s, _, w, cx| {
                        s.open_about(w, cx);
                    })
                    .tab_index(0)
                    .border_1()
                    .border_color(rgba(0))
                    .focus_visible(move |d| d.border_color(rgb(t.accent)))
                    .h(px(32.))
                    .px(px(8.))
                    .gap(px(6.))
                    .child(icon("info", 16., t.muted))
                    .child("关于栖图"),
                )
                .child(
                    self.button(
                        "copy-source-url",
                        "复制源码链接",
                        cx,
                        |s, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(SOURCE_URL.into()));
                            s.message("已复制当前版本的源码下载链接", cx);
                        },
                    )
                    .aria_description(SOURCE_URL)
                    .tab_index(0)
                    .border_1()
                    .border_color(rgba(0))
                    .focus_visible(move |d| d.border_color(rgb(t.accent)))
                    .tooltip(shell::tip(t, "复制当前版本在 GitHub 上的源码下载链接"))
                    .h(px(32.))
                    .px(px(10.))
                    .gap(px(6.))
                    .bg(rgb(t.active))
                    .text_color(rgb(t.accent))
                    .child(icon("copy", 15., t.accent))
                    .child("复制源码链接"),
                );
            return d
                .flex()
                .flex_col()
                .h(px(height - 2.))
                .child(keys)
                .child(actions);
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
                    Menu::Smart => "保存当前范围和筛选条件，按 Alt+← 可返回。".to_owned(),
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
        let h = crate::platform::content_height(window);
        let modal = matches!(
            p.menu,
            Menu::Help
                | Menu::Note
                | Menu::RemoveTags
                | Menu::MoveFolder
                | Menu::TagScope
                | Menu::TagPaths
                | Menu::Folder
                | Menu::AddFolder
                | Menu::Smart
                | Menu::Quick
                | Menu::Assign
                | Menu::Rename(_)
                | Menu::Child(_)
                | Menu::Remove(_)
        );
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
                    .when(p.main.is_some(), |d| {
                        d.on_mouse_move(cx.listener(Self::main_outside))
                    })
                    .on_any_mouse_down(cx.listener(|s, _, w, cx| {
                        if s.menu_open(Menu::Note) {
                            w.prevent_default();
                            s.close_note(true, w, cx);
                            cx.stop_propagation();
                            return;
                        }
                        s.popup = None;
                        s.focus.focus(w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    })),
            );
        if let Some(main) = &p.main {
            return main.render(self, layer, (w, h), cx);
        }
        let (width, height) = match p.menu {
            Menu::Sort => (196., 346.),
            Menu::Filter => (310., 408.),
            Menu::Library => (220., 190.),
            Menu::Import => (224., 130.),
            Menu::Context if self.catalog.reference_index(&self.selection).is_some() => {
                (196., 264.)
            }
            Menu::Context => (196., 230.),
            Menu::Manage(_)
                if p.folder_target
                    .as_deref()
                    .is_some_and(FolderTarget::nested_hint) =>
            {
                (208., 212.)
            }
            Menu::Manage(FolderRef::Folder(_)) => (208., 188.),
            Menu::Manage(FolderRef::Smart(_)) => (208., 85.),
            Menu::Remove(_)
                if p.folder_target
                    .as_deref()
                    .is_some_and(FolderTarget::expanded) =>
            {
                (408., 354.)
            }
            Menu::Remove(_) => (408., 242.),
            Menu::Help => (556., help_height(h - 36.)),
            Menu::Note => ((w - 40.).clamp(260., 630.), 480.),
            Menu::RemoveTags | Menu::TagScope | Menu::TagPaths | Menu::MoveFolder => (488., 492.),
            Menu::Quick | Menu::Assign => (440., 480.),
            _ => (390., 212.),
        };
        let height = f32::min(height, h - 36.);
        let mut panel = div()
            .id("menu-content")
            .occlude()
            .w(px(width))
            .max_h(px(height))
            .when_else(
                matches!(p.menu, Menu::Help | Menu::Note),
                |d| d.overflow_hidden(),
                |d| d.overflow_y_scroll(),
            )
            .rounded(px(if modal { 10. } else { 7. }))
            .bg(rgb(if self.prefs.dark { t.soft } else { t.bg }))
            .border_1()
            .border_color(rgb(t.edge))
            .shadow_xl();
        if let Some(buttons) = &p.note_buttons {
            panel = panel.child(self.note_panel(height, buttons, window, cx));
        } else if let Some(picker) = &p.folder_move {
            panel = panel.child(picker.panel(height, self, cx));
        } else if let Some(batch) = &p.tag_batch {
            panel = panel.child(batch.panel(height, window, self, cx));
        } else if let Some(paths) = &p.tag_paths {
            panel = panel.child(paths.panel(height, self, cx));
        } else if let Some(scope) = &p.tag_scope {
            panel = panel.child(scope.panel(height, self, cx));
        } else if modal {
            panel = panel.child(self.dialog(p, height, cx));
        } else {
            let ax = f32::from(p.anchor.x);
            let py = f32::from(p.anchor.y);
            let (x, y) = match p.menu {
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
                .child(self.menu(p, cx));
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_opens_and_pages_in_whole_rows_at_desktop_and_short_window_sizes() {
        for height in [410., 444., 564., 814., 960.] {
            let panel = help_height(height);
            let viewport = panel - HELP_FRAME;
            assert!(panel <= height && panel <= HELP_HEIGHT);
            assert_eq!(viewport % SHORTCUT_ROW, 0.);
            let step = |key, y| scroll_offset(key, px(y), px(viewport), px(960.), true);
            assert_eq!(step("pagedown", -4.), Some(px(SHORTCUT_ROW - viewport)));
            assert_eq!(step("down", -4.), Some(px(-SHORTCUT_ROW)));
            assert_eq!(step("up", -8.), Some(px(0.)));
            assert_eq!(step("end", 0.), Some(px(-960.)));
            assert_eq!(step("home", -960.), Some(px(0.)));
            assert_eq!(step("tab", -10.), None);
        }
    }

    #[test]
    fn folder_path_navigation_clamps_line_and_page_steps_to_the_content() {
        let step = |key, y| scroll_offset(key, px(y), px(200.), px(300.), false);
        assert_eq!(step("down", 0.), Some(px(-22.)));
        assert_eq!(step("up", -10.), Some(px(0.)));
        assert_eq!(step("pagedown", -10.), Some(px(-180.)));
        assert_eq!(step("pageup", -180.), Some(px(-10.)));
        assert_eq!(step("pagedown", -220.), Some(px(-300.)));
        assert_eq!(step("home", -240.), Some(px(0.)));
        assert_eq!(step("end", -24.), Some(px(-300.)));
        assert_eq!(
            scroll_offset("end", px(0.), px(640.), px(0.), false),
            Some(px(0.))
        );
    }

    #[test]
    fn help_navigation_starts_fresh_and_leaves_other_keys_and_menus_alone() {
        let open = |menu| Popup::new(menu, Point::default());
        let help = open(Menu::Help);
        let handle = help.help_scroll.as_ref().unwrap();
        handle.set_offset(point(px(0.), px(-42.)));
        for key in ["escape", "enter", "space", "c", "tab"] {
            assert!(!help.scroll_content(key));
        }
        assert_eq!(handle.offset().y, px(-42.));
        assert_eq!(open(Menu::Help).help_scroll.unwrap().offset().y, px(0.));
        for menu in [Menu::Quick, Menu::Main, Menu::Assign, Menu::Filter] {
            assert!(!open(menu).scroll_content("down"));
        }
    }
}
