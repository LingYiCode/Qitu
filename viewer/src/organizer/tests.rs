// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use image::{Rgba, RgbaImage};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    sync::atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;

mod detect;
mod folder_moves;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("栖图 # 数据测试 {}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn image(&self, path: &str, rgb: [u8; 3]) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let [r, g, b] = rgb;
        RgbaImage::from_pixel(12, 7, Rgba([r, g, b, 255]))
            .save(&path)
            .unwrap();
        path
    }
    fn library(&self) -> Library {
        Library::open_or_create(&self.0).unwrap()
    }
    fn one(&self) -> Library {
        let mut lib = self.library();
        let path = self.image("山谷.png", [230, 15, 23]);
        assert_eq!(
            lib.import(&[path], &AtomicBool::new(false), |_, _| {})
                .unwrap()
                .added,
            1
        );
        lib
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn import_keeps_all_folder_memberships_and_restores_duplicates() {
    let temp = Temp::new();
    let path = temp.image("合集/第一组/山谷.png", [1, 2, 3]);
    temp.image("合集/第二组/森林.png", [1, 2, 3]);
    temp.image("合集/第二组/城市.png", [5, 6, 7]);
    fs::write(temp.0.join("合集/损坏.png"), b"bad").unwrap();
    let mut lib = temp.library();
    let cancel = AtomicBool::new(false);
    let report = lib
        .import(&[temp.0.join("合集")], &cancel, |_, _| {})
        .unwrap();
    assert_eq!(
        (
            report.added,
            report.duplicates,
            report.skipped,
            report.first
        ),
        (2, 1, 1, Some(0))
    );
    let id = format!("{:x}", Sha256::digest(fs::read(&path).unwrap()));
    let row = &lib.assets[0];
    assert_eq!(row.id, id);
    assert_eq!(row.folders.len(), 2);
    assert_eq!(row.colors, ["#010203"]);
    assert_eq!(row.fingerprint, "0000000000000000");
    assert_eq!(
        fs::read(lib.entry(0).paths().0).unwrap(),
        fs::read(&path).unwrap()
    );
    assert_eq!(
        image::open(lib.entry(0).paths().1.unwrap())
            .unwrap()
            .to_rgba8()[(0, 0)],
        Rgba([1, 2, 3, 255])
    );
    let parent = lib
        .folders
        .iter()
        .find(|f| f.name == "合集")
        .unwrap()
        .id
        .clone();
    assert_eq!(lib.counts().folders[&parent], 2);
    lib.apply(&[0, 0], Edit::Trash(true)).unwrap();
    assert_eq!(lib.counts().trash, 1);
    let report = lib.import(&[path], &cancel, |_, _| {}).unwrap();
    assert_eq!((report.restored, report.added), (1, 0));
    let mut lib = Library::reopen(&lib.root).unwrap();
    assert_eq!(lib.counts().all, 2);
    lib.remove_folder(&parent).unwrap();
    assert_eq!(lib.counts().unfiled, 2);
    lib.undo().unwrap();
    let counts = temp.library().counts();
    assert_eq!(counts.folders[&parent], 2);
    assert_eq!(counts.unfiled, 0);
}

#[test]
fn inline_rating_and_favorite_edits_publish_only_committed_state() {
    let temp = Temp::new();
    let mut lib = temp.one();
    let paths = [
        temp.image("第二张.png", [1, 2, 3]),
        temp.image("回收站.png", [4, 5, 6]),
    ];
    lib.import(&paths, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    lib.apply(&[2], Edit::Trash(true)).unwrap();
    let mut stale = temp.library();
    let mut stale_counts = Some(stale.counts());
    let q = Query::default();
    let mut counts = Some(lib.counts());
    let rows = lib.query(&q);
    let [current, other]: [usize; 2] = rows.as_slice().try_into().unwrap();
    for i in 0..10 {
        let liked = i % 2 == 0;
        assert!(
            lib.apply_and_refresh(&[other, other, 2], Edit::Favorite(liked), &q, &mut counts)
                .unwrap()
        );
        assert_eq!(lib.query(&q), rows);
        assert!(!lib.entry(current).favorite);
        assert_eq!(counts, Some(lib.counts()));
        assert_eq!(lib.counts().favorite, usize::from(liked));
    }
    for _ in 0..2 {
        assert!(
            lib.apply_and_refresh(&rows, Edit::Rating(4), &q, &mut counts)
                .unwrap()
        );
    }
    // A no-op must not add an undo step. Invalid edits and stale writes
    // must not publish partial changes into the side bar or selected items.
    assert_eq!(lib.undo_len(), 2);
    assert!(
        lib.apply_and_refresh(&rows, Edit::Rating(6), &q, &mut counts)
            .is_err()
    );
    assert!(
        stale
            .apply_and_refresh(&rows, Edit::Favorite(true), &q, &mut stale_counts)
            .is_err()
    );
    assert_eq!(stale_counts, Some(stale.counts()));
    assert_eq!(stale.counts().favorite, 0);
    assert_eq!(counts, Some(lib.counts()));
    assert!(rows.iter().all(|&id| lib.assets[id].rating == 4));
    assert_eq!(lib.undo().unwrap(), 2);
    let mut reopened = temp.library();
    assert!(rows.iter().all(|&id| reopened.assets[id].rating == 0));
    assert_eq!(reopened.query(&q), rows);
    let favorites = Query {
        favorite: true,
        ..Default::default()
    };
    assert!(
        !reopened
            .apply_and_refresh(&rows, Edit::Favorite(true), &favorites, &mut counts)
            .unwrap()
    );
    assert_eq!(reopened.query(&favorites), rows);
    assert_eq!(counts, Some(reopened.counts()));
    assert!(
        !reopened
            .apply_and_refresh(&rows, Edit::Trash(true), &q, &mut counts)
            .unwrap()
    );
    assert_eq!(counts, Some(reopened.counts()));
    assert!(reopened.query(&q).is_empty());
}

#[test]
fn inline_tags_count_committed_spellings_once_per_changed_row() {
    let temp = Temp::new();
    let mut lib = temp.one();
    let paths = [
        temp.image("海报.png", [1, 2, 3]),
        temp.image("旧图.png", [4, 5, 6]),
    ];
    lib.import(&paths, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    let folder = lib.create_folder_with_assets("参考", "", &[0, 1]).unwrap();
    lib.apply(&[2], Edit::Trash(true)).unwrap();
    lib.apply(&[0], Edit::Tags(vec!["Ａ".into(), "夏天".into()]))
        .unwrap();
    let q = Query {
        folder,
        sort: Sort::Name,
        ..Default::default()
    };
    let rows = lib.query(&q);
    let mut cached = lib.counts();
    cached.recent = 0;
    let mut counts = Some(cached);
    let ids = [0, 1, 1, 2];
    let add = Edit::AddTags(vec![" a ".into(), "Ａ".into(), "旅行".into(), " ".into()]);
    for _ in 0..2 {
        assert!(
            lib.apply_and_refresh(&ids, add.clone(), &q, &mut counts)
                .unwrap()
        );
        assert_eq!(counts, Some(lib.counts()));
        assert_eq!(lib.query(&q), rows);
    }
    assert_eq!(lib.assets[0].tags, ["Ａ", "夏天", "旅行"]);
    assert_eq!(lib.assets[1].tags, ["a", "旅行"]);
    assert_eq!(lib.counts().tags["旅行"], 2);
    for edit in [
        Edit::RemoveTags(vec!["Ａ".into(), "旅行".into()]),
        Edit::Tags(vec!["秋天".into(), "秋天".into()]),
        Edit::Tags(vec![]),
    ] {
        assert!(lib.apply_and_refresh(&ids, edit, &q, &mut counts).unwrap());
        assert_eq!(counts, Some(lib.counts()));
        assert_eq!(lib.query(&q), rows);
    }
    assert_eq!(lib.counts().untagged, 2);
    assert!(lib.counts().tags.is_empty());
    assert_eq!(lib.undo().unwrap(), 3);
    let reopened = temp.library();
    assert_eq!(reopened.counts(), lib.counts());
    assert_eq!(reopened.counts().tags["秋天"], 2);
}

#[test]
fn remove_tags_respects_legacy_spellings_sparse_targets_and_one_undo() {
    let temp = Temp::new();
    let root = synthetic_catalog(&temp, 7);
    let path = root.join("index/full-0000000032.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let rows = data["change"]["put"].as_array_mut().unwrap();
    rows[0]["tags"] = json!([" 留下 ", "ＴＡＧ", " tag ", "留下", "A", "尾项"]);
    rows[1]["tags"] = json!(["Tag", "Ａ"]); // outside the selection
    rows[2]["tags"] = json!([" 无关 ", "无关", "A-B"]); // selected, no match
    rows[3]["tags"] = json!(["Ｃａｆｅ\u{301}", "  ", "Café"]);
    rows[4]["tags"] = json!([]);
    rows[5]["tags"] = json!(["旧标签", "a"]);
    rows[5]["removed"] = json!(1);
    rows[6]["tags"] = json!(["不要改", "A"]);
    fs::write(path, serde_json::to_vec(&data).unwrap()).unwrap();
    let mut lib = Library::reopen(&root).unwrap();
    let mut stale = Library::reopen(&root).unwrap();
    let before = serde_json::to_value(&lib.assets).unwrap();
    let mut counts = Some(lib.counts());
    let ids = [5, 4, 2, 0, 3, 0, 5];
    let edit = Edit::RemoveTags(
        ["Ａ", " tag ", "a", "CAFÉ", "ＴＡＧ"]
            .map(String::from)
            .into(),
    );
    assert!(lib.apply(&[0, usize::MAX], edit.clone()).is_err());
    assert_eq!(lib.apply(&ids, Edit::RemoveTags(vec![])).unwrap(), 0);
    assert!(
        lib.apply_and_refresh(&ids, edit.clone(), &Query::default(), &mut counts)
            .unwrap()
    );
    assert_eq!(lib.assets[0].tags, [" 留下 ", "留下", "尾项"]);
    assert_eq!(lib.assets[3].tags, ["  "]);
    assert_eq!(lib.assets[5].tags, ["旧标签"]);
    assert_eq!(counts, Some(lib.counts()));
    assert_eq!(lib.apply(&ids, edit.clone()).unwrap(), 0);
    assert_eq!(lib.undo_len(), 3);
    assert_eq!(lib.revision, 33);
    assert!(stale.apply(&ids, edit).is_err());
    assert_eq!(serde_json::to_value(&stale.assets).unwrap(), before);
    let saved = serde_json::to_value(&Library::reopen(&root).unwrap().assets).unwrap();
    assert_eq!(saved, serde_json::to_value(&lib.assets).unwrap());
    for i in [1, 2, 4, 6] {
        assert_eq!(saved[i], before[i]);
    }
    assert_eq!(lib.undo().unwrap(), 3);
    assert_eq!(
        serde_json::to_value(&Library::reopen(&root).unwrap().assets).unwrap(),
        before
    );
}

// Populate a real v1 record with spellings the current editor never creates.
fn reopen_with_tags(lib: Library, tags: &[&str]) -> Library {
    let path = lib.root.join("index/delta-0000000001.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    data["change"]["put"][0]["tags"] = json!(tags);
    fs::write(path, serde_json::to_vec(&data).unwrap()).unwrap();
    Library::reopen(&lib.root).unwrap()
}

#[test]
fn adding_tags_only_appends_new_spellings_to_legacy_rows() {
    let temp = Temp::new();
    let old = ["Ａ", "Ａ", "a", " 旅行 ", "  "];
    let mut lib = reopen_with_tags(temp.one(), &old);
    let original = serde_json::to_value(&lib.assets).unwrap();
    let mut counts = Some(lib.counts());
    let q = Query::default();
    for tags in [vec![], vec!["　".into()], vec![" A ".into(), "旅行".into()]] {
        assert!(
            lib.apply_and_refresh(&[0], Edit::AddTags(tags), &q, &mut counts)
                .unwrap()
        );
        assert_eq!(lib.revision, 1);
        assert_eq!(lib.undo_len(), 0);
        assert_eq!(serde_json::to_value(&lib.assets).unwrap(), original);
        assert_eq!(counts, Some(lib.counts()));
    }
    let add = Edit::AddTags(
        ["a", " Café ", "ＣＡＦＥ\u{301}", "新"]
            .map(String::from)
            .into(),
    );
    assert!(
        lib.apply_and_refresh(&[0, 0], add.clone(), &q, &mut counts)
            .unwrap()
    );
    assert_eq!(lib.apply(&[0], add).unwrap(), 0);
    assert_eq!(lib.revision, 2);
    assert_eq!(counts, Some(lib.counts()));
    assert_eq!(
        temp.library().assets[0].tags,
        ["Ａ", "Ａ", "a", " 旅行 ", "  ", "Café", "新"]
    );
    assert_eq!(lib.undo().unwrap(), 1);
    assert_eq!(
        serde_json::to_value(&temp.library().assets).unwrap(),
        original
    );
}

#[test]
fn removing_one_tag_checks_position_and_counts_distinct_assets_per_spelling() {
    let temp = Temp::new();
    let old = ["Alpha", "alpha", "Alpha", "ＡＬＰＨＡ"];
    let mut lib = reopen_with_tags(temp.one(), &old);
    let exact = Query {
        tags: vec!["Alpha".into()],
        ..Default::default()
    };
    let check = |lib: &Library, counts: &Option<Counts>| {
        let fresh = lib.counts();
        assert_eq!(
            fresh.tags.get("Alpha").copied().unwrap_or_default(),
            lib.query(&exact).len()
        );
        assert_eq!(fresh.tags["alpha"], 1);
        assert_eq!(fresh.tags["ＡＬＰＨＡ"], 1);
        assert_eq!(*counts, Some(fresh));
    };
    let mut counts = Some(lib.counts());
    check(&lib, &counts);
    let remove = |index| Edit::RemoveTagAt {
        index,
        expected: "Alpha".into(),
    };
    assert!(lib.apply(&[0, 0], remove(0)).is_err());
    assert_eq!(lib.apply(&[0], remove(usize::MAX)).unwrap(), 0);
    assert_eq!(lib.apply(&[0], remove(1)).unwrap(), 0);
    assert_eq!(lib.revision, 1);
    assert!(
        lib.apply_and_refresh(&[0], remove(0), &Query::default(), &mut counts)
            .unwrap()
    );
    assert_eq!(lib.apply(&[0], remove(0)).unwrap(), 0);
    assert_eq!(
        temp.library().assets[0].tags,
        ["alpha", "Alpha", "ＡＬＰＨＡ"]
    );
    check(&lib, &counts);
    assert!(
        !lib.apply_and_refresh(&[0], remove(1), &exact, &mut counts)
            .unwrap()
    );
    assert!(lib.query(&exact).is_empty());
    check(&temp.library(), &counts);
    assert_eq!(lib.undo().unwrap(), 1);
    assert_eq!(lib.query(&exact), [0]);
    assert_eq!(lib.undo().unwrap(), 1);
    assert_eq!(temp.library().assets[0].tags, old);
}

#[test]
fn inline_tags_requery_all_dependent_scopes_and_fall_back_without_valid_counts() {
    let temp = Temp::new();
    let mut lib = temp.one();
    let tag = "候选".to_string();
    let tagged = Query {
        tags: vec![tag.clone()],
        ..Default::default()
    };
    let smart = lib.save_smart("候选素材", tagged.filters()).unwrap();
    let mut counts = Some(lib.counts());
    for q in [
        Query {
            untagged: true,
            ..Default::default()
        },
        Query {
            text: tag.clone(),
            ..Default::default()
        },
        tagged,
        Query {
            smart,
            ..Default::default()
        },
        Query {
            sort: Sort::Modified,
            ..Default::default()
        },
        Query {
            recent: true,
            ..Default::default()
        },
        Query {
            similar: lib.assets[0].id.clone(),
            ..Default::default()
        },
    ] {
        let before = lib.query(&q);
        for edit in [
            Edit::AddTags(vec![tag.clone()]),
            Edit::RemoveTags(vec![tag.clone()]),
        ] {
            assert!(!lib.apply_and_refresh(&[0], edit, &q, &mut counts).unwrap());
            assert_eq!(counts, Some(lib.counts()));
            assert_eq!(lib.query(&q), temp.library().query(&q));
        }
        assert_eq!(lib.query(&q), before);
    }
    let q = Query::default();
    counts = None;
    assert!(
        !lib.apply_and_refresh(&[0], Edit::Tags(vec![tag]), &q, &mut counts)
            .unwrap()
    );
    assert_eq!(counts, Some(lib.counts()));
    counts.as_mut().unwrap().tags.clear();
    assert!(
        !lib.apply_and_refresh(&[0], Edit::Tags(vec![]), &q, &mut counts)
            .unwrap()
    );
    assert_eq!(counts, Some(lib.counts()));
    assert!(
        !lib.apply_and_refresh(&[0; 129], Edit::Tags(vec!["大批".into()]), &q, &mut counts)
            .unwrap()
    );
    assert_eq!(counts, Some(lib.counts()));
}

#[test]
fn inline_tags_do_not_publish_partial_counts_on_invalid_ids_or_conflicts() {
    let temp = Temp::new();
    let mut stale = temp.one();
    let q = Query::default();
    let mut counts = Some(stale.counts());
    let add = Edit::AddTags(vec!["未提交".into()]);
    assert!(
        stale
            .apply_and_refresh(&[0, usize::MAX], add.clone(), &q, &mut counts)
            .is_err()
    );
    let mut winner = temp.library();
    winner
        .apply(&[0], Edit::Tags(vec!["已提交".into()]))
        .unwrap();
    assert!(stale.apply_and_refresh(&[0], add, &q, &mut counts).is_err());
    assert_eq!(counts, Some(stale.counts()));
    assert!(stale.assets[0].tags.is_empty());
    assert_eq!(temp.library().counts(), winner.counts());
}

#[test]
fn edits_and_smart_filters_round_trip_through_a_full_snapshot() {
    let temp = Temp::new();
    let mut lib = temp.one();
    let folder = lib.create_folder("画册", "").unwrap();
    let child = lib.create_folder("海报", &folder).unwrap();
    assert!(lib.create_folder(" 海报 ", &folder).is_err());
    assert!(lib.apply(&[0], Edit::Rating(6)).is_err());
    assert!(lib.apply(&[0, 42], Edit::Favorite(true)).is_err());
    assert!(!lib.assets[0].entry.favorite);
    for edit in [
        Edit::AddFolder(child.clone()),
        Edit::Favorite(true),
        Edit::Rating(5),
        Edit::Note("第一行\n第二行".into()),
        Edit::Source("本地来源".into()),
        Edit::Tags(vec!["Ａ".into(), "a".into(), "海报".into()]),
    ] {
        assert_eq!(lib.apply(&[0, 0], edit).unwrap(), 1);
    }
    assert_eq!(lib.assets[0].tags, ["Ａ", "海报"]);
    let q = Query {
        folder: folder.clone(),
        favorite: true,
        rating: 4,
        untagged: false,
        recent: true,
        text: "(森林 OR 山谷) 第二行 -秋天".into(),
        color: "#e60f17".into(),
        tolerance: 0.01,
        ..Default::default()
    };
    assert_eq!(lib.query(&q), [0]);
    let mut filters = Query {
        folder: folder.clone(),
        rating: 4,
        ..Default::default()
    }
    .filters();
    filters["rules"] = json!([{"field":"rating","op":"min","value":"4"},{"field":"note","op":"includes","value":"第二行"}]);
    let smart = lib.save_smart("高分", filters).unwrap();
    let smart_query = Query {
        smart,
        ..Default::default()
    };
    assert_eq!(lib.query(&smart_query), [0]);
    assert!(
        lib.query(&Query {
            text: "无匹配".into(),
            ..smart_query.clone()
        })
        .is_empty()
    );
    lib.apply(&[0], Edit::Trash(true)).unwrap();
    assert!(lib.query(&q).is_empty());
    assert_eq!(
        lib.query(&Query {
            trash: true,
            ..Default::default()
        }),
        [0]
    );
    lib.undo().unwrap();
    while lib.revision < 65 {
        lib.apply(&[0], Edit::Rename(format!("山谷 {}", lib.revision)))
            .unwrap();
    }
    assert_eq!(lib.undo.len(), 30);
    assert!(lib.root.join("index/full-0000000064.json").is_file());
    assert!(lib.root.join("index/delta-0000000065.json").is_file());
    let mut reopened = Library::reopen(&lib.root).unwrap();
    assert_eq!(reopened.query(&q), [0]);
    assert_eq!(reopened.query(&smart_query), [0]);
    assert_eq!(reopened.assets[0].source, "本地来源");
    assert!(!reopened.can_undo());
    reopened.remove_smart(&smart_query.smart).unwrap();
    assert!(reopened.query(&smart_query).is_empty());
    reopened.undo().unwrap();
    assert_eq!(reopened.query(&smart_query), [0]);
}

#[test]
fn concurrent_writers_and_failed_undo_leave_the_live_state_unchanged() {
    let temp = Temp::new();
    let mut first = temp.one();
    let mut second = temp.library();
    let lock = File::options()
        .read(true)
        .write(true)
        .open(first.root.join(".qitu-write.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert!(first.apply(&[0], Edit::Favorite(true)).is_err());
    assert!(!first.can_undo());
    drop(lock);
    first.apply(&[0], Edit::Favorite(true)).unwrap();
    assert!(second.apply(&[0], Edit::Note("过时".into())).is_err());
    assert!(!second.can_undo());
    let mut newer = temp.library();
    newer.apply(&[0], Edit::Rating(4)).unwrap();
    assert!(first.undo().is_err());
    assert!(first.can_undo());
    assert!(first.assets[0].entry.favorite);
    let latest = temp.library();
    assert_eq!(latest.assets[0].rating, 4);
    assert_eq!(latest.assets[0].note, "");
}

#[test]
fn cancellation_is_resumable_and_export_never_overwrites_files() {
    let temp = Temp::new();
    let paths = vec![
        temp.image("1.png", [11, 0, 0]),
        temp.image("2.png", [12, 0, 0]),
    ];
    let cancel = AtomicBool::new(false);
    let mut lib = temp.library();
    let report = lib
        .import(&paths, &cancel, |n, _| {
            if n == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
    assert!(report.cancelled);
    assert_eq!(report.added, 1);
    let mut lib = Library::reopen(&lib.root).unwrap();
    cancel.store(false, Ordering::Relaxed);
    let report = lib.import(&paths, &cancel, |_, _| {}).unwrap();
    assert_eq!((report.duplicates, report.added), (1, 1));
    assert_eq!(
        lib.query(&Query {
            similar: lib.assets[0].id.clone(),
            ..Default::default()
        }),
        [1]
    );
    let dir = temp.0.join("导出");
    fs::create_dir(&dir).unwrap();
    let keep = dir.join("1.png");
    fs::write(&keep, b"old").unwrap();
    assert_eq!(lib.export(&[0, 1], &dir, &cancel, |_, _| {}).unwrap(), 2);
    assert_eq!(fs::read(&keep).unwrap(), b"old");
    assert_eq!(
        fs::read(dir.join("1 (2).png")).unwrap(),
        fs::read(&paths[0]).unwrap()
    );
    let path = &lib.entry(1).paths().0;
    let mut modified = fs::read(path).unwrap();
    modified[5] ^= 1;
    fs::write(path, modified).unwrap();
    assert!(lib.export(&[1], &dir, &cancel, |_, _| {}).is_err());
    assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
}

#[test]
fn orphaned_media_and_foreign_roots_are_not_treated_as_empty() {
    let temp = Temp::new();
    let root = temp.one().root;
    let index = root.join("index");
    fs::remove_dir_all(&index).unwrap();
    fs::create_dir(&index).unwrap();
    assert!(Library::open_or_create(&root).is_err());
    fs::remove_file(root.join("qitu.json")).unwrap();
    assert!(Library::open_or_create(&root).is_err());
    assert!(!root.join("Qitu.library").exists());
    let other = temp.0.join("Eagle 库");
    fs::create_dir_all(other.join("images/test.info")).unwrap();
    fs::write(other.join("metadata.json"), b"{}").unwrap();
    assert!(Library::open_or_create(&other).is_err());
    assert!(!other.join("Qitu.library").exists());
    let missing = temp.0.join("lost");
    assert!(Library::reopen(&missing).is_err());
    assert!(!missing.exists());
}

#[test]
fn staged_media_can_be_reimported_without_replacing_originals() {
    let temp = Temp::new();
    let root = temp.one().root;
    // Simulate a crash after publishing both blobs but before the delta.
    fs::remove_file(root.join("index/delta-0000000001.json")).unwrap();
    let mut lib = Library::reopen(&root).unwrap();
    assert!(lib.assets.is_empty());
    let path = temp.0.join("山谷.png");
    let report = lib
        .import(&[path], &AtomicBool::new(false), |_, _| {})
        .unwrap();
    assert_eq!((report.added, report.duplicates), (1, 0));
    assert_eq!(temp.library().counts().all, 1);
}

#[test]
fn malformed_snapshots_invalid_ids_and_missing_deltas_fail_closed() {
    let temp = Temp::new();
    let root = temp.one().root;
    let file = root.join("index/delta-0000000001.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let write = |path: &Path, v: &Value| fs::write(path, serde_json::to_vec(v).unwrap()).unwrap();
    let third = root.join("index/delta-0000000003.json");
    write(&third, &json!({"rev":3,"change":{}}));
    assert!(Library::reopen(&root).is_err());
    fs::remove_file(third).unwrap();
    let second = root.join("index/full-0000000002.json");
    write(&second, &json!({"rev":2,"change":{"put":[]}}));
    assert!(Library::reopen(&root).is_err());
    fs::remove_file(second).unwrap();
    let old = record["change"]["put"][0]["id"].clone();
    for (field, bad) in [
        ("id", json!("../../escape")),
        ("ext", json!("../x")),
        ("marks", json!([{}])),
        ("rating", json!(6)),
        ("colors", json!(["#123456", "#12345g"])),
        ("colors", json!(["123456"])),
        ("colors", json!(["#FFffFF "])),
        ("colors", json!(["#00é00"])),
        ("colors", json!([null])),
        ("colors", json!([123456])),
        ("colors", json!(null)),
    ] {
        let mut bad_row = record.clone();
        bad_row["change"]["put"][0][field] = bad;
        write(&file, &bad_row);
        assert!(Library::reopen(&root).is_err());
    }
    let colors = json!([
        "#AbCdEf", "#abcdef", "#000000", "#AabbCc", "#112233", "#123456", "#FFFFFF"
    ]);
    record["change"]["put"][0]["colors"] = colors.clone();
    let extra = json!({"key":"新字段","值":[1,2,3]});
    record["change"]["put"][0]["custom"] = extra.clone();
    let marks = json!([{"kind":"area","id":"mark","text":"测试标注","region":{"x":0.0,"y":0.1,"width":0.2,"height":0.5}}]);
    record["change"]["put"][0]["marks"] = marks.clone();
    write(&file, &record);
    let mut lib = Library::reopen(&root).unwrap();
    assert_eq!(
        lib.query(&Query {
            text: "标注".into(),
            ..Default::default()
        }),
        [0]
    );
    fs::write(root.join("index/delta-0000000002.json"), []).unwrap();
    lib.apply(&[0], Edit::Note("第一行\n新行".into())).unwrap();
    let saved: Value =
        serde_json::from_slice(&fs::read(root.join("index/full-0000000002.json")).unwrap())
            .unwrap();
    let row = &saved["change"]["put"][0];
    assert_eq!(row["custom"], extra);
    assert_eq!(row["marks"], marks);
    assert_eq!(row["id"], old);
    assert_eq!(row["colors"], colors);
    let q = Query {
        color: "#ffffff".into(),
        tolerance: 0.,
        ..Default::default()
    };
    assert_eq!(lib.query(&q), [0]);
    lib.apply(&[0], Edit::Tags(vec!["清晨".into()])).unwrap();
    lib.undo().unwrap();
    let reopened = Library::reopen(&root).unwrap();
    assert_eq!(reopened.query(&q), [0]);
    let restored = serde_json::to_value(&reopened.assets[0]).unwrap();
    assert_eq!(restored["colors"], colors);
    assert_eq!(restored["custom"], extra);
    let alias = temp.0.join("素材资料");
    fs::rename(&root, &alias).unwrap();
    assert_eq!(
        Library::open_or_create(&alias).unwrap().assets[0].note,
        "第一行\n新行"
    );
}

#[cfg(unix)]
#[test]
fn symbolic_links_never_redirect_an_import_or_export() {
    use std::os::unix::fs::symlink;
    let temp = Temp::new();
    let mut lib = temp.one();
    let original = lib.entry(0).paths().0;
    let shard = original.parent().unwrap();
    let outside = temp.0.join("outside");
    fs::rename(shard, &outside).unwrap();
    symlink(&outside, shard).unwrap();
    assert!(Library::reopen(&lib.root).is_err());
    let cancel = AtomicBool::new(false);
    assert!(lib.export(&[0], &temp.0, &cancel, |_, _| {}).is_err());
    let link = temp.0.join("shortcut.png");
    symlink(outside.join(original.file_name().unwrap()), &link).unwrap();
    assert_eq!(lib.import(&[link], &cancel, |_, _| {}).unwrap().skipped, 1);
    assert_eq!(fs::read_dir(outside).unwrap().count(), 1);
}

fn portable_at(dir: &Path) -> Result<prefs::Profile, String> {
    let exe = dir.join(if cfg!(windows) { "Qitu.exe" } else { "Qitu" });
    prefs::Profile::select(None, Some(&exe), Some(dir.join("user")))
}

#[test]
fn portable_move_restores_default_library_and_preserves_external_library() {
    let temp = Temp::new();
    let first = temp.0.join("便携版 A");
    let moved = temp.0.join("便携版 B");
    fs::create_dir(&first).unwrap();
    fs::write(first.join("Qitu.portable"), b"Qitu portable v1\n").unwrap();
    let profile = portable_at(&first).unwrap();
    assert_eq!(profile.read().unwrap(), Preferences::default());
    assert!(
        !first.join("Data").exists(),
        "reading settings must not create data"
    );
    let dir = profile.checked_dir().unwrap();
    assert_eq!(dir, first.join("Data"));
    let mut lib = Library::open_or_create(&dir.join("Qitu.library")).unwrap();
    let image = temp.image("栖图测试.png", [123, 45, 67]);
    lib.import(
        std::slice::from_ref(&image),
        &AtomicBool::new(false),
        |_, _| {},
    )
    .unwrap();
    let prefs = Preferences {
        root: Some(lib.root.clone()),
        dark: false,
        zoom: 211,
        ..Preferences::default()
    };
    profile.write(&prefs).unwrap();
    let stored: Value =
        serde_json::from_slice(&fs::read(dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(stored["root"], "Qitu.library");
    let id = lib.id;
    fs::rename(&first, &moved).unwrap();
    let profile = portable_at(&moved).unwrap();
    let loaded = profile.read().unwrap();
    let root = moved.join("Data/Qitu.library");
    assert_eq!(
        loaded,
        Preferences {
            root: Some(root.clone()),
            ..prefs
        }
    );
    let lib = Library::reopen(&root).unwrap();
    assert_eq!(lib.id, id);
    assert_eq!(lib.assets.len(), 1);
    assert_eq!(
        fs::read(lib.entry(0).paths().0).unwrap(),
        fs::read(image).unwrap()
    );
    assert!(!first.exists());

    let external = temp.library().root;
    let custom = Preferences {
        root: Some(external.clone()),
        ..loaded
    };
    profile.write(&custom).unwrap();
    fs::rename(&moved, &first).unwrap();
    let restored = portable_at(&first).unwrap().read().unwrap();
    assert_eq!(restored, custom);
    assert!(Library::reopen(&external).is_ok());
    assert!(!first.join("user").exists());
}

#[test]
fn portable_upgrade_reads_legacy_absolute_paths_and_only_relativizes_the_local_library() {
    let temp = Temp::new();
    let app = temp.0.join("栖图 旧版");
    let data = app.join("Data");
    fs::create_dir_all(&data).unwrap();
    let local = Library::open_or_create(&data.join("Qitu.library")).unwrap();
    let settings = data.join("settings.json");
    let legacy = Preferences {
        root: Some(local.root.clone()),
        zoom: 231,
        dark: false,
        ..Preferences::default()
    };
    legacy.write(&data).unwrap();
    let bytes = fs::read(&settings).unwrap();
    fs::write(app.join("Qitu.portable"), b"Qitu portable v1\n").unwrap();
    let profile = portable_at(&app).unwrap();
    let loaded = profile.read().unwrap();
    assert_eq!(loaded, legacy);
    assert_eq!(fs::read(&settings).unwrap(), bytes, "loading is read-only");
    profile.write(&loaded).unwrap();
    let value: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    assert_eq!(value["root"], "Qitu.library");
    assert_eq!(profile.read().unwrap(), legacy);

    // An explicitly chosen library can also be another portable copy's default.
    let external = temp.0.join("外部/Data/Qitu.library");
    let custom = Preferences {
        root: Some(external.clone()),
        ..legacy
    };
    // A legacy writer must not replace a portable-relative setting. Simulate
    // upgrading a separate old settings file with an absolute external path.
    assert!(custom.write(&data).is_err());
    fs::write(&settings, serde_json::to_vec(&custom).unwrap()).unwrap();
    assert_eq!(profile.read().unwrap(), custom);
    profile.write(&custom).unwrap();
    assert_eq!(Preferences::read(&data).unwrap(), custom);
    assert!(
        !external.exists(),
        "never create disconnected external libraries"
    );
}

#[test]
#[cfg(target_os = "linux")]
fn portable_legacy_location_requires_reselection_after_copy_but_keeps_external_choices() {
    use std::os::unix::fs::MetadataExt;

    let temp = Temp::new();
    let first = temp.0.join("便携版 A");
    let copy = temp.0.join("便携版 B");
    for dir in [&first, &copy] {
        fs::create_dir_all(dir.join("Data")).unwrap();
        fs::write(dir.join("Qitu.portable"), b"Qitu portable v1\n").unwrap();
    }
    let data = first.join("Data");
    let local = Library::open_or_create(&data.join("Qitu.library")).unwrap();
    let external = temp.library();
    let interface = Preferences {
        dark: false,
        reduce_motion: true,
        sidebar: false,
        details: false,
        sidebar_width: 302,
        details_width: 419,
        panels_hidden: true,
        show_counts: false,
        layout: "grid".into(),
        image_background: "checkerboard".into(),
        zoom: 229,
        gap: 15,
        captions: false,
        show_ratings: false,
        show_palette: false,
        ..Preferences::default()
    };
    let bind = |root: &Path| {
        let prefs = Preferences {
            root: Some(root.to_owned()),
            ..interface.clone()
        };
        prefs.write(&data).unwrap();
        let json = fs::read(data.join("settings.json")).unwrap();
        let meta = fs::metadata(&data).unwrap();
        let lines = format!(
            "{}:{}\n{}\n{:x}  -\n",
            meta.dev(),
            meta.ino(),
            data.display(),
            Sha256::digest(&json)
        );
        let stamp = format!("Qitu location v1 {:x}\n", Sha256::digest(lines.as_bytes()));
        fs::write(data.join(".qitu-location"), &stamp).unwrap();
        assert_eq!(portable_at(&first).unwrap().read().unwrap(), prefs);
        fs::write(copy.join("Data/settings.json"), &json).unwrap();
        fs::write(copy.join("Data/.qitu-location"), &stamp).unwrap();
        (json, stamp)
    };

    let profile = portable_at(&copy).unwrap();
    let (original, stamp) = bind(&local.root);
    assert!(profile.read().unwrap_err().contains("F10"));
    assert!(profile.write(&Preferences::default()).is_err());
    let (mut picked, notice) = profile.read_for_startup().unwrap();
    assert!(notice.unwrap().contains("F10"));
    assert_eq!(picked, interface);
    assert!(profile.write(&picked).is_err(), "no library confirmed yet");
    picked.root = Some(copy.join("Data/Qitu.library"));
    assert!(profile.write(&picked).is_err(), "not opened yet");
    assert_eq!(fs::read(copy.join("Data/settings.json")).unwrap(), original);
    let own = Library::open_or_create(picked.root.as_deref().unwrap()).unwrap();
    assert_ne!(own.id, local.id);
    profile.write(&picked).unwrap();
    assert_eq!(profile.read().unwrap(), picked);
    assert_eq!(
        portable_at(&copy).unwrap().read_for_startup().unwrap(),
        (picked.clone(), None)
    );
    assert_eq!(
        fs::read_to_string(copy.join("Data/.qitu-location")).unwrap(),
        stamp
    );
    assert_eq!(fs::read(data.join("settings.json")).unwrap(), original);

    // Even when both locations still exist, never guess the intended library.
    bind(&external.root);
    assert!(profile.read().unwrap_err().contains("F10"));
    let (mut picked, notice) = profile.read_for_startup().unwrap();
    assert!(notice.unwrap().contains("F10"));
    assert_eq!(picked, interface);
    picked.root = Some(external.root);
    profile.write(&picked).unwrap();
    let moved = temp.0.join("便携版 C");
    fs::rename(&copy, &moved).unwrap();
    assert_eq!(portable_at(&moved).unwrap().read().unwrap(), picked);
}

#[test]
fn portable_marker_is_exact_and_an_explicit_directory_has_priority() {
    let temp = Temp::new();
    let dir = &temp.0;
    let marker = dir.join("Qitu.portable");
    let exe = dir.join("Qitu.exe");
    let user = dir.join("user");
    let custom = dir.join("custom");
    let normal = portable_at(dir).unwrap();
    assert_eq!(normal.checked_dir().unwrap(), user.join("Qitu"));
    for invalid in [
        b"".as_slice(),
        b"Qitu portable v1",
        b"Qitu portable v1\r\n",
        b"Qitu portable v2\n",
    ] {
        fs::write(&marker, invalid).unwrap();
        assert!(portable_at(dir).is_err());
        let explicit = prefs::Profile::select(Some(custom.clone()), Some(&exe), None).unwrap();
        assert_eq!(explicit.checked_dir().unwrap(), custom);
    }
    fs::write(&marker, b"Qitu portable v1\n").unwrap();
    for path in [PathBuf::from("relative"), dir.join("../escaped")] {
        assert!(prefs::Profile::select(Some(path), Some(&exe), Some(user.clone())).is_err());
    }
    let installed = prefs::Profile::select(None, None, Some(user.clone())).unwrap();
    assert_eq!(installed.checked_dir().unwrap(), user.join("Qitu"));
    let profile = portable_at(dir).unwrap();
    fs::remove_file(&marker).unwrap();
    assert!(profile.read().is_err());
    assert!(profile.write(&Preferences::default()).is_err());
    fs::create_dir(&marker).unwrap();
    assert!(portable_at(dir).is_err());
    assert!(!user.exists() && !custom.exists() && !dir.join("Data").exists());
}

#[test]
fn portable_settings_reject_traversal_and_do_not_replace_damaged_files() {
    let temp = Temp::new();
    fs::write(temp.0.join("Qitu.portable"), b"Qitu portable v1\n").unwrap();
    let profile = portable_at(&temp.0).unwrap();
    let data = profile.checked_dir().unwrap();
    fs::create_dir(data).unwrap();
    let path = data.join("settings.json");
    for root in [
        "../outside",
        "Qitu.library/..",
        "./Qitu.library",
        "Qitu.library/",
        "other.library",
        "Qitu.library\0",
    ] {
        let original = json!({"root":root}).to_string();
        fs::write(&path, &original).unwrap();
        assert!(profile.read().is_err(), "{root:?}");
        assert!(profile.write(&Preferences::default()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
    fs::write(&path, b"broken").unwrap();
    assert!(profile.write(&Preferences::default()).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"broken");
    fs::write(&path, br#"{"root":"Qitu.library"}"#).unwrap();
    assert!(
        Preferences::read(data).is_err(),
        "normal mode cannot accept a relative library"
    );
    assert_eq!(
        profile.read().unwrap().root.unwrap(),
        data.join("Qitu.library")
    );
}

#[test]
fn portable_marker_and_settings_must_not_be_hard_links() {
    let temp = Temp::new();
    let marker = temp.0.join("Qitu.portable");
    let alias = temp.0.join("alias");
    fs::write(&marker, b"Qitu portable v1\n").unwrap();
    fs::hard_link(&marker, &alias).unwrap();
    assert!(portable_at(&temp.0).is_err());
    fs::remove_file(&alias).unwrap();
    let profile = portable_at(&temp.0).unwrap();
    profile.write(&Preferences::default()).unwrap();
    let settings = temp.0.join("Data/settings.json");
    fs::hard_link(&settings, &alias).unwrap();
    let original = fs::read(&alias).unwrap();
    assert!(profile.read().is_err());
    assert!(profile.write(&Preferences::default()).is_err());
    assert_eq!(fs::read(&alias).unwrap(), original);
    assert_eq!(fs::read(&settings).unwrap(), original);
}

#[cfg(unix)]
#[test]
fn portable_marker_data_and_library_reject_redirects() {
    use std::os::unix::fs::symlink;
    let temp = Temp::new();
    let outside = Temp::new();
    let marker = temp.0.join("Qitu.portable");
    let origin = outside.0.join("marker");
    fs::write(&origin, b"Qitu portable v1\n").unwrap();
    symlink(&origin, &marker).unwrap();
    assert!(portable_at(&temp.0).is_err());
    fs::remove_file(&marker).unwrap();
    fs::write(&marker, b"Qitu portable v1\n").unwrap();
    let data = temp.0.join("Data");
    symlink(&outside.0, &data).unwrap();
    assert!(portable_at(&temp.0).is_err());
    fs::remove_file(&data).unwrap();
    let profile = portable_at(&temp.0).unwrap();
    fs::create_dir(&data).unwrap();
    let settings = data.join("settings.json");
    symlink(&origin, &settings).unwrap();
    assert!(profile.write(&Preferences::default()).is_err());
    fs::remove_file(&settings).unwrap();
    fs::write(&settings, br#"{"root":"Qitu.library"}"#).unwrap();
    symlink(&outside.0, data.join("Qitu.library")).unwrap();
    assert!(profile.read().is_err());
    assert!(profile.write(&Preferences::default()).is_err());
    assert_eq!(fs::read_dir(&outside.0).unwrap().count(), 1);
    assert_eq!(fs::read(&origin).unwrap(), b"Qitu portable v1\n");
}

#[test]
fn settings_round_trip_without_overwriting_corrupt_files() {
    let temp = Temp::new();
    let mut prefs = Preferences::read(&temp.0).unwrap();
    assert!(prefs.dark && !prefs.follow_system && prefs.root.is_none());
    prefs.root = Some(temp.library().root);
    prefs.follow_system = true;
    prefs.zoom = 230;
    prefs.layout = "grid".into();
    prefs.sidebar = false;
    prefs.panels_hidden = true;
    prefs.show_counts = false;
    prefs.reduce_motion = true;
    prefs.gap = 22;
    prefs.captions = false;
    prefs.show_ratings = false;
    prefs.show_palette = true;
    prefs.write(&temp.0).unwrap();
    assert_eq!(Preferences::read(&temp.0).unwrap(), prefs);
    let path = temp.0.join("settings.json");
    fs::write(&path, b"broken").unwrap();
    assert!(prefs.write(&temp.0).is_err());
    assert_eq!(fs::read(path).unwrap(), b"broken");
}

#[test]
fn settings_upgrade_and_reset_keep_the_library() {
    let temp = Temp::new();
    let root = temp.library().root;
    let path = temp.0.join("settings.json");
    fs::write(
        &path,
        json!({
            "root": root, "dark": false, "zoom": 230, "layout": "justified"
        })
        .to_string(),
    )
    .unwrap();
    let mut prefs = Preferences::read(&temp.0).unwrap();
    assert_eq!(
        prefs,
        Preferences {
            root: Some(root.clone()),
            dark: false,
            zoom: 230,
            layout: "justified".into(),
            ..Preferences::default()
        }
    );
    assert!(prefs.show_counts && prefs.show_ratings && prefs.captions);
    assert!(prefs.sidebar && prefs.details && !prefs.panels_hidden);
    assert!(!prefs.reduce_motion && !prefs.show_palette);
    assert_eq!(prefs.gap, 12);
    assert_eq!((prefs.sidebar_width, prefs.details_width), (220, 254));
    assert!(!prefs.follow_system);
    prefs.follow_system = true;
    prefs.sidebar_width = 367;
    prefs.details_width = 418;
    prefs.write(&temp.0).unwrap();
    assert_eq!(Preferences::read(&temp.0).unwrap(), prefs);
    prefs.reset_interface();
    prefs.reset_interface();
    prefs.write(&temp.0).unwrap();
    assert_eq!(
        Preferences::read(&temp.0).unwrap(),
        Preferences {
            root: Some(root.clone()),
            ..Preferences::default()
        }
    );
    assert!(Library::reopen(&root).is_ok());
}

#[test]
fn settings_bound_layout_and_reject_unsafe_roots_before_replacing() {
    let temp = Temp::new();
    let path = temp.0.join("settings.json");
    for (zoom, gap, expected) in [
        (0, 25, (128, 24)),
        (329, 0, (328, 4)),
        (i64::MIN, i64::MAX, (128, 24)),
        (i64::MAX, -1, (328, 4)),
    ] {
        fs::write(
            &path,
            json!({
                "root": temp.0, "zoom": zoom, "gap": gap, "layout": "unknown",
                "sidebar_width": i64::MAX, "details_width": i64::MIN
            })
            .to_string(),
        )
        .unwrap();
        let prefs = Preferences::read(&temp.0).unwrap();
        assert_eq!((prefs.zoom, prefs.gap), expected);
        assert_eq!((prefs.sidebar_width, prefs.details_width), (420, 228));
        assert_eq!(prefs.root.as_ref(), Some(&temp.0));
        assert_eq!(prefs.layout, "masonry");
    }
    for root in [
        PathBuf::from("relative"),
        temp.0.join("..").join("outside"),
        temp.0.join("bad\0path"),
    ] {
        let original = fs::read(&path).unwrap();
        let prefs = Preferences {
            root: Some(root),
            ..Preferences::default()
        };
        assert!(prefs.write(&temp.0).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::write(&path, serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert!(Preferences::read(&temp.0).is_err());
        fs::write(&path, &original).unwrap();
    }
}

#[test]
fn eagle_duplicate_appends_new_tags_without_rewriting_old_spellings() {
    let temp = Temp::new();
    let root = temp.0.join("旧库.library");
    let info = root.join("images/a.info/metadata.json");
    temp.image("旧库.library/images/a.info/山谷.png", [1, 2, 3]);
    fs::write(root.join("metadata.json"), r#"{"folders":[]}"#).unwrap();
    let write = |tags: &[&str]| {
        fs::write(
            &info,
            json!({"name":"山谷","ext":"png","tags":tags}).to_string(),
        )
        .unwrap();
    };
    let import = |lib: &mut Library, path: &Path| {
        lib.import(&[path.to_owned()], &AtomicBool::new(false), |_, _| {})
            .unwrap()
    };
    write(&[]);
    let mut lib = temp.library();
    assert_eq!(import(&mut lib, &root).added, 1);
    let mut lib = reopen_with_tags(lib, &["Alpha", "alpha", " 旧 "]);
    // Folding the old pair would hide the addition in a length comparison.
    write(&["ＡＬＰＨＡ", " 新 ", "新"]);
    assert_eq!(import(&mut lib, &root).duplicates, 1);
    let expected = ["Alpha", "alpha", " 旧 ", "新"];
    assert_eq!(temp.library().assets[0].tags, expected);
    let revision = lib.revision;
    assert_eq!(import(&mut lib, &root).duplicates, 1);
    assert_eq!(lib.revision, revision);
    let other = temp.0.join("另一个库.library");
    fs::rename(&root, &other).unwrap();
    assert_eq!(import(&mut lib, &other).duplicates, 1);
    let reopened = temp.library();
    assert_eq!(reopened.assets[0].folders.len(), 2);
    assert_eq!(reopened.assets[0].tags, expected);
}

#[test]
fn eagle_migration_only_reads_selected_roots_and_merges_duplicates() {
    let temp = Temp::new();
    let mut lib = temp.library();
    let root = temp.0.join("迁入 演示.library");
    let info = |id: &str| root.join(format!("images/{id}.info"));
    let write = |id: &str, meta: Value| {
        fs::create_dir_all(info(id)).unwrap();
        fs::write(info(id).join("metadata.json"), meta.to_string()).unwrap();
    };
    write(
        "a",
        json!({"name":"月色","tags":["配色","海边"],"folders":["poster","art"],"star":4,"annotation":"月光","url":"本地来源","ext":"png"}),
    );
    write(
        "b",
        json!({"name":"月色 2","tags":["海边","海报"],"folders":["art"],"star":1,"ext":"png"}),
    );
    write("c", json!({"name":"不应迁入","isDeleted":true,"ext":"png"}));
    write("d", json!({"name":"仅缩略图","ext":"png"}));
    write("e", json!({"name":"书签","ext":"url"}));
    let marker = json!({"folders":[{"id":"design","name":"设计","children":[{"id":"poster","name":"海报"}]},{"id":"art","name":"插画"}]});
    let marker = format!("\u{feff}{marker}");
    fs::write(root.join("metadata.json"), &marker).unwrap();
    let png = |id: &str, name: &str, color: u8| {
        let path = info(id).join(name);
        RgbaImage::from_pixel(12, 8, Rgba([color, 5, 6, 255]))
            .save(path)
            .unwrap();
    };
    png("a", "月亮.png", 5);
    png("b", "另一份.png", 5);
    png("c", "已删除.png", 6);
    png("d", "thumbnail_02.png", 7);
    png("e", "书签_thumbnail.png", 8);
    png("a", "月色_thumbnail.png", 9);
    let cancel = AtomicBool::new(false);
    let report = lib
        .import(std::slice::from_ref(&temp.0), &cancel, |_, _| {})
        .unwrap();
    assert_eq!(report.added, 0);
    let report = lib
        .import(std::slice::from_ref(&root), &cancel, |_, _| {})
        .unwrap();
    assert_eq!((report.added, report.duplicates, report.skipped), (1, 1, 3));
    assert_eq!(lib.folders.len(), 4);
    let a = &lib.assets[0];
    assert_eq!(a.entry.title, "月色");
    assert_eq!(a.colors, ["#050506"]);
    assert_eq!(a.folders.len(), 2);
    assert_eq!(a.tags, ["配色", "海边", "海报"]);
    assert_eq!(a.rating, 4);
    assert_eq!(a.note, "月光");
    assert_eq!(a.source, "本地来源");
    lib.apply(&[0], Edit::Note("新备注".into())).unwrap();
    assert_eq!(
        lib.import(std::slice::from_ref(&root), &cancel, |_, _| {})
            .unwrap()
            .added,
        0
    );
    assert_eq!(temp.library().assets[0].note, "新备注");
    assert_eq!(
        fs::read_to_string(root.join("metadata.json")).unwrap(),
        marker
    );
    assert_eq!(fs::read_dir(info("a")).unwrap().count(), 3);
}

#[test]
fn selected_folder_creation_is_one_undo_and_the_index_tracks_all_edits() {
    let temp = Temp::new();
    let mut lib = temp.one();
    let first = lib.revision;
    assert!(lib.create_folder_with_assets("无效", "", &[0, 4]).is_err());
    assert_eq!(lib.revision, first);
    let id = lib.create_folder_with_assets("精选", "", &[0, 0]).unwrap();
    assert_eq!(lib.revision, first + 1);
    assert_eq!(lib.undo_len(), 1);
    assert_eq!(lib.assets[0].folders, [id]);
    lib.undo().unwrap();
    assert!(lib.folders.is_empty() && lib.assets[0].folders.is_empty());
    let query = |s: &str| Query {
        text: s.into(),
        ..Default::default()
    };
    lib.apply(&[0], Edit::Rename("森林".into())).unwrap();
    assert_eq!(lib.query(&query("森林")), [0]);
    assert!(lib.query(&query("山谷")).is_empty());
    lib.undo().unwrap();
    assert_eq!(lib.query(&query("山谷")), [0]);
    assert!(lib.query(&query("森林")).is_empty());
    lib.apply(&[0], Edit::AddTags(vec!["新标签".into()]))
        .unwrap();
    assert_eq!(lib.query(&query("新标签")), [0]);
    lib.undo().unwrap();
    assert!(lib.query(&query("新标签")).is_empty());
    lib.revision = 63;
    assert!(lib.needs_snapshot());
}

fn synthetic_catalog(temp: &Temp, count: usize) -> PathBuf {
    synthetic_palette(temp, count, &["#222222", "#ffffff", "#41ba6c"], false)
}

// Odd multiplication modulo 2²⁴ and xor-shifts are reversible, so the
// 600,000 generated colors are distinct without a large set of seen values.
fn distinct_hex(i: usize) -> String {
    let x = (i as u32).wrapping_mul(0x9e3779) & 0xffffff;
    let x = (x ^ (x >> 11)).wrapping_mul(0xc27d4d) & 0xffffff;
    let x = x ^ (x >> 7);
    if i.is_multiple_of(2) {
        format!("#{x:06x}")
    } else {
        format!("#{x:06X}")
    }
}

fn synthetic_palette(temp: &Temp, count: usize, colors: &[&str], distinct: bool) -> PathBuf {
    use std::io::{BufWriter, Write};
    let mut lib = temp.one();
    let mut asset = lib.assets.pop().unwrap();
    asset.colors = colors.iter().map(|s| s.parse().unwrap()).collect();
    asset.tags = vec!["素材".into(), "旅行".into()];
    asset.folders = vec!["nature".into()];
    let mut file =
        BufWriter::new(File::create(lib.root.join("index/full-0000000032.json")).unwrap());
    file.write_all(br#"{"rev":32,"change":{"smart":[],"folders":[{"id":"nature","parent":"","name":"Nature"}],"put":["#).unwrap();
    for i in 0..count {
        if i > 0 {
            file.write_all(b",").unwrap();
        }
        if distinct {
            for (j, swatch) in asset.colors.iter_mut().enumerate() {
                *swatch = distinct_hex(i * colors.len() + j).parse().unwrap();
            }
        }
        asset.id = format!("{i:064x}");
        asset.entry.title = format!("{} {i}", ["山谷", "森林", "城市", "建筑"][i % 4]);
        asset.created -= 1;
        asset.entry.favorite = i % 20 == 0;
        asset.rating = (i % 6) as u8;
        asset.note = if i % 5 == 0 { "海报设计" } else { "" }.into();
        serde_json::to_writer(&mut file, &asset).unwrap();
    }
    file.write_all(b"]}}").unwrap();
    file.flush().unwrap();
    lib.root
}

// Run each size in its own process to keep the previous allocator high-water
// mark out of the measurement. The fixture writer is outside the timed open.
fn measure_palette(colors: usize, distinct: bool) {
    use std::time::{Duration, Instant};
    const N: usize = 100_000;
    let temp = Temp::new();
    let hex = [
        "#222222", "#ffffff", "#41bA6C", "#c18f24", "#8899ee", "#bA118D",
    ];
    let palette = &hex[..colors];
    let root = synthetic_palette(&temp, N, palette, distinct);
    let start = Instant::now();
    let lib = Library::reopen(&root).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(lib.assets.len(), N);
    println!("{N} 条合成元数据，每图 {colors} 色，全部不同={distinct}，重开 {elapsed:.2?}");
    #[cfg(target_os = "linux")]
    for line in fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .filter(|s| s.starts_with("VmRSS") || s.starts_with("VmHWM"))
    {
        println!("{line}");
    }
    let mut samples = [Duration::ZERO; 9];
    let q = Query {
        color: if distinct {
            distinct_hex((N / 2 + 1) * colors - 1).to_ascii_lowercase()
        } else {
            palette.last().unwrap_or(&"#000000").to_ascii_lowercase()
        },
        tolerance: 0.,
        ..Default::default()
    };
    for elapsed in &mut samples {
        let start = Instant::now();
        let rows = lib.query(&q);
        *elapsed = start.elapsed();
        if distinct {
            assert_eq!(rows, [N / 2]);
        } else if colors == 0 {
            assert!(rows.is_empty());
        } else {
            assert!(rows.into_iter().eq(0..N));
        }
    }
    samples.sort_unstable();
    println!("完整颜色查询中位耗时 {:.2?}", samples[4]);
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_palette_0 -- --ignored --nocapture"]
fn benchmark_palette_0() {
    measure_palette(0, false);
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_palette_3 -- --ignored --nocapture"]
fn benchmark_palette_3() {
    measure_palette(3, false);
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_palette_6 -- --ignored --nocapture"]
fn benchmark_palette_6() {
    measure_palette(6, false);
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_palette_entropy -- --ignored --nocapture"]
fn benchmark_palette_entropy() {
    measure_palette(6, true);
}

// A synthetic metadata benchmark. It never opens a personal library or launches
// the UI. Run the release test alone for useful process-memory measurements.
#[test]
#[ignore = "cargo test --release --locked --lib benchmark_catalog -- --ignored --nocapture"]
fn benchmark_catalog() {
    use std::{hint::black_box, time::Instant};
    const N: usize = 100_000;
    let temp = Temp::new();
    let root = synthetic_catalog(&temp, N);
    let start = Instant::now();
    let lib = Library::reopen(&root).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(lib.assets.len(), N);
    println!("{N} 条合成元数据，重开 {elapsed:.2?}");
    #[cfg(target_os = "linux")]
    for line in fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .filter(|s| s.starts_with("VmRSS") || s.starts_with("VmHWM"))
    {
        println!("{line}");
    }
    for (label, q, expected) in [
        (
            "关键词",
            Query {
                text: "山谷".into(),
                ..Default::default()
            },
            25_000,
        ),
        (
            "组合搜索",
            Query {
                text: "(山谷 OR 森林) -海报".into(),
                ..Default::default()
            },
            40_000,
        ),
        (
            "收藏",
            Query {
                favorite: true,
                ..Default::default()
            },
            5_000,
        ),
        (
            "按名称排序",
            Query {
                sort: Sort::Name,
                ..Default::default()
            },
            N,
        ),
    ] {
        let mut samples = [std::time::Duration::ZERO; 7];
        for duration in &mut samples {
            let start = Instant::now();
            let result = black_box(lib.query(&q));
            *duration = start.elapsed();
            assert_eq!(result.len(), expected);
        }
        samples.sort_unstable();
        println!("{label}中位耗时 {:.2?}", samples[3]);
    }
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_tag_edits -- --ignored --nocapture"]
fn benchmark_tag_edits() {
    use std::time::{Duration, Instant};
    let (a, b) = (Temp::new(), Temp::new());
    let mut old = Library::reopen(&synthetic_catalog(&a, 100_000)).unwrap();
    let mut new = Library::reopen(&synthetic_catalog(&b, 100_000)).unwrap();
    let mut counts = Some(new.counts());
    for (label, count, q) in [
        ("添加时间", 1, Query::default()),
        (
            "名称",
            128,
            Query {
                sort: Sort::Name,
                ..Default::default()
            },
        ),
        (
            "标签筛选",
            1,
            Query {
                tags: vec!["候选".into()],
                ..Default::default()
            },
        ),
    ] {
        let ids: Vec<_> = (50_000..50_000 + count).collect();
        let mut rows = new.query(&q);
        let mut samples: [Vec<Duration>; 2] = Default::default();
        for i in 0..9 {
            // Both copies commit the same real delta. Alternate the timed order
            // and compare against the original full refresh outside the timer.
            let edit = match i % 3 {
                0 => Edit::AddTags(vec!["候选".into()]),
                1 => Edit::RemoveTags(vec!["候选".into()]),
                _ => Edit::Tags(vec!["素材".into(), format!("分组{i}")]),
            };
            let mut reference = None;
            for k in [i % 2, 1 - i % 2] {
                let change = edit.clone();
                let start = Instant::now();
                if k == 0 {
                    old.apply(&ids, change).unwrap();
                    reference = Some((old.counts(), old.query(&q)));
                } else if !new
                    .apply_and_refresh(&ids, change, &q, &mut counts)
                    .unwrap()
                {
                    rows = new.query(&q);
                }
                samples[k].push(start.elapsed());
            }
            let (expected_counts, expected_rows) = reference.unwrap();
            assert_eq!(counts.as_ref(), Some(&expected_counts));
            assert_eq!(rows, expected_rows);
            assert!(
                ids.iter()
                    .all(|&id| old.assets[id].tags == new.assets[id].tags)
            );
        }
        for times in &mut samples {
            times.sort_unstable();
        }
        println!(
            "10 万项 · {label} · 编辑 {count} 项 · 写入与刷新中位数 全量 {:.2?} 当前 {:.2?}",
            samples[0][4], samples[1][4]
        );
    }
    assert_eq!(new.revision, 32 + 27);
}

#[test]
fn web_smart_folder_dates_sorting_and_undo_preserve_the_original_selection() {
    let temp = Temp::new();
    let mut lib = temp.library();
    let paths = [
        temp.image("海报 11.png", [1, 2, 3]),
        temp.image("海报 2.png", [1, 2, 4]),
        temp.image("海报 8.png", [1, 2, 5]),
    ];
    lib.import(&paths, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    let start = jiff::civil::date(2026, 9, 7)
        .at(0, 0, 0, 0)
        .to_zoned(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp()
        .as_millisecond() as u64;
    // Distinct timestamps and equal similarity scores reproduce a web snapshot.
    for (i, a) in lib.assets.iter_mut().enumerate() {
        a.created = start - 1 + i as u64;
        a.modified = start - 1;
        a.colors = vec!["#123456".parse().unwrap()];
    }
    let name = Query {
        sort: Sort::Name,
        descending: false,
        ..Default::default()
    };
    assert_eq!(lib.query(&name), [1, 2, 0]);
    assert_eq!(
        lib.query(&Query {
            similar: lib.assets[0].id.clone(),
            ..Default::default()
        }),
        [2, 1]
    );
    let folder = lib
        .create_folder_with_assets("父文件夹", "", &[0, 1, 2])
        .unwrap();
    let mut filters = Query {
        folder: folder.clone(),
        ..Default::default()
    }
    .filters();
    filters["rules"] = json!([{"field":"created","op":"on","value":"2026-09-07"},{"field":"rating","op":"exact","value":"0"}]);
    let id = lib.save_smart("当天", filters).unwrap();
    let q = Query {
        smart: id,
        ..Default::default()
    };
    assert_eq!(lib.query(&q), [2, 1]);
    let before = lib.assets[1].modified;
    lib.apply(&[1], Edit::Rating(3)).unwrap();
    assert_eq!(lib.query(&q), [2]);
    lib.undo().unwrap();
    assert_eq!(lib.assets[1].modified, before);
    lib.remove_folder(&folder).unwrap();
    assert!(lib.smart.is_empty());
    lib.undo().unwrap();
    assert_eq!(temp.library().query(&q), [2, 1]);
}

#[test]
fn annotations_are_independent_searchable_and_preserved_across_reopen_and_undo() {
    let temp = Temp::new();
    let mut lib = temp.one();
    let area = |id: &str, text: &str| json!({"id":id,"kind":"area","region":{"x":0.1,"y":0.4,"width":0.7,"height":0.5},"text":text});
    let first = area("a", "构图");
    let second = area("b", "强调色");
    lib.apply(&[0], Edit::AddMark(first.clone())).unwrap();
    let revision = lib.revision;
    let mut invalid = second.clone();
    invalid["region"]["width"] = json!(3.0);
    for bad in [
        invalid,
        area("a", "覆盖"),
        area("c", " "),
        json!({"kind":"time","id":"d","time":1,"text":"视频"}),
    ] {
        assert!(lib.apply(&[0], Edit::AddMark(bad)).is_err());
    }
    assert!(lib.apply(&[0, 0], Edit::AddMark(second.clone())).is_err());
    assert!(lib.apply(&[0], Edit::DeleteMark("missing".into())).is_err());
    assert_eq!(lib.revision, revision);
    assert_eq!(lib.assets[0].marks, std::slice::from_ref(&first));
    lib.apply(&[0], Edit::AddMark(second.clone())).unwrap();
    let query = Query {
        text: "强调色".into(),
        ..Default::default()
    };
    assert_eq!(lib.query(&query), [0]);
    lib.undo().unwrap();
    assert!(lib.query(&query).is_empty());
    lib.apply(&[0], Edit::AddMark(second.clone())).unwrap();
    let mut lib = temp.library();
    lib.apply(&[0], Edit::DeleteMark("a".into())).unwrap();
    assert_eq!(lib.assets[0].marks, std::slice::from_ref(&second));
    lib.undo().unwrap();
    assert_eq!(temp.library().assets[0].marks, [first, second]);
    lib.apply(&[0], Edit::Trash(true)).unwrap();
    assert!(lib.apply(&[0], Edit::DeleteMark("b".into())).is_err());
}

#[test]
fn a_failed_thumbnail_never_publishes_an_incomplete_batch() {
    let temp = Temp::new();
    let mut lib = temp.one();
    let paths = [
        temp.image("one.png", [8, 9, 10]),
        temp.image("two.png", [30, 40, 50]),
    ];
    let media = paths.each_ref().map(|path| {
        let id = format!("{:x}", Sha256::digest(fs::read(path).unwrap()));
        store::paths(&lib.root, &id, "png")
    });
    // A directory occupies the second thumbnail destination.
    fs::create_dir_all(&media[1].1).unwrap();
    let revision = lib.revision;
    let cancel = AtomicBool::new(false);
    assert!(lib.import(&paths, &cancel, |_, _| {}).is_err());
    assert_eq!(lib.revision, revision);
    assert_eq!(temp.library().assets.len(), 1);
    assert!(!media[0].0.exists() && !media[0].1.exists() && !media[1].0.exists());
    assert!(media[1].1.is_dir());
    fs::remove_dir(&media[1].1).unwrap();
    assert_eq!(lib.import(&paths, &cancel, |_, _| {}).unwrap().added, 2);
}

#[test]
fn web_coordinates_duration_and_future_fields_keep_every_fraction_bit() {
    let temp = Temp::new();
    let root = temp.one().root;
    let first = root.join("index/delta-0000000001.json");
    let mut saved: Value = serde_json::from_slice(&fs::read(&first).unwrap()).unwrap();
    let row = &mut saved["change"]["put"][0];
    let width = 0.23391808403862846_f64;
    let y = 0.11929824338321797_f64;
    let mark = json!({"id":"position","kind":"area","text":"检查位置","region":{"x":0.12,"y":y,"width":width,"height":0.41}});
    row["marks"] = json!([mark]);
    row["duration"] = json!(y);
    row["extraV1"] = json!({"fraction":width,"pair":[y,width]});
    fs::write(&first, serde_json::to_vec(&saved).unwrap()).unwrap();
    let mut reopened = Library::reopen(&root).unwrap();
    reopened
        .apply(&[0], Edit::DeleteMark("position".into()))
        .unwrap();
    reopened.undo().unwrap();
    let latest = Library::reopen(&root).unwrap();
    let a = &latest.assets[0];
    assert_eq!(a.marks, [mark]);
    assert_eq!(
        a.marks[0]["region"]["y"].as_f64().unwrap().to_bits(),
        y.to_bits()
    );
    assert_eq!(
        a.marks[0]["region"]["width"].as_f64().unwrap().to_bits(),
        width.to_bits()
    );
    assert_eq!(a.duration.to_bits(), y.to_bits());
    assert_eq!(
        a.extra["extraV1"],
        json!({"fraction":width,"pair":[y,width]})
    );
}

#[test]
fn only_new_validated_svg_files_render_the_original_and_legacy_svg_keeps_its_poster() {
    let temp = Temp::new();
    let mut lib = temp.library();
    let path = temp.0.join("静态图形.svg");
    let invalid = temp.0.join("含外链.svg");
    let input = r##"<svg xmlns="http://www.w3.org/2000/svg" width="900" height="600"><rect width="720" height="440" fill="#ff1100"/></svg>"##;
    fs::write(&path, input).unwrap();
    fs::write(
        &invalid,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="file:///omitted.png"/></svg>"#,
    )
    .unwrap();
    let token = std::sync::Arc::new(AtomicBool::new(false));
    let report = lib.import(&[path, invalid], &token, |_, _| {}).unwrap();
    assert_eq!((report.added, report.skipped), (1, 1));
    let mut lib = temp.library();
    assert!(!lib.entry(0).thumbnail_only());
    let (path, thumb) = lib.entry(0).paths_for(1280);
    let image = crate::decode::load(&path, thumb.as_deref(), 1280, &token).unwrap();
    assert_eq!(image.bgra.dimensions(), (900, 600));
    assert_eq!(fs::read_to_string(&path).unwrap(), input);
    lib.assets[0].extra.clear();
    assert!(lib.entry(0).thumbnail_only());
    let (path, thumb) = lib.entry(0).paths_for(1280);
    fs::remove_file(&path).unwrap();
    let poster = crate::decode::load(&path, thumb.as_deref(), 1280, &token).unwrap();
    assert_eq!(poster.bgra.width(), 512);
}

#[test]
fn natural_sort_handles_multiple_and_very_long_numbers_and_keeps_ties_stable() {
    let temp = Temp::new();
    let mut lib = temp.library();
    let names = [
        "图 11-5",
        "图 2-13",
        "图 ２-002",
        "图 2-2",
        "图 001-31",
        "图 1000000000000000000000-01",
    ];
    let paths: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| temp.image(&format!("{name}.png"), [i as u8, 20, 30]))
        .collect();
    lib.import(&paths, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    for item in &mut lib.assets {
        item.created = 73;
    }
    let mut q = Query {
        sort: Sort::Name,
        descending: false,
        ..Default::default()
    };
    assert_eq!(lib.query(&q), [4, 2, 3, 1, 0, 5]);
    q.descending = true;
    assert_eq!(lib.query(&q), [5, 0, 1, 2, 3, 4]);
    lib.assets[3].created = 74;
    assert_eq!(lib.query(&q), [5, 0, 1, 3, 2, 4]);
    lib.apply(&[0], Edit::Rename("图 1-1".into())).unwrap();
    assert_eq!(lib.query(&q), [5, 1, 3, 2, 4, 0]);
    // The very long title forces the allocation-free comparator.
    lib.apply(&[0], Edit::Rename(format!("图 0 {}", "长".repeat(2048))))
        .unwrap();
    assert_eq!(lib.query(&q), [5, 1, 3, 2, 4, 0]);
    q.descending = false;
    assert_eq!(lib.query(&q), [0, 4, 3, 2, 1, 5]);
}
