// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use qitu_view::organizer::Folder;

fn catalog(lib: Library) -> Catalog {
    Catalog {
        folders: quick::folder_rows(&lib.folders),
        library: Some(lib),
        ..Default::default()
    }
}

#[test]
fn namesakes_preserve_their_id_from_inspector_to_prompt_and_undo() {
    let (mut lib, _temporary) = demo::open(&AtomicBool::new(false)).unwrap();
    let mut leaves = Vec::new();
    for name in ["东棚", "西棚"] {
        let root = lib.create_folder(name, "").unwrap();
        let poster = lib.create_folder("海报", &root).unwrap();
        let leaf = lib
            .create_folder_with_assets("样片", &poster, &[0])
            .unwrap();
        leaves.push(leaf);
    }
    let child = lib
        .create_folder_with_assets("精修", &leaves[0], &[1])
        .unwrap();
    let filters = Query {
        folder: child.clone(),
        ..Default::default()
    }
    .filters();
    let smart = lib.save_smart("精修选片", filters).unwrap();
    let mut catalog = catalog(lib);
    let assigned = quick::Assignments::default();
    for (key, name) in leaves.iter().zip(["东棚", "西棚"]) {
        let label = assigned.label(&catalog, key).unwrap();
        assert_eq!(label.name, "样片");
        assert_eq!(label.hint.as_deref(), Some(name));
        assert_eq!(label.full, format!("{name} / 海报 / 样片"));
        for removing in [false, true] {
            let target = FolderTarget::new(&catalog, label.index, removing);
            assert!(!target.expanded());
            assert_eq!(target.context(), label.full);
            assert_eq!(target.identity().1, key.as_str());
        }
    }
    let chosen = assigned.label(&catalog, &leaves[0]).unwrap();
    let other = assigned.label(&catalog, &leaves[1]).unwrap();
    let target = FolderRef::Folder(chosen.index);
    let expected = FolderTarget::new(&catalog, chosen.index, true).identity();
    assert!(same_folder(&catalog, target, Some(&expected)));
    assert!(!same_folder(
        &catalog,
        FolderRef::Folder(other.index),
        Some(&expected)
    ));
    assert!(!same_folder(&catalog, target, None));
    catalog.session += 1;
    assert!(!same_folder(&catalog, target, Some(&expected)));

    let lib = catalog.library.as_mut().unwrap();
    let original = lib.assets[0].folders.clone();
    assert!(original.contains(&leaves[0]) && original.contains(&leaves[1]));
    let count = lib.assets.len();
    lib.apply(&[0], Edit::RemoveFolder(leaves[0].clone()))
        .unwrap();
    assert!(!lib.assets[0].folders.contains(&leaves[0]));
    assert!(lib.assets[0].folders.contains(&leaves[1]));
    assert!(lib.folders.iter().any(|f| f.id == child));
    lib.undo().unwrap();
    assert_eq!(lib.assets[0].folders, original);

    lib.remove_folder(&leaves[0]).unwrap();
    assert_eq!(lib.assets.len(), count);
    assert!(
        lib.folders
            .iter()
            .all(|f| f.id != child && f.id != leaves[0])
    );
    assert!(lib.smart.iter().all(|f| f.id != smart));
    assert!(lib.assets[0].folders.contains(&leaves[1]));
    lib.undo().unwrap();
    assert_eq!(lib.assets[0].folders, original);
    assert!(lib.assets[1].folders.contains(&child));
    assert!(lib.smart.iter().any(|f| f.id == smart));
}

#[test]
fn a_deep_shared_prefix_reveals_the_exact_fork_and_every_level_can_be_inspected() {
    let (mut lib, _temporary) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.folders = (0..20_000)
        .map(|i: usize| Folder {
            id: i.to_string(),
            parent: match i {
                0 => String::new(),
                15_000 => "9999".into(),
                _ => (i - 1).to_string(),
            },
            name: match i {
                10_000 => "春".into(),
                15_000 => "秋".into(),
                14_999 | 19_999 => "封面".into(),
                _ => "画册".into(),
            },
            ..Default::default()
        })
        .collect();
    let catalog = catalog(lib);
    for (index, fork, name, rank) in [(14_999, 10_000, "春", 1), (19_999, 15_000, "秋", 2)] {
        let target = FolderTarget::new(&catalog, index, true);
        assert!(target.expanded());
        assert_eq!(target.address.trail.len(), 15_000);
        assert_eq!(target.address.reveal, 10_000);
        assert_eq!(target.address.trail[target.address.reveal], fork);
        assert_eq!(target.address.trail.last(), Some(&index));
        assert_eq!(target.address.ordinal, Some(rank));
        assert!(target.context().contains(name));
        assert!(target.context().chars().count() < 70);

        let mut popup = Popup::new(Menu::Remove(FolderRef::Folder(index)), Point::default());
        popup.folder_target = Some(Box::new(target));
        for key in ["up", "down", "pageup", "pagedown", "home", "end"] {
            assert!(popup.scroll_content(key));
        }
        // Escape is handled by the normal popup cancellation path, never
        // interpreted as navigation or confirmation.
        assert!(!popup.scroll_content("escape"));
        assert!(!popup.scroll_content("enter"));
        drop(popup);
        assert_eq!(catalog.library().folders.len(), 20_000);
    }
}

#[test]
fn repeated_branch_names_get_distinct_hints_and_ordinary_folders_stay_compact() {
    let (mut lib, _temporary) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.folders.clear();
    for root in ["A", "B"] {
        let mut add = |id: String, parent: &str, name: &str| {
            lib.folders.push(Folder {
                id,
                parent: parent.into(),
                name: name.into(),
                ..Default::default()
            });
        };
        add(root.into(), "", root);
        for branch in ["春", "秋"] {
            let id = format!("{root}{branch}");
            add(id.clone(), root, branch);
            add(format!("{id}图"), &id, "样片");
        }
    }
    let mut catalog = catalog(lib);
    let mut cache = quick::Assignments::default();
    assert!(cache.label(&catalog, "A").unwrap().hint.is_none());
    for (id, expected) in [
        ("A春图", "A / 春"),
        ("A秋图", "A / 秋"),
        ("B春图", "B / 春"),
        ("B秋图", "B / 秋"),
    ] {
        assert_eq!(
            cache.label(&catalog, id).unwrap().hint.as_deref(),
            Some(expected)
        );
    }
    catalog.library.as_mut().unwrap().folders[0].name = "很长的同名分支甲".into();
    cache.clear();
    let renamed = cache.label(&catalog, "A春图").unwrap();
    assert!(renamed.full.starts_with("很长的同名分支甲 / 春 / 样片"));
    assert!(renamed.hint.unwrap().starts_with("同名 1"));

    // A legacy import may have even repeated the same textual path.
    catalog.library.as_mut().unwrap().folders[0].name = "B".into();
    cache.clear();
    let first = cache.label(&catalog, "A春图").unwrap();
    let third = cache.label(&catalog, "B春图").unwrap();
    assert!(first.full.contains("同名第 1 项"));
    assert!(third.full.contains("同名第 3 项"));
}
