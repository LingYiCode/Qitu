// SPDX-License-Identifier: AGPL-3.0-only
//! Keep directory identity distinct from labels. Only visible matches build GPUI elements.
use super::*;
use gpui::{Div, ScrollStrategy, UniformListScrollHandle, div, rgb, uniform_list};
use qitu_view::organizer::Folder;
use std::{collections::HashMap, ops::Range};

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
    Folder(FolderRef, Option<usize>),
    Tag(String),
}

#[derive(Default)]
pub(super) struct Quick {
    rows: Vec<Target>,
    index: usize,
    scroll: UniformListScrollHandle,
}

impl Quick {
    fn matches(menu: Menu, catalog: &Catalog, counts: &Counts, text: &str) -> Self {
        let lib = catalog.library();
        let text = text.trim().to_lowercase();
        let matches = |name: &str| text.is_empty() || name.to_lowercase().contains(&text);
        let mut rows = Vec::new();
        for row in &catalog.folders {
            if matches(&lib.folders[row.index].name) {
                rows.push(Target::Folder(FolderRef::Folder(row.index), row.parent));
            }
        }
        if menu == Menu::Quick {
            for (i, item) in lib.smart.iter().enumerate() {
                if matches(&item.name) {
                    rows.push(Target::Folder(FolderRef::Smart(i), None));
                }
            }
            rows.extend(
                counts
                    .tags
                    .keys()
                    .filter(|s| matches(s))
                    .cloned()
                    .map(Target::Tag),
            );
        }
        Self {
            rows,
            ..Default::default()
        }
    }
}

impl Viewer {
    pub(super) fn update_quick(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.popup.as_mut()
            && matches!(p.menu, Menu::Quick | Menu::Assign)
            && let Some(counts) = &self.counts
        {
            p.quick = Quick::matches(
                p.menu,
                &self.catalog,
                counts,
                self.fields[Field::Prompt as usize].read(cx).text(),
            );
        }
    }

    pub(super) fn quick_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(p) = &mut self.popup else {
            return false;
        };
        let quick = &mut p.quick;
        if quick.rows.is_empty() {
            return false;
        }
        let by = match key {
            "up" => -1,
            "down" => 1,
            "pageup" => -7,
            "pagedown" => 7,
            _ => return false,
        };
        quick.index = quick
            .index
            .saturating_add_signed(by)
            .min(quick.rows.len() - 1);
        quick
            .scroll
            .scroll_to_item(quick.index, ScrollStrategy::Nearest);
        cx.notify();
        true
    }

    fn choose_match(&mut self, menu: Menu, target: Target, cx: &mut Context<Self>) {
        match target {
            Target::Folder(folder, _) => {
                let id = folder.info(self.catalog.library()).0.to_owned();
                match folder {
                    FolderRef::Smart(_) => self.browse(|q| q.smart = id, cx),
                    _ if menu == Menu::Assign => self.edit(Edit::AddFolder(id), cx),
                    _ => self.browse(|q| q.folder = id, cx),
                }
            }
            Target::Tag(tag) => self.browse(|q| q.tags = vec![tag], cx),
        }
    }

    pub(super) fn submit_quick(
        &mut self,
        menu: Menu,
        text: String,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = &self.popup else { return false };
        if let Some(row) = p.quick.rows.get(p.quick.index).cloned() {
            self.choose_match(menu, row, cx);
        } else if menu == Menu::Quick {
            self.browse(|q| q.text = text, cx);
        } else {
            return false;
        }
        true
    }

    pub(super) fn quick_list(&self, menu: Menu, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let quick = &self.popup.as_ref().unwrap().quick;
        let count = quick.rows.len();
        let list = div().mt(px(8.));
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
                    let quick = &s.popup.as_ref().unwrap().quick;
                    range
                        .map(|i| {
                            let target = quick.rows[i].clone();
                            let (symbol, text, folder) = match &target {
                                Target::Folder(f, parent) => (
                                    if matches!(f, FolderRef::Smart(_)) {
                                        "smart"
                                    } else {
                                        "folder-line"
                                    },
                                    match parent {
                                        Some(i) => format!(
                                            "{} / {}",
                                            s.catalog.library().folders[*i].name,
                                            f.info(s.catalog.library()).1
                                        ),
                                        None => f.info(s.catalog.library()).1.to_owned(),
                                    },
                                    Some(*f),
                                ),
                                Target::Tag(tag) => ("tag", tag.clone(), None),
                            };
                            s.button(("jump", i), text.clone(), cx, move |s, _, _, cx| {
                                s.choose_match(menu, target.clone(), cx)
                            })
                            .when_some(folder, |d, f| {
                                d.on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |s, e, w, cx| s.folder_menu(f, e, w, cx)),
                                )
                            })
                            .h(px(33.))
                            .w_full()
                            .px(px(9.))
                            .gap(px(8.))
                            .when(quick.index == i, |d| {
                                d.bg(rgb(t.active)).text_color(rgb(t.accent))
                            })
                            .child(icon(symbol, 15., t.muted))
                            .child(div().flex_1().truncate().child(text))
                        })
                        .collect()
                }),
            )
            .w_full()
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
        let find = |text| Quick::matches(Menu::Quick, &catalog, &counts, text).rows;
        assert_eq!(find("").len(), 7128);
        assert!(matches!(
            find("素材 1998").as_slice(),
            [Target::Folder(FolderRef::Folder(1998), None)]
        ));
        assert!(matches!(
            find(" cloud 127 ").as_slice(),
            [Target::Folder(FolderRef::Smart(127), None)]
        ));
        assert!(matches!(find("4999").as_slice(), [Target::Tag(tag)] if tag == "标签 4999"));
        assert_eq!(
            Quick::matches(Menu::Assign, &catalog, &counts, "")
                .rows
                .len(),
            2000
        );
    }
}
