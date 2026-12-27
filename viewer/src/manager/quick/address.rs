// SPDX-License-Identifier: AGPL-3.0-only
//! Resolve one real folder at a time. A destructive prompt keeps its ordered
//! indices so even an exceptionally deep tree can be inspected level by level.
use super::*;
use std::{cell::RefCell, collections::VecDeque};

#[derive(Clone)]
pub(in crate::app) struct FolderLabel {
    pub index: usize,
    pub name: SharedString,
    pub full: SharedString,
    pub hint: Option<SharedString>,
}

pub(in crate::app) struct FolderAddress {
    pub label: FolderLabel,
    pub trail: Vec<usize>,
    pub reveal: usize,
    pub ordinal: Option<usize>,
}

impl FolderAddress {
    pub(in crate::app) fn new(catalog: &Catalog, index: usize) -> Self {
        let folders = &catalog.library().folders;
        let rows = &catalog.folders;
        let name = &folders[index].name;
        // Walk backwards through display order, not storage order, once.
        let pos = rows
            .iter()
            .position(|row| row.index == index)
            .expect("folder in tree");
        let mut level = rows[pos].depth + 1;
        let mut trail = Vec::with_capacity(level);
        for row in rows[..=pos].iter().rev() {
            if row.depth < level {
                trail.push(row.index);
                level = row.depth;
                if level == 0 {
                    break;
                }
            }
        }
        trail.reverse();

        // The longest common prefix with a namesake identifies the branch
        // to reveal. No other folder needs a materialized path.
        let mut common = 0usize;
        let mut divergence = 0usize;
        let mut rank = 1;
        let mut duplicate = false;
        let mut identical = false;
        for (i, row) in rows.iter().enumerate() {
            common = common.min(row.depth);
            // Imported v1 folders can repeat names even under the same
            // parent. Compare the visible words, not just their IDs.
            if common == row.depth
                && trail
                    .get(row.depth)
                    .is_some_and(|&i| i == row.index || folders[i].name == folders[row.index].name)
            {
                common += 1;
            }
            if i != pos && folders[row.index].name == *name {
                duplicate = true;
                identical |= row.depth + 1 == trail.len() && common == trail.len();
                divergence = divergence.max(common);
                rank += usize::from(i < pos);
            }
        }
        let depth = trail.len();
        let parent = depth.saturating_sub(2);
        let reveal = if duplicate {
            divergence.min(parent)
        } else {
            parent
        };
        let part = |i: usize| folders[trail[i]].name.as_str();
        let mut full = if depth == 1 && duplicate {
            format!("根目录 / {name}")
        } else if depth <= 16 {
            (0..depth).map(part).collect::<Vec<_>>().join(" / ")
        } else {
            let mut text = part(0).to_owned();
            let mut last = 0;
            for i in [reveal, parent, depth - 1] {
                if i > last {
                    text.push_str(if i == last + 1 { " / " } else { " / … / " });
                    text.push_str(part(i));
                    last = i;
                }
            }
            text
        };
        // Include the prefix through the distinguishing branch. A local
        // parent name alone may repeat under several different roots.
        let mut ordinal = None;
        let hint = duplicate.then(|| {
            let branch = if depth == 1 {
                "根目录".to_owned()
            } else if depth > 4 {
                part(reveal).to_owned()
            } else {
                (0..=reveal).map(part).collect::<Vec<_>>().join(" / ")
            };
            // Keep a consistent tree-order number if two narrow rows can
            // have the same visible prefix or a v1 import repeats a sibling.
            if super::paths::number_needed(depth, branch.encode_utf16().count(), identical) {
                ordinal = Some(rank);
                super::paths::numbered_branch(rank, &branch).into()
            } else {
                branch.into()
            }
        });
        if let Some(n) = ordinal {
            full.push_str(&format!("（第 {depth} 层，同名第 {n} 项）"));
        } else if depth > 16 {
            full.push_str(&format!("（第 {depth} 层）"));
        }
        Self {
            label: FolderLabel {
                index,
                name: name.clone().into(),
                full: full.into(),
                hint,
            },
            trail,
            reveal,
            ordinal,
        }
    }
}

// Keep just a few visible inspector labels, not their entire ancestor lists.
// sync_inputs invalidates these on library, metadata and selection changes.
#[derive(Default)]
pub(in crate::app) struct Assignments(RefCell<VecDeque<(String, FolderLabel)>>);

impl Assignments {
    pub(in crate::app) fn clear(&mut self) {
        self.0.get_mut().clear();
    }

    pub(in crate::app) fn label(&self, catalog: &Catalog, id: &str) -> Option<FolderLabel> {
        let mut labels = self.0.borrow_mut();
        if let Some((_, label)) = labels.iter().find(|(key, _)| key == id) {
            return Some(label.clone());
        }
        let index = catalog.library().folders.iter().position(|f| f.id == id)?;
        let label = FolderAddress::new(catalog, index).label;
        if labels.len() >= 12 {
            labels.pop_front();
        }
        labels.push_back((id.to_owned(), label.clone()));
        Some(label)
    }
}
