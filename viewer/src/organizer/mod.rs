// SPDX-License-Identifier: AGPL-3.0-only
//! Writable Qitu.library v1 storage for the native organizer. The read-only
//! viewer never initializes this module or writes settings.
mod color;
mod eagle;
mod edit;
mod expression;
mod import;
mod index;
mod prefs;
mod query;
mod store;
pub(crate) mod svg;
mod visual;

use crate::model::Entry;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub use color::Color;
pub use edit::{Edit, FolderTargets};
pub use import::ImportReport;
pub use prefs::Preferences;
pub use query::{Counts, Query, Sort, TagPath};
pub use store::LibraryLocation;
pub use visual::rgb as lab;

// Trim the spare capacity of common short lists while the allocator
// can reuse it on the next item instead of after the complete snapshot.
fn strings<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let mut values = Vec::<String>::deserialize(d)?;
    values.shrink_to_fit();
    Ok(values)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asset {
    #[serde(flatten)]
    pub entry: Details,
    pub id: String,
    pub ext: String,
    pub size: u64,
    pub created: u64,
    pub modified: u64,
    pub removed: u64,
    pub rating: u8,
    #[serde(deserialize_with = "strings")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "strings")]
    pub folders: Vec<String>,
    pub note: String,
    pub source: String,
    #[serde(deserialize_with = "color::palette")]
    pub colors: Vec<Color>,
    pub fingerprint: String,
    pub duration: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Value>,
    // Preserve unknown library metadata across edits, including future v1 fields.
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Details {
    #[serde(rename = "name")]
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub favorite: bool,
}

/// Both the loose-file viewer and the manager resolve paths on a cache miss.
/// A managed item retains only its digest and extension in the catalog.
pub trait MediaSource: Copy {
    fn has_thumbnail(self) -> bool;
    fn thumbnail_only(self) -> bool;
    fn paths(self) -> (PathBuf, Option<PathBuf>);
    fn paths_for(self, edge: u32) -> (PathBuf, Option<PathBuf>) {
        let (original, thumbnail) = self.paths();
        if edge > crate::decode::THUMB_EDGE && !self.thumbnail_only() {
            (original, None)
        } else {
            (original, thumbnail)
        }
    }
}
impl MediaSource for &Entry {
    fn thumbnail_only(self) -> bool {
        self.thumb.is_some()
            && self
                .path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(crate::decode::thumbnail_only)
    }

    fn has_thumbnail(self) -> bool {
        self.thumb.is_some()
    }
    fn paths(self) -> (PathBuf, Option<PathBuf>) {
        (self.path.clone(), self.thumb.clone())
    }
}

#[derive(Clone, Copy)]
pub struct Item<'a> {
    root: &'a Path,
    asset: &'a Asset,
}
impl std::ops::Deref for Item<'_> {
    type Target = Details;
    fn deref(&self) -> &Details {
        &self.asset.entry
    }
}
impl Asset {
    fn thumbnail_only(&self) -> bool {
        if self.ext == "svg" && self.extra.get("staticSvg").and_then(Value::as_bool) == Some(true) {
            return false;
        }
        crate::decode::thumbnail_only(&self.ext)
    }
}
impl MediaSource for Item<'_> {
    fn thumbnail_only(self) -> bool {
        self.asset.thumbnail_only()
    }

    fn has_thumbnail(self) -> bool {
        true
    }
    fn paths(self) -> (PathBuf, Option<PathBuf>) {
        let (path, thumb) = store::paths(self.root, &self.asset.id, &self.asset.ext);
        (path, Some(thumb))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Folder {
    pub id: String,
    pub name: String,
    pub parent: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SmartFolder {
    pub id: String,
    pub name: String,
    pub filters: Value,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Default)]
struct Change {
    put: Vec<(usize, Asset)>,
    folders: Option<Vec<Folder>>,
    smart: Option<Vec<SmartFolder>>,
}

pub struct Library {
    pub root: PathBuf,
    pub name: String,
    pub assets: Vec<Asset>,
    pub folders: Vec<Folder>,
    pub smart: Vec<SmartFolder>,
    id: String,
    revision: u64,
    undo: VecDeque<edit::Undo>,
    text: index::TextIndex,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl Library {
    pub fn entry(&self, index: usize) -> Item<'_> {
        Item {
            root: &self.root,
            asset: &self.assets[index],
        }
    }

    /// Resolve the default personal destination without creating any directories.
    pub fn default_path() -> Result<PathBuf, String> {
        Ok(prefs::directory()?.join("Qitu.library"))
    }

    /// Opening the personal library is explicit. Sample libraries never update it.
    pub fn open_default() -> Result<Self, String> {
        Self::open_or_create(&Self::default_path()?)
    }
    pub fn open_or_create(path: &Path) -> Result<Self, String> {
        store::open(path, true)
    }
    pub fn reopen(path: &Path) -> Result<Self, String> {
        store::open(path, false)
    }
    /// Schedule checkpoint writes on the background executor.
    pub fn needs_snapshot(&self) -> bool {
        (self.revision + 1).is_multiple_of(64)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn clear_undo(&mut self) {
        self.undo.clear()
    }
}

#[cfg(test)]
mod tests;
