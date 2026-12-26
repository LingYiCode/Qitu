// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::organizer::query::tests::image_library;

fn level<'a>(counts: &'a Counts, parent: &str) -> Vec<(&'a str, Option<usize>, usize)> {
    counts
        .tag_paths(parent)
        .into_iter()
        .map(|row| (row.path, row.exact, row.descendants))
        .collect()
}

#[test]
fn tag_paths_distinguish_real_tags_and_virtual_parents_in_key_order() {
    let mut counts = Counts::default();
    for (tag, n) in [
        ("设计", 7),
        ("设计/UI", 2),
        ("设计/交互", 5),
        ("设计/交互/按钮", 9),
        ("设计稿", 1),
        ("a/a", 3),
        ("a/a!", 8),
        ("a/a/b", 4),
    ] {
        counts.tags.insert(tag.into(), n);
    }
    assert!(counts.has_tag_paths());
    assert_eq!(
        level(&counts, ""),
        [("a", None, 3), ("设计", Some(7), 3), ("设计稿", Some(1), 0)]
    );
    assert_eq!(
        level(&counts, "设计"),
        [("设计/UI", Some(2), 0), ("设计/交互", Some(5), 1)]
    );
    assert_eq!(
        level(&counts, "设计/交互"),
        [("设计/交互/按钮", Some(9), 0)]
    );
    assert_eq!(
        level(&counts, "a"),
        [("a/a", Some(3), 1), ("a/a!", Some(8), 0)]
    );
    assert_eq!(level(&counts, "a/a"), [("a/a/b", Some(4), 0)]);
    assert!(counts.tag_paths("设").is_empty());
    assert_eq!(TagPath::parent("设计/交互/按钮"), Some("设计/交互"));
}

#[test]
fn tag_paths_leave_urls_empty_segments_and_literal_spellings_intact() {
    let literals = [
        "",
        " ",
        "设计",
        "设计／排版",
        "/设计/图",
        "设计/",
        "设计/UI/",
        "设计//图",
        "设计/  /图",
        "设计/　/图",
        "  /设计",
        "https://example.org/a/b",
        "FILE:/home/a",
        "https:example.org/a",
        "data:image/png;base64,a/b",
        "git+ssh:host/a",
        "www.example.org/a",
    ];
    let mut counts = Counts::default();
    for tag in literals {
        assert_eq!(TagPath::parent(tag), None);
        counts.tags.insert(tag.into(), 1);
    }
    assert!(!counts.has_tag_paths());
    let roots = counts.tag_paths("");
    assert_eq!(roots.len(), literals.len());
    assert!(
        roots
            .iter()
            .all(|t| t.exact == Some(1) && t.descendants == 0 && literals.contains(&t.path))
    );
    for p in [
        "设计",
        "设计/",
        "https:",
        "FILE:",
        "data:image",
        "www.example.org",
    ] {
        assert!(counts.tag_paths(p).is_empty(), "{p}");
    }
    for root in ["UI.v2", "UI", "ui", "ＵＩ", " UI "] {
        let tag = format!("{root}/ 图 ");
        assert_eq!(TagPath::parent(&tag), Some(root));
        counts.tags.insert(tag.clone(), 2);
        assert_eq!(level(&counts, root), [(tag.as_str(), Some(2), 0)]);
    }
}

#[test]
fn tag_paths_intersect_existing_scopes_without_changing_exact_tags_or_sort() {
    let tags: [&[&str]; 13] = [
        &["设计"],
        &["设计/UI"],
        &["设计/UI", "设计/UI/图", "标记"],
        &["设计稿"],
        &["设计/"],
        &["设计//图"],
        &["设计/UI/ "],
        &["设计/交互", "标记"],
        &["设计/UI/回收站"],
        &["设计／交互"],
        &["设计/ui"],
        &[],
        &["https://site/a"],
    ];
    let mut lib = catalog(tags.len());
    for (a, row) in lib.assets.iter_mut().zip(tags) {
        a.tags = row.iter().map(|&s| s.into()).collect();
    }
    lib.assets[8].removed = 1;
    lib.text = TextIndex::build(&lib.assets);
    let exact = |tag: &str| Query {
        tags: vec![tag.into()],
        ..Default::default()
    };
    assert_eq!(lib.query(&exact("设计")), [0]);
    assert_eq!(lib.query(&exact("设计//图")), [5]);
    assert_eq!(lib.query(&exact("https://site/a")), [12]);
    let path = |name: &str| Query {
        tag_path: name.into(),
        ..Default::default()
    };
    assert_eq!(lib.query(&path("设计/ui")), [10]);
    assert_eq!(lib.query(&path("设计/UI")).len(), 2);
    assert!(lib.query(&path("https:")).is_empty());
    assert!(lib.query(&path("设")).is_empty());
    let mut filters = exact("标记").filters();
    filters["tagMode"] = json!("any");
    lib.smart.push(SmartFolder {
        id: "s".into(),
        name: "智能".into(),
        filters,
        ..Default::default()
    });
    for base in [
        Query::default(),
        exact("标记"),
        Query {
            smart: "s".into(),
            ..Default::default()
        },
        Query {
            trash: true,
            ..Default::default()
        },
        Query {
            text: "海报 OR 山谷".into(),
            folder: "f".into(),
            sort: Sort::Name,
            ..Default::default()
        },
        Query {
            required_tags: vec!["标记".into()],
            excluded_tags: vec!["设计/UI".into()],
            ..Default::default()
        },
        Query {
            rating: 2,
            sort: Sort::Rating,
            descending: false,
            ..Default::default()
        },
    ] {
        let expected: Vec<_> = lib
            .query(&base)
            .into_iter()
            .filter(|i| [0, 1, 2, 7, 8, 10].contains(i))
            .collect();
        let scoped = Query {
            tag_path: "设计".into(),
            ..base
        };
        assert_eq!(lib.query(&scoped), expected, "{scoped:?}");
        assert!(lib.filters_for_save(&scoped).is_err());
    }
}

#[test]
fn tag_paths_follow_edits_and_undo_but_never_save_a_broader_view() {
    let (_temp, mut lib) = image_library();
    let q = Query {
        tag_path: "设计".into(),
        sort: Sort::Name,
        ..Default::default()
    };
    assert!(!q.has_media_filters());
    assert_eq!(lib.fixed_tag_state(&q), Some(true));
    let filtered = Query {
        text: "风景".into(),
        required_tags: vec!["其他".into()],
        rating: 3,
        ..q.clone()
    };
    let clean = filtered.without_media_filters();
    assert_eq!(
        (&clean.tag_path, &clean.text, clean.sort),
        (&q.tag_path, &filtered.text, q.sort)
    );
    assert!(q.filters().is_null());
    assert!(lib.filters_for_save(&q).unwrap_err().contains("标签路径"));
    let revision = lib.revision;
    assert!(lib.save_smart("不能保存", q.filters()).is_err());
    assert_eq!(lib.revision, revision);
    assert!(lib.smart.is_empty());
    let mut counts = Some(lib.counts());
    for (edit, visible) in [
        (Edit::AddTags(vec!["设计/UI".into()]), true),
        (Edit::Tags(vec!["设计/UI/图标".into()]), true),
        (Edit::RemoveTags(vec!["设计/UI/图标".into()]), false),
    ] {
        assert!(!lib.apply_and_refresh(&[0], edit, &q, &mut counts).unwrap());
        assert_eq!(counts, Some(lib.counts()));
        assert_eq!(counts.as_ref().unwrap().has_tag_paths(), visible);
        assert_eq!(lib.query(&q).contains(&0), visible);
    }
    lib.undo().unwrap();
    let reopened = Library::reopen(&lib.root).unwrap();
    assert_eq!(reopened.query(&clean), [0]);
    assert_eq!(reopened.assets[0].tags, ["设计/UI/图标"]);
    assert!(reopened.smart.is_empty());
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_tag_paths -- --ignored --nocapture"]
fn benchmark_tag_paths() {
    let mut lib = catalog(100_000);
    for (i, a) in lib.assets.iter_mut().enumerate() {
        a.tags = vec![format!(
            "主题{:02}/分组{:02}/标签{}",
            i % 40,
            i / 40 % 50,
            i / 2000 % 10
        )];
    }
    lib.text = TextIndex::build(&lib.assets);
    let counts = lib.counts();
    assert_eq!(counts.tags.len(), 20_000);
    let scope = Query {
        tag_path: "主题17".into(),
        ..Default::default()
    };
    let expected: Vec<_> = lib
        .query(&Query::default())
        .into_iter()
        .filter(|i| i % 40 == 17)
        .collect();
    assert_eq!(expected.len(), 2_500);
    let mut samples: [Vec<Duration>; 3] = Default::default();
    for _ in 0..9 {
        let start = Instant::now();
        let roots = counts.tag_paths("");
        samples[0].push(start.elapsed());
        let start = Instant::now();
        let children = counts.tag_paths(&scope.tag_path);
        samples[1].push(start.elapsed());
        let start = Instant::now();
        let rows = lib.query(&scope);
        samples[2].push(start.elapsed());
        assert_eq!((roots.len(), children.len()), (40, 50));
        assert!(roots.iter().all(|r| r.descendants == 500));
        assert!(children.iter().all(|r| r.descendants == 10));
        assert_eq!(rows, expected);
    }
    for times in &mut samples {
        times.sort_unstable();
    }
    println!(
        "10 万项 2 万标签 9 轮中位数，按已有计数取根层 {:.2?}、取单分支 {:.2?}、检索并排序 2500 项 {:.2?}",
        samples[0][4], samples[1][4], samples[2][4]
    );
}
