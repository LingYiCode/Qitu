// SPDX-License-Identifier: AGPL-3.0-only
//! A single contiguous text buffer keeps repeated searches off the original
//! strings. Updating one item appends one row; compact only after bulk edits.
use super::{Asset, query::normalize};
use std::borrow::Cow;

// Only starter characters unchanged by NFKC. Within this alphabet only
// ASCII letters have lowercase mappings. Normalize the entire input on any
// exception: a combining mark or final sigma can depend on its neighbors.
fn plain(c: char) -> bool {
    matches!(c, '\0'..='\x7f' | '一'..='\u{9fff}' | '·' | '–' | '—' | '‘' | '’' | '“' | '”'
        | '、' | '。' | '〈'..='】')
}

// Reuse an existing spelling only if no character needs folding. As in
// append(), trimming before NFKC is only safe within the plain alphabet.
pub(super) fn normalized_tag(tag: &str) -> Cow<'_, str> {
    if tag.chars().all(|c| plain(c) && !c.is_ascii_uppercase()) {
        Cow::Borrowed(tag.trim())
    } else {
        Cow::Owned(normalize(tag))
    }
}

fn append(bytes: &mut String, text: &str) {
    if text.is_ascii() || text.chars().all(plain) {
        let at = bytes.len();
        bytes.push_str(text.trim());
        bytes[at..].make_ascii_lowercase();
    } else {
        bytes.push_str(&normalize(text));
    }
}

struct Slice {
    start: usize,
    name_end: usize,
    end: usize,
}
pub(super) struct TextIndex {
    bytes: String,
    rows: Vec<Slice>,
    stale: usize,
}
impl TextIndex {
    pub fn build(assets: &[Asset]) -> Self {
        let mut index = Self {
            bytes: String::with_capacity(assets.len() * 64),
            rows: Vec::with_capacity(assets.len()),
            stale: 0,
        };
        let mut rest = String::new();
        for (i, a) in assets.iter().enumerate() {
            index.set(i, a, &mut rest);
        }
        index
    }
    pub fn update(&mut self, i: usize, old: Option<&Asset>, a: &Asset) {
        if let Some(old) = old {
            if old.entry.title == a.entry.title
                && old.tags == a.tags
                && old.note == a.note
                && old.source == a.source
                && old.ext == a.ext
                && old.marks == a.marks
            {
                return;
            }
            let old = &self.rows[i];
            self.stale += old.end - old.start;
        }
        self.set(i, a, &mut String::new());
    }
    pub fn compact(&mut self, assets: &[Asset]) {
        if self.stale > 1024 * 1024 && self.stale > self.bytes.len() / 4 {
            *self = Self::build(assets);
        }
    }
    fn set(&mut self, i: usize, a: &Asset, rest: &mut String) {
        let start = self.bytes.len();
        append(&mut self.bytes, &a.entry.title);
        let name_end = self.bytes.len();
        self.bytes.push('.');
        self.bytes.push_str(&a.ext);
        rest.clear();
        for field in a.tags.iter().chain([&a.note, &a.source]) {
            rest.push_str(field);
            rest.push('\n');
        }
        for mark in &a.marks {
            if let Some(text) = mark["text"].as_str() {
                rest.push_str(text);
                rest.push('\n');
            }
        }
        if !rest.trim().is_empty() {
            self.bytes.push('\n');
            append(&mut self.bytes, rest);
        }
        let row = Slice {
            start,
            name_end,
            end: self.bytes.len(),
        };
        if i == self.rows.len() {
            self.rows.push(row)
        } else {
            self.rows[i] = row;
        }
    }
    pub fn text(&self, i: usize) -> &str {
        let row = &self.rows[i];
        &self.bytes[row.start..row.end]
    }

    // v1 name searches normalize “title.ext” together. The index trims the
    // title separately, and even a dot can affect the lowercase of a final Σ.
    // Reuse the slice only after an NFKC-stable, non-case-ignorable starter.
    pub fn file_name(&self, i: usize, a: &Asset) -> Cow<'_, str> {
        if a.entry
            .title
            .ends_with(|c: char| c.is_ascii_alphanumeric() || ('一'..='\u{9fff}').contains(&c))
            && a.ext
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        {
            let row = &self.rows[i];
            Cow::Borrowed(&self.bytes[row.start..row.name_end + 1 + a.ext.len()])
        } else {
            Cow::Owned(normalize(&format!("{}.{}", a.entry.title, a.ext)))
        }
    }

    pub fn name(&self, i: usize) -> &str {
        let row = &self.rows[i];
        &self.bytes[row.start..row.name_end]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organizer::{Library, Query, Sort};
    use serde_json::json;

    fn asset(name: &str, tags: &[&str], note: &str) -> Asset {
        serde_json::from_value(json!({
            "id":"", "name":name, "ext":"jpg", "size":1, "width":1, "height":1,
            "created":0, "modified":0, "removed":0, "rating":0, "favorite":false,
            "tags":tags, "folders":[], "note":note, "source":"",
            "colors":[], "fingerprint":"", "duration":0
        }))
        .unwrap()
    }

    // Original builder as an independent oracle for offsets and field boundaries.
    fn reference(assets: &[Asset]) -> TextIndex {
        let mut bytes = String::with_capacity(assets.len() * 64);
        let mut rows = Vec::with_capacity(assets.len());
        let mut rest = String::new();
        for a in assets {
            let start = bytes.len();
            bytes.push_str(&normalize(&a.entry.title));
            let name_end = bytes.len();
            bytes.push('.');
            bytes.push_str(&a.ext);
            rest.clear();
            for value in a.tags.iter().chain([&a.note, &a.source]) {
                rest.push_str(value);
                rest.push('\n');
            }
            for mark in &a.marks {
                if let Some(text) = mark["text"].as_str() {
                    rest.push_str(text);
                    rest.push('\n');
                }
            }
            if !rest.trim().is_empty() {
                bytes.push('\n');
                bytes.push_str(&normalize(&rest));
            }
            rows.push(Slice {
                start,
                name_end,
                end: bytes.len(),
            });
        }
        TextIndex {
            bytes,
            rows,
            stale: 0,
        }
    }

    fn check(index: &TextIndex, expected: &TextIndex) {
        assert_eq!(index.rows.len(), expected.rows.len());
        for i in 0..expected.rows.len() {
            assert_eq!(index.name(i), expected.name(i), "name {i}");
            assert_eq!(index.text(i), expected.text(i), "text {i}");
        }
    }

    #[test]
    fn direct_append_matches_nfkc_lowercase_for_the_complete_fast_alphabet() {
        let all: String = ('\0'..=char::MAX).filter(|&c| plain(c)).collect();
        let mut dst = "KeepPrefix".to_owned();
        append(&mut dst, &all);
        assert_eq!(dst, format!("KeepPrefix{}", normalize(&all)));
        let lower = all.to_ascii_lowercase();
        assert!(matches!(normalized_tag(&lower), Cow::Borrowed(_)));
        for tag in [
            &all[..],
            &lower,
            "  ",
            "\t海岸·02\n",
            "森林 A",
            "　Ｓｅｔ　",
            "Cafe\u{301}",
            "İΟΣ",
        ] {
            assert_eq!(normalized_tag(tag), normalize(tag));
        }
    }

    #[test]
    fn mixed_text_round_trips_updates_compaction_and_name_sort() {
        let mut assets = vec![
            asset("  画册 · 海岸 ２  ", &[" 城市 ", "旅行"], "AΣ"),
            asset("画册 · 海岸 10", &["摄影", "“Poster”"], "AΣΒ"),
            asset("Cafe\u{301} 2", &["ＡＢＣ", "ΟΣ"], "İSTANBUL"),
            asset("【封面】—《儿童、画册》。", &["\t", "  "], ""),
            asset("  ARCHIVE_03  ", &["summer", "Notes"], " An Example "),
        ];
        assets[0].source = "ABC".into();
        assets[2].marks = vec![json!({"text":"ＸＹ、注释 №１"}), json!({"text":"ΟΣ"})];
        let mut index = TextIndex::build(&assets);
        check(&index, &reference(&assets));
        assert!(index.text(0).contains("aς\nabc"));
        for note in [
            "设计 ABC·".repeat(120_000),
            "  ＡＢＣ，Cafe\u{301}  ".into(),
        ] {
            let old = assets[2].clone();
            assets[2].note = note;
            index.update(2, Some(&old), &assets[2]);
        }
        assets.push(asset("画册 · 海岸 1", &["NEW"], "ΟΣ"));
        index.update(5, None, &assets[5]);
        let oracle = reference(&assets);
        check(&index, &oracle);
        assert!(index.stale > 1024 * 1024);
        index.compact(&assets);
        assert_eq!(index.stale, 0);
        assert_eq!(index.bytes, oracle.bytes);
        check(&index, &oracle);

        let mut lib = Library {
            root: Default::default(),
            name: String::new(),
            id: String::new(),
            revision: 0,
            text: index,
            assets,
            folders: vec![],
            smart: vec![],
            undo: Default::default(),
        };
        let q = Query {
            sort: Sort::Name,
            descending: false,
            ..Default::default()
        };
        let order = lib.query(&q);
        lib.text = oracle;
        assert_eq!(lib.query(&q), order);
        assert!(order.ends_with(&[5, 0, 1]));
    }

    #[test]
    #[ignore = "cargo test --release --locked --lib benchmark_text_index -- --ignored --nocapture"]
    fn benchmark_text_index() {
        use std::time::{Duration, Instant};
        for (label, template) in [
            (
                "中文",
                asset("冬日印象 · 山谷【海报】", &["旅行", "自然"], "城市、风景。"),
            ),
            (
                "英文",
                asset("Golden_Hour", &["Travel", "Nature"], "Landscape JPG"),
            ),
            (
                "混合",
                asset("Café · ＳＥＴ", &["夏天，海岸", "ΟΣ"], "Cafe\u{301} ΑΣΒ"),
            ),
        ] {
            let assets: Vec<_> = (0..100_000)
                .map(|i| {
                    let mut a = template.clone();
                    a.entry.title = format!("{} {i:06}", a.entry.title);
                    a
                })
                .collect();
            let mut samples: [Vec<Duration>; 2] = Default::default();
            for i in 0..9 {
                let mut first = None;
                for k in [i % 2, 1 - i % 2] {
                    let start = Instant::now();
                    let result = if k == 0 {
                        reference(&assets)
                    } else {
                        TextIndex::build(&assets)
                    };
                    samples[k].push(start.elapsed());
                    if let Some(other) = &first {
                        check(&result, other);
                    } else {
                        first = Some(result);
                    }
                }
            }
            for times in &mut samples {
                times.sort_unstable();
            }
            println!(
                "10 万项 {label} 文本索引中位数 原实现 {:.2?} 当前 {:.2?}",
                samples[0][4], samples[1][4]
            );
        }
    }
}
