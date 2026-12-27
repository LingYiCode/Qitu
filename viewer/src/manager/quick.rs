// SPDX-License-Identifier: AGPL-3.0-only
//! Keep directory identity distinct from labels. Only visible matches build GPUI elements.
use super::*;
use gpui::{Div, ScrollStrategy, SharedString, UniformListScrollHandle, div, rgb, uniform_list};
use qitu_view::organizer::Folder;
use std::{collections::HashMap, ops::Range};

mod address;
mod paths;
mod search;
pub(super) use address::{Assignments, FolderAddress};
pub(super) use paths::FolderPaths;
use search::Search;

pub(super) struct FolderRow {
    pub index: usize,
    pub depth: usize,
    pub branch: usize,
    pub parent: Option<usize>,
}

// The store validates the tree, but the index need not be in display order.
pub(super) fn folder_rows(folders: &[Folder]) -> Vec<FolderRow> {
    let mut children = HashMap::<&str, Vec<usize>>::new();
    for (i, folder) in folders.iter().enumerate().rev() {
        children.entry(&folder.parent).or_default().push(i);
    }
    let mut rows = Vec::with_capacity(folders.len());
    let mut stack: Vec<_> = children
        .remove("")
        .unwrap_or_default()
        .into_iter()
        .map(|i| (i, None, 0))
        .collect();
    let mut branch = 0;
    while let Some((index, parent, depth)) = stack.pop() {
        if parent.is_none() && !rows.is_empty() {
            branch += 1;
        }
        rows.push(FolderRow {
            index,
            depth,
            parent,
            branch,
        });
        if let Some(kids) = children.remove(folders[index].id.as_str()) {
            stack.extend(kids.into_iter().map(|i| (i, Some(index), depth + 1)));
        }
    }
    rows
}

// Moving a folder (including via undo) changes its parent without changing
// the library's folder indices. Compare against the old display tree once.
pub(super) fn moved_folder(rows: &[FolderRow], folders: &[Folder]) -> Option<usize> {
    if rows.len() != folders.len() {
        return None;
    }
    rows.iter().find_map(|row| {
        let parent = row.parent.map_or("", |i| folders[i].id.as_str());
        (folders[row.index].parent != parent).then_some(row.index)
    })
}

#[derive(Clone)]
enum Target {
    Folder(FolderRef, SharedString),
    Tag(SharedString),
}

pub(super) struct RowLabel {
    pub name: SharedString,
    pub ancestors: Option<String>,
    pub full: SharedString,
}

fn folder_key(folder: FolderRef, lib: &Library) -> Option<&str> {
    match folder {
        FolderRef::Folder(i) => lib.folders.get(i).map(|f| f.id.as_str()),
        FolderRef::Smart(i) => lib.smart.get(i).map(|f| f.id.as_str()),
    }
}

impl Target {
    fn label(&self, lib: &Library, paths: &FolderPaths) -> RowLabel {
        let name = match self {
            Self::Folder(FolderRef::Folder(i), _) => return paths.label(&lib.folders, *i, None),
            Self::Folder(f, _) => SharedString::new(f.info(lib).1),
            Self::Tag(tag) => tag.clone(),
        };
        RowLabel {
            full: name.clone(),
            name,
            ancestors: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Quick {
    paths: FolderPaths,
    rows: Option<Box<Search>>,
    index: usize,
    scroll: UniformListScrollHandle,
}

impl Quick {
    fn step(&mut self, key: &str) -> bool {
        let Some(last) = self
            .rows
            .as_ref()
            .and_then(|rows| rows.len().checked_sub(1))
        else {
            return false;
        };
        let by = match key {
            "up" => -1,
            "down" => 1,
            "pageup" => -7,
            "pagedown" => 7,
            _ => return false,
        };
        self.index = self.index.saturating_add_signed(by).min(last);
        self.scroll
            .scroll_to_item(self.index, ScrollStrategy::Nearest);
        true
    }

    #[cfg(test)]
    fn matches(menu: Menu, catalog: &Catalog, counts: &Counts, text: &str) -> Vec<Target> {
        let mut rows = Search::new(menu, catalog, counts);
        rows.filter(catalog, counts, text);
        (0..rows.len())
            .map(|i| rows.row(i, catalog, counts).unwrap().1)
            .collect()
    }
}

impl Viewer {
    pub(super) fn update_quick(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.popup.as_mut()
            && matches!(p.menu, Menu::Quick | Menu::Assign)
            && let Some(counts) = &self.counts
        {
            if p.quick.paths.is_empty() {
                p.quick.paths = FolderPaths::new(&self.catalog);
            }
            p.quick.index = 0;
            p.quick.scroll = UniformListScrollHandle::default();
            // A held press must not select a different row after typing.
            self.stale_press = true;
            let rows = p
                .quick
                .rows
                .get_or_insert_with(|| Box::new(Search::new(p.menu, &self.catalog, counts)));
            if rows.current(p.menu, &self.catalog, counts) {
                rows.filter(
                    &self.catalog,
                    counts,
                    self.fields[Field::Prompt as usize].read(cx).text(),
                );
            }
        }
    }

    pub(super) fn quick_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if !self.popup.as_mut().is_some_and(|p| p.quick.step(key)) {
            return false;
        }
        cx.notify();
        true
    }

    fn choose_match(&mut self, menu: Menu, session: u64, target: Target, cx: &mut Context<Self>) {
        if self.work.is_some() || self.catalog.session != session {
            return;
        }
        let Some(lib) = &self.catalog.library else {
            return;
        };
        match target {
            Target::Folder(folder, id) => {
                if folder_key(folder, lib) != Some(id.as_str()) {
                    return;
                }
                let id = id.to_string();
                match folder {
                    FolderRef::Smart(_) => self.browse(|q| q.smart = id, cx),
                    _ if menu == Menu::Assign => self.edit(Edit::AddFolder(id), cx),
                    _ => self.browse(|q| q.folder = id, cx),
                }
            }
            Target::Tag(tag)
                if self
                    .counts
                    .as_ref()
                    .is_some_and(|c| c.tags.contains_key(tag.as_str())) =>
            {
                self.browse(|q| q.tags = vec![tag.to_string()], cx)
            }
            _ => {}
        }
    }

    pub(super) fn submit_quick(
        &mut self,
        menu: Menu,
        text: String,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = &self.popup else { return false };
        let (Some(rows), Some(counts)) = (p.quick.rows.as_deref(), self.counts.as_ref()) else {
            return false;
        };
        if p.menu != menu || !rows.current(menu, &self.catalog, counts) {
            return false;
        }
        if let Some((_, row)) = rows.row(p.quick.index, &self.catalog, counts) {
            self.choose_match(menu, self.catalog.session, row, cx);
        } else if menu == Menu::Quick && rows.len() == 0 {
            self.browse(|q| q.text = text, cx);
        } else {
            return false;
        }
        true
    }

    pub(super) fn quick_list(&self, menu: Menu, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let quick = &self.popup.as_ref().unwrap().quick;
        let count = quick.rows.as_deref().map_or(0, Search::len);
        let session = self.catalog.session;
        let list = div().w_full().min_w_0().mt(px(8.));
        if count == 0 {
            return list
                .text_color(rgb(t.muted))
                .px(px(6.))
                .child(if menu == Menu::Quick {
                    "没有匹配的文件夹或标签，按 Enter 搜索素材"
                } else {
                    "没有匹配的文件夹"
                });
        }
        let height = if menu == Menu::Quick { 9 } else { 8 }.min(count) as f32 * 33.;
        list.child(
            uniform_list(
                "quick-list",
                count,
                cx.processor(move |s, range: Range<usize>, _, cx| {
                    let Some(p) = s.popup.as_ref().filter(|p| p.menu == menu) else {
                        return Vec::new();
                    };
                    let quick = &p.quick;
                    let (Some(rows), Some(counts)) = (quick.rows.as_deref(), s.counts.as_ref())
                    else {
                        return Vec::new();
                    };
                    if !rows.current(menu, &s.catalog, counts) || session != s.catalog.session {
                        return Vec::new();
                    }
                    range
                        .filter_map(|i| {
                            let (position, target) = rows.row(i, &s.catalog, counts)?;
                            let label = target.label(s.catalog.library(), &quick.paths);
                            let full = label.full;
                            let folder = match &target {
                                Target::Folder(f, _) => Some(*f),
                                _ => None,
                            };
                            let (id, symbol) = match folder {
                                Some(FolderRef::Folder(index)) => {
                                    (("jump-folder", index), "folder-line")
                                }
                                Some(FolderRef::Smart(index)) => (("jump-smart", index), "smart"),
                                None => (("jump-tag", position), "tag"),
                            };
                            Some(
                                s.button(id, full.clone(), cx, move |s, _, _, cx| {
                                    s.choose_match(menu, session, target.clone(), cx)
                                })
                                .aria_position_in_set(i + 1)
                                .aria_size_of_set(count)
                                .aria_selected(quick.index == i)
                                .tooltip(shell::tip(t, full))
                                .when_some(folder, |d, f| {
                                    d.on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |s, e, w, cx| s.folder_menu(f, e, w, cx)),
                                    )
                                })
                                .h(px(33.))
                                .w_full()
                                .min_w_0()
                                .px(px(9.))
                                .gap(px(8.))
                                .when(quick.index == i, |d| {
                                    d.aria_active_descendant()
                                        .bg(rgb(t.active))
                                        .text_color(rgb(t.accent))
                                })
                                .child(icon(symbol, 15., t.muted))
                                .child(div().flex_1().min_w_0().truncate().child(label.name))
                                .when_some(
                                    label.ancestors,
                                    |d, path| {
                                        d.child(
                                            div()
                                                .max_w(px(175.))
                                                .min_w_0()
                                                .truncate()
                                                .text_size(px(12.))
                                                .text_color(rgb(t.muted))
                                                .child(path),
                                        )
                                    },
                                ),
                            )
                        })
                        .collect()
                }),
            )
            .w_full()
            .min_w_0()
            .h(px(height))
            .track_scroll(&quick.scroll),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qitu_view::organizer::SmartFolder;

    #[test]
    fn tree_groups_children_and_quick_search_reaches_rows_beyond_sidebar() {
        let (mut lib, _temporary) = demo::open(&AtomicBool::new(false)).unwrap();
        lib.folders = (0..2000)
            .map(|i| Folder {
                id: i.to_string(),
                parent: if i == 1999 { "0".into() } else { String::new() },
                name: format!("素材 {i}"),
                ..Default::default()
            })
            .collect();
        lib.smart = (0..128)
            .map(|i| SmartFolder {
                id: format!("filter-{i}"),
                name: format!("Cloud {i}"),
                filters: Query::default().filters(),
                ..Default::default()
            })
            .collect();
        let catalog = Catalog {
            folders: folder_rows(&lib.folders),
            library: Some(lib),
            ..Default::default()
        };
        assert_eq!(catalog.folders.len(), 2000);
        assert_eq!(catalog.folders[1].index, 1999);
        assert_eq!(catalog.folders[1].depth, 1);
        assert_eq!(catalog.folders[1].parent, Some(0));
        let counts = Counts {
            tags: (0..5000).map(|i| (format!("标签 {i}"), 1)).collect(),
            ..Default::default()
        };
        let find = |text| Quick::matches(Menu::Quick, &catalog, &counts, text);
        assert_eq!(find("").len(), 7128);
        assert!(matches!(
            find("素材 1998").as_slice(),
            [Target::Folder(FolderRef::Folder(1998), _)]
        ));
        assert!(matches!(
            find(" cloud 127 ").as_slice(),
            [Target::Folder(FolderRef::Smart(127), _)]
        ));
        assert!(matches!(find("4999").as_slice(), [Target::Tag(tag)] if tag == "标签 4999"));
        assert_eq!(
            Quick::matches(Menu::Assign, &catalog, &counts, "").len(),
            2000
        );
    }

    #[test]
    fn quick_and_assign_disambiguate_identical_leaves_without_changing_their_targets() {
        let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
        lib.smart.clear();
        // Deliberately out of tree order, with identical parent and leaf names.
        lib.folders = [
            ("a-sample", "a-poster", "样片"),
            ("b-poster", "b", "海报"),
            ("a", "", "A"),
            ("b", "", "B"),
            ("b-sample", "b-poster", "样片"),
            ("a-poster", "a", "海报"),
            ("other", "b", "其他"),
        ]
        .into_iter()
        .map(|(id, parent, name)| Folder {
            id: id.into(),
            parent: parent.into(),
            name: name.into(),
            ..Default::default()
        })
        .collect();
        let catalog = Catalog {
            folders: folder_rows(&lib.folders),
            library: Some(lib),
            ..Default::default()
        };
        let paths = FolderPaths::new(&catalog);
        let lib = catalog.library();
        let counts = Counts::default();
        for menu in [Menu::Quick, Menu::Assign] {
            let find = |s| Quick::matches(menu, &catalog, &counts, s);
            let leaves = find("样片");
            assert_eq!(leaves.len(), 2);
            for (row, (id, parent)) in leaves
                .iter()
                .zip([("a-sample", "A / 海报"), ("b-sample", "B / 海报")])
            {
                let Target::Folder(folder, _) = row else {
                    panic!("expected folder");
                };
                assert_eq!(folder.info(lib).0, id);
                let label = row.label(lib, &paths);
                assert_eq!(label.name, "样片");
                assert_eq!(label.ancestors.as_deref(), Some(parent));
                assert_eq!(label.full, format!("{parent} / 样片"));
            }
            let ids = |s| {
                find(s)
                    .into_iter()
                    .map(|row| match row {
                        Target::Folder(folder, _) => folder.info(lib).0,
                        Target::Tag(_) => panic!("unexpected tag"),
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(ids(" a "), ["a", "a-poster", "a-sample"]);
            assert_eq!(
                ids("海报"),
                ["a-poster", "a-sample", "b-poster", "b-sample"]
            );
            assert_eq!(ids("B"), ["b", "b-poster", "b-sample", "other"]);
            assert!(ids("不存在").is_empty());
        }
    }

    #[test]
    fn deep_branch_matching_and_breadcrumbs_keep_both_ends_bounded() {
        let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
        lib.folders = (0..20_000)
            .map(|i: usize| Folder {
                id: i.to_string(),
                parent: i
                    .checked_sub(1)
                    .map(|parent| parent.to_string())
                    .unwrap_or_default(),
                name: if i == 0 {
                    "顶层".into()
                } else {
                    format!("目录 {i}")
                },
                ..Default::default()
            })
            .collect();
        let catalog = Catalog {
            folders: folder_rows(&lib.folders),
            library: Some(lib),
            ..Default::default()
        };
        let paths = FolderPaths::new(&catalog);
        let rows = Quick::matches(Menu::Assign, &catalog, &Counts::default(), "顶层");
        assert_eq!(rows.len(), 20_000);
        assert_eq!(rows[0].label(catalog.library(), &paths).full, "顶层");
        let path = rows[19_999].label(catalog.library(), &paths).full;
        assert!(path.starts_with("顶层 / … / "));
        assert!(path.ends_with("目录 19998 / 目录 19999"));
        assert_eq!(path.split(" / ").count(), 18);
    }
}
