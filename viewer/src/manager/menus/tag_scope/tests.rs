// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

fn draft(names: &[&str], q: &Query) -> Draft {
    let mut d = Draft::new(
        names.iter().map(|name| name.to_string()).collect(),
        &q.required_tags,
        &q.excluded_tags,
    );
    d.filter("");
    d
}

#[test]
fn combining_and_clearing_names_preserve_folder_search_and_media_filters() {
    let q = Query {
        folder: "album".into(),
        text: "秋".into(),
        rating: 4,
        sort: Sort::Name,
        descending: false,
        ..Default::default()
    };
    assert!(model::candidate_query(&q).is_none());
    let mut d = draft(&["树木", "风景", "房屋"], &q);
    for name in ["树木", "风景"] {
        d.filter(name);
        d.toggle(0, Choice::Require);
    }
    d.filter("房屋");
    d.toggle(0, Choice::Exclude);
    assert!(q.required_tags.is_empty());
    d.toggle_review();
    assert_eq!(d.visible.len(), 3);
    let applied = d.updated(&q).unwrap();
    assert_eq!(applied.required_tags, ["树木", "风景"]);
    assert_eq!(applied.excluded_tags, ["房屋"]);
    assert!(d.updated(&applied).is_none());
    d.picked.clear();
    let cleared = d.updated(&applied).unwrap();
    assert_eq!(cleared.folder, "album");
    assert_eq!(cleared.text, "秋");
    assert_eq!(cleared.rating, 4);
    assert_eq!(cleared.sort, Sort::Name);
    assert!(!cleared.descending);
    assert!(cleared.required_tags.is_empty() && cleared.excluded_tags.is_empty());
}

#[test]
fn variant_search_keeps_exact_spellings_separate_and_choices_are_exclusive() {
    let q = Query::default();
    let mut d = draft(&["Alpha", "alpha", "ＡＬＰＨＡ"], &q);
    d.filter("Ａlph");
    assert_eq!(d.visible.len(), 3);
    d.toggle(0, Choice::Require);
    d.toggle(1, Choice::Exclude);
    d.toggle(2, Choice::Require);
    d.toggle(2, Choice::Exclude);
    let next = d.updated(&q).unwrap();
    assert_eq!(next.required_tags, ["Alpha"]);
    assert_eq!(next.excluded_tags, ["alpha", "ＡＬＰＨＡ"]);
    d.toggle(2, Choice::Exclude);
    assert_eq!(d.updated(&q).unwrap().excluded_tags, ["alpha"]);
}

#[test]
fn reopens_trash_or_local_untagged_without_broadening_navigation_scope() {
    for mut q in [
        Query {
            trash: true,
            ..Default::default()
        },
        Query {
            folder: "album".into(),
            ..Default::default()
        },
        Query {
            tag_path: "旅行/山川".into(),
            ..Default::default()
        },
    ] {
        assert!(model::candidate_query(&q).is_none());
        q.has_tags = Some(false);
        let base = model::candidate_query(&q).unwrap();
        assert_eq!(base.trash, q.trash);
        assert_eq!(base.folder, q.folder);
        assert_eq!(base.tag_path, q.tag_path);
        assert_eq!(base.has_tags, None);
        let mut d = draft(&["山"], &q);
        assert!(d.updated(&q).is_none());
        d.toggle(0, Choice::Require);
        let next = d.updated(&q).unwrap();
        assert_eq!(next.has_tags, None);
        assert_eq!(next.trash, q.trash);
        assert_eq!(next.folder, q.folder);
        assert_eq!(next.tag_path, q.tag_path);
        assert_eq!(next.without_media_filters().tag_path, q.tag_path);
        assert_eq!(q.has_tags, Some(false));
    }
}

#[test]
fn missing_conditions_remain_removable_after_an_empty_search_or_gallery() {
    let q = Query {
        tags: vec!["导航标签".into()],
        required_tags: vec!["海边".into(), "山谷".into()],
        excluded_tags: vec!["雾".into()],
        ..Default::default()
    };
    let base = model::candidate_query(&q).unwrap();
    assert_eq!(base.tags, q.tags);
    assert!(base.required_tags.is_empty() && base.excluded_tags.is_empty());
    let mut d = draft(&[], &q);
    assert!(d.tags.iter().all(|t| t.missing));
    assert!(d.updated(&q).is_none());
    d.filter("不匹配");
    d.toggle(0, Choice::Exclude);
    assert_eq!(d.picked.len(), 3);
    d.toggle_review();
    d.move_by(6);
    assert_eq!(d.cursor, 2);
    while let Some(&id) = d.visible.get(d.cursor) {
        d.toggle(d.cursor, d.picked[&id]);
    }
    assert_eq!(d.cursor, 0);
    assert!(d.picked.is_empty());
    let next = d.updated(&q).unwrap();
    assert_eq!(next.tags, q.tags);
}

#[test]
fn blank_legacy_labels_are_only_listed_when_they_need_to_be_cleared() {
    let q = Query {
        excluded_tags: vec!["  ".into()],
        ..Default::default()
    };
    let mut d = draft(&["", "  ", "　", "原文"], &q);
    assert_eq!(d.tags.len(), 2);
    d.toggle_review();
    let tag = &d.tags[d.visible[0]];
    assert_eq!(tag.label(), "空白标签");
    assert_eq!(tag.name, "  ");
    d.toggle(0, Choice::Exclude);
    assert!(d.updated(&q).unwrap().excluded_tags.is_empty());
}

#[test]
fn scoped_or_filtered_picker_never_uses_the_global_tag_union() {
    let restrict: [fn(&mut Query); 15] = [
        |q| q.folder = "album".into(),
        |q| q.smart = "smart".into(),
        |q| q.text = "图".into(),
        |q| q.tags.push("导航".into()),
        |q| q.tag_path = "旅行/山川".into(),
        |q| q.trash = true,
        |q| q.favorite = true,
        |q| q.recent = true,
        |q| q.untagged = true,
        |q| q.unfiled = true,
        |q| q.rating = 4,
        |q| q.ext = "gif".into(),
        |q| q.shape = "wide".into(),
        |q| q.color = "#ABCDEF".into(),
        |q| q.similar = "image".into(),
    ];
    for set in restrict {
        let mut q = Query::default();
        set(&mut q);
        assert!(!model::all_tags(&q), "{q:?}");
        q.required_tags.push("旧".into());
        q.excluded_tags.push("标签".into());
        assert!(!model::all_tags(&q), "{q:?}");
    }
}

fn scanned(lib: &Library, ids: &[usize], q: &Query) -> Draft {
    let mut names = HashSet::new();
    for &id in ids {
        for tag in &lib.assets[id].tags {
            if !names.contains(tag) {
                names.insert(tag.clone());
            }
        }
    }
    Draft::new(names, &q.required_tags, &q.excluded_tags)
}

fn counted(counts: &Counts, q: &Query) -> Draft {
    assert!(model::all_tags(q));
    let mut ordered = Vec::new();
    while !model::copy_counts(&mut ordered, &counts.tags, Instant::now()) {
        assert!(ordered.len() < counts.tags.len());
    }
    Draft::from_sorted(ordered, &q.required_tags, &q.excluded_tags)
}

#[test]
fn live_counts_match_the_candidate_rows_for_reopened_filters_and_pending_input() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.assets[0].tags = ["Alpha", "alpha", "Alpha", "　", "ＡＬＰＨＡ"]
        .map(String::from)
        .into();
    lib.assets[1].tags = vec!["回收站独有".into()];
    lib.assets[1].removed = 1;
    lib.assets[2].tags.clear();
    let counts = lib.counts();
    assert!(!counts.tags.contains_key("回收站独有"));
    for has_tags in [None, Some(false), Some(true)] {
        let q = Query {
            required_tags: vec!["Alpha".into(), "回收站独有".into()],
            excluded_tags: vec!["alpha".into(), "　".into()],
            sort: Sort::Name,
            descending: false,
            has_tags,
            ..Query::default()
        };
        let ids = lib.query(&model::candidate_query(&q).unwrap());
        let mut expected = scanned(&lib, &ids, &q);
        let mut actual = counted(&counts, &q);
        for text in ["Ａlph", "回收站", ""] {
            expected.filter(text);
            actual.filter(text);
            assert_eq!(actual, expected);
        }
        assert!(actual.updated(&q).is_none());
    }
}

#[test]
fn sliced_reads_resume_after_the_exact_spelling_including_blank_names() {
    let mut counts = Counts::default();
    // Whitespace sorts before every printable tag, and must still advance the cursor.
    for i in 0..1024 {
        counts.tags.insert(" ".repeat(i), 1);
    }
    counts.tags.insert("首项".into(), 1);
    let mut tags = vec![];
    let expired = Instant::now() - Duration::from_millis(10);
    assert!(!model::copy_counts(&mut tags, &counts.tags, expired));
    assert_eq!(tags.len(), 1024);
    assert!(model::copy_counts(&mut tags, &counts.tags, expired));
    let list = Draft::from_sorted(tags, &[], &[]);
    assert_eq!(list.tags.len(), 1);
    assert_eq!(list.tags[0].name, "首项");
}

#[test]
#[ignore = "cargo test --release --locked --bin Qitu benchmark_tag_scope -- --ignored --nocapture"]
fn benchmark_tag_scope() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    let q = Query::default();
    let count = 100_000;
    let shared = [
        "风景",
        "插画",
        "旅行",
        "图标",
        "Alpha",
        "alpha",
        "ＡＬＰＨＡ",
        "海报",
        "摄影",
        "文字",
        "素材",
    ];
    // Only the label columns and their existing counts are read. Neither
    // the search index nor a materialized catalog on disk is needed here.
    let seed = lib.assets[0].clone();
    lib.assets.clear();
    lib.assets.resize(count, seed);
    for (i, asset) in lib.assets.iter_mut().enumerate() {
        asset.tags = vec![
            format!("A{:05}", i % 20_000),
            shared[i % 11].into(),
            shared[(i + 5) % 11].into(),
            shared[(i + 7) % 11].into(),
        ];
    }
    let counts = lib.counts();
    let ids: Vec<_> = (0..count).rev().collect();
    let mut expected = scanned(&lib, &ids, &q);
    expected.filter("");
    assert_eq!(expected.visible.len(), 20_011);
    let mut samples = [Vec::new(), Vec::new()];
    for round in 0..11 {
        for k in [round % 2, 1 - round % 2] {
            let start = Instant::now();
            let mut draft = if k == 0 {
                scanned(&lib, &ids, &q)
            } else {
                counted(&counts, &q)
            };
            draft.filter("");
            samples[k].push(start.elapsed());
            assert_eq!(draft, expected);
        }
    }
    let [scan, cached] = samples.map(|mut times| {
        times.sort_unstable();
        times[times.len() / 2]
    });
    eprintln!(
        "tag scope, {count} rows x 4 labels, 20011 unique, medians of 11 alternating rounds (no scheduling or UI): scan {scan:?}, counts {cached:?}"
    );
}
