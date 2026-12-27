// SPDX-License-Identifier: AGPL-3.0-only
//! Search uses stable positions in the open picker, not copies of every result.
use super::*;
use std::ops::Bound::{Included, Unbounded};

#[cfg(test)]
mod tests;

// BTreeMap has no positional lookup. Resume from a nearby key even when
// the visible rows are near the end of a very large, filtered tag list.
const STRIDE: usize = 64;

struct Keys {
    text: String,
    offsets: Vec<usize>,
}

impl Keys {
    fn new<'a>(names: impl Iterator<Item = &'a str> + Clone, count: usize) -> Self {
        let mut text = String::with_capacity(names.clone().map(str::len).sum());
        let mut offsets = Vec::with_capacity(count + 1);
        offsets.push(0);
        for name in names {
            // Fold common mixed English / Han labels directly into the shared
            // buffer. Keep str::to_lowercase for contextual and expanding rules.
            if name.is_ascii()
                || name
                    .chars()
                    .all(|c| c.is_ascii() || matches!(c, '\u{4e00}'..='\u{9fff}'))
            {
                let start = text.len();
                text.push_str(name);
                text[start..].make_ascii_lowercase();
            } else {
                text.push_str(&name.to_lowercase());
            }
            offsets.push(text.len());
        }
        Self { text, offsets }
    }

    fn get(&self, i: usize) -> &str {
        &self.text[self.offsets[i]..self.offsets[i + 1]]
    }
}

pub(super) struct Search {
    session: u64,
    folders: usize,
    smart: usize,
    tags: usize,
    anchors: Vec<SharedString>,
    keys: Option<Keys>,
    query: String,
    hits: Vec<usize>,
}

impl Search {
    pub(super) fn new(menu: Menu, catalog: &Catalog, counts: &Counts) -> Self {
        let (smart, tags) = if menu == Menu::Quick {
            (catalog.library().smart.len(), counts.tags.len())
        } else {
            (0, 0)
        };
        Self {
            session: catalog.session,
            folders: catalog.folders.len(),
            smart,
            tags,
            anchors: counts
                .tags
                .keys()
                .take(tags)
                .step_by(STRIDE)
                .map(SharedString::new)
                .collect(),
            keys: None,
            query: String::new(),
            hits: Vec::new(),
        }
    }

    pub(super) fn current(&self, menu: Menu, catalog: &Catalog, counts: &Counts) -> bool {
        self.session == catalog.session
            && self.folders == catalog.folders.len()
            && catalog.library.as_ref().is_some_and(|lib| match menu {
                Menu::Quick => self.smart == lib.smart.len() && self.tags == counts.tags.len(),
                Menu::Assign => self.smart == 0 && self.tags == 0,
                _ => false,
            })
    }

    pub(super) fn len(&self) -> usize {
        if self.query.is_empty() {
            self.folders + self.smart + self.tags
        } else {
            self.hits.len()
        }
    }

    pub(super) fn filter(&mut self, catalog: &Catalog, counts: &Counts, text: &str) {
        let query = text.trim().to_lowercase();
        if query == self.query {
            return;
        }
        if query.is_empty() {
            self.query.clear();
            self.hits.clear();
            return;
        }
        let count = self.folders + self.smart + self.tags;
        let keys = self.keys.get_or_insert_with(|| {
            let lib = catalog.library();
            let names = catalog
                .folders
                .iter()
                .map(|r| lib.folders[r.index].name.as_str())
                .chain(lib.smart.iter().take(self.smart).map(|s| s.name.as_str()))
                .chain(counts.tags.keys().take(self.tags).map(String::as_str));
            Keys::new(names, count)
        });
        // A matched folder includes its contiguous subtree. A gap in a prior
        // result set ends that subtree even if the next match is just as deep.
        let mut next = 0;
        let mut branch = None;
        let keep = |&i: &usize| {
            let Some(row) = catalog.folders.get(i) else {
                return keys.get(i).contains(&query);
            };
            if i != next || branch.is_none_or(|depth| row.depth <= depth) {
                branch = keys.get(i).contains(&query).then_some(row.depth);
            }
            next = i + 1;
            branch.is_some()
        };
        if !self.query.is_empty() && query.contains(&self.query) {
            self.hits.retain(keep);
        } else {
            self.hits.clear();
            self.hits.extend((0..count).filter(keep));
        }
        self.query = query;
    }

    pub(super) fn row(
        &self,
        i: usize,
        catalog: &Catalog,
        counts: &Counts,
    ) -> Option<(usize, Target)> {
        let pos = if self.query.is_empty() {
            i
        } else {
            *self.hits.get(i)?
        };
        let target = if pos < self.folders {
            let folder = FolderRef::Folder(catalog.folders.get(pos)?.index);
            Target::Folder(
                folder,
                SharedString::new(folder_key(folder, catalog.library.as_ref()?)?),
            )
        } else if pos < self.folders + self.smart {
            let folder = FolderRef::Smart(pos - self.folders);
            Target::Folder(
                folder,
                SharedString::new(folder_key(folder, catalog.library.as_ref()?)?),
            )
        } else {
            let n = pos - self.folders - self.smart;
            let anchor = self.anchors.get(n / STRIDE)?;
            let (name, _) = counts
                .tags
                .range::<str, _>((Included(anchor.as_str()), Unbounded))
                .nth(n % STRIDE)?;
            Target::Tag(SharedString::new(name))
        };
        Some((pos, target))
    }
}
