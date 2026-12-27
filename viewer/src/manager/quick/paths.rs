// SPDX-License-Identifier: AGPL-3.0-only
//! Folder pickers share a temporary index, never a path string per folder.
use super::{Catalog, Folder, RowLabel};
use gpui::SharedString;
use std::collections::{HashMap, hash_map::Entry};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Default)]
struct Link {
    parent: usize,
    root: usize,
    rank: usize,
    branch: usize,
}

pub(super) fn number_needed(depth: usize, branch_len: usize, identical: bool) -> bool {
    identical || depth > 4 || branch_len > 6
}

pub(super) fn numbered_branch(rank: usize, name: &str) -> String {
    format!("同名 {rank} · {name}")
}

#[derive(Default)]
pub(in crate::app) struct FolderPaths(Vec<Link>);

impl FolderPaths {
    pub(in crate::app) fn new(catalog: &Catalog) -> Self {
        let folders = &catalog.library().folders;
        let rows = &catalog.folders;
        let mut links = vec![Link::default(); rows.len()];
        let mut last = HashMap::<&str, (usize, usize)>::new();
        let mut trail = Vec::new();

        // Namesakes sharing a branch are contiguous among matches in display
        // order. Only the previous and next namesake can share a longer prefix.
        for (pos, row) in rows.iter().enumerate() {
            let i = row.index;
            let parent = row.parent.unwrap_or(i);
            links[i].parent = parent;
            links[i].root = row.parent.map_or(i, |p| links[p].root);
            trail.truncate(row.depth);
            trail.push(pos);
            let (previous, rank) = last.entry(&folders[i].name).or_default();
            if *rank != 0 {
                // Ancestors that were already open at the previous match are
                // common to both. Positions increase monotonically down a path.
                let split = trail.partition_point(|&p| p <= *previous);
                let other = &mut links[rows[*previous].index];
                other.branch = other.branch.max(split);
                other.rank = *rank;
                links[i].branch = split;
                links[i].rank = *rank + 1;
            }
            *previous = pos;
            *rank += 1;
        }
        if last.len() == rows.len() {
            return Self(links);
        }
        drop(last);

        // Resolve split depths to actual ancestors. Short distinguishable
        // paths keep their usual labels, including after searching. Imported
        // siblings can repeat an entire textual path, so compare those too.
        let mut short = HashMap::new();
        for row in rows {
            let i = row.index;
            trail.truncate(row.depth);
            trail.push(i);
            let rank = links[i].rank;
            if rank == 0 {
                continue;
            }
            let reveal = links[i].branch.min(row.depth.saturating_sub(1));
            links[i].branch = trail[reveal];
            if trail.len() > 4 {
                continue;
            }
            let length = if row.depth == 0 {
                3 // 根目录
            } else {
                trail[..=reveal]
                    .iter()
                    .map(|&j| folders[j].name.encode_utf16().count())
                    .sum::<usize>()
                    + reveal * 3
            };
            let mut key = [None; 4];
            for (slot, &j) in key.iter_mut().zip(&trail) {
                *slot = Some(folders[j].name.as_str());
            }
            match short.entry(key) {
                Entry::Vacant(slot) => {
                    slot.insert((i, rank));
                    if !number_needed(trail.len(), length, false) {
                        links[i].rank = 0;
                    }
                }
                Entry::Occupied(slot) => {
                    let &(first, first_rank) = slot.get();
                    links[first].rank = first_rank;
                }
            }
        }
        Self(links)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(in crate::app) fn numbered(&self, index: usize) -> bool {
        self.0[index].rank != 0
    }

    pub(in crate::app) fn parent(&self, index: usize) -> Option<usize> {
        let parent = self.0[index].parent;
        (parent != index).then_some(parent)
    }

    pub(in crate::app) fn label(
        &self,
        folders: &[Folder],
        i: usize,
        root: Option<&str>,
    ) -> RowLabel {
        let link = self.0[i];
        let name = SharedString::new(&folders[i].name);
        if link.rank == 0 {
            let ancestors = self
                .parent(i)
                .map(|p| self.path(folders, p))
                .or_else(|| root.map(str::to_owned));
            let full = match &ancestors {
                Some(path) => format!("{path} / {name}").into(),
                None => name.clone(),
            };
            return RowLabel {
                name,
                ancestors,
                full,
            };
        }

        // Keep the differentiating branch beside its number in the narrow
        // column. Tooltip and accessible name also carry the root and parent.
        let branch = if link.parent == i {
            "根目录"
        } else {
            &folders[link.branch].name
        };
        let ancestors = Some(numbered_branch(link.rank, branch));
        let mut full = if link.parent == i {
            format!("根目录 / {name}")
        } else {
            self.path(folders, i)
        };
        full.push_str(&format!("（同名第 {} 项）", link.rank));
        RowLabel {
            name,
            ancestors,
            full: full.into(),
        }
    }

    fn compressed(&self, folders: &[Folder], i: usize) -> String {
        let link = self.0[i];
        let mut full = folders[link.root].name.clone();
        let mut last = link.root;
        for j in [link.branch, link.parent, i] {
            if j != last {
                full.push_str(if self.0[j].parent == last {
                    " / "
                } else {
                    " / … / "
                });
                full.push_str(&folders[j].name);
                last = j;
            }
        }
        full
    }

    pub(in crate::app) fn path(&self, folders: &[Folder], mut index: usize) -> String {
        let target = index;
        let root = self.0[index].root;
        // Bounded stack scratch keeps scrolling from allocating a temporary
        // vector for every displayed breadcrumb.
        let mut parts = [""; 17];
        let mut start = parts.len();
        while index != root {
            if start == 2 {
                if self.numbered(target) {
                    return self.compressed(folders, target);
                }
                start -= 1;
                parts[start] = "…";
                break;
            }
            start -= 1;
            parts[start] = &folders[index].name;
            index = self.0[index].parent;
        }
        start -= 1;
        parts[start] = &folders[root].name;
        parts[start..].join(" / ")
    }
}
