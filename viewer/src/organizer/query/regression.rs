// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::organizer::{SmartFolder, index::TextIndex};
use std::time::{Duration, Instant};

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
                a.colors.push(format!("#{:06x}", n >> 40));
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
        }],
        smart: Vec::new(),
        undo: Default::default(),
    }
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
