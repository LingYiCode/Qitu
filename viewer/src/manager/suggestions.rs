// SPDX-License-Identifier: AGPL-3.0-only
//! Keep a short list of popular tags and only the current completion results.
//! The catalog's own counts remain the source of truth.
use gpui::{ScrollHandle, SharedString};
use icu_normalizer::ComposingNormalizer;
use std::{
    cell::OnceCell,
    cmp::Reverse,
    collections::{BTreeMap, HashSet},
};

pub(super) const SEPARATORS: [char; 4] = [',', '，', ';', '；'];
const SHOWN: usize = 5;
const POPULAR: usize = 24;

// Match the organizer's tag deduplication, but keep the saved spelling for display.
pub(super) fn key(name: &str) -> String {
    // ASCII and the basic unified Han block are unchanged by NFKC. Other
    // scripts, compatibility ideographs and combining marks use the full path.
    if name.is_ascii()
        || name
            .chars()
            .all(|c| c.is_ascii() || matches!(c, '\u{4e00}'..='\u{9fff}'))
    {
        return name.trim().to_ascii_lowercase();
    }
    ComposingNormalizer::new_nfkc()
        .normalize(name)
        .trim()
        .to_lowercase()
}

pub(super) fn fragment(text: &str) -> &str {
    text.rsplit(SEPARATORS)
        .next()
        .unwrap_or_default()
        .trim_start()
}

fn common<'a>(mut rows: impl Iterator<Item = &'a [String]>) -> HashSet<String> {
    let first = rows.next().unwrap_or_default();
    let mut owned: HashSet<_> = first.iter().map(|s| key(s)).collect();
    for row in rows {
        if owned.is_empty() {
            break;
        }
        // A partial match can still fill in the missing items of a batch.
        if first == row {
            continue;
        }
        if owned.len() > 8 && row.len() > 8 {
            let keys: HashSet<_> = row.iter().map(|s| key(s)).collect();
            owned.retain(|k| keys.contains(k));
        } else {
            owned.retain(|k| row.iter().any(|tag| tag == k || key(tag) == *k));
        }
    }
    owned
}

fn safe_in_line(name: &str) -> bool {
    !name.contains(SEPARATORS) && !name.contains(['\r', '\n', '\t', '\u{2028}', '\u{2029}'])
}

struct Match<'a> {
    name: &'a str,
    key: String,
    count: usize,
    prefix: bool,
}

impl Match<'_> {
    fn rank(&self) -> (bool, Reverse<usize>, &str) {
        (!self.prefix, Reverse(self.count), self.name)
    }
}

fn top(
    tags: &BTreeMap<String, usize>,
    query: &str,
    skip: impl Fn(&str, &str) -> bool,
    limit: usize,
) -> Vec<SharedString> {
    let mut best: Vec<Match> = Vec::with_capacity(limit);
    for (name, &count) in tags {
        // The map is already in name order. A later tie can't outrank a
        // prefix match (all names match an empty prefix).
        if count == 0
            || best.len() == limit && best.last().is_some_and(|m| m.prefix && m.count >= count)
        {
            continue;
        }
        let k = key(name);
        if k.is_empty() || name.trim() != name || !k.contains(query) || skip(name, &k) {
            continue;
        }
        let candidate = Match {
            name,
            prefix: k.starts_with(query),
            key: k,
            count,
        };
        let pos = best.partition_point(|m| m.rank() < candidate.rank());
        if pos == limit || best[..pos].iter().any(|m| m.key == candidate.key) {
            continue;
        }
        if let Some(duplicate) = best[pos..].iter().position(|m| m.key == candidate.key) {
            best.remove(pos + duplicate);
        } else if best.len() == limit {
            best.pop();
        }
        best.insert(pos, candidate);
    }
    best.into_iter()
        .map(|m| SharedString::from(m.name.to_owned()))
        .collect()
}

#[derive(Default)]
pub(super) struct Suggestions {
    paths: OnceCell<bool>,
    popular: Option<Vec<SharedString>>,
    owned: Option<HashSet<String>>,
    matches: Option<Vec<SharedString>>,
    pub(super) scroll: ScrollHandle,
    pub(super) draft_hint: Option<&'static str>,
}

impl Suggestions {
    // Same lifetime as the popular tags: reset on tag edits, trash, undo
    // and library replacement, but not while hovering or changing a selection.
    pub(super) fn has_paths(&self, counts: &super::Counts) -> bool {
        *self.paths.get_or_init(|| counts.has_tag_paths())
    }

    pub(super) fn selection_changed(&mut self) {
        self.owned = None;
        self.invalidate();
    }

    pub(super) fn invalidate(&mut self) {
        self.matches = None;
        self.draft_hint = None;
        self.scroll.set_offset(Default::default());
    }

    pub(super) fn list<'a>(
        &mut self,
        tags: &BTreeMap<String, usize>,
        selected: impl Iterator<Item = &'a [String]>,
        draft: &str,
    ) -> &[SharedString] {
        let is_new = self.matches.is_none();
        let matches = self.matches.get_or_insert_with(|| {
            // Batch edits may span the entire library. Reuse only small tag
            // intersections while the user types, never a per-asset index.
            let owned = self.owned.get_or_insert_with(|| common(selected));
            let entered: HashSet<_> = draft
                .split(SEPARATORS)
                .map(key)
                .filter(|s| !s.is_empty())
                .collect();
            self.draft_hint = if entered.is_empty() {
                None
            } else if entered.is_subset(owned) {
                Some("所选素材已有这些标签")
            } else {
                Some("按回车添加标签")
            };
            let query = key(fragment(draft));
            let skip = |name: &str, k: &str| {
                owned.contains(k) || entered.contains(k) || !draft.is_empty() && !safe_in_line(name)
            };
            if query.is_empty() {
                let popular = self
                    .popular
                    .get_or_insert_with(|| top(tags, "", |_, _| false, POPULAR));
                let hits: Vec<_> = popular
                    .iter()
                    .filter(|s| !skip(s, &key(s)))
                    .take(SHOWN)
                    .cloned()
                    .collect();
                if hits.len() == SHOWN || popular.len() < POPULAR {
                    return hits;
                }
            }
            top(tags, &query, skip, SHOWN)
        });
        if is_new
            && self.owned.as_ref().is_some_and(|set| {
                set.len() > 128
                    || set.capacity() > 256
                    || set.iter().map(String::len).sum::<usize>() > 16 * 1024
            })
        {
            self.owned = None;
        }
        matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(n: usize) -> BTreeMap<String, usize> {
        let mut tags: BTreeMap<_, _> = (0..n).map(|i| (format!("A{i:05}"), 1)).collect();
        tags.extend(
            [
                ("风景摄影", 50_000),
                ("静物摄影", 24_999),
                ("海景风景摄影", 14_286),
                ("山野", 14_285),
                ("POSTER", 9_999),
                ("色彩", 7_692),
                ("旅途", 5_882),
                ("风景绘画", 3),
                ("风景插画", 3),
                ("ＰＯＳＴＥＲ", 2),
                ("旧，标签", 6),
            ]
            .map(|(name, n)| (name.to_owned(), n)),
        );
        tags
    }

    fn names(items: &[SharedString]) -> Vec<&str> {
        items.iter().map(AsRef::as_ref).collect()
    }

    #[test]
    fn searches_beyond_the_first_page_and_prefers_prefixes_before_frequency() {
        let tags = fixture(20_000);
        let mut cache = Suggestions::default();
        for (draft, expected) in [
            (
                "",
                vec!["风景摄影", "静物摄影", "海景风景摄影", "山野", "POSTER"],
            ),
            (
                "风景",
                vec!["风景摄影", "风景插画", "风景绘画", "海景风景摄影"],
            ),
            ("雪山，ｐｏｓｔ", vec!["POSTER"]),
            (
                "雨天;风景摄影； 🌄, 风景",
                vec!["风景插画", "风景绘画", "海景风景摄影"],
            ),
            (
                "风景摄影；ｐＯｓｔＥＲ，旅途；",
                vec!["静物摄影", "海景风景摄影", "山野", "色彩", "风景插画"],
            ),
            ("未知", vec![]),
        ] {
            cache.invalidate();
            assert_eq!(
                names(cache.list(&tags, std::iter::empty(), draft)),
                expected,
                "{draft}"
            );
        }
    }

    #[test]
    fn batch_excludes_only_shared_tags_and_updates_after_selection_changes() {
        let tags = fixture(4);
        let first = ["ｐｏｓｔｅｒ".into(), "风景摄影".into()];
        let second = ["Poster".into(), "山野".into()];
        let mut cache = Suggestions::default();
        let results = cache.list(&tags, [first.as_slice(), second.as_slice()].into_iter(), "");
        assert_eq!(
            names(results),
            ["风景摄影", "静物摄影", "海景风景摄影", "山野", "色彩"]
        );
        cache.invalidate();
        let no_rescan = std::iter::once_with(|| panic!("must reuse the selection"));
        assert!(cache.list(&tags, no_rescan, "ｐｏ").is_empty());
        cache.selection_changed();
        assert!(
            cache
                .list(&tags, std::iter::once(first.as_slice()), "风景摄")
                .iter()
                .all(|n| n.as_ref() != "风景摄影")
        );
        assert_eq!(
            cache.list(&tags, std::iter::empty(), "风景摄")[0].as_ref(),
            "海景风景摄影"
        );
    }

    #[test]
    fn empty_results_offer_to_add_only_tags_missing_from_the_selection() {
        let tags = BTreeMap::from([("雪景".to_owned(), 2), ("POSTER".to_owned(), 1)]);
        let first = ["雪景".into(), "Ｐｏｓｔｅｒ".into()];
        let second = ["雪景".into()];
        let mut cache = Suggestions::default();
        for (text, hint) in [
            ("", None),
            ("，； , ;", None),
            ("雪景，poster", Some("所选素材已有这些标签")),
            ("雪景，花园", Some("按回车添加标签")),
            ("旅行；雪景", Some("按回车添加标签")),
        ] {
            cache.invalidate();
            assert!(
                cache
                    .list(&tags, std::iter::once(first.as_slice()), text)
                    .is_empty()
            );
            assert_eq!(cache.draft_hint, hint);
        }
        cache.selection_changed();
        assert_eq!(cache.draft_hint, None);
        let batch = [first.as_slice(), second.as_slice()].into_iter();
        assert!(cache.list(&tags, batch, "雪景；poster").is_empty());
        assert_eq!(cache.draft_hint, Some("按回车添加标签"));
    }

    #[test]
    fn fills_from_the_whole_catalog_when_all_cached_popular_tags_are_owned() {
        let tags: BTreeMap<_, _> = (0..100).map(|i| (format!("作品{i:02}"), 1)).collect();
        let first: Vec<_> = tags.keys().take(40).cloned().collect();
        let mut cache = Suggestions::default();
        let results = cache.list(&tags, std::iter::once(first.as_slice()), "");
        assert_eq!(
            names(results),
            ["作品40", "作品41", "作品42", "作品43", "作品44"]
        );
        assert_eq!(cache.popular.unwrap().len(), POPULAR);
    }

    #[test]
    fn special_characters_and_legacy_delimiters_cannot_split_completions() {
        let tags = [
            ("旧，标签", 20),
            ("旧;标签", 10),
            ("⚡ C++", 8),
            ("CAFÉ", 3),
        ]
        .map(|(s, n)| (s.to_owned(), n))
        .into();
        for (draft, expected) in [
            ("", vec!["旧，标签", "旧;标签", "⚡ C++", "CAFÉ"]),
            ("旧", vec![]),
            ("现代, C+", vec!["⚡ C++"]),
            ("旅行；cafe\u{301}，", vec!["⚡ C++"]),
            ("标签;⚡", vec!["⚡ C++"]),
        ] {
            assert_eq!(
                names(Suggestions::default().list(&tags, std::iter::empty(), draft)),
                expected
            );
        }
        assert_eq!(fragment("🌄, 旅行；   风景"), "风景");
    }

    #[test]
    fn bounded_candidates_match_a_full_sort_including_duplicate_spellings() {
        let mut tags = fixture(512);
        for i in 0..512 {
            for name in [
                format!("风景 {i}"),
                format!("🌄 风景 {i}"),
                format!("Ａ{i:05}"),
            ] {
                tags.insert(name, i * 13 % 21);
            }
        }
        for query in ["", "风景", "a", "0", "1", "5", "🌄"] {
            let mut all: Vec<_> = tags
                .iter()
                .filter(|(name, n)| **n != 0 && key(name).contains(query))
                .collect();
            all.sort_by_key(|&(name, &n)| (!key(name).starts_with(query), Reverse(n), name));
            let mut seen = HashSet::new();
            let expected: Vec<_> = all
                .into_iter()
                .filter(|(s, _)| seen.insert(key(s)))
                .take(5)
                .map(|(s, _)| s.as_str())
                .collect();
            assert_eq!(
                names(&top(&tags, query, |_, _| false, SHOWN)),
                expected,
                "{query}"
            );
        }
    }

    #[test]
    fn tag_keys_agree_with_the_editors_normalization() {
        let han: String = ('\u{4e00}'..='\u{9fff}').collect();
        for label in [
            " 旅行ABC  ",
            &han,
            "神",
            "PＯＳＴ",
            "Cafe\u{301}",
            "⚡K",
            "ÄΣ",
        ] {
            let normalized = ComposingNormalizer::new_nfkc().normalize(label);
            assert_eq!(key(label), normalized.trim().to_lowercase());
        }
    }

    #[test]
    fn new_queries_show_the_first_result_and_the_hot_list_survives_only_selection_changes() {
        let mut tags = fixture(16);
        let mut cache = Suggestions::default();
        let _ = cache.list(&tags, std::iter::empty(), "");
        cache
            .scroll
            .set_offset(gpui::point(gpui::px(0.), gpui::px(-28.)));
        let repeated = std::iter::once_with(|| panic!("a redraw must reuse results"));
        let _ = cache.list(&tags, repeated, "");
        assert_eq!(cache.scroll.offset().y, gpui::px(-28.));
        cache.selection_changed();
        assert!(cache.popular.is_some());
        assert_eq!(cache.scroll.offset().y, gpui::px(0.));
        tags.insert("新标签".into(), 60_000);
        cache = Suggestions::default();
        assert_eq!(
            cache.list(&tags, std::iter::empty(), "")[0].as_ref(),
            "新标签"
        );
        let other = BTreeMap::from([("新库".into(), 1)]);
        cache = Suggestions::default();
        assert_eq!(names(cache.list(&other, std::iter::empty(), "")), ["新库"]);
    }

    #[test]
    #[ignore = "cargo test --release --locked --bin Qitu benchmark_tag_suggestions -- --ignored --nocapture"]
    fn benchmark_tag_suggestions() {
        use std::{
            hint::black_box,
            time::{Duration, Instant},
        };
        for (n, prefix) in [(20_000, "A"), (100_000, "A"), (100_000, "素材灵感")] {
            let mut tags = fixture(0);
            tags.extend((0..n).map(|i| (format!("{prefix}{i:05}"), 1)));
            let mut cache = Suggestions::default();
            let mut samples = [Duration::ZERO; 9];
            for draft in ["", "风景", "旅行；ｐｏｓｔ"] {
                for sample in &mut samples {
                    if draft.is_empty() {
                        cache = Suggestions::default();
                    } else {
                        cache.invalidate();
                    }
                    let start = Instant::now();
                    let matches = cache.list(&tags, std::iter::empty(), draft);
                    *sample = start.elapsed();
                    assert_eq!(
                        matches[0].as_ref(),
                        if draft.ends_with('ｔ') {
                            "POSTER"
                        } else {
                            "风景摄影"
                        }
                    );
                }
                samples.sort_unstable();
                let start = Instant::now();
                for _ in 0..1000 {
                    black_box(cache.list(&tags, std::iter::empty(), draft));
                }
                println!(
                    "{} 个标签（{prefix}…），输入「{}」中位数 {:.2?}，缓存命中平均 {:.2?}",
                    tags.len(),
                    draft,
                    samples[4],
                    start.elapsed() / 1000
                );
            }
        }
    }
}
