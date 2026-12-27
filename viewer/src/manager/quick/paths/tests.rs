// SPDX-License-Identifier: AGPL-3.0-only
use super::super::*;

#[test]
fn same_root_and_deep_identical_tails_keep_their_branch_and_original_number() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.smart.clear();
    lib.folders = (0..20_000)
        .map(|i: usize| Folder {
            id: i.to_string(),
            parent: match i {
                0 => String::new(),
                10_000 => "0".into(),
                _ => (i - 1).to_string(),
            },
            name: match i {
                0 => "主题".into(),
                1 => "甲".into(),
                10_000 => "乙".into(),
                9_999 | 19_998 => "样片".into(),
                _ => "目录".into(),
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
    let counts = Counts::default();
    for menu in [Menu::Quick, Menu::Assign] {
        let mut search = Search::new(menu, &catalog, &counts);
        search.filter(&catalog, &counts, "样片");
        let mut quick = Quick {
            rows: Some(Box::new(search)),
            ..Default::default()
        };
        // The final child of the second sample also matches the ancestor.
        assert_eq!(quick.rows.as_ref().unwrap().len(), 3);
        for (pos, (key, branch)) in [(9_999, "甲"), (19_998, "乙")].into_iter().enumerate() {
            let search = quick.rows.as_ref().unwrap();
            let (_, target) = search.row(quick.index, &catalog, &counts).unwrap();
            let label = target.label(catalog.library(), &paths);
            let rank = pos + 1;
            assert_eq!(label.name, "样片");
            assert_eq!(label.ancestors.unwrap(), format!("同名 {rank} · {branch}"));
            assert_eq!(
                label.full,
                format!("主题 / {branch} / … / 目录 / 样片（同名第 {rank} 项）")
            );
            let expected = FolderAddress::new(&catalog, key);
            assert_eq!(expected.ordinal, Some(rank));
            assert_eq!(
                expected.trail[expected.reveal],
                if pos == 0 { 1 } else { 10_000 }
            );
            assert!(matches!(target, Target::Folder(FolderRef::Folder(i), _) if i==key));
            assert!(quick.step("down"));
        }
        assert!(quick.step("up"));
        assert_eq!(quick.index, 1);
        let search = quick.rows.as_mut().unwrap();
        search.filter(&catalog, &counts, "乙");
        let (_, target) = search.row(search.len() - 2, &catalog, &counts).unwrap();
        assert_eq!(
            target.label(catalog.library(), &paths).ancestors.as_deref(),
            Some("同名 2 · 乙")
        );
    }
}

#[test]
fn repeated_textual_paths_in_an_old_library_do_not_collapse() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.folders = [
        ("r1", "", "主题"),
        ("a", "r1", "海报"),
        ("x", "a", "样片"),
        ("r2", "", "主题"),
        ("b", "r2", "海报"),
        ("y", "b", "样片"),
        ("z", "b", "样片"),
        ("other", "", "另一目录"),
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
    let folders = &catalog.library().folders;
    for (index, rank) in [(0, 1), (3, 2), (2, 1), (5, 2), (6, 3)] {
        let label = paths.label(folders, index, None);
        assert!(
            label
                .ancestors
                .unwrap()
                .starts_with(&format!("同名 {rank} · "))
        );
        assert!(label.full.ends_with(&format!("（同名第 {rank} 项）")));
        assert_eq!(FolderAddress::new(&catalog, index).ordinal, Some(rank));
    }
    assert_eq!(paths.label(folders, 7, None).full, "另一目录");
    assert!(paths.label(folders, 7, None).ancestors.is_none());
}
