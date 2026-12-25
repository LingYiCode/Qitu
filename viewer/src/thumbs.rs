// SPDX-License-Identifier: AGPL-3.0-only
//! Protect visible thumbnails, including pending decodes. The native viewer
//! also requests a separate measurement row of up to ten images.
use std::collections::HashSet;

#[derive(Default)]
pub struct Thumbnails {
    visible: HashSet<usize>,
}

impl Thumbnails {
    pub fn update(&mut self, ids: &[usize]) {
        self.visible.clear();
        self.visible.extend(ids);
    }

    pub fn visible(&self, id: usize) -> bool {
        self.visible.contains(&id)
    }

    pub fn evict(
        &self,
        count: usize,
        slots: impl Iterator<Item = (u64, usize)>,
    ) -> Vec<(u64, usize)> {
        // Leave 16 spare slots after trimming, plus eight to amortize scans.
        // Typical windows need at most 48 slots. A dense 4K window may need
        // hundreds of visible images; never evict one to admit its neighbor.
        let limit = (self.visible.len() + 24).max(48);
        if count <= limit {
            return Vec::new();
        }
        let mut inactive: Vec<_> = slots.filter(|&(_, id)| !self.visible(id)).collect();
        inactive.sort_unstable();
        inactive.truncate(count - limit + 8);
        inactive
    }
}
