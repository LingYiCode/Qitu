// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

fn checklist(counter: Counter) -> Checklist {
    let mut list = Checklist {
        tags: counter.finish(),
        ..Default::default()
    };
    list.filter("");
    list
}

#[test]
fn coverage_counts_each_selected_asset_once_and_coalesces_legacy_spellings() {
    let mut counter = Counter::default();
    counter.add(
        9,
        &[
            "海报".into(),
            "ＣＯＮＤＩＴＩＯＮ：新".into(),
            "condition:新".into(),
        ],
    );
    counter.add(
        18,
        &[
            "海报".into(),
            " Condition:新 ".into(),
            "condition:旧".into(),
        ],
    );
    counter.add(25, &["海报".into(), "海报".into(), "  ".into()]);
    let mut list = checklist(counter);
    assert_eq!(list.tags.len(), 3);
    assert_eq!(list.tags[0].label, "海报");
    assert_eq!(list.tags[0].count, 3);
    assert_eq!(list.tags[1].count, 2);
    assert_eq!(list.tags[2].count, 1);
    assert!(!list.tags[0].has_variants);
    assert!(list.tags[1].has_variants);
    assert!(!list.tags[2].has_variants);
    list.filter("CONDITION:");
    assert_eq!(list.visible, [1, 2]);
    list.filter("：旧");
    assert_eq!(list.visible, [2]);
}

#[test]
fn only_checked_merged_labels_warn_including_across_search_and_review() {
    let mut counter = Counter::default();
    counter.add(0, &["Alpha".into(), "alpha".into(), "Blue".into()]);
    counter.add(1, &["Blue".into(), "红色".into()]);
    counter.add(2, &[" 红色 ".into()]);
    let mut list = checklist(counter);
    list.filter("Blue");
    list.toggle(0);
    assert_eq!(list.checked_with_variants, 0);
    list.filter("ＡＬＰＨＡ");
    assert_eq!(list.tags[list.visible[0]].count, 1);
    list.toggle(0);
    list.filter("红色");
    assert_eq!(list.checked_with_variants, 1);
    list.toggle(0);
    assert_eq!(list.checked_with_variants, 2);
    assert!(list.removal().is_none());
    list.review();
    let Some(Edit::RemoveTags(tags)) = list.removal() else {
        panic!("expected one edit after review")
    };
    assert_eq!(tags, ["Blue", "红色", "Alpha"]);
    list.toggle(1);
    list.toggle(1);
    assert_eq!(list.checked_with_variants, 0);
    assert_eq!(list.checked.len(), 1);
}

#[test]
fn searches_keep_marks_but_hidden_choices_must_be_reviewed_before_removal() {
    let mut counter = Counter::default();
    counter.add(0, &["自然风景".into(), "日落".into(), "未选择".into()]);
    let mut list = checklist(counter);
    assert!(list.removal().is_none());
    list.filter("自然");
    list.toggle(0);
    let revision = list.revision;
    list.filter("日落");
    list.toggle(0);
    assert_ne!(revision, list.revision);
    assert_eq!(list.checked.len(), 2);
    assert_eq!(list.hidden, 1);
    assert!(list.removal().is_none());
    list.filter("找不到");
    list.toggle(0);
    assert_eq!(list.hidden, 2);
    assert!(list.removal().is_none());
    list.review();
    assert_eq!(list.visible.len(), 2);
    let Some(Edit::RemoveTags(tags)) = list.removal() else {
        panic!("missing confirmed edit")
    };
    assert_eq!(tags, ["日落", "自然风景"]);
    list.toggle(1);
    assert_eq!(list.cursor, 0);
    list.toggle(0);
    assert!(list.visible.is_empty());
    assert!(list.removal().is_none());
    list.review();
    assert_eq!(list.visible.len(), 3);
}

#[test]
fn a_replaced_selection_cursor_or_session_cannot_reuse_a_confirmation() {
    let mut catalog = Catalog {
        visible: vec![10, 20, 30],
        session: 5,
        ..Default::default()
    };
    let targets = Targets {
        session: catalog.session,
        current: Some(10),
        ids: vec![10, 20],
    };
    let selected = BTreeSet::from([10, 20]);
    assert!(targets.matches(&catalog, &selected));
    assert!(!targets.matches(&catalog, &BTreeSet::from([10, 30])));
    assert!(!targets.matches(&catalog, &BTreeSet::from([10])));
    catalog.selected = 1;
    assert!(!targets.matches(&catalog, &selected));
    catalog.selected = 0;
    catalog.session += 1;
    assert!(!targets.matches(&catalog, &selected));
}

#[test]
fn partial_tags_are_removed_in_one_edit_and_undo_leaves_outside_assets_alone() {
    let (mut lib, _temporary) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.apply(&[0, 1, 2, 3], Edit::Tags(Vec::new())).unwrap();
    lib.apply(&[0, 2, 3], Edit::AddTags(vec!["批次：一".into()]))
        .unwrap();
    lib.apply(&[1, 2, 3], Edit::AddTags(vec!["批次：二".into()]))
        .unwrap();
    lib.apply(&[1, 2, 3], Edit::AddTags(vec!["保留".into()]))
        .unwrap();
    lib.clear_undo();
    let ids = [0, 1, 2];
    let mut counter = Counter::default();
    for id in ids {
        counter.add(id, &lib.assets[id].tags);
    }
    let mut list = checklist(counter);
    list.filter("批次:");
    assert_eq!(list.visible.len(), 2);
    assert!(list.visible.iter().all(|&id| list.tags[id].count == 2));
    list.toggle(0);
    list.toggle(1);
    let query = Query {
        has_tags: Some(true),
        ..Default::default()
    };
    let before = lib.query(&query);
    let prior = lib.counts();
    let mut counts = Some(lib.counts());
    let outside = lib.assets[3].tags.clone();
    assert!(
        !lib.apply_and_refresh(&ids, list.removal().unwrap(), &query, &mut counts)
            .unwrap()
    );
    assert_eq!(lib.undo_len(), 3);
    assert_eq!(counts, Some(lib.counts()));
    assert!(lib.assets[0].tags.is_empty());
    assert!(!lib.query(&query).contains(&0));
    assert_eq!(lib.assets[1].tags, ["保留"]);
    assert_eq!(lib.assets[2].tags, ["保留"]);
    assert_eq!(lib.assets[3].tags, outside);
    let reopened = Library::reopen(&lib.root).unwrap();
    assert_eq!(reopened.query(&query), lib.query(&query));
    assert_eq!(reopened.assets[3].tags, outside);
    assert_eq!(lib.undo().unwrap(), 3);
    assert!(!lib.can_undo());
    assert_eq!(lib.query(&query), before);
    assert_eq!(lib.counts(), prior);
    assert_eq!(lib.assets[3].tags, outside);
    assert_eq!(Library::reopen(&lib.root).unwrap().query(&query), before);
}

#[test]
fn empty_and_long_lists_keep_the_keyboard_cursor_inside_filtered_results() {
    let mut list = Checklist::default();
    list.move_by(1);
    list.toggle(0);
    assert!(list.removal().is_none());
    let mut counter = Counter::default();
    for id in 0..20_000 {
        counter.add(id, &[format!("项目 {id:05}"), "共用".into()]);
    }
    let mut list = checklist(counter);
    assert_eq!(list.tags[0].count, 20_000);
    list.move_by(isize::MAX);
    assert_eq!(list.cursor, 20_000);
    list.toggle(list.cursor);
    list.filter("项目 19999");
    assert_eq!(list.cursor, 0);
    assert_eq!(list.visible, [20_000]);
    list.move_by(-6);
    assert_eq!(list.cursor, 0);
    assert_eq!(list.hidden, 0);
    list.toggle(0);
    assert!(list.checked.is_empty());
}
