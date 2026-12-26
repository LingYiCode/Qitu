// SPDX-License-Identifier: AGPL-3.0-only
//! A single contiguous text buffer keeps repeated searches off the original
//! strings. Updating one item appends one row; compact only after bulk edits.
use super::{Asset, query::normalize};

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
        self.bytes.push_str(&normalize(&a.entry.title));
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
            self.bytes.push_str(&normalize(rest));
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
    pub fn name(&self, i: usize) -> &str {
        let row = &self.rows[i];
        &self.bytes[row.start..row.name_end]
    }
}
