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
    ] {
        assert!(model::candidate_query(&q).is_none());
        q.has_tags = Some(false);
        let base = model::candidate_query(&q).unwrap();
        assert_eq!(base.trash, q.trash);
        assert_eq!(base.folder, q.folder);
        assert_eq!(base.has_tags, None);
        let mut d = draft(&["山"], &q);
        assert!(d.updated(&q).is_none());
        d.toggle(0, Choice::Require);
        let next = d.updated(&q).unwrap();
        assert_eq!(next.has_tags, None);
        assert_eq!(next.trash, q.trash);
        assert_eq!(next.folder, q.folder);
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
