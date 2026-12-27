// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{ScrollStrategy, UniformListScrollHandle, uniform_list};
use qitu_view::organizer::Folder;
use std::ops::Range;

const ROW: f32 = 30.;
const SCOPES: usize = 7;
const TREE_INSET: f32 = 25.;
const ACTION_SIZE: f32 = 32.;

fn selected_item(row: Stateful<Div>, theme: Theme) -> Stateful<Div> {
    row.relative()
        .bg(rgb(theme.active))
        .text_color(rgb(theme.accent))
        .font_weight(FontWeight::MEDIUM)
        .child(
            div()
                .absolute()
                .top(px((ROW - 14.) / 2.))
                .left(px(2.))
                .w(px(2.))
                .h(px(14.))
                .rounded_full()
                .bg(rgb(theme.accent)),
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Smart,
    Folders,
    Tags,
}

#[derive(Default)]
pub(in crate::app) struct Navigation {
    root: PathBuf,
    folded: [bool; 3],
    closed: BTreeSet<String>,
    // Only needed when some branches are collapsed. Indices refer to the
    // catalog's precomputed tree, which is also used by quick switching.
    visible: Option<Vec<usize>>,
    tree_len: usize,
    active_folder: String,
    folder_index: Option<usize>,
    parent_index: Option<usize>,
    scroll: UniformListScrollHandle,
    pub(super) layout_indicator: settings::interaction::Indicator,
    pub(super) layout_target: Option<View>,
    pub(in crate::app) main_index: Option<usize>,
}

#[derive(Clone, Copy)]
struct Sections {
    folders: usize,
    tags: usize,
    len: usize,
}

impl Navigation {
    // Resolve once per navigation even when the sidebar is hidden. Verify
    // IDs before reusing indices after a deletion, undo, or library switch.
    pub(super) fn locate_folder(
        &mut self,
        folders: &[Folder],
        id: &str,
    ) -> Option<(usize, Option<usize>)> {
        let resolve = |cached: Option<usize>, target: &str| {
            if target.is_empty() {
                return None;
            }
            cached
                .filter(|&i| folders.get(i).is_some_and(|f| f.id == target))
                .or_else(|| folders.iter().position(|f| f.id == target))
        };
        self.folder_index = resolve(self.folder_index, id);
        let index = self.folder_index?;
        self.parent_index = resolve(self.parent_index, &folders[index].parent);
        Some((index, self.parent_index))
    }

    fn reindex(&mut self, catalog: &Catalog) {
        self.tree_len = catalog.folders.len();
        self.visible = (!self.closed.is_empty()).then(|| {
            let folders = &catalog.library().folders;
            let mut hidden_below = None;
            let mut indexes = Vec::new();
            for (pos, row) in catalog.folders.iter().enumerate() {
                if hidden_below.is_some_and(|level| row.depth > level) {
                    continue;
                }
                indexes.push(pos);
                hidden_below = self
                    .closed
                    .contains(&folders[row.index].id)
                    .then_some(row.depth);
            }
            indexes
        });
    }

    // Reveal the new location once, even when the active query did not change.
    // Keep the old navigation cursor so a different current folder stays selected.
    pub(in crate::app) fn reveal_move(&mut self, catalog: &Catalog, counts: &Counts, index: usize) {
        let active = std::mem::take(&mut self.active_folder);
        self.reindex(catalog);
        self.prepare(catalog, counts, &catalog.library().folders[index].id);
        self.active_folder = active;
    }

    fn sections(&self, catalog: &Catalog, counts: &Counts) -> Sections {
        let lib = catalog.library();
        let size = |s: Section, n| if self.folded[s as usize] { 0 } else { n };
        let folders = 1 + size(Section::Smart, lib.smart.len());
        let count = self
            .visible
            .as_ref()
            .map_or(catalog.folders.len(), Vec::len);
        let tags = folders + 1 + size(Section::Folders, count);
        let len = tags + 1 + size(Section::Tags, counts.tags.len());
        Sections { folders, tags, len }
    }

    fn prepare(&mut self, catalog: &Catalog, counts: &Counts, target: &str) -> Sections {
        let lib = catalog.library();
        if self.root != lib.root {
            *self = Self {
                root: lib.root.clone(),
                layout_indicator: self.layout_indicator.clone(),
                ..Default::default()
            };
        }
        if self.tree_len != catalog.folders.len() {
            self.reindex(catalog);
        }
        // J, history and the inspector can jump into a collapsed folder.
        // Reveal it once on selection, then allow users to fold it again.
        if target != self.active_folder {
            self.active_folder = target.to_owned();
            if !target.is_empty()
                && let Some(pos) = catalog
                    .folders
                    .iter()
                    .position(|row| lib.folders[row.index].id == target)
            {
                self.folded[Section::Folders as usize] = false;
                if !self.closed.is_empty() {
                    let mut depth = catalog.folders[pos].depth;
                    for parent in catalog.folders[..pos].iter().rev() {
                        if depth == 0 {
                            break;
                        }
                        if parent.depth < depth {
                            self.closed.remove(&lib.folders[parent.index].id);
                            depth = parent.depth;
                        }
                    }
                    self.reindex(catalog);
                }
                let offset = self
                    .visible
                    .as_ref()
                    .and_then(|v| v.binary_search(&pos).ok())
                    .unwrap_or(pos);
                let row = self.sections(catalog, counts).folders + 1 + offset;
                self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
            }
        }
        self.sections(catalog, counts)
    }
}

impl Viewer {
    fn nav_count(&self, count: usize, selected: bool) -> Div {
        let t = self.theme;
        div()
            .flex_none()
            .text_size(px(12.))
            .text_color(rgb(if selected { t.accent } else { t.muted }))
            .child(count.to_string())
    }

    fn scope_row(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let c = self.counts.as_ref().unwrap();
        let q = &self.query;
        let all = !q.trash
            && !q.recent
            && !q.favorite
            && !q.unfiled
            && !q.untagged
            && q.folder.is_empty()
            && q.smart.is_empty()
            && q.tags.is_empty()
            && q.tag_path.is_empty()
            && q.similar.is_empty();
        let (symbol, label, count, selected) = [
            ("library", "全部素材", c.all, all),
            ("recent", "最近添加", c.recent, q.recent),
            ("heart", "我的收藏", c.favorite, q.favorite),
            ("archive", "未分类", c.unfiled, q.unfiled),
            ("tag", "无标签", c.untagged, q.untagged),
            ("find", "相似图查重", 0, false),
            ("trash", "回收站", c.trash, q.trash),
        ][i];
        self.button(("scope", i), label, cx, move |s, _, _, cx| {
            if i == 5 {
                s.scan_duplicates(duplicates::Level::Balanced, cx);
                return;
            }
            if i == 0 {
                s.navigation
                    .scroll
                    .scroll_to_item_strict(0, ScrollStrategy::Top);
            }
            s.browse(
                |q| match i {
                    1 => q.recent = true,
                    2 => q.favorite = true,
                    3 => q.unfiled = true,
                    4 => q.untagged = true,
                    6 => q.trash = true,
                    _ => {}
                },
                cx,
            )
        })
        .aria_selected(selected)
        .h(px(ROW))
        .w_full()
        .rounded(px(5.))
        .px(px(10.))
        .gap(px(8.))
        .when(selected, |d| selected_item(d, t))
        .child(icon(symbol, 16., if selected { t.accent } else { t.muted }))
        .child(div().flex_1().child(label))
        .when(i != 5 && self.prefs.show_counts, |d| {
            d.child(self.nav_count(count, selected))
        })
        .into_any_element()
    }

    fn heading(&self, section: Section, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let lib = self.catalog.library();
        let (name, count, add, action) = match section {
            Section::Smart => (
                "智能文件夹",
                lib.smart.len(),
                "保存为智能文件夹",
                Menu::Smart,
            ),
            Section::Folders => ("文件夹", lib.folders.len(), "新建文件夹", Menu::Folder),
            Section::Tags => (
                "标签",
                self.counts.as_ref().unwrap().tags.len(),
                "",
                Menu::Quick,
            ),
        };
        let folded = self.navigation.folded[section as usize];
        let hint = if count == 0 {
            if section == Section::Tags {
                "快速切换文件夹或标签    J"
            } else {
                add
            }
        } else if folded {
            "展开分区"
        } else {
            "折叠分区"
        };
        let title = self
            .button(
                ("section", section as usize),
                name,
                cx,
                move |s, e, w, cx| {
                    if count == 0 {
                        s.show_menu(action, e.position(), w, cx);
                    } else {
                        s.navigation.folded[section as usize] = !folded;
                    }
                },
            )
            .when(count > 0, |d| d.aria_expanded(!folded))
            .workspace_tip(self, hint)
            .flex_1()
            .justify_start()
            .h(px(26.))
            .rounded(px(4.))
            .pl(px(7.))
            .pr(px(4.))
            .gap(px(6.))
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .child(div().flex_none().size(px(12.)).when(count > 0, |d| {
                d.child(icon(
                    if folded {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    },
                    12.,
                    t.muted,
                ))
            }))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .when(self.prefs.show_counts, |d| {
                d.child(self.nav_count(count, false))
            });
        div()
            .flex()
            .items_center()
            .w_full()
            .h(px(ROW))
            .pt(px(4.))
            .child(title)
            .when(section != Section::Tags, |d| {
                d.child(
                    self.button(
                        ("section-add", section as usize),
                        add,
                        cx,
                        move |s, e, w, cx| s.show_menu(action, e.position(), w, cx),
                    )
                    .size(px(26.))
                    .rounded(px(4.))
                    .workspace_tip(self, add)
                    .child(icon("larger", 15., t.muted)),
                )
            })
            .when(section == Section::Tags, |d| {
                if !self
                    .tag_suggestions
                    .has_paths(self.counts.as_ref().unwrap())
                {
                    return d.pr(px(26.));
                }
                let active = !self.query.tag_path.is_empty();
                let hint = if active {
                    format!(
                        "{}（含下级） · 按层级浏览标签    Ctrl+Shift+J",
                        self.query.tag_path
                    )
                } else {
                    "按层级浏览标签    Ctrl+Shift+J".into()
                };
                d.child(
                    self.tool(
                        "tag-tree",
                        "按层级浏览标签",
                        active,
                        cx,
                        Self::open_tag_paths,
                    )
                    .size(px(26.))
                    .rounded(px(4.))
                    .aria_selected(active)
                    .aria_keyshortcuts("Ctrl+Shift+J")
                    .workspace_tip(self, hint),
                )
            })
            .into_any_element()
    }

    fn smart_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let f = &self.catalog.library().smart[index];
        let active = self.query.smart == f.id;
        self.button(("smart", index), f.name.clone(), cx, move |s, _, _, cx| {
            let id = s.catalog.library().smart[index].id.clone();
            s.browse(|q| q.smart = id, cx)
        })
        .aria_selected(active)
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |s, e, w, cx| s.folder_menu(FolderRef::Smart(index), e, w, cx)),
        )
        .workspace_tip(self, f.name.clone())
        .h(px(ROW))
        .w_full()
        .rounded(px(5.))
        .pl(px(TREE_INSET))
        .gap(px(8.))
        .pr(px(10.))
        .when(active, |d| selected_item(d, t))
        .child(icon("smart", 16., t.accent))
        .child(div().flex_1().min_w_0().truncate().child(f.name.clone()))
        .into_any_element()
    }

    fn folder_row(&self, offset: usize, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let tree = &self.catalog.folders;
        let pos = self
            .navigation
            .visible
            .as_ref()
            .map_or(offset, |rows| rows[offset]);
        let row = &tree[pos];
        let i = row.index;
        let f = &self.catalog.library().folders[i];
        let active = self.query.folder == f.id;
        let count = self
            .counts
            .as_ref()
            .unwrap()
            .folders
            .get(&f.id)
            .copied()
            .unwrap_or_default();
        let parent = tree.get(pos + 1).is_some_and(|next| next.depth > row.depth);
        let folded = self.navigation.closed.contains(&f.id);
        let colors = if self.prefs.dark {
            [0x93cda9, 0xd6a675, 0xaaaff1, 0x82b7dc, 0xd48c9f, 0x90c7c5]
        } else {
            [0x33855f, 0x9c6428, 0x6259ad, 0x346fa0, 0xa44765, 0x277c79]
        };
        let hue = colors[row.branch % colors.len()];
        let button = self
            .button(("folder", i), f.name.clone(), cx, move |s, _, _, cx| {
                let id = s.catalog.library().folders[i].id.clone();
                s.browse(|q| q.folder = id, cx)
            })
            .aria_selected(active)
            .aria_level(row.depth + 1)
            .when(parent, |d| d.aria_expanded(!folded))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, e, w, cx| s.folder_menu(FolderRef::Folder(i), e, w, cx)),
            )
            .workspace_tip(self, f.name.clone())
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(px(5.))
            .gap(px(8.))
            .pr(px(9.))
            .when(active, |d| d.text_color(rgb(t.accent)))
            .child(icon(
                if parent && !folded {
                    "folder-open"
                } else {
                    "folder-line"
                },
                16.,
                hue,
            ))
            .child(div().flex_1().min_w_0().truncate().child(f.name.clone()))
            .when(self.prefs.show_counts, |d| {
                d.child(self.nav_count(count, active))
            });
        div()
            .id(("folder-target", i))
            .flex()
            .items_center()
            .w_full()
            .h(px(ROW))
            .rounded(px(5.))
            .border_1()
            .border_color(rgba(0))
            .pl(px(
                (12. * row.depth.min(6) as f32).min((width - 160.).max(0.))
            ))
            .drag_over::<gallery::DragAssets>(move |style, _, _, _| {
                style.bg(rgb(t.active)).border_color(rgb(t.accent))
            })
            .on_drop(
                cx.listener(move |s, drag: &gallery::DragAssets, window, cx| {
                    cx.stop_propagation();
                    if !s.stale_press
                        && s.commit_input(window, cx)
                        && let Some(ids) = drag.take_ids(s)
                    {
                        let f = &s.catalog.library().folders[i];
                        let name = f.name.clone();
                        if s.edit_ids(ids, Edit::AddFolder(f.id.clone()), cx) && s.work.is_none() {
                            s.message(format!("已加入「{name}」，可用 Ctrl+Z 撤销"), cx);
                        }
                    }
                }),
            )
            .when(!parent, |d| {
                d.child(div().flex_none().w(px(TREE_INSET - 1.)))
            })
            .when(parent, |d| {
                d.child(
                    self.button(
                        ("branch", i),
                        format!("{}{}", if folded { "展开" } else { "折叠" }, f.name),
                        cx,
                        move |s, _, _, _| {
                            let id = &s.catalog.library().folders[i].id;
                            if !s.navigation.closed.remove(id) {
                                s.navigation.closed.insert(id.clone());
                            }
                            s.navigation.reindex(&s.catalog);
                        },
                    )
                    .aria_expanded(!folded)
                    .h(px(26.))
                    .w(px(TREE_INSET - 1.))
                    .rounded(px(4.))
                    .child(icon(
                        if folded {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        },
                        12.,
                        t.muted,
                    )),
                )
            })
            .child(button)
            .when(active, |d| selected_item(d, t))
            .into_any_element()
    }

    fn tag_row(&self, i: usize, tag: &str, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let name = tag.to_owned();
        let active = self.query.tags.contains(&name);
        self.button(("tag", i), name.clone(), cx, move |s, _, _, cx| {
            s.browse(|q| q.tags = vec![name.clone()], cx)
        })
        .aria_selected(active)
        .workspace_tip(self, tag.to_owned())
        .h(px(ROW))
        .w_full()
        .rounded(px(5.))
        .pl(px(TREE_INSET))
        .gap(px(8.))
        .pr(px(10.))
        .when(active, |d| selected_item(d, t))
        .child(icon("tag", 16., if active { t.accent } else { t.muted }))
        .child(div().min_w_0().flex_1().truncate().child(tag.to_owned()))
        .when(self.prefs.show_counts, |d| {
            d.child(self.nav_count(count, active))
        })
        .into_any_element()
    }

    fn side_rows(
        &self,
        rows: Sections,
        width: f32,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let counts = self.counts.as_ref().unwrap();
        let mut tags = counts
            .tags
            .iter()
            .skip(range.start.saturating_sub(rows.tags + 1));
        range
            .map(|i| {
                if i == 0 {
                    self.heading(Section::Smart, cx)
                } else if i < rows.folders {
                    self.smart_row(i - 1, cx)
                } else if i == rows.folders {
                    self.heading(Section::Folders, cx)
                } else if i < rows.tags {
                    self.folder_row(i - rows.folders - 1, width, cx)
                } else if i == rows.tags {
                    self.heading(Section::Tags, cx)
                } else {
                    let (tag, &count) = tags.next().unwrap();
                    self.tag_row(i, tag, count, cx)
                }
            })
            .collect()
    }

    pub(super) fn side(&mut self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let lib = self.catalog.library();
        let counts = self.counts.as_ref().unwrap();
        let rows = self
            .navigation
            .prepare(&self.catalog, counts, &self.query.folder);
        let expanded = self.menu_open(Menu::Library);
        let jumping = self.menu_open(Menu::Quick);
        let helping = self.menu_open(Menu::Help);
        let theme_tip = match (self.prefs.follow_system, self.prefs.dark) {
            (true, true) => "切换到浅色并停止跟随系统",
            (true, false) => "切换到深色并停止跟随系统",
            (false, true) => "切换到浅色",
            (false, false) => "切换到深色",
        };
        let location = self
            .button("locations", "切换素材库", cx, |s, _, w, cx| {
                s.show_menu(Menu::Library, point(px(8.), px(TOP + TOOLBAR - 4.)), w, cx)
            })
            .workspace_tip(
                self,
                if self.demo.is_some() {
                    "示例素材库，编辑仅本次有效".to_owned()
                } else {
                    lib.root.display().to_string()
                },
            )
            .h(px(ACTION_SIZE))
            .aria_expanded(expanded)
            .when(expanded, |d| d.bg(rgb(t.hover)))
            .flex_1()
            .min_w_0()
            .px(px(9.))
            .gap(px(7.))
            .justify_start()
            .rounded(px(5.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icon("library-case", 18., t.accent))
            .child(div().min_w_0().truncate().child(lib.name.clone()))
            .child(icon("switch", 14., t.muted));
        let jump = self
            .button("switch", "快速切换", cx, |s, e, w, cx| {
                s.show_menu(Menu::Quick, e.position(), w, cx)
            })
            .aria_keyshortcuts("J")
            .aria_expanded(jumping)
            .workspace_tip(self, "快速切换文件夹或标签    J")
            .h(px(ACTION_SIZE))
            .px(px(8.))
            .gap(px(5.))
            .rounded(px(5.))
            .when(jumping, |d| d.bg(rgb(t.active)))
            .child(icon("quick", 16., if jumping { t.accent } else { t.muted }))
            .when(width >= 208., |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(18.))
                        .rounded(px(4.))
                        .bg(rgb(t.soft))
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child("J"),
                )
            });
        let list = uniform_list(
            "nav-rows",
            rows.len,
            cx.processor(move |s, range: Range<usize>, _, cx| s.side_rows(rows, width, range, cx)),
        )
        .track_scroll(&self.navigation.scroll)
        .size_full();
        let tools = div()
            .h(px(TOOLBAR))
            .flex_none()
            .flex()
            .items_center()
            .border_t_1()
            .border_color(rgb(t.line))
            .gap(px(4.))
            .child(
                self.button("settings", "偏好设置", cx, |s, _, w, cx| {
                    s.open_settings(w, cx)
                })
                .aria_keyshortcuts("Control+,")
                .workspace_tip(self, "偏好设置    Ctrl+,")
                .h(px(ACTION_SIZE))
                .rounded(px(5.))
                .px(px(8.))
                .gap(px(8.))
                .child(icon("settings", 16., t.muted))
                .child("偏好设置"),
            )
            .child(div().flex_1())
            .child(
                self.tool(
                    if self.prefs.dark { "sun" } else { "moon" },
                    "切换主题",
                    false,
                    cx,
                    |s, w, cx| s.toggle_theme(w, cx),
                )
                .size(px(ACTION_SIZE))
                .rounded(px(5.))
                .aria_description(theme_tip)
                .workspace_tip(self, theme_tip),
            )
            .child(
                self.button("help", "快捷键帮助", cx, |s, e, w, cx| {
                    s.show_menu(Menu::Help, e.position(), w, cx)
                })
                .h(px(ACTION_SIZE))
                .px(px(8.))
                .gap(px(5.))
                .rounded(px(5.))
                .aria_expanded(helping)
                .aria_keyshortcuts("F1")
                .workspace_tip(self, "快捷键帮助    F1")
                .when(helping, |d| d.bg(rgb(t.active)).text_color(rgb(t.accent)))
                .child(icon("help", 16., if helping { t.accent } else { t.muted }))
                .when(width >= 216., |d| d.child("帮助")),
            );
        div()
            .w(px(width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(8.))
            .bg(rgb(t.bar))
            .border_r_1()
            .border_color(rgb(t.line))
            .child(
                div()
                    .flex_none()
                    .h(px(TOOLBAR))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(location)
                    .child(jump),
            )
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .h(px(SCOPES as f32 * ROW))
                    .children((0..SCOPES).map(|i| self.scope_row(i, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .mt(px(4.))
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .overflow_hidden()
                    .child(list),
            )
            .child(tools)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(id: &str, parent: &str) -> Folder {
        Folder {
            id: id.into(),
            parent: parent.into(),
            name: "设计".into(),
            ..Default::default()
        }
    }

    #[test]
    fn duplicate_labels_follow_the_selected_folder_id_after_reordering() {
        let mut nav = Navigation::default();
        let mut folders = [folder("a", ""), folder("b", "a"), folder("c", "a")];
        assert_eq!(nav.locate_folder(&folders, "b"), Some((1, Some(0))));
        folders.rotate_left(1);
        assert_eq!(nav.locate_folder(&folders, "b"), Some((0, Some(2))));
        assert_eq!(nav.locate_folder(&folders[..2], "b"), Some((0, None)));
        assert_eq!(nav.locate_folder(&[], "b"), None);
    }

    #[test]
    fn moving_into_a_collapsed_branch_reveals_the_new_path_and_preserves_other_folds() {
        let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
        lib.folders = vec![
            folder("a", ""),
            folder("b", "a"),
            folder("source", ""),
            folder("other", ""),
            folder("other-child", "other"),
        ];
        let counts = Counts::default();
        let mut catalog = Catalog {
            folders: quick::folder_rows(&lib.folders),
            library: Some(lib),
            ..Default::default()
        };
        let mut nav = Navigation::default();
        nav.prepare(&catalog, &counts, "source");
        nav.closed.extend(["a".into(), "b".into(), "other".into()]);
        nav.folded[Section::Folders as usize] = true;
        nav.reindex(&catalog);
        catalog.library.as_mut().unwrap().folders[2].parent = "b".into();
        catalog.folders = quick::folder_rows(&catalog.library().folders);
        nav.reveal_move(&catalog, &counts, 2);
        assert_eq!(nav.active_folder, "source");
        assert!(!nav.folded[Section::Folders as usize]);
        assert_eq!(nav.closed, BTreeSet::from(["other".into()]));
        assert_eq!(nav.visible.as_deref(), Some([0, 1, 2, 3].as_slice()));
        assert_eq!(
            nav.locate_folder(&catalog.library().folders, "source"),
            Some((2, Some(1)))
        );
    }

    #[test]
    fn changing_parent_or_returning_to_root_drops_the_stale_crumb() {
        let mut nav = Navigation::default();
        let mut folders = [folder("a", ""), folder("b", "a"), folder("c", "")];
        assert_eq!(nav.locate_folder(&folders, "b"), Some((1, Some(0))));
        folders[1].parent = "c".into();
        assert_eq!(nav.locate_folder(&folders, "b"), Some((1, Some(2))));
        assert_eq!(nav.locate_folder(&folders, "c"), Some((2, None)));
        assert_eq!(nav.locate_folder(&folders, ""), None);
    }
}
