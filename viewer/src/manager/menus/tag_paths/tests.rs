// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

fn counts() -> Counts {
    Counts {
        tags: [
            ("街景", 8),
            ("风景", 13),
            ("风景/山", 5),
            ("风景/山/日出", 3),
            ("风景/山/日落", 7),
            ("风景/河/雪", 1),
            ("https://example.org/Photo", 4),
            ("Ａ//Ｂ", 2),
        ]
        .map(|(name, count)| (name.to_owned(), count))
        .into(),
        ..Default::default()
    }
}

fn query(level: &Level, exact: bool) -> Query {
    let mut query = Query::default();
    level.target(level.cursor, exact).unwrap().apply(&mut query);
    query
}

#[test]
fn real_branch_separates_exact_assets_and_distinct_descendant_labels() {
    let counts = counts();
    let mut level = Level::new(&counts, &Query::default());
    level.filter("风景");
    let entry = level.entry(0).unwrap();
    assert_eq!(entry.exact, Some(13));
    assert_eq!(entry.descendants, 4);
    let branch = query(&level, false);
    assert_eq!(branch.tag_path, "风景");
    assert!(branch.tags.is_empty());
    let exact = query(&level, true);
    assert_eq!(exact.tags, ["风景"]);
    assert!(exact.tag_path.is_empty());

    assert!(level.down(&counts, 0, "风景"));
    level.filter("河");
    assert_eq!(query(&level, false).tag_path, "风景/河");
    assert!(level.target(0, true).is_none());
    level.filter("不存在");
    assert!(level.target(0, false).is_none());
    assert!(!level.down(&counts, 0, "不存在"));
}

#[test]
fn ascending_restores_search_and_cursor_and_reopening_lands_on_the_active_branch() {
    let counts = counts();
    let mut level = Level::new(&counts, &Query::default());
    level.filter("景");
    assert_eq!(level.rows.len(), 2);
    assert!(level.down(&counts, 1, "景"));
    assert!(level.down(&counts, 0, ""));
    level.filter("日落");
    let leaf = query(&level, false);
    assert_eq!(leaf.tags, ["风景/山/日落"]);
    assert!(!level.down(&counts, 0, "日落"));
    assert_eq!(level.up(&counts).as_deref(), Some(""));
    let branch = query(&level, false);
    assert_eq!(branch.tag_path, "风景/山");
    assert_eq!(level.up(&counts).as_deref(), Some("景"));
    assert_eq!(level.cursor, 1);
    assert_eq!(query(&level, false).tag_path, "风景");
    assert!(level.up(&counts).is_none());
    for q in [branch, leaf] {
        let reopened = Level::new(&counts, &q);
        let selected = query(&reopened, false);
        assert_eq!(selected.tags, q.tags);
        assert_eq!(selected.tag_path, q.tag_path);
    }
}

#[test]
fn searching_literal_and_incomplete_paths_does_not_rewrite_the_exact_name() {
    let counts = counts();
    let removed = Query {
        tag_path: "已移除/山".into(),
        ..Default::default()
    };
    let mut level = Level::new(&counts, &removed);
    assert!(level.parent.is_empty());
    for (term, literal) in [("PHOTO", "https://example.org/Photo"), ("a//b", "Ａ//Ｂ")] {
        level.filter(term);
        assert_eq!(query(&level, false).tags, [literal]);
        assert!(!level.down(&counts, 0, term));
    }
}
