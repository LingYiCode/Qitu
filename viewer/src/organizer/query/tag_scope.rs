// SPDX-License-Identifier: AGPL-3.0-only
use super::{tests::image_library, *};

fn labels(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

fn round_trip(lib: &mut Library, q: &Query, name: &str) -> Value {
    let expected = lib.query(q);
    let filters = lib.filters_for_save(q).unwrap();
    assert!(valid_filters(&filters));
    let saved = Query {
        smart: lib.save_smart(name, filters.clone()).unwrap(),
        sort: q.sort,
        descending: q.descending,
        ..Default::default()
    };
    let reopened = Library::reopen(&lib.root).unwrap();
    assert_eq!(reopened.query(&saved), expected, "{filters}");
    filters
}

#[test]
fn tag_filters_are_literal_and_clear_without_leaving_the_sidebar_scope() {
    let (_temp, mut lib) = image_library();
    let ordered = Query {
        sort: Sort::Name,
        descending: false,
        ..Default::default()
    };
    let [a, b, c, d]: [usize; 4] = lib.query(&ordered).try_into().unwrap();
    lib.apply(&[a, b, c], Edit::Tags(labels(&["旅行", "夜空"])))
        .unwrap();
    lib.apply(&[a, b], Edit::AddTags(labels(&["Alpha"])))
        .unwrap();
    lib.apply(&[b], Edit::AddTags(labels(&["其他"]))).unwrap();
    lib.apply(&[c], Edit::AddTags(labels(&["alpha"]))).unwrap();
    lib.apply(&[d], Edit::Tags(labels(&["ＡＬＰＨＡ"])))
        .unwrap();
    let q = Query {
        text: "风景".into(),
        tags: labels(&["旅行"]),
        required_tags: labels(&["夜空", "Alpha", "旅行"]),
        excluded_tags: labels(&["不存在", "其他"]),
        ..ordered.clone()
    };
    assert!(q.has_media_filters());
    assert_eq!(lib.query(&q), [a]);
    let saved = round_trip(&mut lib, &q, "按标签筛选");
    assert_eq!(saved["tags"], json!(["旅行", "夜空", "Alpha"]));
    assert_eq!(saved["tagMode"], "all");
    assert_eq!(saved["omitTags"], json!(q.excluded_tags));
    let clear = q.without_media_filters();
    assert!(!clear.has_media_filters());
    assert_eq!(clear.text, q.text);
    assert_eq!(clear.tags, q.tags);
    assert_eq!(lib.query(&clear), [a, b, c]);
    let mut exclude = Query {
        excluded_tags: labels(&["Alpha", "alpha"]),
        ..ordered
    };
    assert!(exclude.has_media_filters());
    assert_eq!(lib.fixed_tag_state(&exclude), None);
    assert_eq!(lib.query(&exclude), [d]);
    exclude
        .excluded_tags
        .extend((0..64).map(|i| format!("标签{i}")));
    assert_eq!(lib.query(&exclude), [d]);
    round_trip(&mut lib, &exclude, "长排除清单");
}

#[test]
fn edits_recheck_required_and_excluded_tags_after_commit() {
    let (_temp, mut lib) = image_library();
    let mut counts = Some(lib.counts());
    for required in [false, true] {
        let mut q = Query::default();
        if required {
            q.required_tags = labels(&["旅行"]);
        } else {
            q.excluded_tags = labels(&["旅行"]);
        }
        assert_eq!(lib.fixed_tag_state(&q), required.then_some(true));
        assert_eq!(lib.query(&q).contains(&0), !required);
        for (present, edit) in [
            (true, Edit::AddTags(labels(&["旅行"]))),
            (
                false,
                Edit::RemoveTagAt {
                    index: 0,
                    expected: "旅行".into(),
                },
            ),
        ] {
            assert!(!lib.apply_and_refresh(&[0], edit, &q, &mut counts).unwrap());
            assert_eq!(lib.query(&q).contains(&0), present == required);
            assert_eq!(counts, Some(lib.counts()));
        }
    }
    lib.undo().unwrap();
    let q = Query {
        required_tags: labels(&["旅行"]),
        ..Default::default()
    };
    assert_eq!(Library::reopen(&lib.root).unwrap().query(&q), [0]);
}

#[test]
fn refining_tags_keeps_folder_depth_trash_and_non_tag_rule_groups() {
    let (_temp, mut lib) = image_library();
    let parent = lib.create_folder_with_assets("画册", "", &[0, 1]).unwrap();
    lib.create_folder_with_assets("内页", &parent, &[2])
        .unwrap();
    lib.apply(&[0, 1, 2, 3], Edit::Tags(labels(&["封面", "青"])))
        .unwrap();
    lib.apply(&[1], Edit::AddTags(labels(&["旧版"]))).unwrap();
    let mut base = Query {
        folder: parent,
        text: "风景".into(),
        tags: labels(&["封面"]),
        ..Default::default()
    }
    .filters();
    base["field"] = json!("name");
    base["omitTags"] = json!(["旧版"]);
    base["match"] = json!("any");
    base["rules"] = json!([
        {"field":"name","op":"includes","value":"风景","original":1},
        {"field":"rating","op":"min","value":"5"}
    ]);
    base["custom"] = json!({"保留":true});
    for (scope, direct, total) in [
        ("folder", false, 2),
        ("folder", true, 1),
        ("trash", false, 1),
    ] {
        if scope == "trash" {
            lib.apply(&[0, 1], Edit::Trash(true)).unwrap();
        }
        base["scope"] = json!(scope);
        base["direct"] = json!(direct);
        let smart = lib
            .save_smart(&format!("原条件-{scope}-{direct}"), base.clone())
            .unwrap();
        let q = Query {
            smart,
            text: " \t　".into(),
            required_tags: labels(&["青", "封面"]),
            excluded_tags: labels(&["旧版", "草稿"]),
            has_tags: Some(true),
            ..Default::default()
        };
        assert_eq!(lib.query(&q).len(), total);
        if total == 1 {
            assert_eq!(lib.query(&q), [0]);
        }
        let saved = round_trip(&mut lib, &q, &format!("细分-{scope}-{direct}"));
        let mut expected = base.clone();
        expected["tags"] = json!(["封面", "青"]);
        expected["omitTags"] = json!(["旧版", "草稿"]);
        assert_eq!(saved, expected);
        assert_eq!(
            lib.smart.iter().find(|s| s.id == q.smart).unwrap().filters,
            base
        );
    }
}

#[test]
fn legacy_any_and_exact_only_flatten_when_equivalent() {
    let (_temp, mut lib) = image_library();
    lib.apply(&[0, 1, 2], Edit::Tags(labels(&["C"]))).unwrap();
    lib.apply(&[0, 3], Edit::AddTags(labels(&["A"]))).unwrap();
    lib.apply(&[1], Edit::AddTags(labels(&["B"]))).unwrap();
    let cases = [
        ("any", vec![], vec!["C"], vec![], Some(3)),
        ("any", vec!["A", "B"], vec![], vec!["A"], Some(1)),
        ("any", vec!["A", "B"], vec!["A", "C"], vec![], Some(1)),
        ("any", vec!["A", "A", "B"], vec!["C"], vec!["B"], Some(1)),
        ("any", vec!["A", ""], vec!["C"], vec!["A"], Some(0)),
        ("any", vec!["A", "B"], vec!["C"], vec!["A", "B"], Some(0)),
        ("any", vec!["A", "B"], vec!["C"], vec![], None),
        ("exact", vec![], vec!["A"], vec![], Some(2)),
        ("exact", vec!["A", "C"], vec!["A"], vec!["B"], Some(1)),
        ("exact", vec!["A", "A"], vec!["A"], vec![], Some(1)),
        ("exact", vec!["A"], vec!["C"], vec![], None),
    ];
    for (i, (mode, tags, required, excluded, total)) in cases.into_iter().enumerate() {
        let mut base = Query::default().filters();
        base["tagMode"] = json!(mode);
        base["tags"] = json!(tags);
        let q = Query {
            smart: lib.save_smart(&format!("原条件{i}"), base.clone()).unwrap(),
            required_tags: labels(&required),
            excluded_tags: labels(&excluded),
            ..Default::default()
        };
        if let Some(total) = total {
            assert_eq!(lib.query(&q).len(), total, "{base}");
            let saved = round_trip(&mut lib, &q, &format!("组合{i}"));
            if required.is_empty() || (mode == "exact" && !tags.is_empty()) {
                assert_eq!(saved["tags"], base["tags"]);
                assert_eq!(saved["tagMode"], base["tagMode"]);
            }
        } else {
            assert!(lib.filters_for_save(&q).is_err());
        }
        assert_eq!(
            lib.smart.iter().find(|s| s.id == q.smart).unwrap().filters,
            base
        );
    }
}

#[test]
fn whitespace_is_not_a_second_search_condition() {
    let (_temp, mut lib) = image_library();
    lib.apply(&[0], Edit::Note("只在备注中".into())).unwrap();
    let mut base = Query::default().filters();
    base["field"] = json!("name");
    base["text"] = json!("　 ");
    let mut q = Query {
        smart: lib.save_smart("空白条件", base.clone()).unwrap(),
        text: "只在备注中".into(),
        ..Default::default()
    };
    assert_eq!(lib.query(&q), [0]);
    assert_eq!(round_trip(&mut lib, &q, "备注检索")["field"], "all");
    base["text"] = json!("风景");
    q.smart = lib.save_smart("名称条件", base.clone()).unwrap();
    assert!(lib.filters_for_save(&q).is_err());
    q.text = "风景".into();
    assert!(lib.filters_for_save(&q).is_err());
    q.text = "　 ".into();
    assert_eq!(round_trip(&mut lib, &q, "保留名称"), base);
}
