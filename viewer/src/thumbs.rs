// SPDX-License-Identifier: AGPL-3.0-only
//! Protect visible thumbnails, including pending decodes. The native viewer
//! also requests a separate measurement row of up to ten images.
use std::collections::{HashMap, hash_map::Entry};

#[derive(Default)]
pub struct Thumbnails {
    visible: HashMap<usize, u32>,
}

impl Thumbnails {
    pub fn update(&mut self, ids: &[usize]) {
        self.visible.clear();
        for &id in ids {
            self.request(id, 0);
        }
    }

    /// Record the largest painted size for this item. Zero protects a
    /// placeholder without requesting a change to its existing resolution.
    pub fn request(&mut self, id: usize, edge: u32) -> bool {
        match self.visible.entry(id) {
            Entry::Vacant(v) => {
                v.insert(edge);
                true
            }
            Entry::Occupied(mut o) => {
                let current = o.get_mut();
                *current = (*current).max(edge);
                false
            }
        }
    }

    pub fn edge(&self, id: usize) -> Option<u32> {
        self.visible.get(&id).copied()
    }

    pub fn visible(&self, id: usize) -> bool {
        self.edge(id).is_some()
    }

    pub fn evict(
        &self,
        count: usize,
        slots: impl Iterator<Item = (u64, usize)>,
    ) -> Vec<(u64, usize)> {
        let units = self.reclaim(count);
        if units == 0 {
            return Vec::new();
        }
        let mut inactive: Vec<_> = slots.filter(|&(_, id)| !self.visible(id)).collect();
        inactive.sort_unstable();
        inactive.truncate(units);
        inactive
    }

    pub fn reclaim(&self, count: usize) -> usize {
        // Leave 16 spare slots after trimming, plus eight to amortize scans.
        // Typical windows need at most 48 slots. A dense 4K window may need
        // hundreds of visible images; never evict one to admit its neighbor.
        let limit = (self.visible.len() + 24).max(48);
        if count <= limit {
            return 0;
        }
        count - limit + 8
    }
}
