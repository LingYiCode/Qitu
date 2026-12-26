// SPDX-License-Identifier: AGPL-3.0-only
//! Coverage is per asset. Old libraries can contain different spellings of
//! the same key, which Edit::RemoveTags removes together.
use super::{Catalog, Edit, suggestions};
use std::collections::{BTreeSet, HashMap};

pub(super) struct Targets {
    pub session: u64,
    pub current: Option<usize>,
    pub ids: Vec<usize>,
}

impl Targets {
    pub fn matches(&self, catalog: &Catalog, selection: &BTreeSet<usize>) -> bool {
        self.session == catalog.session
            && self.ids.len() >= 2
            && catalog.same_selection(selection, self.current, &self.ids)
    }
}

struct Coverage {
    label: String,
    count: usize,
    last: usize,
    has_variants: bool,
}

#[derive(Default)]
pub(super) struct Counter(HashMap<String, Coverage>);

impl Counter {
    pub fn add(&mut self, id: usize, tags: &[String]) {
        for tag in tags {
            let key = suggestions::key(tag);
            if key.is_empty() {
                continue;
            }
            let entry = self.0.entry(key).or_insert_with(|| Coverage {
                label: tag.clone(),
                count: 0,
                last: id,
                has_variants: false,
            });
            // Spellings may differ even within one asset. Retain only the
            // first label and a flag, independently of the per-asset count.
            if entry.count > 0 && !entry.has_variants && entry.label != *tag {
                entry.has_variants = true;
            }
            if entry.count == 0 || entry.last != id {
                entry.count += 1;
                entry.last = id;
            }
        }
    }

    pub fn finish(self) -> Vec<Tag> {
        let mut rows: Vec<_> = self
            .0
            .into_iter()
            .map(|(key, entry)| Tag {
                key,
                label: entry.label,
                count: entry.count,
                has_variants: entry.has_variants,
            })
            .collect();
        rows.sort_unstable_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
        rows
    }
}

pub(super) struct Tag {
    key: String,
    pub label: String,
    pub count: usize,
    pub has_variants: bool,
}

#[derive(Default)]
pub(super) struct Checklist {
    pub tags: Vec<Tag>,
    pub visible: Vec<usize>,
    pub checked: BTreeSet<usize>,
    pub checked_with_variants: usize,
    pub cursor: usize,
    pub reviewing: bool,
    pub hidden: usize,
    pub revision: usize,
}

impl Checklist {
    pub fn filter(&mut self, text: &str) {
        let needle = suggestions::key(text);
        self.reviewing = false;
        self.visible.clear();
        self.cursor = 0;
        self.hidden = self.checked.len();
        for (index, tag) in self.tags.iter().enumerate() {
            if tag.key.contains(&needle) {
                self.visible.push(index);
                self.hidden -= usize::from(self.checked.contains(&index));
            }
        }
        self.revision += 1;
    }

    pub fn review(&mut self) {
        if self.reviewing {
            return self.filter("");
        }
        self.visible.clear();
        self.visible.extend(self.checked.iter().copied());
        self.reviewing = true;
        self.cursor = 0;
        self.hidden = 0;
        self.revision += 1;
    }

    pub fn move_by(&mut self, delta: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.visible.len().saturating_sub(1));
    }

    pub fn toggle(&mut self, position: usize) {
        let Some(&id) = self.visible.get(position) else {
            return;
        };
        self.cursor = position;
        let variants = usize::from(self.tags[id].has_variants);
        if self.checked.insert(id) {
            self.checked_with_variants += variants;
        } else {
            self.checked.remove(&id);
            self.checked_with_variants -= variants;
            if self.reviewing {
                self.visible.remove(position);
                self.move_by(0);
            }
        }
        self.revision += 1;
    }

    pub fn removal(&self) -> Option<Edit> {
        if self.checked.is_empty() || self.hidden != 0 {
            return None;
        }
        Some(Edit::RemoveTags(
            self.checked
                .iter()
                .map(|&id| self.tags[id].label.clone())
                .collect(),
        ))
    }
}
