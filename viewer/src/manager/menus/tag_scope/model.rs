// SPDX-License-Identifier: AGPL-3.0-only
//! Candidate search is forgiving. The applied conditions keep exact v1 spellings.
use super::{Query, suggestions};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Require,
    Exclude,
}

pub(super) struct Tag {
    pub name: String,
    key: String,
    pub missing: bool,
}

impl Tag {
    pub fn label(&self) -> &str {
        if self.name.trim().is_empty() {
            "空白标签"
        } else {
            &self.name
        }
    }
}

#[derive(Default)]
pub(super) struct Draft {
    pub tags: Vec<Tag>,
    pub visible: Vec<usize>,
    pub picked: BTreeMap<usize, Choice>,
    pub cursor: usize,
    pub review: bool,
}

// A fresh picker can borrow the gallery's rows, including in the trash.
// Reopening it must also offer labels hidden by the current tag criteria.
pub(super) fn candidate_query(q: &Query) -> Option<Query> {
    if q.required_tags.is_empty() && q.excluded_tags.is_empty() && q.has_tags != Some(false) {
        return None;
    }
    let mut base = q.clone();
    base.required_tags.clear();
    base.excluded_tags.clear();
    if base.has_tags == Some(false) {
        base.has_tags = None;
    }
    Some(base)
}

impl Draft {
    pub fn new(names: HashSet<String>, required: &[String], excluded: &[String]) -> Self {
        let mut selected: BTreeMap<_, _> = required
            .iter()
            .map(|s| (s.as_str(), Choice::Require))
            .chain(excluded.iter().map(|s| (s.as_str(), Choice::Exclude)))
            .collect();
        let mut tags: Vec<_> = names
            .into_iter()
            .filter(|name| !name.trim().is_empty())
            .map(|name| Tag {
                key: suggestions::key(&name),
                name,
                missing: false,
            })
            .collect();
        tags.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        let mut picked = BTreeMap::new();
        for (id, tag) in tags.iter().enumerate() {
            if let Some(choice) = selected.remove(tag.name.as_str()) {
                picked.insert(id, choice);
            }
        }
        // A rename, removal or a narrower search can leave a selected tag
        // with no matches. It must still be possible to clear that condition.
        for (name, choice) in selected {
            picked.insert(tags.len(), choice);
            tags.push(Tag {
                name: name.to_owned(),
                key: suggestions::key(name),
                missing: true,
            });
        }
        Self {
            tags,
            picked,
            ..Self::default()
        }
    }

    pub fn filter(&mut self, text: &str) {
        self.review = false;
        self.cursor = 0;
        self.visible.clear();
        let needle = suggestions::key(text);
        if needle.is_empty() {
            self.visible.extend(0..self.tags.len());
        } else {
            self.visible
                .extend((0..self.tags.len()).filter(|&id| self.tags[id].key.contains(&needle)));
        }
    }

    pub fn toggle_review(&mut self) {
        if self.review {
            return self.filter("");
        }
        self.review = true;
        self.cursor = 0;
        self.visible.clear();
        self.visible.extend(self.picked.keys().copied());
    }

    pub fn move_by(&mut self, delta: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.visible.len().saturating_sub(1));
    }

    pub fn toggle(&mut self, row: usize, choice: Choice) {
        let Some(&id) = self.visible.get(row) else {
            return;
        };
        self.cursor = row;
        if self.picked.insert(id, choice) == Some(choice) {
            self.picked.remove(&id);
            if self.review {
                self.visible.remove(row);
                self.move_by(0);
            }
        }
    }

    pub fn updated(&self, current: &Query) -> Option<Query> {
        let mut required = Vec::new();
        let mut excluded = Vec::new();
        for (&id, choice) in &self.picked {
            let target = match choice {
                Choice::Require => &mut required,
                Choice::Exclude => &mut excluded,
            };
            target.push(self.tags[id].name.clone());
        }
        required.sort_unstable();
        excluded.sort_unstable();
        let mut q = current.clone();
        // Order is not a filter change and must not create history.
        q.required_tags.sort_unstable();
        q.excluded_tags.sort_unstable();
        if required == q.required_tags && excluded == q.excluded_tags {
            return None;
        }
        if q.has_tags == Some(false) && !self.picked.is_empty() {
            q.has_tags = None;
        }
        q.required_tags = required;
        q.excluded_tags = excluded;
        Some(q)
    }
}
