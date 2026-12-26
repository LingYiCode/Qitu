// SPDX-License-Identifier: AGPL-3.0-only
use super::{
    Asset, Change, Counts, Folder, Library, SmartFolder, index::normalized_tag, now, query,
};
use serde_json::Value;
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub enum Edit {
    Favorite(bool),
    Rating(u8),
    Rename(String),
    Note(String),
    Source(String),
    Tags(Vec<String>),
    AddTags(Vec<String>),
    RemoveTags(Vec<String>),
    RemoveTagAt { index: usize, expected: String },
    AddFolder(String),
    RemoveFolder(String),
    Trash(bool),
    AddMark(Value),
    DeleteMark(String),
}

/// One picker snapshot. The mask uses the original Library::folders order.
#[derive(Debug, PartialEq, Eq)]
pub struct FolderTargets {
    pub root: bool,
    pub folders: Vec<bool>,
}

// Apply the same constraints to the picker and the final write. A parent
// already containing this spelling includes the current parent itself.
struct MoveRules<'a> {
    branch: HashSet<&'a str>,
    occupied: HashSet<&'a str>,
}

impl<'a> MoveRules<'a> {
    fn new(folders: &'a [Folder], source: &'a Folder) -> Self {
        let key = normalized_tag(&source.name);
        let occupied = folders
            .iter()
            .filter(|f| normalized_tag(&f.name) == key)
            .map(|f| f.parent.as_str())
            .collect();
        Self {
            branch: query::subtree(folders, &source.id),
            occupied,
        }
    }

    fn check(&self, parent: &str) -> Result<(), &'static str> {
        if self.branch.contains(parent) {
            Err("不能将文件夹移到自身或它的子文件夹中。")
        } else if self.occupied.contains(parent) {
            Err("同一层级已有同名文件夹。")
        } else {
            Ok(())
        }
    }
}

fn name(text: &str) -> Result<String, String> {
    let value = text.trim();
    if value.is_empty() {
        return Err("名称不能为空。".into());
    }
    Ok(value.to_owned())
}

// Existing v1 labels can differ in spelling or repeat. Only deduplicate
// incoming labels, leaving every existing string and its position intact.
pub(super) fn new_tags(existing: &[String], tags: &[String]) -> Vec<String> {
    if tags.is_empty() {
        return Vec::new();
    }
    let mut seen: HashSet<_> = existing.iter().map(|s| normalized_tag(s)).collect();
    tags.iter()
        .map(|v| v.trim())
        .filter(|&v| !v.is_empty() && seen.insert(normalized_tag(v)))
        .map(str::to_owned)
        .collect()
}

// Normalize once per checked label. Sort the existing vector in place so
// large requests have logarithmic lookup without a second collection.
fn removal_keys(mut tags: Vec<String>) -> Vec<String> {
    for tag in &mut tags {
        *tag = query::normalize(tag);
    }
    tags.sort_unstable();
    tags.dedup();
    tags
}

fn remove_tags(old: &Asset, keys: &[String], timestamp: u64) -> Option<Asset> {
    if keys.is_empty() {
        return None;
    }
    let selected = |tag: &String| {
        let needle = normalized_tag(tag);
        keys.binary_search_by(|key| key.as_str().cmp(&needle))
            .is_ok()
    };
    // Most selected assets may not have any checked labels. Wait for a hit
    // before cloning the row, then continue after it without rescanning.
    let first = old.tags.iter().position(selected)?;
    let mut row = old.clone();
    row.tags.remove(first);
    row.tags
        .extract_if(first.., |tag| selected(tag))
        .for_each(drop);
    row.modified = timestamp;
    Some(row)
}

// Keep only the values that changed. A bulk favorite operation does not pin
// another copy of every path, note, tag list and annotation in memory.
enum Previous {
    Favorite(bool),
    Rating(u8),
    Title(String),
    Note(String),
    Source(String),
    Tags(Vec<String>),
    Folders(Vec<String>),
    Removed(u64),
    Marks(Vec<Value>),
}
impl Previous {
    fn diff(old: Asset, new: &Asset) -> Self {
        if old.entry.favorite != new.entry.favorite {
            Self::Favorite(old.entry.favorite)
        } else if old.rating != new.rating {
            Self::Rating(old.rating)
        } else if old.removed != new.removed {
            Self::Removed(old.removed)
        } else if old.entry.title != new.entry.title {
            Self::Title(old.entry.title)
        } else if old.tags != new.tags {
            Self::Tags(old.tags)
        } else if old.folders != new.folders {
            Self::Folders(old.folders)
        } else if old.marks != new.marks {
            Self::Marks(old.marks)
        } else if old.note != new.note {
            Self::Note(old.note)
        } else {
            Self::Source(old.source)
        }
    }

    fn restore(&self, row: &mut Asset) {
        match self {
            Self::Favorite(v) => row.entry.favorite = *v,
            Self::Rating(v) => row.rating = *v,
            Self::Removed(v) => row.removed = *v,
            Self::Title(v) => row.entry.title.clone_from(v),
            Self::Tags(v) => row.tags.clone_from(v),
            Self::Folders(v) => row.folders.clone_from(v),
            Self::Note(v) => row.note.clone_from(v),
            Self::Marks(v) => row.marks.clone_from(v),
            Self::Source(v) => row.source.clone_from(v),
        }
    }
    fn bytes(&self) -> usize {
        match self {
            Self::Title(v) | Self::Note(v) | Self::Source(v) => v.capacity(),
            Self::Marks(v) => v
                .iter()
                .map(|m| size_of::<Value>() + m.to_string().len())
                .sum(),
            Self::Tags(v) | Self::Folders(v) => {
                v.capacity() * size_of::<String>() + v.iter().map(String::capacity).sum::<usize>()
            }
            _ => 0,
        }
    }
}
#[derive(Default)]
pub(super) struct Undo {
    rows: Vec<(usize, u64, Previous)>,
    folders: Option<Vec<Folder>>,
    moved: Option<(String, String)>,
    smart: Option<Vec<SmartFolder>>,
    bytes: usize,
}

// Account for nested extension data without serializing it again just to
// measure it. The enclosing struct or collection already counts the Value.
fn json_heap(value: &Value) -> usize {
    match value {
        Value::String(text) => text.capacity(),
        Value::Array(items) => {
            items.capacity() * size_of::<Value>() + items.iter().map(json_heap).sum::<usize>()
        }
        Value::Object(fields) => fields_heap(fields),
        _ => 0,
    }
}

fn fields_heap<'a>(fields: impl IntoIterator<Item = (&'a String, &'a Value)>) -> usize {
    fields
        .into_iter()
        .map(|(key, value)| size_of::<(String, Value)>() + key.capacity() + json_heap(value))
        .sum()
}

impl Library {
    fn edit_row(&self, index: usize, edit: &Edit, timestamp: u64) -> Result<Option<Asset>, String> {
        let old = self.assets.get(index).ok_or("选择中的素材已不存在。")?;
        if let Edit::RemoveTags(keys) = edit {
            return Ok(remove_tags(old, keys, timestamp));
        }
        if let Edit::AddTags(tags) = edit {
            let additions = new_tags(&old.tags, tags);
            if additions.is_empty() {
                return Ok(None);
            }
            let mut row = old.clone();
            row.tags.extend(additions);
            row.modified = timestamp;
            return Ok(Some(row));
        }
        if let Edit::RemoveTagAt { index, expected } = edit
            && old.tags.get(*index) != Some(expected)
        {
            return Ok(None);
        }
        let mut row = old.clone();
        match edit {
            Edit::AddMark(_) | Edit::DeleteMark(_) if old.removed != 0 => {
                return Err("请先恢复素材。".into());
            }
            Edit::AddMark(_) | Edit::DeleteMark(_) if old.thumbnail_only() => {
                return Err("仅有缩略图时无法编辑区域标注。".into());
            }
            Edit::AddMark(mark) => {
                let mut next = mark.clone();
                let text = mark["text"].as_str().unwrap_or_default().trim();
                if text.is_empty() {
                    return Err("请填写标注内容。".into());
                }
                if mark["kind"] != "area" {
                    return Err("请选择图片区域。".into());
                }
                next["text"] = Value::String(text.into());
                row.marks.push(next);
                if !super::store::valid_marks(&row) {
                    return Err("标注区域无效或该标注已存在，请重新选择。".into());
                }
            }
            Edit::DeleteMark(id) => {
                let i = row
                    .marks
                    .iter()
                    .position(|m| m["kind"] == "area" && m["id"] == id.as_str())
                    .ok_or("找不到该区域标注。")?;
                row.marks.remove(i);
            }
            Edit::Favorite(v) if *v != old.entry.favorite => row.entry.favorite = *v,
            Edit::Rating(v) if *v != old.rating => row.rating = *v,
            Edit::Trash(v) if *v != (old.removed != 0) => {
                row.removed = if *v { timestamp } else { 0 }
            }
            Edit::Rename(v) if *v != old.entry.title => row.entry.title.clone_from(v),
            Edit::Note(v) if *v != old.note => row.note.clone_from(v),
            Edit::Source(v) if *v != old.source => row.source.clone_from(v),
            Edit::Tags(v) if *v != old.tags => row.tags.clone_from(v),
            Edit::RemoveTagAt { index, .. } => {
                row.tags.remove(*index);
            }
            Edit::AddFolder(v) if !old.folders.contains(v) => row.folders.push(v.clone()),
            Edit::RemoveFolder(v) if old.folders.contains(v) => row.folders.retain(|f| f != v),
            _ => return Ok(None),
        }
        row.modified = timestamp;
        Ok(Some(row))
    }
    pub fn apply(&mut self, ids: &[usize], edit: Edit) -> Result<usize, String> {
        let edit = match edit {
            Edit::AddMark(_) | Edit::DeleteMark(_) if ids.len() != 1 => {
                return Err("请只选择一张图片进行标注。".into());
            }
            Edit::RemoveTagAt { .. } if ids.len() != 1 => {
                return Err("请只选择一项素材移除单个标签。".into());
            }
            Edit::Rating(v) if v > 5 => return Err("评分应为 0 至 5。".into()),
            Edit::Rename(v) => Edit::Rename(name(&v)?),
            Edit::Tags(v) => Edit::Tags(new_tags(&[], &v)),
            Edit::AddTags(v) => Edit::AddTags(new_tags(&[], &v)),
            Edit::RemoveTags(v) => Edit::RemoveTags(removal_keys(v)),
            Edit::AddFolder(ref v) | Edit::RemoveFolder(ref v)
                if !self.folders.iter().any(|f| &f.id == v) =>
            {
                return Err("找不到指定文件夹。".into());
            }
            edit => edit,
        };
        let timestamp = now();
        let mut seen = HashSet::new();
        let mut change = Change::default();
        for &i in ids {
            if seen.insert(i)
                && let Some(row) = self.edit_row(i, &edit, timestamp)?
            {
                change.put.push((i, row));
            }
        }
        self.commit(change, &mut [], true)
    }

    // The most recent committed edit already owns the old tags for exactly
    // the changed IDs. No-op writes have no inverse and must never replay one.
    pub(super) fn refresh_tag_counts(&self, changed: usize, counts: &mut Counts) -> Option<()> {
        if changed == 0 {
            return Some(());
        }
        let last = self.undo.back().filter(|u| u.rows.len() == changed)?;
        for (index, _, prior) in &last.rows {
            let Previous::Tags(tags) = prior else {
                return None;
            };
            let row = self.assets.get(*index)?;
            if row.removed == 0 {
                counts.replace_tags(tags, &row.tags)?;
            }
        }
        Some(())
    }

    // Persist first. The live catalog, indexes and undo stack stay unchanged
    // if another writer wins, storage fills up or an export is cancelled.
    pub(super) fn commit(
        &mut self,
        change: Change,
        files: &mut [super::store::Pending],
        remember: bool,
    ) -> Result<usize, String> {
        let count = change.put.len();
        if count == 0 && change.folders.is_none() && change.smart.is_none() {
            return Ok(0);
        }
        super::store::persist(self, &change, files)?;
        self.revision += 1;
        let mut inverse = Undo::default();
        for (index, item) in change.put {
            self.text.update(index, self.assets.get(index), &item);
            if index == self.assets.len() {
                self.assets.push(item);
            } else {
                let old = std::mem::replace(&mut self.assets[index], item);
                if remember {
                    let modified = old.modified;
                    let prev = Previous::diff(old, &self.assets[index]);
                    inverse.bytes += prev.bytes();
                    inverse.rows.push((index, modified, prev));
                }
            }
        }
        self.text.compact(&self.assets);
        if let Some(folders) = change.folders {
            inverse.folders = Some(std::mem::replace(&mut self.folders, folders));
        }
        if let Some(smart) = change.smart {
            inverse.smart = Some(std::mem::replace(&mut self.smart, smart));
        }
        if remember {
            inverse.bytes += inverse.rows.capacity() * size_of::<(usize, u64, Previous)>();
            if let Some(ref list) = inverse.folders {
                inverse.bytes += list
                    .iter()
                    .map(|f| {
                        size_of::<Folder>()
                            + f.id.len()
                            + f.name.len()
                            + f.parent.len()
                            + fields_heap(&f.extra)
                    })
                    .sum::<usize>();
            }
            if let Some(ref list) = inverse.smart {
                inverse.bytes += list
                    .iter()
                    .map(|f| {
                        size_of::<SmartFolder>()
                            + f.id.len()
                            + f.name.len()
                            + json_heap(&f.filters)
                            + fields_heap(&f.extra)
                    })
                    .sum::<usize>();
            }
            self.remember(inverse);
        }
        Ok(count)
    }

    fn remember(&mut self, inverse: Undo) {
        self.undo.push_back(inverse);
        while self.undo.len() > 1
            && (self.undo.len() > 30
                || self.undo.iter().map(|c| c.bytes).sum::<usize>() > 20 * 1024 * 1024)
        {
            self.undo.pop_front();
        }
    }

    pub fn undo(&mut self) -> Result<usize, String> {
        let Some(previous) = self.undo.back() else {
            return Ok(0);
        };
        let put = previous
            .rows
            .iter()
            .map(|(index, modified, old)| {
                let mut row = self.assets[*index].clone();
                old.restore(&mut row);
                row.modified = *modified;
                (*index, row)
            })
            .collect();
        let folders = if let Some((id, parent)) = &previous.moved {
            let i = self.folder_index(id)?;
            let mut folders = self.folders.clone();
            folders[i].parent.clone_from(parent);
            Some(folders)
        } else {
            previous.folders.clone()
        };
        let change = Change {
            put,
            folders,
            smart: previous.smart.clone(),
        };
        let count = self.commit(change, &mut [], false)?;
        self.undo.pop_back();
        Ok(count)
    }

    fn unused_folder_name(
        &self,
        title: &str,
        parent: &str,
        exclude: &str,
    ) -> Result<String, String> {
        let title = name(title)?;
        if title.encode_utf16().count() > 120 {
            return Err("文件夹名称须为 1 至 120 个字符。".into());
        }
        let key = query::normalize(&title);
        if self
            .folders
            .iter()
            .any(|f| f.parent == parent && f.id != exclude && query::normalize(&f.name) == key)
        {
            return Err("同一层级已有同名文件夹。".into());
        }
        Ok(title)
    }
    pub fn undo_len(&self) -> usize {
        self.undo.back().map_or(0, |previous| previous.rows.len())
    }

    fn folder_index(&self, id: &str) -> Result<usize, String> {
        self.folders
            .iter()
            .position(|f| f.id == id)
            .ok_or_else(|| "找不到指定文件夹。".into())
    }

    pub fn folder_move_targets(&self, id: &str) -> Result<FolderTargets, String> {
        let source = &self.folders[self.folder_index(id)?];
        let rules = MoveRules::new(&self.folders, source);
        Ok(FolderTargets {
            root: rules.check("").is_ok(),
            folders: self
                .folders
                .iter()
                .map(|f| rules.check(&f.id).is_ok())
                .collect(),
        })
    }

    /// Reparent a subtree by ID. An empty parent denotes the library root.
    pub fn move_folder(&mut self, id: &str, parent: &str) -> Result<(), String> {
        let i = self.folder_index(id)?;
        let source = &self.folders[i];
        if source.parent == parent {
            return Ok(());
        }
        if !parent.is_empty() && !self.folders.iter().any(|f| f.id == parent) {
            return Err("找不到上级文件夹。".into());
        }
        MoveRules::new(&self.folders, source).check(parent)?;
        let mut folders = self.folders.clone();
        let old = std::mem::replace(&mut folders[i].parent, parent.into());
        // v1 writes the folder list atomically. The inverse needs only two
        // IDs; retaining every prior tree would exhaust the undo budget.
        self.commit(
            Change {
                folders: Some(folders),
                ..Default::default()
            },
            &mut [],
            false,
        )?;
        self.remember(Undo {
            bytes: id.len() + old.capacity(),
            moved: Some((id.to_owned(), old)),
            ..Default::default()
        });
        Ok(())
    }

    pub fn create_folder(&mut self, title: &str, parent: &str) -> Result<String, String> {
        self.create_folder_with_assets(title, parent, &[])
    }
    pub fn create_folder_with_assets(
        &mut self,
        title: &str,
        parent: &str,
        ids: &[usize],
    ) -> Result<String, String> {
        if !parent.is_empty() && !self.folders.iter().any(|f| f.id == parent) {
            return Err("找不到上级文件夹。".into());
        }
        let name = self.unused_folder_name(title, parent, "")?;
        let id = Uuid::new_v4().to_string();
        let mut folders = self.folders.clone();
        folders.push(Folder {
            id: id.clone(),
            name,
            parent: parent.into(),
            ..Default::default()
        });
        let mut change = Change {
            folders: Some(folders),
            ..Default::default()
        };
        let edit = Edit::AddFolder(id.clone());
        let mut seen = HashSet::new();
        let timestamp = now();
        for &i in ids {
            if seen.insert(i)
                && let Some(row) = self.edit_row(i, &edit, timestamp)?
            {
                change.put.push((i, row));
            }
        }
        self.commit(change, &mut [], true)?;
        Ok(id)
    }
    pub fn rename_folder(&mut self, id: &str, title: &str) -> Result<(), String> {
        let mut folders = self.folders.clone();
        let folder = folders
            .iter_mut()
            .find(|f| f.id == id)
            .ok_or("找不到指定文件夹。")?;
        let next = self.unused_folder_name(title, &folder.parent, id)?;
        if folder.name == next {
            return Ok(());
        }
        folder.name = next;
        self.commit(
            Change {
                folders: Some(folders),
                ..Default::default()
            },
            &mut [],
            true,
        )?;
        Ok(())
    }
    pub fn remove_folder(&mut self, id: &str) -> Result<(), String> {
        if !self.folders.iter().any(|f| f.id == id) {
            return Err("找不到指定文件夹。".into());
        }
        let subtree = query::subtree(&self.folders, id);
        let folders = self
            .folders
            .iter()
            .filter(|f| !subtree.contains(f.id.as_str()))
            .cloned()
            .collect();
        let smart: Vec<_> = self
            .smart
            .iter()
            .filter(|s| {
                s.filters["scope"] != "folder"
                    || !s.filters["folder"]
                        .as_str()
                        .is_some_and(|id| subtree.contains(id))
            })
            .cloned()
            .collect();
        let mut change = Change {
            folders: Some(folders),
            smart: (smart.len() != self.smart.len()).then_some(smart),
            ..Default::default()
        };
        for (i, a) in self.assets.iter().enumerate() {
            if a.folders.iter().any(|v| subtree.contains(v.as_str())) {
                let mut row = a.clone();
                row.folders.retain(|v| !subtree.contains(v.as_str()));
                change.put.push((i, row));
            }
        }
        self.commit(change, &mut [], true)?;
        Ok(())
    }

    pub fn save_smart(&mut self, title: &str, filters: Value) -> Result<String, String> {
        let name = name(title)?;
        let key = query::normalize(&name);
        if self.smart.iter().any(|s| query::normalize(&s.name) == key) {
            return Err("已有同名智能文件夹。".into());
        }
        let id = Uuid::new_v4().to_string();
        let mut smart = self.smart.clone();
        smart.push(SmartFolder {
            id: id.clone(),
            name,
            filters,
            ..Default::default()
        });
        self.commit(
            Change {
                smart: Some(smart),
                ..Default::default()
            },
            &mut [],
            true,
        )?;
        Ok(id)
    }
    pub fn remove_smart(&mut self, id: &str) -> Result<(), String> {
        let mut smart = self.smart.clone();
        smart.retain(|s| s.id != id);
        if smart.len() == self.smart.len() {
            return Err("找不到指定智能文件夹。".into());
        }
        self.commit(
            Change {
                smart: Some(smart),
                ..Default::default()
            },
            &mut [],
            true,
        )?;
        Ok(())
    }
}

#[test]
#[ignore = "cargo test --release --locked --lib benchmark_remove_tags -- --ignored --nocapture"]
fn benchmark_remove_tags() {
    use std::time::{Duration, Instant};
    const N: usize = 20_000;
    let template: Asset = serde_json::from_value(serde_json::json!({
        "id":"", "name":"海报素材", "ext":"jpg", "size":1, "width":1024, "height":768,
        "created":0, "modified":0, "removed":0, "rating":4, "favorite":false,
        "tags":["素材", "poster"], "folders":["f"], "note":"冬日山谷", "source":"",
        "colors":[], "fingerprint":"0000000000000000", "duration":0
    }))
    .unwrap();
    let assets: Vec<_> = (0..N)
        .map(|i| {
            let mut a = template.clone();
            a.id = format!("{i:064x}");
            a.tags[1] = ["Ｐｏｓｔｅｒ", " Poster ", "poster", "poster"][i % 4].into();
            a.tags.push(format!("主题{:04}", i * 43 % 5000));
            a.tags.push(format!("作者{:04}", i * 31 % 5000));
            a
        })
        .collect();
    for (n, common) in [
        (1, true),
        (2, true),
        (1, false),
        (2, false),
        (100, false),
        (500, false),
    ] {
        let labels = if common {
            assets[0].tags[..n].to_vec()
        } else {
            (0..n).map(|i| format!("主题{i:04}")).collect()
        };
        let mut samples: [Vec<Duration>; 2] = Default::default();
        let hits = if common { N } else { n * 4 };
        for turn in 0..7 {
            let mut reference = None;
            for k in [turn % 2, 1 - turn % 2] {
                let input = labels.clone();
                // Prepare the staged rows, excluding I/O, undo and UI refresh.
                let start = Instant::now();
                let keys = if k == 0 {
                    input.iter().map(|t| query::normalize(t)).collect()
                } else {
                    removal_keys(input)
                };
                let rows: Vec<_> = assets
                    .iter()
                    .enumerate()
                    .filter_map(|(i, old)| {
                        let row = if k == 0 {
                            // Original edit_row implementation, including no-op clones.
                            let mut row = old.clone();
                            row.tags.retain(|t| !keys.contains(&query::normalize(t)));
                            if row.tags == old.tags {
                                return None;
                            }
                            row.modified = 42;
                            row
                        } else {
                            remove_tags(old, &keys, 42)?
                        };
                        Some((i, row))
                    })
                    .collect();
                samples[k].push(start.elapsed());
                assert_eq!(rows.len(), hits);
                let check: Vec<_> = rows
                    .into_iter()
                    .map(|(i, row)| (i, row.tags, row.modified))
                    .collect();
                if let Some(other) = &reference {
                    assert_eq!(&check, other);
                } else {
                    reference = Some(check);
                }
            }
        }
        for times in &mut samples {
            times.sort_unstable();
        }
        println!(
            "{N} 项 · 勾选 {n} 个标签，命中 {hits} 项，7 轮交替准备更改中位数 原实现 {:.2?} 当前 {:.2?}",
            samples[0][3], samples[1][3]
        );
    }
}
