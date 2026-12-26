// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::organizer::{SmartFolder, index::TextIndex};
use std::time::{Duration, Instant};

mod counts;
mod paths;

fn catalog(count: usize) -> Library {
    let template: Asset = serde_json::from_value(json!({
        "id":"", "name":"", "ext":"jpg", "size":1, "width":1, "height":1,
        "created":0, "modified":0, "removed":0, "rating":0, "favorite":false,
        "tags":["旅行","夏天"], "folders":["f"], "note":"", "source":"",
        "colors":[], "fingerprint":"", "duration":0
    }))
    .unwrap();
    let assets: Vec<_> = (0..count)
        .map(|i| {
            let n = (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut a = template.clone();
            a.id = format!("{i:064x}");
            a.entry.title = format!("{} {}", ["山谷 2", "海报 １１", "山谷 002"][i % 3], n % 137);
            a.entry.favorite = i % 5 == 0;
            a.entry.width = 300 + (n % 41) as u32;
            a.entry.height = 200 + (n % 47) as u32;
            a.created = n % 79;
            a.modified = n % 103;
            a.size = n % 313;
            a.rating = (n % 6) as u8;
            a.fingerprint = format!("{n:016x}");
            if i % 13 != 0 {
                a.colors.push(format!("#{:06x}", n >> 40).parse().unwrap());
            }
            a
        })
        .collect();
    Library {
        root: Default::default(),
        name: String::new(),
        id: String::new(),
        revision: 0,
        text: TextIndex::build(&assets),
        assets,
        folders: vec![Folder {
            id: "f".into(),
            name: "旅行".into(),
            parent: String::new(),
            ..Default::default()
        }],
        smart: Vec::new(),
        undo: Default::default(),
    }
}

// The v1 field=name path normalized the title and extension in one call.
fn original_file_name(a: &Asset) -> String {
    normalize(&format!("{}.{}", a.entry.title, a.ext))
}

#[test]
fn smart_name_matches_v1_per_row_across_unicode_boundaries() {
    let cases = [
        ("", "png", false),
        ("  ", "jpg", false),
        ("  档案 · A", "mp4", true),
        ("画册\u{3000}", "jpg", false),
        ("Title\t", "png", false),
        ("x．", "jpg", false),
        ("αΣ", "jpg", false),
        ("ΟΣ\u{301}·", "mov", false),
        ("ΩΣ.Z", "jpeg", true),
        ("Α\u{34f}Σ。风", "gif", true),
        ("\u{1d6ba}Σ·1", "m4v", true),
        ("Cafe\u{301} 2", "webp", true),
        ("İＳＴＡＮＢＵＬ ２", "svg", false),
        ("行\n内换行", "png", true),
        ("A", "JPG", false),
        ("A", "ｐｎｇ", false),
    ];
    let mut lib = catalog(cases.len());
    for (a, (title, ext, _)) in lib.assets.iter_mut().zip(cases) {
        a.entry.title = title.into();
        a.ext = ext.into();
    }
    let index = TextIndex::build(&lib.assets);
    for (i, a) in lib.assets.iter().enumerate() {
        let name = index.file_name(i, a);
        assert_eq!(name, original_file_name(a), "{:?}", cases[i]);
        let borrowed = matches!(name, std::borrow::Cow::Borrowed(_));
        assert_eq!(borrowed, cases[i].2, "{:?}", cases[i]);
    }
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_smart_name -- --ignored --nocapture"]
fn benchmark_smart_name() {
    let mut lib = catalog(100_000);
    for (i, a) in lib.assets.iter_mut().enumerate() {
        a.created = i as u64;
        // 90% indexed, 10% with significant whitespace or a contextual sigma.
        a.entry.title.push_str(match i % 20 {
            0 => " ",
            1 => " ΟΣ",
            2..=10 => " · 作品集",
            _ => "",
        });
    }
    lib.text = TextIndex::build(&lib.assets);
    let text = "(山谷 OR 海报) -002 .jpg";
    let terms = Expression::compile(text).unwrap();
    let mut filters = Query::default().filters();
    filters["field"] = json!("name");
    filters["text"] = json!(text);
    lib.smart.push(SmartFolder {
        id: "one".into(),
        name: "名称".into(),
        filters,
        ..Default::default()
    });
    let expected = lib.query(&Query {
        smart: "one".into(),
        descending: false,
        ..Default::default()
    });
    assert_eq!(expected.len(), 66_667);
    let mut samples: [Vec<Duration>; 2] = Default::default();
    for turn in 0..9 {
        for k in [turn % 2, 1 - turn % 2] {
            // Time only the name predicate, checking every matching ID against
            // a complete smart-folder query outside the timed section.
            let start = Instant::now();
            let rows: Vec<_> = lib
                .assets
                .iter()
                .enumerate()
                .filter_map(|(i, a)| {
                    let found = if k == 0 {
                        terms.matches(&original_file_name(a))
                    } else {
                        terms.matches(&lib.text.file_name(i, a))
                    };
                    found.then_some(i)
                })
                .collect();
            samples[k].push(start.elapsed());
            assert_eq!(rows, expected);
        }
    }
    for times in &mut samples {
        times.sort_unstable();
    }
    println!(
        "10 万项 · {} 条相同结果，名称条件 9 轮交替中位数 原实现 {:.2?} 当前 {:.2?}",
        expected.len(),
        samples[0][4],
        samples[1][4]
    );
}

// The original implementation sorted the entire matching catalog and then
// performed a second, stable sort by visual score. Keep it only as an oracle.
fn full_sort(lib: &Library, q: &Query) -> Vec<usize> {
    let mut rows = lib.query(&Query {
        similar: String::new(),
        ..q.clone()
    });
    if let Some(seed) = lib.assets.iter().find(|a| a.id == q.similar) {
        let hash = |a: &Asset| u64::from_str_radix(&a.fingerprint, 16).unwrap();
        let color = |a: &Asset| a.colors.first().and_then(|v| rgb(v));
        let (bits, first) = (hash(seed), color(seed));
        rows.retain(|&i| lib.assets[i].id != q.similar);
        rows.sort_by_cached_key(|&i| {
            let row = &lib.assets[i];
            let d = first
                .zip(color(row))
                .map_or(20.0, |(x, y)| distance(x, y).sqrt());
            (((bits ^ hash(row)).count_ones() as f32) + d * 0.4).to_bits()
        });
        rows.truncate(100);
    }
    rows
}

#[test]
fn similar_matches_stable_full_sort_including_ties_across_the_cutoff() {
    let mut lib = catalog(4096);
    for (i, a) in lib.assets.iter_mut().enumerate() {
        if i % 3 == 0 {
            a.removed = 1 + (i % 83) as u64;
        }
    }
    for tied in [false, true] {
        if tied {
            for a in &mut lib.assets {
                a.fingerprint = "0".repeat(16);
                a.colors.clear();
            }
        }
        for sort in [
            Sort::Created,
            Sort::Modified,
            Sort::Name,
            Sort::Size,
            Sort::Rating,
            Sort::Area,
        ] {
            for descending in [true, false] {
                for trash in [false, true] {
                    let q = Query {
                        similar: lib.assets[if trash { 3 } else { 1 }].id.clone(),
                        sort,
                        descending,
                        trash,
                        ..Default::default()
                    };
                    assert_eq!(lib.query(&q), full_sort(&lib, &q), "{q:?}, tied={tied}");
                }
            }
        }
    }
}

#[test]
fn similar_respects_smart_filters_explicit_seed_and_missing_seed() {
    let mut lib = catalog(1024);
    let mut base = Query {
        similar: lib.assets[0].id.clone(),
        text: "山谷".into(),
        rating: 2,
        ..Default::default()
    };
    lib.smart.push(SmartFolder {
        id: "one".into(),
        name: "收藏夹".into(),
        filters: base.filters(),
        ..Default::default()
    });
    let mut q = Query {
        smart: "one".into(),
        ..Default::default()
    };
    assert_eq!(lib.query(&q), full_sort(&lib, &base));
    for id in [lib.assets[7].id.clone(), "f".repeat(64)] {
        q.similar.clone_from(&id);
        base.similar = id;
        assert_eq!(lib.query(&q), full_sort(&lib, &base));
    }
}

#[test]
fn similar_handles_empty_short_and_exactly_full_results() {
    for n in [0, 1, 2, 100, 101, 102] {
        let lib = catalog(n);
        let q = Query {
            similar: "0".repeat(64),
            ..Default::default()
        };
        assert_eq!(lib.query(&q), full_sort(&lib, &q));
    }
}

#[test]
fn similar_omits_the_seed_id_even_when_repeated_outside_the_first_batch() {
    let mut lib = catalog(2048);
    let q = Query {
        similar: lib.assets[17].id.clone(),
        ..Default::default()
    };
    lib.assets[2019] = lib.assets[17].clone();
    assert_eq!(lib.query(&q), full_sort(&lib, &q));
}

#[test]
fn rating_and_favorite_refresh_keeps_only_independent_results() {
    let mut lib = catalog(200);
    lib.assets[0].removed = 1;
    lib.assets[1].created = now() - 8 * DAY;
    lib.assets[2].created = now();
    let mut counts = lib.counts();
    counts.recent += 1; // The last refresh included a now-expired row.
    let base = Query {
        text: "山谷 OR 海报".into(),
        tags: vec!["夏天".into()],
        folder: "f".into(),
        ext: "jpg".into(),
        shape: "landscape".into(),
        ..Default::default()
    };
    for sort in [Sort::Created, Sort::Name, Sort::Size, Sort::Area] {
        for descending in [false, true] {
            for trash in [false, true] {
                let q = Query {
                    sort,
                    descending,
                    trash,
                    ..base.clone()
                };
                let before = lib.query(&q);
                assert!(!before.is_empty());
                for a in &mut lib.assets {
                    a.entry.favorite ^= true;
                    a.rating = 5 - a.rating;
                    a.modified = now();
                }
                assert!(lib.refresh_rating_or_favorite(&q, &mut counts));
                assert_eq!(counts, lib.counts());
                assert_eq!(lib.query(&q), before);
            }
        }
    }
    for q in [
        Query {
            favorite: true,
            ..base.clone()
        },
        Query {
            rating: 4,
            ..base.clone()
        },
        Query {
            recent: true,
            ..base.clone()
        },
        Query {
            sort: Sort::Modified,
            ..base.clone()
        },
        Query {
            sort: Sort::Rating,
            ..base.clone()
        },
        Query {
            smart: "date".into(),
            ..base.clone()
        },
        Query {
            similar: lib.assets[0].id.clone(),
            ..base.clone()
        },
        Query {
            folder: "gone".into(),
            ..base
        },
    ] {
        assert!(!lib.refresh_rating_or_favorite(&q, &mut counts), "{q:?}");
        assert_eq!(counts, lib.counts());
    }
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_rating_refresh -- --ignored --nocapture"]
fn benchmark_rating_refresh() {
    let mut lib = catalog(100_000);
    for (i, a) in lib.assets.iter_mut().enumerate() {
        a.created = i as u64;
    }
    let mut counts = lib.counts();
    for sort in [Sort::Created, Sort::Name, Sort::Rating] {
        let q = Query {
            sort,
            ..Default::default()
        };
        let mut rows = lib.query(&q);
        let mut samples: [Vec<Duration>; 2] = Default::default();
        for i in 0..9 {
            // Time only the refresh after commit, excluding disk I/O and painting.
            let a = &mut lib.assets[50_000 + i];
            a.entry.favorite ^= true;
            a.rating = 5 - a.rating;
            a.modified = now();
            let mut expected = None;
            for k in [i % 2, 1 - i % 2] {
                let start = Instant::now();
                if k == 0 {
                    expected = Some((lib.counts(), lib.query(&q)));
                } else if !lib.refresh_rating_or_favorite(&q, &mut counts) {
                    rows = lib.query(&q);
                }
                samples[k].push(start.elapsed());
            }
            let (expected_counts, expected_rows) = expected.unwrap();
            assert_eq!(counts, expected_counts);
            assert_eq!(rows, expected_rows);
        }
        for times in &mut samples {
            times.sort_unstable();
        }
        println!(
            "10 万项 {sort:?} 提交后计数与查询中位数 全量刷新 {:.2?} 当前实现 {:.2?}",
            samples[0][4], samples[1][4]
        );
    }
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_similar -- --ignored --nocapture"]
fn benchmark_similar() {
    let mut lib = catalog(100_000);
    for tied in [false, true] {
        if tied {
            for a in &mut lib.assets {
                a.fingerprint = "0".repeat(16);
                a.colors.clear();
            }
        }
        for sort in [Sort::Created, Sort::Name] {
            let q = Query {
                sort,
                similar: lib.assets[50_000].id.clone(),
                ..Default::default()
            };
            let mut samples: [Vec<Duration>; 2] = Default::default();
            let expected = full_sort(&lib, &q);
            for i in 0..9 {
                for k in [i % 2, 1 - i % 2] {
                    let start = Instant::now();
                    let rows = if k == 0 {
                        full_sort(&lib, &q)
                    } else {
                        lib.query(&q)
                    };
                    samples[k].push(start.elapsed());
                    assert_eq!(rows, expected);
                }
            }
            for times in &mut samples {
                times.sort_unstable();
            }
            println!(
                "10 万项 {sort:?} 同分={tied} 全量排序 {:.2?} 当前实现 {:.2?}",
                samples[0][4], samples[1][4]
            );
        }
    }
}

// Keep the old numeric comparator independent of the production query path.
fn metadata_key(a: &Asset, q: &Query) -> (u64, u64) {
    let value = match q.sort {
        Sort::Created if q.trash => a.removed,
        Sort::Created => a.created,
        Sort::Modified => a.modified,
        Sort::Size => a.size,
        Sort::Rating => a.rating.into(),
        Sort::Area => u64::from(a.entry.width) * u64::from(a.entry.height),
        Sort::Name => unreachable!(),
    };
    (if q.descending { !value } else { value }, !a.created)
}

#[test]
fn numeric_order_preserves_catalog_ties_at_both_thresholds() {
    for n in [0, 1, 1_023, 1_024, 1_025, crate::model::MAX_ITEMS + 1] {
        for group in [1, 4, usize::MAX] {
            let descending = |i: usize| (!(i / group) as u64, 0);
            let mut ids: Vec<_> = (0..n).collect();
            let mut expected = ids.clone();
            expected.sort_by_key(|&i| descending(i));
            sort_metadata(&mut ids, descending);
            assert_eq!(ids, expected);
            // A second pass over an already sorted slice must be a no-op.
            sort_metadata(&mut ids, descending);
            assert_eq!(ids, expected);
        }
    }
}

#[test]
fn numeric_queries_match_stable_sort_with_extremes_and_trash() {
    let mut lib = catalog(4_096);
    for (i, a) in lib.assets.iter_mut().enumerate() {
        if i % 8 < 2 {
            a.entry.width = u32::MAX;
            a.entry.height = u32::MAX;
            a.created = u64::MAX;
            a.size = u64::MAX;
            a.modified = 0;
        }
        if i % 2 != 0 {
            a.removed = u64::MAX - (i % 5) as u64;
        }
    }
    for sort in [
        Sort::Created,
        Sort::Modified,
        Sort::Size,
        Sort::Rating,
        Sort::Area,
    ] {
        for descending in [false, true] {
            for trash in [false, true] {
                let q = Query {
                    sort,
                    descending,
                    trash,
                    ..Default::default()
                };
                let mut expected: Vec<_> = (0..lib.assets.len())
                    .filter(|&i| (lib.assets[i].removed != 0) == trash)
                    .collect();
                expected.sort_by_key(|&i| metadata_key(&lib.assets[i], &q));
                assert_eq!(lib.query(&q), expected, "{q:?}");
            }
        }
    }
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_metadata_sort -- --ignored --nocapture"]
fn benchmark_metadata_sort() {
    let mut lib = catalog(100_000);
    for (i, a) in lib.assets.iter_mut().enumerate() {
        // Strictly increasing creation times exercise default reverse order.
        // File sizes vary, with repeated ratings and modification timestamps.
        a.created = i as u64;
        a.size = a.created.wrapping_mul(0x9e37_79b9_7f4a_7c15) % 9_000_000;
    }
    for (sort, descending, favorite) in [
        (Sort::Created, true, false),
        (Sort::Created, false, false),
        (Sort::Modified, true, false),
        (Sort::Size, true, false),
        (Sort::Rating, true, false),
        (Sort::Area, true, false),
        (Sort::Size, true, true),
    ] {
        let q = Query {
            sort,
            descending,
            favorite,
            ..Default::default()
        };
        let key = |i: usize| metadata_key(&lib.assets[i], &q);
        let matches: Vec<_> = (0..lib.assets.len())
            .filter(|&i| !favorite || lib.assets[i].entry.favorite)
            .collect();
        let expected = lib.query(&q);
        let mut samples: [Vec<Duration>; 2] = Default::default();
        for turn in 0..9 {
            for k in [turn % 2, 1 - turn % 2] {
                // Only time the sorting stage. Verify the entire visible order
                // against a real query outside the measurement window.
                let mut ids = matches.clone();
                let start = Instant::now();
                if k == 0 {
                    ids.sort_by_key(|&i| key(i));
                } else {
                    sort_metadata(&mut ids, key);
                }
                samples[k].push(start.elapsed());
                assert_eq!(ids, expected);
            }
        }
        for times in &mut samples {
            times.sort_unstable();
        }
        println!(
            "10 万项 · {} 条结果 {sort:?} 降序={descending} 排序中位数 原实现 {:.2?} 当前 {:.2?}",
            matches.len(),
            samples[0][4],
            samples[1][4]
        );
    }
}
