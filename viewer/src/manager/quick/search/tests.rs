// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use qitu_view::organizer::SmartFolder;

enum Before {
    Folder(FolderRef),
    Tag(String),
}

// Independent baseline: the previous picker built every matching target even
// if the list only painted a handful of rows.
fn before(menu: Menu, catalog: &Catalog, counts: &Counts, text: &str) -> Vec<Before> {
    let lib = catalog.library();
    let text = text.trim().to_lowercase();
    let matches = |s: &str| text.is_empty() || s.to_lowercase().contains(&text);
    let mut rows = Vec::new();
    let mut matched_depth = None;
    for row in &catalog.folders {
        if matched_depth.is_none_or(|depth| row.depth <= depth) {
            matched_depth = matches(&lib.folders[row.index].name).then_some(row.depth);
        }
        if matched_depth.is_some() {
            rows.push(Before::Folder(FolderRef::Folder(row.index)));
        }
    }
    if menu == Menu::Quick {
        for (i, item) in lib.smart.iter().enumerate() {
            if matches(&item.name) {
                rows.push(Before::Folder(FolderRef::Smart(i)));
            }
        }
        rows.extend(
            counts
                .tags
                .keys()
                .filter(|s| matches(s))
                .cloned()
                .map(Before::Tag),
        );
    }
    rows
}

fn compare(search: &Search, catalog: &Catalog, counts: &Counts, old: &[Before], i: usize) {
    let (_, target) = search.row(i, catalog, counts).unwrap();
    match (&old[i], target) {
        (Before::Folder(old), Target::Folder(folder, id)) => {
            assert!(folder == *old);
            assert_eq!(id, old.info(catalog.library()).0);
        }
        (Before::Tag(name), Target::Tag(tag)) => assert_eq!(tag, name.as_str()),
        _ => panic!("different row type at {i}"),
    }
}

fn catalog(lib: Library) -> Catalog {
    Catalog {
        folders: folder_rows(&lib.folders),
        library: Some(lib),
        ..Default::default()
    }
}

#[test]
fn indexed_rows_follow_original_order_and_spelling_after_refinements_and_gaps() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.folders = [
        ("leaf", "a", "海报"),
        ("a", "", "AB"),
        ("b", "", "其他"),
        ("sub", "b", "中间"),
        ("hidden", "sub", "AX"),
        ("upper", "", "İstanbul"),
    ]
    .into_iter()
    .map(|(id, parent, name)| Folder {
        id: id.into(),
        parent: parent.into(),
        name: name.into(),
        ..Default::default()
    })
    .collect();
    lib.smart = vec![SmartFolder {
        id: "smart".into(),
        name: "Project A".into(),
        ..Default::default()
    }];
    let catalog = catalog(lib);
    let mut counts = Counts::default();
    for name in [
        "Alpha",
        "alpha",
        "ＡＬＰＨＡ",
        "ΟΣ",
        "ΟΣΑ",
        "İstanbul",
        "海报 Print",
        "SprÏng",
        "a\0b",
    ] {
        counts.tags.insert(name.into(), 1);
    }
    for i in 0..(STRIDE * 3 + 3) {
        counts.tags.insert(format!("素材灵感{i:05}"), 1);
    }
    for menu in [Menu::Quick, Menu::Assign] {
        let mut search = Search::new(menu, &catalog, &counts);
        assert!(search.keys.is_none() && search.hits.capacity() == 0);
        if menu == Menu::Assign {
            assert!(search.anchors.is_empty());
        }
        for text in [
            "",
            "a",
            "AB",
            "a",
            " Alpha ",
            "ALPH",
            "ａｌ",
            "海",
            "海报",
            "报 print",
            "ΟΣ",
            "οσ",
            "ος",
            "İ",
            "i\u{307}",
            "Ï",
            "\0",
            "素材",
            "素材灵感00",
            "99",
            "找不到",
            "",
            "  ",
        ] {
            search.filter(&catalog, &counts, text);
            let old = before(menu, &catalog, &counts, text);
            assert_eq!(search.len(), old.len(), "{text}");
            for i in 0..old.len() {
                compare(&search, &catalog, &counts, &old, i);
            }
            assert!(search.row(old.len(), &catalog, &counts).is_none());
        }
    }
}

#[test]
fn moving_the_cursor_and_reopening_after_undo_or_a_switch_never_reuse_old_hits() {
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.smart.clear();
    for i in 0..9 {
        lib.create_folder(&format!("原片 {i}"), "").unwrap();
    }
    let id = lib.create_folder("另一个目录", "").unwrap();
    let mut catalog = catalog(lib);
    let counts = Counts::default();
    let mut search = Search::new(Menu::Assign, &catalog, &counts);
    search.filter(&catalog, &counts, "原片");
    assert_eq!(search.len(), 9);
    let mut quick = Quick {
        rows: Some(Box::new(search)),
        ..Default::default()
    };
    assert!(quick.step("pagedown"));
    assert_eq!(quick.index, 7);
    assert!(quick.step("pagedown"));
    assert_eq!(quick.index, 8);
    assert!(quick.step("up"));
    assert_eq!(quick.index, 7);
    assert!(!quick.step("enter"));
    let rows = quick.rows.as_mut().unwrap();
    rows.filter(&catalog, &counts, "找不到");
    assert_eq!(rows.len(), 0);
    assert!(!quick.step("down"));

    let prior = Search::new(Menu::Quick, &catalog, &counts);
    let lib = catalog.library.as_mut().unwrap();
    lib.undo().unwrap();
    assert!(lib.folders.iter().all(|f| f.id != id));
    catalog.folders = folder_rows(&lib.folders);
    assert!(!prior.current(Menu::Quick, &catalog, &counts));
    let reopened = Search::new(Menu::Quick, &catalog, &counts);
    assert!(reopened.current(Menu::Quick, &catalog, &counts));
    catalog.session += 1;
    assert!(!reopened.current(Menu::Quick, &catalog, &counts));
}

// Capacity of result buffers only, excluding the common catalog, GPUI and
// allocator overhead. Count even short inline anchor strings conservatively.
fn buffers(s: &Search) -> usize {
    let keys = s.keys.as_ref().map_or(0, |k| {
        k.text.capacity() + k.offsets.capacity() * size_of::<usize>()
    });
    keys + s.hits.capacity() * size_of::<usize>()
        + s.query.capacity()
        + s.anchors.capacity() * size_of::<SharedString>()
        + s.anchors.iter().map(|s| s.len()).sum::<usize>()
}

#[test]
#[ignore = "cargo test --release --locked --bin Qitu benchmark_quick_picker -- --ignored --test-threads=1 --nocapture"]
fn benchmark_quick_picker() {
    use std::hint::black_box;
    let (mut lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    lib.smart.clear();
    lib.folders = (0..20_000)
        .map(|i| Folder {
            id: i.to_string(),
            name: format!("目录 {i}"),
            ..Default::default()
        })
        .collect();
    let catalog = catalog(lib);
    for prefix in ["A", "素材灵感", "素材灵感/第 42 号方案/海报-PRO-"] {
        let counts = Counts {
            tags: (0..100_000)
                .map(|i| (format!("{prefix}{i:05}"), 1))
                .collect(),
            ..Default::default()
        };
        let input = [
            "",
            prefix,
            &format!("{prefix}9"),
            &format!("{prefix}9999"),
            &format!("{prefix}99999"),
            "",
        ];
        let mut samples: [[Vec<Duration>; 5]; 2] = Default::default();
        let mut sizes = [[0; 2]; 2];
        for round in 0..9 {
            for kind in [round % 2, 1 - round % 2] {
                let mut result = Vec::new();
                let mut search = None;
                let mut elapsed = [Duration::ZERO; 5];
                for (step, text) in input.iter().enumerate() {
                    let start = Instant::now();
                    let len = if kind == 0 {
                        result = before(Menu::Quick, &catalog, &counts, black_box(text));
                        black_box(&result).len()
                    } else {
                        let rows = search
                            .get_or_insert_with(|| Search::new(Menu::Quick, &catalog, &counts));
                        rows.filter(&catalog, &counts, black_box(text));
                        black_box(rows).len()
                    };
                    let duration = start.elapsed();
                    elapsed[match step {
                        0 => 0,
                        1 => 1,
                        5 => 3,
                        _ => 2,
                    }] += duration;
                    elapsed[4] += duration;
                    assert_eq!(len, [120_000, 100_000, 10_000, 10, 1, 120_000][step]);
                    if round == 0 && step < 2 {
                        sizes[kind][step] = if let Some(rows) = &search {
                            buffers(rows)
                        } else {
                            result.capacity() * size_of::<Before>()
                                + result
                                    .iter()
                                    .map(|row| match row {
                                        Before::Folder(_) => 0,
                                        Before::Tag(tag) => tag.capacity(),
                                    })
                                    .sum::<usize>()
                        };
                    }
                }
                for (stage, duration) in samples[kind].iter_mut().zip(elapsed) {
                    stage.push(duration);
                }
            }
        }
        for (kind, times) in samples.into_iter().enumerate() {
            let [open, first, refine, clear, total] = times.map(|mut t| {
                t.sort_unstable();
                t[4]
            });
            println!(
                "20k folders + 100k {prefix:?} tags {} medians: open {open:.2?}, first filter {first:.2?}, 3 refinements {refine:.2?}, clear {clear:.2?}, total {total:.2?}. Result buffers after open / first filter: {:?} B",
                ["before", "indexed"][kind],
                sizes[kind]
            );
        }
    }
}
