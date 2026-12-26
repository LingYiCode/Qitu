// SPDX-License-Identifier: AGPL-3.0-only
use super::{BTreeMap, Folder, HashMap};

#[derive(Default)]
struct Node {
    parent: usize,
    pending: usize,
    single: usize,
    shared: usize,
    last_row: usize,
}

/// Transient for one counts() call. Slot zero is the invisible root. A
/// dangling, nonempty v1 reference gets its own slot with no parent.
pub(super) struct FolderCounts<'a> {
    ids: HashMap<&'a str, usize>,
    nodes: Vec<Node>,
}

impl<'a> FolderCounts<'a> {
    pub(super) fn new(folders: &'a [Folder]) -> Self {
        let mut counts = Self {
            ids: HashMap::with_capacity(folders.len()),
            nodes: Vec::with_capacity(folders.len() + 1),
        };
        counts.nodes.push(Node::default());
        for f in folders {
            let id = counts.slot(&f.id);
            let parent = counts.slot(&f.parent);
            counts.nodes[id].parent = parent;
        }
        counts
    }

    fn slot(&mut self, id: &'a str) -> usize {
        if id.is_empty() {
            return 0;
        }
        *self.ids.entry(id).or_insert_with(|| {
            let index = self.nodes.len();
            self.nodes.push(Node::default());
            index
        })
    }

    pub(super) fn add(&mut self, folders: &'a [String], row: usize) {
        if let [id] = folders {
            let i = self.slot(id);
            self.nodes[i].single += 1;
            return;
        }
        // A shared asset contributes once to the union of its ancestor paths.
        // On reaching a marked node the whole path above is already counted.
        for id in folders {
            let mut i = self.slot(id);
            while i != 0 && self.nodes[i].last_row != row {
                let node = &mut self.nodes[i];
                node.last_row = row;
                node.shared += 1;
                i = node.parent;
            }
        }
    }

    pub(super) fn finish(self) -> BTreeMap<String, usize> {
        let Self { ids, mut nodes } = self;
        // Each node gets one visit of its own plus one from each child.
        // Only its last visit forwards the single-membership subtotal. This
        // works in any input order without recursion or a separate queue.
        for i in 1..nodes.len() {
            let parent = nodes[i].parent;
            nodes[parent].pending += 1;
        }
        for start in 1..nodes.len() {
            let mut i = start;
            while i != 0 {
                let node = &mut nodes[i];
                if node.pending != 0 {
                    node.pending -= 1;
                    break;
                }
                i = node.parent;
                let subtotal = node.single;
                nodes[i].single += subtotal;
            }
        }
        ids.into_iter()
            .filter_map(|(id, i)| {
                let total = nodes[i].single + nodes[i].shared;
                if total == 0 {
                    None
                } else {
                    Some((id.to_owned(), total))
                }
            })
            .collect()
    }
}
