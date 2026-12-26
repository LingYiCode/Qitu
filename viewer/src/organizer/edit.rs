// SPDX-License-Identifier: AGPL-3.0-only
use super::{Asset, Change, Counts, Folder, Library, SmartFolder, now, query};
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
    AddFolder(String),
    RemoveFolder(String),
    Trash(bool),
    AddMark(Value),
    DeleteMark(String),
}

fn name(text: &str) -> Result<String, String> {
    let value = text.trim();
    if value.is_empty() {
        return Err("名称不能为空。".into());
    }
    Ok(value.to_owned())
}
pub(super) fn clean(tags: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    tags.iter()
        .map(|v| v.trim())
        .filter(|v| !v.is_empty() && seen.insert(query::normalize(v)))
        .map(str::to_owned)
        .collect()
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
    smart: Option<Vec<SmartFolder>>,
    bytes: usize,
}

impl Library {
    fn edit_row(&self, index: usize, edit: &Edit, timestamp: u64) -> Result<Option<Asset>, String> {
        let old = self.assets.get(index).ok_or("选择中的素材已不存在。")?;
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
            Edit::AddTags(v) => {
                row.tags.extend(v.iter().cloned());
                row.tags = clean(&row.tags);
                if row.tags == old.tags {
                    return Ok(None);
                }
            }
            Edit::RemoveTags(v) => {
                row.tags.retain(|t| !v.contains(&query::normalize(t)));
                if row.tags == old.tags {
                    return Ok(None);
                }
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
            Edit::Rating(v) if v > 5 => return Err("评分应为 0 至 5。".into()),
            Edit::Rename(v) => Edit::Rename(name(&v)?),
            Edit::Tags(v) => Edit::Tags(clean(&v)),
            Edit::AddTags(v) => Edit::AddTags(clean(&v)),
            Edit::RemoveTags(v) => {
                Edit::RemoveTags(v.iter().map(|t| query::normalize(t)).collect())
            }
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
                    .map(|f| size_of::<Folder>() + f.id.len() + f.name.len() + f.parent.len())
                    .sum::<usize>();
            }
            if let Some(ref list) = inverse.smart {
                inverse.bytes += list
                    .iter()
                    .map(|f| {
                        size_of::<SmartFolder>()
                            + f.id.len()
                            + f.name.len()
                            + f.filters.to_string().len()
                    })
                    .sum::<usize>();
            }
            self.undo.push_back(inverse);
            while self.undo.len() > 1
                && (self.undo.len() > 30
                    || self.undo.iter().map(|c| c.bytes).sum::<usize>() > 20 * 1024 * 1024)
            {
                self.undo.pop_front();
            }
        }
        Ok(count)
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
        let change = Change {
            put,
            folders: previous.folders.clone(),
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
