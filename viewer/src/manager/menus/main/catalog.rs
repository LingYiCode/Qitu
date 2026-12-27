// SPDX-License-Identifier: AGPL-3.0-only
//! The mouse and keyboard use the same actions and availability checks.
use super::*;
use std::path::Path;

const PICKER_OPEN: &str = "请先关闭文件选择窗口";
const NEED_SELECTION: &str = "请先选择素材";

type Action = fn(&mut Viewer, &mut Window, &mut Context<Viewer>);

#[derive(Clone, Copy)]
pub(super) struct Header {
    pub(super) name: &'static str,
    pub(super) icon: &'static str,
    pub(super) key: &'static str,
    pub(super) divider: bool,
    pub(super) direct: Option<Action>,
}

impl Header {
    const fn group(name: &'static str, icon: &'static str, divider: bool) -> Self {
        Self {
            name,
            icon,
            key: "",
            divider,
            direct: None,
        }
    }
}

pub(super) const ROOT: [Header; 8] = [
    Header::group("素材库", "library", false),
    Header::group("导入与导出", "import", false),
    Header::group("编辑", "edit", true),
    Header::group("整理", "folder", false),
    Header::group("视图", "grid", false),
    Header::group("转到", "quick", false),
    Header {
        name: "偏好设置…",
        icon: "settings",
        key: "Ctrl+,",
        divider: true,
        direct: Some(Viewer::open_settings),
    },
    Header::group("帮助", "help", false),
];

#[derive(Clone, Copy)]
pub(super) struct Command {
    pub(super) name: &'static str,
    pub(super) icon: &'static str,
    pub(super) key: &'static str,
    pub(super) enabled: bool,
    pub(super) reason: Option<&'static str>,
    pub(super) run: Action,
    pub(super) divider: bool,
    pub(super) checked: Option<bool>,
}

impl Command {
    fn new(name: &'static str, icon: &'static str, key: &'static str, run: Action) -> Self {
        Self {
            name,
            icon,
            key,
            enabled: true,
            reason: None,
            run,
            divider: false,
            checked: None,
        }
    }

    fn disabled_for(mut self, reason: Option<&'static str>) -> Self {
        self.enabled = reason.is_none();
        self.reason = reason;
        self
    }

    fn requires(self, available: bool, reason: &'static str) -> Self {
        self.disabled_for((!available).then_some(reason))
    }

    fn section(mut self) -> Self {
        self.divider = true;
        self
    }

    fn checked(mut self, value: bool) -> Self {
        self.checked = Some(value);
        self
    }
}

// Esc can leave the cursor on a row without selecting it. A smart folder
// can also show deleted assets without setting the query's trash flag.
#[derive(Clone, Copy, Default)]
struct Target {
    count: usize,
    removed: bool,
    favorite: bool,
}

impl Target {
    fn selected(catalog: &Catalog, selection: &BTreeSet<usize>) -> Self {
        let Some(asset) = catalog.selected_asset(selection) else {
            return Self::default();
        };
        Self {
            count: selection.len(),
            removed: asset.removed != 0,
            favorite: asset.entry.favorite,
        }
    }
}

impl Viewer {
    // The demo is temporary. Preferences may also point at a different,
    // previously opened library, so only expose the current library root.
    fn user_library(&self) -> Option<&Library> {
        self.catalog
            .library
            .as_ref()
            .filter(|_| self.demo.is_none())
    }

    pub(super) fn main_commands(&self, group: usize) -> Vec<Command> {
        let Some(lib) = self.catalog.library.as_ref() else {
            return Vec::new();
        };
        let picker = self.pending_pickers == 0;
        let selected = || Target::selected(&self.catalog, &self.selection);
        match group {
            0 => libraries(
                picker,
                self.user_library().map(|lib| lib.root.as_path()),
                smart_error(lib, &self.query),
            ),
            1 => transfers(picker, selected().count > 0),
            2 => editing(
                selected(),
                lib.can_undo(),
                !self.catalog.visible.is_empty(),
                !self.query.text.is_empty(),
            ),
            3 => organizing(
                selected(),
                self.catalog.movable_folder(&self.query).is_some(),
                self.counts.as_ref().map_or(0, |c| c.all),
            ),
            4 => views(
                selected(),
                self.view,
                self.sidebar,
                self.details,
                self.captions,
            ),
            5 => navigation(
                !self.history.is_empty(),
                !self.forward.is_empty(),
                self.counts
                    .as_ref()
                    .is_some_and(|c| self.tag_suggestions.has_paths(c)),
                self.query.has_media_filters(),
            ),
            7 => help(),
            _ => Vec::new(),
        }
    }
}

// Simple scopes need no serialization on hover. For inherited filters and
// tag paths, surface the same constraint the save dialog would encounter.
fn smart_error(lib: &Library, query: &Query) -> Option<&'static str> {
    if query.smart.is_empty() && query.tag_path.is_empty() {
        return None;
    }
    lib.filters_for_save(query).err()
}

fn libraries(picker: bool, root: Option<&Path>, save_error: Option<&'static str>) -> Vec<Command> {
    const DEMO: &str = "示例库是临时的，请先打开自己的素材库";
    vec![
        Command::new("打开已有素材库…", "folder-open", "", |s, _, cx| {
            s.choose(Picker::Open, cx)
        })
        .requires(picker, PICKER_OPEN),
        Command::new("新建素材库…", "library-case", "", |s, _, cx| {
            s.choose(Picker::Create, cx)
        })
        .requires(picker, PICKER_OPEN),
        Command::new(
            if root.is_none() {
                "返回我的素材库"
            } else {
                "浏览示例库"
            },
            "library",
            "",
            |s, _, cx| {
                if s.demo.is_some() {
                    s.personal(Vec::new(), cx)
                } else {
                    s.open(Destination::Demo, Vec::new(), cx)
                }
            },
        )
        .requires(picker, PICKER_OPEN),
        Command::new("显示素材库位置", "folder-line", "", |s, _, cx| {
            if let Some(lib) = s.user_library() {
                cx.reveal_path(&lib.root);
            }
        })
        .section()
        .requires(root.is_some(), DEMO),
        Command::new("复制素材库路径", "copy", "", |s, _, cx| {
            if let Some(path) = s.user_library().and_then(|lib| lib.root.to_str()) {
                cx.write_to_clipboard(ClipboardItem::new_string(path.to_owned()));
                s.message("已复制素材库路径，换电脑时请复制整个文件夹", cx);
            }
        })
        .disabled_for(match root {
            None => Some(DEMO),
            Some(path) if path.to_str().is_none() => {
                Some("路径无法完整复制，请使用「显示素材库位置」")
            }
            _ => None,
        }),
        Command::new("新建文件夹…", "folder-plus", "", |s, w, cx| {
            s.show_menu(Menu::Folder, Point::default(), w, cx)
        })
        .section(),
        Command::new("保存为智能文件夹…", "smart", "", |s, w, cx| {
            s.show_menu(Menu::Smart, Point::default(), w, cx)
        })
        .disabled_for(save_error),
    ]
}

fn transfers(picker: bool, selected: bool) -> Vec<Command> {
    vec![
        Command::new("导入文件…", "picture", "Ctrl+O", |s, _, cx| {
            s.choose(Picker::Files, cx)
        })
        .requires(picker, PICKER_OPEN),
        Command::new(
            "导入文件夹…",
            "folder",
            "Ctrl+Shift+O",
            |s, _, cx| s.choose(Picker::Folder, cx),
        )
        .requires(picker, PICKER_OPEN),
        Command::new("从 Eagle 资源库迁入…", "import", "", |s, _, cx| {
            s.choose(Picker::Eagle, cx)
        })
        .requires(picker, PICKER_OPEN),
        Command::new("导出原文件…", "download", "", |s, _, cx| {
            s.choose(Picker::Export, cx)
        })
        .section()
        .requires(
            picker && selected,
            if picker {
                "请先选择要导出的素材"
            } else {
                PICKER_OPEN
            },
        ),
    ]
}

fn focus_field(viewer: &mut Viewer, field: Field, window: &mut Window, cx: &mut Context<Viewer>) {
    if field != Field::Search {
        if !viewer.details {
            viewer.toggle_details(cx);
        }
        viewer.info_scroll = ScrollHandle::new();
    }
    viewer.focus_input(field, window, cx);
    viewer.field(field).update(cx, |f, cx| f.select_all(cx));
}

fn editing(target: Target, undo: bool, visible: bool, searching: bool) -> Vec<Command> {
    let selected = target.count > 0;
    vec![
        Command::new("撤销上一步", "undo", "Ctrl+Z", |s, _, cx| s.undo(cx))
            .requires(undo, "当前没有可撤销的素材库操作"),
        Command::new("全选", "check", "Ctrl+A", |s, _, cx| {
            s.selection = s.catalog.visible.iter().copied().collect();
            s.sync_inputs(cx);
        })
        .section()
        .requires(visible, "当前范围内没有可选的素材"),
        // Esc clears search first when a search term is present.
        Command::new(
            "取消选择",
            "close",
            if searching { "" } else { "Esc" },
            |s, _, cx| {
                s.selection.clear();
                s.sync_inputs(cx);
            },
        )
        .requires(selected, "当前未选择素材"),
        Command::new("重命名素材…", "edit", "F2", |s, w, cx| {
            focus_field(s, Field::Title, w, cx)
        })
        .section()
        .requires(target.count == 1, "请选择一张素材再重命名"),
        Command::new("展开备注…", "bars", "Ctrl+M", Viewer::open_note)
            .requires(target.count == 1, "请选择一张素材再编辑备注"),
        // F applies the focused item's new state to the whole selection.
        Command::new(
            match (target.count > 1, target.favorite) {
                (true, true) => "取消所选素材收藏",
                (true, false) => "收藏所选素材",
                (false, true) => UNLIKE,
                (false, false) => LIKE,
            },
            "heart",
            "F",
            |s, _, cx| {
                if s.catalog.selected_asset(&s.selection).is_some() {
                    s.favorite(s.catalog.selected, cx);
                }
            },
        )
        .requires(selected, NEED_SELECTION),
        Command::new(
            match (target.count > 1, target.removed) {
                (true, true) => "恢复所选素材",
                (true, false) => "将所选素材移入回收站",
                (false, true) => "恢复素材",
                (false, false) => "移入回收站",
            },
            if target.removed { "undo" } else { "trash" },
            "Delete",
            |s, _, cx| {
                if let Some(asset) = s.catalog.selected_asset(&s.selection) {
                    s.edit(Edit::Trash(asset.removed == 0), cx);
                }
            },
        )
        .requires(selected, NEED_SELECTION),
    ]
}

fn organizing(target: Target, movable: bool, live: usize) -> Vec<Command> {
    vec![
        Command::new("加入文件夹…", "folder-plus", "", |s, w, cx| {
            s.show_menu(Menu::Assign, Point::default(), w, cx)
        })
        .requires(
            target.count > 0 && !target.removed,
            if target.removed {
                "请先恢复回收站中的素材"
            } else {
                "请先选择要加入文件夹的素材"
            },
        ),
        Command::new(
            "移动当前文件夹…",
            "folder-open",
            "Ctrl+Shift+M",
            |s, w, cx| {
                if let Some(index) = s.catalog.movable_folder(&s.query) {
                    s.open_folder_move(index, w, cx);
                }
            },
        )
        .requires(movable, "请先进入一个普通文件夹"),
        Command::new("添加标签…", "tag", "T", |s, w, cx| {
            focus_field(s, Field::Tags, w, cx)
        })
        .section()
        .requires(target.count > 0, "请先选择要添加标签的素材"),
        Command::new(
            "批量移除标签…",
            "smaller",
            "Ctrl+Shift+T",
            Viewer::open_tag_batch,
        )
        .requires(target.count >= 2, "请选择至少两项素材再批量移除标签"),
        Command::new("查找相似素材", "search", "", |s, _, cx| s.similar(cx))
            .section()
            .requires(
                target.count == 1 && live > usize::from(!target.removed),
                if target.count != 1 {
                    "请选择一张素材作为参照"
                } else {
                    "素材库中没有其他可匹配的素材"
                },
            ),
        Command::new("相似图查重", "find", "", |s, _, cx| {
            s.scan_duplicates(duplicates::Level::Balanced, cx)
        })
        .requires(live >= 2, "素材库中至少需要两张未移入回收站的素材"),
    ]
}

fn views(target: Target, mode: View, sidebar: bool, details: bool, captions: bool) -> Vec<Command> {
    vec![
        Command::new(
            if target.count > 1 {
                "预览当前图片"
            } else {
                "预览图片"
            },
            "picture",
            "Space",
            |s, w, cx| {
                if s.catalog.selected_asset(&s.selection).is_some() {
                    if w.is_fullscreen() {
                        w.toggle_fullscreen();
                    }
                    s.show_preview(true, cx);
                }
            },
        )
        .requires(target.count > 0, "请先选择要预览的素材"),
        Command::new("并排对比", "compare", "C", |s, _, cx| s.compare(cx))
            .requires(target.count == 2, "请选择两张素材进行对比"),
        Command::new("打开参考窗", "pin", "Ctrl+R", |s, w, cx| {
            s.open_reference(w, cx)
        })
        .requires(
            target.count == 1 && !target.removed,
            "请选择一张未移入回收站的素材",
        ),
        Command::new("网格", "grid", "", |s, _, cx| s.set_view(View::Grid, cx))
            .section()
            .checked(mode == View::Grid),
        Command::new("自适应", "justified", "", |s, _, cx| {
            s.set_view(View::Justified, cx)
        })
        .checked(mode == View::Justified),
        Command::new("瀑布流", "masonry", "", |s, _, cx| {
            s.set_view(View::Masonry, cx)
        })
        .checked(mode == View::Masonry),
        Command::new("列表", "list", "", |s, _, cx| s.set_view(View::List, cx))
            .checked(mode == View::List),
        Command::new("显示名称和尺寸", "bars", "", |s, _, cx| {
            s.toggle_captions(cx)
        })
        .section()
        .checked(captions),
        Command::new(
            if sidebar || details {
                "隐藏两侧面板"
            } else {
                "恢复两侧面板"
            },
            "left-panel",
            "Tab",
            |s, _, cx| s.toggle_panels(cx),
        ),
        Command::new(
            if details {
                "隐藏详情"
            } else {
                "显示详情"
            },
            "right-panel",
            "I",
            |s, _, cx| s.toggle_details(cx),
        ),
    ]
}

fn navigation(back: bool, forward: bool, paths: bool, filtered: bool) -> Vec<Command> {
    vec![
        Command::new("后退", "previous", "Alt+Left", |s, _, cx| {
            s.history(false, cx)
        })
        .requires(back, "没有更早的浏览记录"),
        Command::new("前进", "next", "Alt+Right", |s, _, cx| {
            s.history(true, cx)
        })
        .requires(forward, "没有可前进的浏览记录"),
        Command::new("快速切换…", "quick", "J", |s, w, cx| {
            s.show_menu(Menu::Quick, Point::default(), w, cx)
        })
        .section(),
        Command::new(
            "按层级浏览标签…",
            "tag-tree",
            "Ctrl+Shift+J",
            Viewer::open_tag_paths,
        )
        .requires(paths, "添加如「风景/山川」的标签后即可分层浏览"),
        Command::new("搜索素材", "search", "Ctrl+K", |s, w, cx| {
            focus_field(s, Field::Search, w, cx)
        }),
        Command::new("筛选…", "filter", "Ctrl+Shift+F", Viewer::show_filter),
        Command::new("清除筛选", "close", "", |s, _, cx| s.clear_filters(cx))
            .requires(filtered, "当前没有可清除的筛选条件"),
        Command::new("全部素材", "library", "", |s, _, cx| {
            s.browse(|_| {}, cx)
        })
        .section(),
        Command::new("我的收藏", "heart", "", |s, _, cx| {
            s.browse(|q| q.favorite = true, cx)
        }),
        Command::new("回收站", "trash", "", |s, _, cx| {
            s.browse(|q| q.trash = true, cx)
        }),
    ]
}

fn help() -> Vec<Command> {
    vec![
        Command::new("快捷键帮助", "help", "F1", |s, w, cx| {
            s.show_menu(Menu::Help, Point::default(), w, cx)
        }),
        Command::new("全部快捷键", "keyboard", "", Viewer::open_shortcuts),
        Command::new("关于栖图", "info", "", Viewer::open_about).section(),
        Command::new("复制源码链接", "copy", "", |s, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(SOURCE_URL.into()));
            s.message("已复制当前版本的源码下载链接", cx);
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::AssetSource;

    fn by_name(rows: &[Command], name: &str) -> Command {
        *rows.iter().find(|row| row.name == name).unwrap()
    }

    #[test]
    fn groups_have_distinct_shortcuts_and_bundled_icons() {
        let groups = [
            libraries(true, None, None),
            transfers(true, true),
            editing(Target::default(), true, true, false),
            organizing(Target::default(), true, 2),
            views(Target::default(), View::Grid, true, true, true),
            navigation(true, true, true, true),
            Vec::new(),
            help(),
        ];
        let mut keys = BTreeSet::new();
        for (header, rows) in ROOT.into_iter().zip(groups) {
            assert_eq!(header.direct.is_some(), rows.is_empty());
            assert!(rows.iter().all(|c| c.enabled == c.reason.is_none()));
            assert!(rows.len() <= 10);
            assert!(rows.iter().filter(|row| row.divider).count() <= 2);
            assert!(!rows.first().is_some_and(|row| row.divider));
            let labels = std::iter::once((header.icon, header.key))
                .chain(rows.iter().map(|row| (row.icon, row.key)));
            for (icon, key) in labels {
                assert!(
                    crate::assets::Assets.load(icon).unwrap().is_some(),
                    "{icon}"
                );
                assert!(key.is_empty() || keys.insert(key), "{key}");
            }
        }
    }

    #[test]
    fn only_real_libraries_offer_transfer_paths() {
        for root in [None, Some(Path::new("旅行 # 100%/Qitu.library"))] {
            let rows = libraries(true, root, None);
            for label in ["显示素材库位置", "复制素材库路径"] {
                let cmd = by_name(&rows, label);
                assert_eq!(cmd.enabled, root.is_some());
                assert_eq!(cmd.reason.is_some(), root.is_none());
            }
            assert_eq!(
                rows[2].name,
                if root.is_none() {
                    "返回我的素材库"
                } else {
                    "浏览示例库"
                }
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn copying_never_substitutes_invalid_path_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff/Qitu.library"));
        let rows = libraries(true, Some(path), None);
        let copy = by_name(&rows, "复制素材库路径");
        assert!(!copy.enabled);
        assert!(copy.reason.unwrap().contains("显示素材库位置"));
    }

    #[test]
    fn disabled_export_distinguishes_an_empty_selection_from_a_busy_picker() {
        for (picker, selected, reason) in [
            (true, true, None),
            (true, false, Some("请先选择要导出的素材")),
            (false, true, Some(PICKER_OPEN)),
            (false, false, Some(PICKER_OPEN)),
        ] {
            let export = by_name(&transfers(picker, selected), "导出原文件…");
            assert_eq!(export.enabled, reason.is_none());
            assert_eq!(export.reason, reason);
        }
    }

    #[test]
    fn empty_and_stale_selections_do_not_offer_edits_or_export() {
        let catalog = Catalog {
            visible: vec![0, 1],
            ..Default::default()
        };
        for ids in [BTreeSet::new(), BTreeSet::from([1])] {
            let target = Target::selected(&catalog, &ids);
            let rows = editing(target, false, true, false);
            let enabled: Vec<_> = rows
                .iter()
                .filter(|row| row.enabled)
                .map(|row| row.name)
                .collect();
            assert_eq!(enabled, ["全选"]);
            assert!(!by_name(&transfers(true, target.count > 0), "导出原文件…").enabled);
            assert!(!by_name(&organizing(target, false, 3), "加入文件夹…").enabled);
        }
    }

    #[test]
    fn actions_follow_the_selected_assets_including_saved_trash_scopes() {
        let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
        lib.apply(&[0], Edit::Favorite(true)).unwrap();
        lib.apply(&[1], Edit::Favorite(false)).unwrap();
        lib.apply(&[0, 1], Edit::Trash(true)).unwrap();
        let trash = Query {
            trash: true,
            ..Query::default()
        };
        let filters = lib.filters_for_save(&trash).unwrap();
        let smart = lib.save_smart("已回收", filters).unwrap();
        let visible = lib.query(&Query {
            smart,
            ..Query::default()
        });
        let mut catalog = Catalog {
            visible,
            library: Some(lib),
            ..Default::default()
        };
        let both = BTreeSet::from([0, 1]);
        for (id, label) in [(0, "取消所选素材收藏"), (1, "收藏所选素材")] {
            catalog.selected = catalog.visible.iter().position(|v| *v == id).unwrap();
            let target = Target::selected(&catalog, &both);
            let edit = editing(target, true, true, false);
            assert_eq!(by_name(&edit, label).key, "F");
            assert_eq!(by_name(&edit, "恢复所选素材").key, "Delete");
            assert!(!by_name(&edit, "重命名素材…").enabled);
            let tags = organizing(target, false, 14);
            assert!(!by_name(&tags, "加入文件夹…").enabled);
            assert!(by_name(&tags, "批量移除标签…").enabled);
            assert!(by_name(&views(target, View::Grid, false, false, false), "并排对比").enabled);
        }
        let single = Target::selected(&catalog, &BTreeSet::from([1]));
        assert!(by_name(&editing(single, true, true, false), "恢复素材").enabled);
        assert!(!by_name(&views(single, View::List, false, true, true), "打开参考窗").enabled);
    }

    #[test]
    fn preview_uses_the_active_item_and_comparison_requires_exactly_two() {
        for count in 0..=3 {
            let target = Target {
                count,
                ..Default::default()
            };
            let menu = views(target, View::Grid, false, true, true);
            let name = if count > 1 {
                "预览当前图片"
            } else {
                "预览图片"
            };
            let preview = by_name(&menu, name);
            assert_eq!(preview.enabled, count != 0);
            assert_eq!(preview.reason.is_some(), count == 0);
            assert_eq!(preview.key, "Space");
            let compare = by_name(&menu, "并排对比");
            assert_eq!(compare.enabled, count == 2);
            assert_eq!(compare.reason.is_some(), count != 2);
            let organize = organizing(target, false, 5);
            assert_eq!(by_name(&organize, "添加标签…").reason.is_some(), count == 0);
            assert_eq!(
                by_name(&organize, "批量移除标签…").reason.is_some(),
                count < 2
            );
        }
    }

    #[test]
    fn smart_folder_explains_why_tag_paths_cannot_be_saved() {
        let (lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
        let path = Query {
            tag_path: "作品".into(),
            ..Query::default()
        };
        let reason = lib.filters_for_save(&path).unwrap_err();
        let rows = libraries(true, None, smart_error(&lib, &path));
        let command = by_name(&rows, "保存为智能文件夹…");
        assert!(!command.enabled);
        assert_eq!(command.reason, Some(reason));
        assert!(smart_error(&lib, &Query::default()).is_none());
    }

    #[test]
    fn active_layout_and_contextual_shortcuts_track_workspace_state() {
        let target = Target {
            count: 1,
            ..Default::default()
        };
        for mode in [View::Grid, View::Justified, View::Masonry, View::List] {
            let menu = views(target, mode, true, false, false);
            let active: Vec<_> = menu
                .iter()
                .filter(|row| row.checked == Some(true))
                .map(|r| r.icon)
                .collect();
            assert_eq!(active, [mode.key()]);
            assert!(by_name(&menu, "打开参考窗").enabled);
            assert!(!by_name(&menu, "并排对比").enabled);
            assert!(by_name(&menu, "显示名称和尺寸").enabled);
        }
        let nav = navigation(true, false, false, true);
        assert!(by_name(&nav, "后退").enabled);
        assert!(!by_name(&nav, "前进").enabled);
        assert!(!by_name(&nav, "按层级浏览标签…").enabled);
        assert!(by_name(&nav, "清除筛选").enabled);
        let empty = navigation(false, false, false, false);
        assert!(by_name(&empty, "清除筛选").reason.is_some());
        assert_eq!(
            by_name(&editing(target, true, true, true), "取消选择").key,
            ""
        );
        assert!(transfers(false, true).iter().all(|r| !r.enabled));
    }
}
