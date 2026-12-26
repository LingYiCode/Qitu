// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[test]
fn moving_a_branch_preserves_memberships_and_recomputes_every_scope() {
    let temp = Temp::new();
    let mut lib = temp.library();
    let paths = [1, 2, 3, 4].map(|n| temp.image(&format!("{n}.png"), [n, 2, 3]));
    lib.import(&paths, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    let old = lib.create_folder("原目录", "").unwrap();
    let branch = lib.create_folder("分支", &old).unwrap();
    let leaf = lib.create_folder("叶子", &branch).unwrap();
    let new = lib.create_folder("目标", "").unwrap();
    lib.apply(&[0, 1, 3], Edit::AddFolder(leaf.clone()))
        .unwrap();
    lib.apply(&[1], Edit::AddFolder(new.clone())).unwrap();
    lib.apply(&[2], Edit::AddFolder(old.clone())).unwrap();
    lib.apply(&[3], Edit::Trash(true)).unwrap();
    let destination = Query {
        folder: new.clone(),
        ..Default::default()
    };
    let mut filters = destination.filters();
    let subtree = lib.save_smart("含子目录", filters.clone()).unwrap();
    filters["direct"] = json!(true);
    let direct = lib.save_smart("仅本级", filters).unwrap();
    lib.clear_undo();
    let original = lib.folders.clone();
    let mut moved = original.clone();
    moved[1].parent.clone_from(&new);
    let assets = serde_json::to_value(&lib.assets).unwrap();
    let smart = lib.smart.clone();
    let check = |library: &Library, after: bool| {
        let counts = library.counts();
        assert_eq!((counts.all, counts.trash, counts.unfiled), (3, 1, 0));
        assert_eq!(counts.folders[&old], if after { 1 } else { 3 });
        assert_eq!(counts.folders[&new], if after { 2 } else { 1 });
        assert_eq!((counts.folders[&branch], counts.folders[&leaf]), (2, 2));
        assert_eq!(&library.folders, if after { &moved } else { &original });
        assert_eq!(library.smart, smart);
        assert_eq!(serde_json::to_value(&library.assets).unwrap(), assets);
        let smart_rows = |id: &str| {
            library.query(&Query {
                smart: id.to_owned(),
                ..Default::default()
            })
        };
        assert_eq!(smart_rows(&direct), [1]);
        let mut rows = library.query(&destination);
        assert_eq!(smart_rows(&subtree), rows);
        rows.sort_unstable();
        assert_eq!(rows, if after { vec![0, 1] } else { vec![1] });
        let trash = Query {
            trash: true,
            ..destination.clone()
        };
        assert_eq!(library.query(&trash), if after { vec![3] } else { vec![] });
    };
    check(&lib, false);
    lib.move_folder(&branch, &new).unwrap();
    check(&lib, true);
    check(&temp.library(), true);
    let delta = lib
        .root
        .join(format!("index/delta-{:010}.json", lib.revision));
    let saved: Value = serde_json::from_slice(&fs::read(delta).unwrap()).unwrap();
    assert_eq!(saved["change"]["put"], json!([]));
    assert!(saved["change"].get("smart").is_none());
    lib.move_folder(&branch, &new).unwrap();
    // A full tree undo can restore a previously moved folder at its old
    // index. The compact move inverse must still address that same ID.
    lib.remove_folder(&new).unwrap();
    assert!(lib.smart.is_empty());
    assert_eq!(lib.undo().unwrap(), 3);
    check(&lib, true);
    assert_eq!(lib.undo().unwrap(), 0);
    assert!(!lib.can_undo());
    check(&lib, false);
    check(&temp.library(), false);
}

#[test]
fn move_targets_and_write_agree_on_cycles_and_normalized_collisions() {
    let temp = Temp::new();
    let mut lib = temp.library();
    let old = lib.create_folder("旧目录", "").unwrap();
    let branch = lib.create_folder("Ｃａｆé", &old).unwrap();
    let child = lib.create_folder("子目录", &branch).unwrap();
    let leaf = lib.create_folder("叶子", &child).unwrap();
    let blocked = lib.create_folder("有同名子目录", "").unwrap();
    lib.create_folder("cafe\u{301}", &blocked).unwrap();
    let sibling = lib.create_folder("另一分支", &old).unwrap();
    let targets = lib.folder_move_targets(&branch).unwrap();
    assert!(targets.root);
    assert_eq!(
        targets.folders,
        [false, false, false, false, false, true, true]
    );
    assert!(lib.folder_move_targets("missing").is_err());
    lib.clear_undo();
    let revision = lib.revision;
    lib.move_folder(&branch, &old).unwrap();
    assert!(lib.move_folder("missing", "").is_err());
    for invalid in ["missing", &branch, &child, &leaf, &blocked] {
        assert!(lib.move_folder(&branch, invalid).is_err());
    }
    assert_eq!(lib.revision, revision);
    assert!(!lib.can_undo());
    lib.move_folder(&branch, "").unwrap();
    assert!(!lib.folder_move_targets(&branch).unwrap().root);
    assert!(temp.library().folders[1].parent.is_empty());
    lib.undo().unwrap();
    assert_eq!(lib.folders[1].parent, old);
    lib.create_folder(" CAFÉ ", "").unwrap();
    assert!(!lib.folder_move_targets(&branch).unwrap().root);
    assert!(lib.move_folder(&branch, "").is_err());
    lib.move_folder(&branch, &sibling).unwrap();
    assert_eq!(temp.library().folders[1].parent, sibling);
}

#[test]
fn conflicting_writes_keep_the_tree_and_undo_stack_intact() {
    let temp = Temp::new();
    let mut lib = temp.library();
    let a = lib.create_folder("甲", "").unwrap();
    let b = lib.create_folder("乙", "").unwrap();
    let c = lib.create_folder("丙", "").unwrap();
    lib.clear_undo();
    let mut stale = temp.library();
    lib.move_folder(&a, &b).unwrap();
    assert!(stale.move_folder(&a, &c).is_err());
    assert!(stale.folders[0].parent.is_empty());
    assert!(!stale.can_undo());
    temp.library().rename_folder(&c, "新名称").unwrap();
    assert!(lib.undo().is_err());
    assert!(lib.can_undo());
    assert_eq!(lib.folders[0].parent, b);
    let saved = temp.library();
    assert_eq!(saved.folders[0].parent, b);
    assert_eq!(saved.folders[2].name, "新名称");
}

#[test]
fn checkpoint_and_undo_keep_v1_extension_keys_case_and_values() {
    let temp = Temp::new();
    let mut lib = temp.one();
    lib.assets[0].folders.push("leaf".into());
    let mut filters = Query::default().filters();
    filters["futureKey"] = json!({"A": ["保留", null]});
    let change = json!({
        "put": lib.assets,
        "folders": [
            {"id":"leaf", "name":"子目录", "parent":"old", "Parent":"原值", "mixedCase":[{"k":0.23391808403862846}]},
            {"id":"new", "name":"目标", "parent":"", "Name":false},
            {"id":"old", "name":"原目录", "parent":"", "tags": ["标签"]}
        ],
        "smart":[{"id":"all","name":"所有","filters":filters,"ownerID":"原值"}]
    });
    let index = lib.root.join("index");
    fs::write(
        index.join("full-0000000063.json"),
        serde_json::to_vec(&json!({"rev":63, "change":change})).unwrap(),
    )
    .unwrap();
    let mut lib = temp.library();
    lib.move_folder("leaf", "new").unwrap();
    let full: Value =
        serde_json::from_slice(&fs::read(index.join("full-0000000064.json")).unwrap()).unwrap();
    let mut expected = change.clone();
    expected["folders"][0]["parent"] = json!("new");
    assert_eq!(full["change"], expected);
    assert_eq!(temp.library().counts().folders["new"], 1);
    lib.undo().unwrap();
    let reopened = temp.library();
    assert_eq!(
        serde_json::to_value(&reopened.folders).unwrap(),
        change["folders"]
    );
    assert_eq!(
        serde_json::to_value(&reopened.smart).unwrap(),
        change["smart"]
    );
    assert_eq!(reopened.counts().folders["old"], 1);
}

#[test]
fn move_targets_handle_deep_and_wide_trees_in_original_order() {
    let temp = Temp::new();
    let mut lib = temp.library();
    const N: usize = 10_000;
    lib.folders = (0..2 * N)
        .map(|i| Folder {
            id: i.to_string(),
            name: format!("目录{i}"),
            parent: if i == 0 || i >= N {
                String::new()
            } else {
                (i - 1).to_string()
            },
            ..Default::default()
        })
        .collect();
    let targets = lib.folder_move_targets("0").unwrap();
    assert!(!targets.root);
    assert_eq!(targets.folders.len(), 2 * N);
    assert!(targets.folders[..N].iter().all(|&b| !b));
    assert!(targets.folders[N..].iter().all(|&b| b));
    let leaf = lib.folder_move_targets(&(N - 1).to_string()).unwrap();
    assert!(leaf.root && leaf.folders[0]);
    assert!(!leaf.folders[N - 2] && !leaf.folders[N - 1]);
}
