// SPDX-License-Identifier: AGPL-3.0-only
//! Read-only import. Never join an untrusted metadata value onto a path:
//! every original must be a direct, regular child of the selected .info.
use super::{query::normalize, store};
use crate::model::{MAX_ITEMS, redirected};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

type FolderPath = Arc<[String]>;
pub(super) struct Collection {
    label: FolderPath,
    paths: HashMap<String, FolderPath>,
}

pub(super) struct Record {
    pub path: PathBuf,
    pub folders: Vec<FolderPath>,
    pub name: String,
    pub tags: Vec<String>,
    pub rating: u8,
    pub note: String,
    pub source: String,
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default().trim()
}
fn strings(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}
fn metadata(directory: &Path, limit: u64) -> Option<Value> {
    let file = directory.join("metadata.json");
    let size = store::regular(&file).ok()??.len();
    if size > limit {
        return None;
    }
    let mut bytes = Vec::with_capacity(size as usize);
    File::open(file)
        .ok()?
        .take(size + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() != size as usize {
        return None;
    }
    let value: Value =
        serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes)).ok()?;
    value.is_object().then_some(value)
}

fn collect_paths(
    nodes: &[Value],
    prefix: &mut Vec<String>,
    paths: &mut HashMap<String, FolderPath>,
    bytes: &mut usize,
) -> Result<(), String> {
    for node in nodes {
        let id = text(&node["id"]);
        let name = text(&node["name"]);
        if id.is_empty() || name.is_empty() {
            continue;
        }
        prefix.push(name.chars().take(120).collect());
        *bytes += prefix
            .iter()
            .map(|s| s.len() + size_of::<String>())
            .sum::<usize>();
        if *bytes > 32 * 1024 * 1024 || prefix.len() > 128 {
            return Err("Eagle 文件夹过多或层级过深。".into());
        }
        paths.insert(id.into(), prefix.clone().into());
        if let Some(children) = node["children"].as_array() {
            collect_paths(children, prefix, paths, bytes)?
        }
        prefix.pop();
    }
    Ok(())
}

impl Collection {
    pub fn open(root: &Path, cancel: &AtomicBool) -> Result<(Self, Vec<PathBuf>), String> {
        let images = root.join("images");
        store::directory(&images, false)?;
        let data =
            metadata(root, 16 * 1024 * 1024).ok_or("无法读取 Eagle 资源库的 metadata.json。")?;
        let folders = data["folders"]
            .as_array()
            .ok_or("未识别到 Eagle 文件夹信息。")?;
        let name = if root
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("library"))
        {
            root.file_stem()
        } else {
            root.file_name()
        };
        let label = format!(
            "{} (Eagle)",
            name.unwrap_or_default().to_string_lossy().trim()
        );
        let mut collection = Self {
            label: vec![label.clone()].into(),
            paths: HashMap::new(),
        };
        collect_paths(folders, &mut vec![label], &mut collection.paths, &mut 0)?;
        let mut groups = Vec::new();
        for item in fs::read_dir(images).map_err(|e| e.to_string())? {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let entry = item.map_err(|e| e.to_string())?;
            let path = entry.path();
            if !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("info"))
            {
                continue;
            }
            let meta = entry.metadata().map_err(|e| e.to_string())?;
            if meta.is_dir() && !redirected(&meta) {
                groups.push(path);
            }
            if groups.len() > MAX_ITEMS {
                return Err("Eagle 资源库超过当前 20 万项上限。".into());
            }
        }
        if groups.is_empty() && !cancel.load(Ordering::Relaxed) {
            return Err("没有找到 images 下的 Eagle 素材目录。".into());
        }
        groups.sort_unstable();
        Ok((collection, groups))
    }
    pub fn read(&self, dir: &Path) -> Option<Record> {
        store::directory(dir, false).ok()?;
        let info = metadata(dir, 2 * 1024 * 1024)?;
        if !matches!(
            info.get("isDeleted"),
            None | Some(Value::Bool(false)) | Some(Value::Null)
        ) {
            return None;
        }
        let name = text(&info["name"]);
        let ext = text(&info["ext"])
            .trim_start_matches('.')
            .to_ascii_lowercase();
        let path = original(dir, &ext, &normalize(name), info["size"].as_u64())?;
        let mut folders: Vec<_> = strings(&info["folders"])
            .filter_map(|id| self.paths.get(id).cloned())
            .collect();
        if folders.is_empty() {
            folders.push(self.label.clone());
        }
        let stars = if info["star"].is_null() {
            &info["rating"]
        } else {
            &info["star"]
        };
        let rating = stars
            .as_u64()
            .or_else(|| text(stars).parse().ok())
            .filter(|n| (1..=5).contains(n))
            .unwrap_or(0) as u8;
        let annotation = text(&info["annotation"]);
        let note = if annotation.is_empty() {
            text(&info["note"])
        } else {
            annotation
        };
        Some(Record {
            path,
            folders,
            name: name.into(),
            tags: strings(&info["tags"]).map(str::to_owned).collect(),
            rating,
            note: note.into(),
            source: text(&info["url"]).into(),
        })
    }
}

fn original(
    dir: &Path,
    extension: &str,
    name: &str,
    expected_size: Option<u64>,
) -> Option<PathBuf> {
    let mut best = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if !super::import::supported(&path) {
            continue;
        }
        let suffix = path.extension()?.to_string_lossy().to_ascii_lowercase();
        let jpeg = |ext: &str| matches!(ext, "jpeg" | "jpg");
        if !extension.is_empty() && extension != suffix && !(jpeg(extension) && jpeg(&suffix)) {
            continue;
        }
        let stem = normalize(&path.file_stem()?.to_string_lossy());
        if stem.starts_with('.')
            || stem == "thumbnail"
            || stem.starts_with("thumbnail_")
            || stem.starts_with("thumbnail-")
            || stem.ends_with("_thumbnail")
            || stem.ends_with("-thumbnail")
        {
            continue;
        }
        let Ok(Some(meta)) = store::regular(&path) else {
            continue;
        };
        let key = (
            stem == name,
            Some(meta.len()) == expected_size,
            meta.len(),
            path,
        );
        if best.as_ref().is_none_or(|prev| prev < &key) {
            best = Some(key);
        }
    }
    best.map(|(_, _, _, path)| path)
}
