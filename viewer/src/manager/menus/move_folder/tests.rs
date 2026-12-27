// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

fn catalog(lib: Library) -> Catalog {
    Catalog {
        folders: quick::folder_rows(&lib.folders),
        library: Some(lib),
        ..Default::default()
    }
}

#[test]
fn duplicate_names_have_distinct_breadcrumbs_and_search_never_reuses_a_stale_choice() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    let mut destinations = Vec::new();
    for name in ["东棚", "西棚"] {
        let root = lib.create_folder(name, "").unwrap();
        let parent = lib.create_folder("项目", &root).unwrap();
        destinations.push(lib.create_folder("选片", &parent).unwrap());
    }
    let source = lib.folders.len();
    lib.create_folder("移动来源", &destinations[0]).unwrap();
    let mut catalog = catalog(lib);
    let mut choices = Choices::new(&catalog, source).unwrap();
    assert_eq!(choices.destination(&catalog, 0), Some(""));
    choices.filter(&catalog, "选片");
    // The current parent is not an available destination.
    assert_eq!(choices.rows.len(), 1);
    assert_eq!(
        choices.destination(&catalog, 0),
        Some(destinations[1].as_str())
    );
    choices.filter(&catalog, "项目");
    let path = |i: usize| choices.path(&catalog.library().folders, choices.rows[i]);
    assert_eq!([path(0), path(1)], ["东棚 / 项目", "西棚 / 项目"]);
    let pressed = choices.destination(&catalog, 0).unwrap().to_owned();
    choices.step(6);
    assert_eq!(choices.cursor, 1);
    choices.filter(&catalog, "选片");
    assert_eq!(choices.cursor, 0);
    assert_ne!(choices.destination(&catalog, 0), Some(pressed.as_str()));
    choices.filter(&catalog, "没有这种文件夹");
    choices.step(6);
    assert_eq!(choices.destination(&catalog, choices.cursor), None);
    choices.filter(&catalog, ROOT);
    assert_eq!(choices.destination(&catalog, 0), Some(""));
    catalog.session += 1;
    assert_eq!(choices.destination(&catalog, 0), None);
}

#[test]
fn move_and_undo_rebuild_the_same_size_tree_without_changing_the_current_folder_id() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    let parent = lib.create_folder("原位置", "").unwrap();
    let target = lib.create_folder("新位置", "").unwrap();
    let index = lib.folders.len();
    let source = lib
        .create_folder_with_assets("原片", &parent, &[0])
        .unwrap();
    let child = lib.create_folder("剪辑", &source).unwrap();
    let query = Query {
        folder: source.clone(),
        ..Default::default()
    };
    let items = lib.query(&query);
    assert_eq!(items, [0]);
    let mut rows = quick::folder_rows(&lib.folders);
    assert_eq!(quick::moved_folder(&rows, &lib.folders), None);
    lib.move_folder(&source, &target).unwrap();
    assert_eq!(quick::moved_folder(&rows, &lib.folders), Some(index));
    assert_eq!(lib.query(&query), items);
    assert_eq!(lib.folders[index + 1].id, child);
    assert_eq!(lib.folders[index + 1].parent, source);
    rows = quick::folder_rows(&lib.folders);
    assert_eq!(lib.undo_len(), 0);
    lib.undo().unwrap();
    assert_eq!(quick::moved_folder(&rows, &lib.folders), Some(index));
    assert_eq!(lib.folders[index].parent, parent);
    assert_eq!(lib.query(&query), items);
}

#[test]
fn root_descendants_and_same_name_conflicts_cannot_be_selected() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    let original = lib.create_folder("拍摄日", "").unwrap();
    let same = lib.create_folder("另一个目录", "").unwrap();
    lib.create_folder("RAW", &same).unwrap();
    lib.create_folder("Raw", "").unwrap();
    let source = lib.folders.len();
    let id = lib.create_folder("raw", &original).unwrap();
    let child = lib.create_folder("后期", &id).unwrap();
    let grandchild = lib.create_folder("交付", &child).unwrap();
    let catalog = catalog(lib);
    let choices = Choices::new(&catalog, source).unwrap();
    for rejected in ["", &original, &same, &id, &child, &grandchild] {
        assert!(
            !(0..choices.rows.len())
                .any(|pos| choices.destination(&catalog, pos) == Some(rejected))
        );
    }
}

#[test]
fn large_tree_search_reaches_the_last_folder_and_rejects_non_folder_scopes() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.folders = (0..20_000)
        .map(|i| Folder {
            id: format!("folder-{i}"),
            name: format!("Album {i}"),
            ..Default::default()
        })
        .collect();
    let catalog = catalog(lib);
    let mut query = Query {
        folder: "folder-0".into(),
        ..Default::default()
    };
    assert_eq!(catalog.movable_folder(&query), Some(0));
    query.trash = true;
    assert_eq!(catalog.movable_folder(&query), None);
    query.trash = false;
    query.smart = "some-smart-folder".into();
    assert_eq!(catalog.movable_folder(&query), None);
    assert_eq!(catalog.movable_folder(&Query::default()), None);
    let mut choices = Choices::new(&catalog, 0).unwrap();
    assert_eq!(choices.rows.len(), 19_999);
    choices.filter(&catalog, " album 19999 ");
    assert_eq!(choices.destination(&catalog, 0), Some("folder-19999"));
}

#[test]
fn disallowed_targets_keep_the_remaining_namesakes_number_and_move_undo_updates_it() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    let root = lib.create_folder("拍摄主题", "").unwrap();
    let mut leaves = Vec::new();
    for branch in ["甲", "乙"] {
        let mut parent = lib.create_folder(branch, &root).unwrap();
        for _ in 0..20 {
            parent = lib.create_folder("同名层", &parent).unwrap();
        }
        leaves.push(lib.create_folder("样片", &parent).unwrap());
    }
    let source = lib.folders.len();
    let source_id = lib.create_folder("移动来源", &leaves[0]).unwrap();
    let mut data = catalog(lib);
    let destination = |data: &Catalog| {
        let mut choices = Choices::new(data, source).unwrap();
        choices.filter(data, "样片");
        assert_eq!(choices.rows.len(), 1);
        let index = choices.rows[0].unwrap();
        let label = choices
            .paths
            .label(&data.library().folders, index, Some(ROOT));
        (choices.destination(data, 0).unwrap().to_owned(), label)
    };
    let (second, label) = destination(&data);
    assert_eq!(second, leaves[1]);
    assert_eq!(label.ancestors.as_deref(), Some("同名 2 · 乙"));
    assert!(label.full.contains("乙 / … / 同名层 / 样片"));
    data.library
        .as_mut()
        .unwrap()
        .move_folder(&source_id, &second)
        .unwrap();
    data.folders = quick::folder_rows(&data.library().folders);
    let (first, label) = destination(&data);
    assert_eq!(first, leaves[0]);
    assert_eq!(label.ancestors.as_deref(), Some("同名 1 · 甲"));
    data.library.as_mut().unwrap().undo().unwrap();
    data.folders = quick::folder_rows(&data.library().folders);
    assert_eq!(destination(&data).0, second);
}
