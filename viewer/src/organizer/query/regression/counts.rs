// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

// The old per-row, per-ancestor implementation is the reference for both
// correctness and timing. It stays out of the application build.
fn original(lib: &Library) -> Counts {
    let mut counts = Counts::default();
    let parents: HashMap<_, _> = lib
        .folders
        .iter()
        .map(|f| (f.id.as_str(), f.parent.as_str()))
        .collect();
    let mut seen = HashSet::new();
    let mut tags: HashMap<&str, (usize, usize)> = HashMap::new();
    let mut folders: HashMap<&str, usize> = HashMap::new();
    let since = now().saturating_sub(7 * DAY);
    for a in &lib.assets {
        if a.removed != 0 {
            counts.trash += 1;
            continue;
        }
        counts.all += 1;
        counts.favorite += usize::from(a.entry.favorite);
        counts.recent += usize::from(a.created >= since);
        counts.untagged += usize::from(a.tags.is_empty());
        counts.unfiled += usize::from(a.folders.is_empty());
        for tag in &a.tags {
            // The one-based live row number lets us count each spelling
            // once per asset without allocating a set for every row.
            let (count, last) = tags.entry(tag).or_default();
            if *last != counts.all {
                *last = counts.all;
                *count += 1;
            }
        }
        seen.clear();
        for folder in &a.folders {
            let mut id = folder.as_str();
            while !id.is_empty() && (a.folders.len() == 1 || seen.insert(id)) {
                *folders.entry(id).or_default() += 1;
                id = parents.get(id).copied().unwrap_or_default();
            }
        }
    }
    counts.tags = tags
        .into_iter()
        .map(|(k, (count, _))| (k.to_owned(), count))
        .collect();
    counts.folders = folders
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
    counts
}

fn folder(id: &str, parent: &str) -> Folder {
    Folder {
        id: id.into(),
        parent: parent.into(),
        name: "同名".into(),
        ..Default::default()
    }
}

#[test]
fn counts_preserve_exact_ids_legacy_references_and_sparse_results() {
    let mut lib = catalog(8);
    lib.folders = vec![
        folder("L", "root"),
        folder("l", "root"),
        folder("leaf", "L"),
        folder("root", ""),
        folder("orphan", "missing"),
        folder("trash", ""),
        folder("unused", ""),
    ];
    let rows: [&[&str]; 8] = [
        &["L", "L", "root", "l", "leaf", "missing", "Missing", ""],
        &["L"],
        &["leaf"],
        &["l", "root"],
        &[""],
        &[],
        &["orphan"],
        &["trash"],
    ];
    for (a, ids) in lib.assets.iter_mut().zip(rows) {
        a.folders = ids.iter().map(|&id| id.into()).collect();
        a.tags = ["Alpha", "Alpha", "alpha"].map(String::from).into();
    }
    lib.assets[7].removed = 1;
    let counts = lib.counts();
    assert_eq!(counts, original(&lib));
    assert_eq!((counts.unfiled, counts.trash), (1, 1));
    assert_eq!(counts.tags["Alpha"], 7);
    assert_eq!(counts.folders["root"], 4);
    assert_eq!(counts.folders["L"], 3);
    assert_eq!(counts.folders["l"], 2);
    assert_eq!(counts.folders["missing"], 2);
    assert_eq!(counts.folders["Missing"], 1);
    for absent in ["", "trash", "unused"] {
        assert!(!counts.folders.contains_key(absent));
    }
    // The loader rejects duplicate folder definitions. An in-memory catalog
    // still resolves a repeated ID by the last definition, as before.
    lib.folders.push(folder("leaf", "l"));
    assert_eq!(lib.counts(), original(&lib));
}

#[test]
fn shuffled_forests_match_the_old_counts_and_sidebar_queries() {
    let mut state = 0x9748_51ca_u64;
    let mut next = |limit: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as usize % limit
    };
    let mut lib = catalog(96);
    for n in 0..40 {
        lib.folders.clear();
        for i in 0..n {
            let parent = next(i + 1);
            let parent = if parent == i {
                String::new()
            } else {
                parent.to_string()
            };
            lib.folders.push(folder(&i.to_string(), &parent));
        }
        for i in (1..n).rev() {
            lib.folders.swap(i, next(i + 1));
        }
        for a in &mut lib.assets {
            a.removed = u64::from(next(6) == 0);
            a.folders = (0..next(6)).map(|_| next(n + 2).to_string()).collect();
        }
        let counts = lib.counts();
        assert_eq!(counts, original(&lib), "n={n}");
        for f in &lib.folders {
            let q = Query {
                folder: f.id.clone(),
                ..Default::default()
            };
            assert_eq!(
                counts.folders.get(&f.id).copied().unwrap_or_default(),
                lib.query(&q).len()
            );
        }
    }
}

#[test]
fn deep_chains_count_single_and_shared_assets_without_recursion() {
    let mut lib = catalog(3);
    lib.folders = (1..=20_000)
        .rev()
        .map(|i| folder(&i.to_string(), &(i - 1).to_string()))
        .collect();
    lib.folders.push(folder("0", ""));
    lib.assets[0].folders = vec!["20000".into()];
    lib.assets[1].folders = vec!["10000".into(), "20000".into()];
    lib.assets[2].folders = vec!["10000".into()];
    let counts = lib.counts();
    assert_eq!(counts.folders.len(), 20_001);
    assert_eq!(counts.folders["0"], 3);
    assert_eq!(counts.folders["10000"], 3);
    assert_eq!(counts.folders["10001"], 2);
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_folder_counts -- --ignored --nocapture"]
fn benchmark_folder_counts() {
    let mut lib = catalog(100_000);
    let id = |i: usize| format!("00000000-0000-4000-a000-{i:012x}");
    // Each leaf is below the same chain. Multi-folder rows include two
    // siblings, their direct parent and one repeated leaf.
    for (label, depth, leaves, shared) in [
        ("浅层", 0, 32, false),
        ("大量叶子", 1, 20_000, false),
        ("深层", 63, 1, false),
        ("多重归属", 23, 256, true),
    ] {
        lib.folders.clear();
        let mut parent = String::new();
        for i in 0..depth {
            let next = id(i);
            lib.folders.push(folder(&next, &parent));
            parent = next;
        }
        let leaf = |i: usize| id(depth + i % leaves);
        lib.folders
            .extend((0..leaves).map(|i| folder(&leaf(i), &parent)));
        for (i, a) in lib.assets.iter_mut().enumerate() {
            a.folders = if shared {
                vec![leaf(i), leaf(i + 1), parent.clone(), leaf(i)]
            } else {
                vec![leaf(i)]
            };
        }
        let mut samples: [Vec<Duration>; 2] = Default::default();
        for turn in 0..5 {
            let mut results: [Counts; 2] = Default::default();
            for k in [turn % 2, 1 - turn % 2] {
                let start = Instant::now();
                let counts = if k == 0 { original(&lib) } else { lib.counts() };
                samples[k].push(start.elapsed());
                results[k] = counts;
            }
            assert_eq!(results[0], results[1]);
        }
        for times in &mut samples {
            times.sort_unstable();
        }
        println!(
            "10 万项 {label}（{depth} 层上级，{leaves} 个叶子）完整计数 5 轮中位数 旧版 {:.2?} 当前 {:.2?}",
            samples[0][2], samples[1][2]
        );
    }
}
