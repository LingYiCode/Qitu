// SPDX-License-Identifier: AGPL-3.0-only
//! FolderStore v1. Only a complete, uniquely numbered journal file publishes
//! an edit. Media use content-addressed names; originals are never replaced.
use super::{Asset, Change, Folder, Library, SmartFolder};
use crate::model::{MAX_ITEMS, redirected};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    fs::{self, File, Metadata},
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Component, Path, PathBuf},
};
use uuid::Uuid;

const INVALID: &str = "素材库索引损坏或不完整。请保留原目录，从备份恢复。";
const UNSAFE: &str = "素材库路径包含链接、重解析点或不安全的文件名。";
const CONFLICT: &str = "素材库已在其他窗口更新，请重新打开后再编辑。";
const MAX_INDEX: u64 = 128 * 1024 * 1024;
const LIMIT: &str = "素材库超过当前版本可处理的大小。";
const EXTENSIONS: [&str; 13] = [
    "jpg", "jpeg", "png", "webp", "avif", "gif", "bmp", "svg", "ico", "mp4", "webm", "mov", "m4v",
];

fn io_error(e: io::Error) -> String {
    format!("访问本地文件失败，{e}")
}

fn inspect(path: &Path) -> Result<Option<Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if redirected(&meta) => Err(UNSAFE.into()),
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_error(e)),
    }
}

pub(super) fn regular(path: &Path) -> Result<Option<Metadata>, String> {
    let meta = inspect(path)?;
    if meta.as_ref().is_some_and(|m| !m.is_file()) {
        return Err(UNSAFE.into());
    }
    Ok(meta)
}

// Check each component before descending. Unlike canonicalize, this cannot
// silently follow a junction outside the selected location.
pub(super) fn directory(path: &Path, create: bool) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(UNSAFE.into());
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        if component == Component::ParentDir {
            return Err(UNSAFE.into());
        }
        current.push(component);
        if !matches!(component, Component::Normal(_)) {
            continue;
        }
        match inspect(&current)? {
            Some(m) if m.is_dir() => (),
            Some(_) => return Err(UNSAFE.into()),
            None if create => fs::create_dir(&current).map_err(io_error)?,
            None => return Err("找不到指定目录，请检查位置和访问权限。".into()),
        }
    }
    Ok(())
}

fn child_dir(path: &Path, create: bool) -> Result<bool, String> {
    match inspect(path)? {
        Some(meta) if meta.is_dir() => Ok(true),
        Some(_) => Err(UNSAFE.into()),
        None if create => {
            fs::create_dir(path).map_err(io_error)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

pub(super) fn read_json<T: DeserializeOwned>(path: &Path, limit: u64) -> Result<T, String> {
    let len = regular(path)?.ok_or(INVALID)?.len();
    if len > limit {
        return Err(LIMIT.into());
    }
    let file = File::open(path).map_err(io_error)?;
    serde_json::from_reader(BufReader::with_capacity(64 * 1024, file.take(len + 1)))
        .map_err(|_| INVALID.into())
}

pub(super) struct Pending {
    pub temp: PathBuf,
    pub dest: PathBuf,
    file: Option<File>,
}
impl Pending {
    pub fn new(dest: PathBuf) -> Result<Self, String> {
        let temp = dest.with_file_name(format!(".qitu-{}.tmp", Uuid::new_v4()));
        let file = File::create_new(&temp).map_err(io_error)?;
        Ok(Self {
            temp,
            dest,
            file: Some(file),
        })
    }
    pub fn write(
        &mut self,
        fill: impl FnOnce(&mut BufWriter<File>) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut out = BufWriter::with_capacity(64 * 1024, self.file.take().ok_or(INVALID)?);
        fill(&mut out)?;
        out.flush().map_err(io_error)?;
        out.get_ref().sync_all().map_err(io_error)
    }
    pub fn write_json(&mut self, data: &impl Serialize) -> Result<(), String> {
        self.write(|w| serde_json::to_writer(w, data).map_err(|e| format!("无法写入索引，{e}")))
    }
    // Never replace an existing name, including during a concurrent import.
    pub fn publish(&self) -> Result<(), String> {
        if self.file.is_some() || regular(&self.dest)?.is_some() {
            return Err(CONFLICT.into());
        }
        publish_file(&self.temp, &self.dest).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => CONFLICT.into(),
            io::ErrorKind::Unsupported => {
                "当前磁盘不支持原子发布，请选择支持硬链接的本地磁盘。".into()
            }
            _ => io_error(e),
        })
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.temp);
    }
}

#[derive(Serialize, Deserialize)]
struct Header {
    version: u8,
    id: String,
    name: String,
}

fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}
#[derive(Deserialize)]
struct Record {
    rev: u64,
    change: Changes,
}
#[derive(Deserialize)]
struct Changes {
    #[serde(default, deserialize_with = "present")]
    put: Option<Vec<Asset>>,
    #[serde(default, deserialize_with = "present")]
    remove: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    folders: Option<Vec<Folder>>,
    #[serde(default, deserialize_with = "present")]
    smart: Option<Vec<SmartFolder>>,
}

#[derive(Serialize)]
struct Saved<'a> {
    rev: u64,
    change: SavedChange<'a>,
}
#[derive(Serialize)]
struct SavedChange<'a> {
    put: Vec<&'a Asset>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folders: Option<&'a [Folder]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    smart: Option<&'a [SmartFolder]>,
}

fn hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
pub(super) fn valid_id(id: &str) -> bool {
    hex(id, 64)
}

pub(super) fn valid_marks(a: &Asset) -> bool {
    if a.marks.is_empty() {
        return true;
    }
    let mut seen = HashSet::new();
    let video = matches!(a.ext.as_str(), "mp4" | "webm" | "mov" | "m4v");
    for mark in &a.marks {
        let Some(id) = mark["id"].as_str() else {
            return false;
        };
        if id.is_empty()
            || !seen.insert(id)
            || mark["text"].as_str().is_none_or(|v| v.trim().is_empty())
        {
            return false;
        }
        let valid = match mark["kind"].as_str() {
            Some("time") if video => mark["time"]
                .as_f64()
                .is_some_and(|t| t >= 0.0 && (a.duration == 0.0 || t <= a.duration + 0.01)),
            Some("area") if !video => {
                let r = &mark["region"];
                let fits = |pos: &str, size: &str| {
                    r[pos]
                        .as_f64()
                        .zip(r[size].as_f64())
                        .is_some_and(|(x, w)| x >= 0.0 && w > 0.0 && x + w <= 1.000001)
                };
                fits("x", "width") && fits("y", "height")
            }
            _ => false,
        };
        if !valid {
            return false;
        }
    }
    true
}

pub(super) fn validate(a: &Asset) -> Result<(), String> {
    if !valid_id(&a.id) || !EXTENSIONS.contains(&a.ext.as_str()) {
        return Err(UNSAFE.into());
    }
    if a.rating > 5
        || a.entry.width == 0
        || a.entry.height == 0
        || !a.duration.is_finite()
        || a.duration < 0.
        || !hex(&a.fingerprint, 16)
        || a.colors.iter().any(|s| !super::visual::valid_color(s))
        || !valid_marks(a)
    {
        return Err(INVALID.into());
    }
    Ok(())
}

pub(super) fn paths(root: &Path, id: &str, ext: &str) -> (PathBuf, PathBuf) {
    let shard = &id[..2];
    let location = |area: &str, ext: &str| {
        let mut path =
            PathBuf::with_capacity(root.as_os_str().len() + area.len() + id.len() + ext.len() + 6);
        path.push(root);
        path.push(area);
        path.push(shard);
        path.push(id);
        path.set_extension(ext);
        path
    };
    (location("originals", ext), location("thumbnails", "webp"))
}

fn validate_folders(folders: &[Folder]) -> Result<(), String> {
    let mut parents = HashMap::new();
    for f in folders {
        if f.id.is_empty() || parents.insert(f.id.as_str(), f.parent.as_str()).is_some() {
            return Err(INVALID.into());
        }
    }
    let mut known = HashSet::new();
    for f in folders {
        let mut id = f.id.as_str();
        if known.contains(id) {
            continue;
        }
        let mut chain = HashSet::new();
        while !id.is_empty() && !known.contains(id) {
            if !chain.insert(id) {
                return Err(INVALID.into());
            }
            id = parents.get(id).ok_or(INVALID)?;
        }
        known.extend(chain);
    }
    Ok(())
}

fn validate_smart(folders: &[SmartFolder]) -> Result<(), String> {
    if folders
        .iter()
        .any(|f| f.id.is_empty() || !super::query::valid_filters(&f.filters))
    {
        return Err(INVALID.into());
    }
    Ok(())
}

struct Index {
    rev: u64,
    path: PathBuf,
    full: bool,
    empty: bool,
}
fn index_name(name: &str) -> Option<(u64, bool)> {
    let (kind, number) = name.strip_suffix(".json")?.split_once('-')?;
    if !matches!(kind, "full" | "delta")
        || number.len() != 10
        || !number.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((number.parse().ok()?, kind == "full"))
}

fn records(root: &Path) -> Result<Vec<Index>, String> {
    let dir = root.join("index");
    if !child_dir(&dir, false)? {
        return Err(INVALID.into());
    }
    let mut files = Vec::new();
    for item in fs::read_dir(dir).map_err(io_error)? {
        let item = item.map_err(io_error)?;
        let Some((rev, full)) = index_name(&item.file_name().to_string_lossy()) else {
            continue;
        };
        let meta = item.metadata().map_err(io_error)?;
        if redirected(&meta) || !meta.is_file() {
            return Err(UNSAFE.into());
        }
        if meta.len() > MAX_INDEX || files.len() >= 4096 {
            return Err(LIMIT.into());
        }
        files.push(Index {
            rev,
            full,
            path: item.path(),
            empty: meta.len() == 0,
        });
    }
    files.sort_unstable_by_key(|i| i.rev);
    let newest = files.last().map(|i| i.rev);
    let retries: HashSet<_> = files
        .windows(2)
        .filter_map(|w| (w[0].rev == w[1].rev).then_some(w[0].rev))
        .collect();
    files.retain(|i| !i.empty || (Some(i.rev) != newest && !retries.contains(&i.rev)));
    if files.windows(2).any(|w| w[0].rev == w[1].rev) {
        return Err(INVALID.into());
    }
    if let Some(start) = files.iter().rposition(|f| f.full) {
        files.drain(..start);
    }
    let mut revision = 0;
    for index in &files {
        if index.empty || (!index.full && index.rev != revision + 1) {
            return Err(INVALID.into());
        }
        revision = index.rev;
    }
    Ok(files)
}

#[cfg(not(windows))]
fn publish_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)
}

#[cfg(windows)]
fn publish_file(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(src: *const u16, dst: *const u16, options: u32) -> i32;
    }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (src, dst) = (wide(from), wide(to));
    // SAFETY: both buffers are owned, NUL-terminated paths. No replace flag.
    // Rename works on removable exFAT media without requiring hard links.
    if unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), 0) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn header(root: &Path) -> Result<Header, String> {
    let h: Header = read_json(&root.join("qitu.json"), 1024 * 1024)?;
    if h.version != 1 || h.id.is_empty() {
        return Err("不支持的栖图素材库版本。".into());
    }
    Ok(h)
}

fn check_media(root: &Path, empty: bool) -> Result<(), String> {
    const ORPHANS: &str = "素材库仍有文件，但没有可用索引。请保留原目录并恢复 index，或在新库中导入 originals 里的原件。";
    for name in ["originals", "thumbnails"] {
        let area = root.join(name);
        if !child_dir(&area, false)? {
            continue;
        }
        for part in fs::read_dir(area).map_err(io_error)? {
            let part = part.map_err(io_error)?;
            let path = part.path();
            let name = part.file_name().to_string_lossy().to_ascii_lowercase();
            if !hex(&name, 2) {
                if empty
                    && name
                        .rsplit_once('.')
                        .is_some_and(|(_, ext)| EXTENSIONS.contains(&ext))
                    && regular(&path)?.is_some_and(|m| m.len() > 0)
                {
                    return Err(ORPHANS.into());
                }
                continue;
            }
            // Check each shard once. The decoder also rejects links to files
            // when it lazily opens each individual thumbnail or original.
            if !child_dir(&path, false)? {
                return Err(INVALID.into());
            }
            if empty {
                for item in fs::read_dir(path).map_err(io_error)? {
                    let item = item.map_err(io_error)?;
                    if regular(&item.path())?.is_some_and(|m| m.len() > 0) {
                        return Err(ORPHANS.into());
                    }
                }
            }
        }
    }
    Ok(())
}

fn locate(input: &Path, create: bool) -> Result<PathBuf, String> {
    let input = std::path::absolute(input).map_err(io_error)?;
    directory(&input, create)?;
    if regular(&input.join("qitu.json"))?.is_some() {
        return Ok(input);
    }
    let name = input
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if !create {
        return Err("找不到上次的素材库，请重新选择原目录。".into());
    }
    let root = if name == "qitu.library" {
        input
    } else {
        let images = input.join("images");
        if name.ends_with(".library")
            || (regular(&input.join("metadata.json"))?.is_some()
                && child_dir(&images, false)?
                && fs::read_dir(&images).map_err(io_error)?.any(|e| {
                    e.map_or(true, |e| {
                        e.file_name()
                            .to_string_lossy()
                            .to_ascii_lowercase()
                            .ends_with(".info")
                    })
                }))
        {
            return Err("请选择栖图素材库或其上级文件夹，不能在其他应用的资源库中建库。".into());
        }
        let index = input.join("index");
        if child_dir(&index, false)? {
            if fs::read_dir(&index).map_err(io_error)?.any(|e| {
                e.map_or(true, |e| {
                    index_name(&e.file_name().to_string_lossy()).is_some()
                })
            }) {
                return Err(INVALID.into());
            }
            check_media(&input, true)?;
        }
        input.join("Qitu.library")
    };
    child_dir(&root, true)?;
    if regular(&root.join("qitu.json"))?.is_some() {
        return Ok(root);
    }
    if fs::read_dir(&root).map_err(io_error)?.next().is_some() {
        return Err("Qitu.library 已有其他内容且缺少 qitu.json，请从备份恢复。".into());
    }
    let name = root
        .parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .unwrap_or("本地素材库")
        .to_owned();
    let h = Header {
        version: 1,
        id: Uuid::new_v4().to_string(),
        name,
    };
    let mut file = Pending::new(root.join("qitu.json"))?;
    file.write_json(&h)?;
    child_dir(&root.join("index"), true)?;
    file.publish()?;
    Ok(root)
}

pub(super) fn open(input: &Path, create: bool) -> Result<Library, String> {
    let root = locate(input, create)?;
    let Header { id, name, .. } = header(&root)?;
    let files = records(&root)?;
    check_media(&root, files.is_empty())?;
    let mut revision = 0;
    let mut assets: Vec<Asset> = Vec::new();
    // During replay the map owns each ID in place of its asset. Move live IDs
    // back after the last delta; superseded or removed rows remain empty.
    let mut positions = HashMap::new();
    let mut folders = Vec::new();
    let mut smart = Vec::new();
    for file in files {
        let Record { rev, change } = read_json(&file.path, MAX_INDEX)?;
        if rev != file.rev
            || (file.full
                && (change.put.is_none() || change.folders.is_none() || change.smart.is_none()))
        {
            return Err(INVALID.into());
        }
        if let Some(next) = change.folders {
            validate_folders(&next)?;
            folders = next;
        }
        if let Some(next) = change.smart {
            validate_smart(&next)?;
            smart = next;
        }
        if let Some(put) = change.put {
            if put.len() > MAX_ITEMS {
                return Err(LIMIT.into());
            }
            positions.reserve(put.len().saturating_sub(positions.len()));
            if assets.is_empty() {
                assets = put;
                // Adopt the first snapshot buffer directly. A repeated id
                // replaces its earlier row while retaining that row's order.
                for i in 0..assets.len() {
                    validate(&assets[i])?;
                    let id = std::mem::take(&mut assets[i].id);
                    let first = *positions.entry(id).or_insert(i);
                    if first != i {
                        assets.swap(first, i);
                    }
                }
            } else {
                for mut a in put {
                    validate(&a)?;
                    let full = positions.len() >= MAX_ITEMS;
                    match positions.entry(std::mem::take(&mut a.id)) {
                        Entry::Occupied(slot) => assets[*slot.get()] = a,
                        Entry::Vacant(slot) => {
                            if full {
                                return Err(LIMIT.into());
                            }
                            slot.insert(assets.len());
                            assets.push(a);
                        }
                    }
                }
            }
        }
        for id in change.remove.unwrap_or_default() {
            if !valid_id(&id) {
                return Err(UNSAFE.into());
            }
            positions.remove(&id);
        }
        revision = rev;
    }
    let gaps = assets.len() != positions.len();
    for (id, i) in positions {
        assets[i].id = id;
    }
    if gaps {
        assets.retain(|a| !a.id.is_empty());
    }
    let text = super::index::TextIndex::build(&assets);
    Ok(Library {
        root,
        name,
        id,
        assets,
        text,
        folders,
        smart,
        revision,
        undo: Default::default(),
    })
}

fn writable(lib: &Library) -> Result<(File, Vec<Index>), String> {
    directory(&lib.root, false)?;
    let path = lib.root.join(".qitu-write.lock");
    regular(&path)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(io_error)?;
    lock.try_lock()
        .map_err(|_| "素材库正在写入，请稍后重试。")?;
    if header(&lib.root)?.id != lib.id {
        return Err(CONFLICT.into());
    }
    let history = records(&lib.root)?;
    if history.last().map_or(0, |i| i.rev) != lib.revision {
        return Err(CONFLICT.into());
    }
    if history.is_empty() {
        check_media(&lib.root, true)?;
    }
    Ok((lock, history))
}

// Write an explicit empty snapshot before staging a first import. Even a
// crash after publishing some media leaves a readable committed catalog.
pub(super) fn prepare_import(lib: &Library) -> Result<(), String> {
    let (_lock, history) = writable(lib)?;
    if history.is_empty() {
        let mut initial = Pending::new(lib.root.join("index/full-0000000000.json"))?;
        initial.write_json(&Saved {
            rev: 0,
            change: SavedChange {
                put: vec![],
                folders: Some(&[]),
                smart: Some(&[]),
            },
        })?;
        initial.publish()?;
    }
    Ok(())
}

pub(super) fn persist(lib: &Library, change: &Change, files: &mut [Pending]) -> Result<(), String> {
    let (_lock, history) = writable(lib)?;
    let rev = lib.revision + 1;
    if rev > 9_999_999_999 {
        return Err(LIMIT.into());
    }
    let mut full = lib.needs_snapshot();
    let name = |full: bool| {
        lib.root.join("index").join(format!(
            "{}-{rev:010}.json",
            if full { "full" } else { "delta" }
        ))
    };
    // A Web File System API crash may leave a zero-byte placeholder.
    if regular(&name(full))?.is_some_and(|m| m.len() == 0) {
        full = !full;
    }
    let mut pending = Pending::new(name(full))?;
    if let Some(f) = &change.folders {
        validate_folders(f)?
    }
    if let Some(f) = &change.smart {
        validate_smart(f)?
    }
    let mut put = Vec::new();
    if full {
        put.extend(lib.assets.iter());
    }
    for (i, asset) in &change.put {
        validate(asset)?;
        let row = asset;
        if full && *i < put.len() {
            put[*i] = row
        } else {
            put.push(row)
        }
    }
    let saved = SavedChange {
        put,
        folders: change
            .folders
            .as_deref()
            .or_else(|| full.then_some(lib.folders.as_slice())),
        smart: change
            .smart
            .as_deref()
            .or_else(|| full.then_some(lib.smart.as_slice())),
    };
    pending.write_json(&Saved { rev, change: saved })?;
    if regular(&pending.temp)?.ok_or(INVALID)?.len() > MAX_INDEX {
        return Err(LIMIT.into());
    }
    for file in files.iter() {
        file.publish()?
    }
    pending.publish()?;
    // Only compact managed, superseded index files, after the snapshot has
    // been published. Originals and thumbnails are never deleted on edit.
    if full {
        for old in history {
            let _ = fs::remove_file(old.path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replay_preserves_ids_order_and_short_lists_after_replacements() {
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let temp = Temp(std::env::temp_dir().join(format!("qitu-replay-{}", Uuid::new_v4())));
        let root = Library::open_or_create(&temp.0).unwrap().root;
        let id = |n: u32| format!("{n:064x}");
        let row = |n, name: &str| {
            json!({
                "id": id(n), "name": name, "ext":"png", "size": 1, "width":1, "height":1,
                "favorite":false, "rating":0, "duration":0.0, "created":1, "modified":1, "removed":0,
                "tags":["中","文","三","四","五","六","七"], "folders":[], "source":"", "note":"",
                "colors":["#aB0cF9"], "fingerprint":"0000000000000000"
            })
        };
        let write = |file: &str, rev, change| {
            let record = json!({"rev": rev, "change": change});
            fs::write(
                root.join("index").join(file),
                serde_json::to_vec(&record).unwrap(),
            )
            .unwrap();
        };
        write(
            "full-0000000001.json",
            1,
            json!({
                "put": [row(1,"旧名"),row(2,"移除"),row(1,"新版"),row(3,"待更新")],
                "folders": [], "smart": []
            }),
        );
        write(
            "delta-0000000002.json",
            2,
            json!({
                "put":[row(3,"新名"),row(4,"添加"),row(4,"再改")], "remove":[id(2),id(9)]
            }),
        );
        write("delta-0000000003.json", 3, json!({"put":[row(2,"重加")]}));
        let library = Library::reopen(&root).unwrap();
        let live: Vec<_> = library
            .assets
            .iter()
            .map(|a| (a.id.clone(), a.entry.title.as_str()))
            .collect();
        assert_eq!(
            live,
            [
                (id(1), "新版"),
                (id(3), "新名"),
                (id(4), "再改"),
                (id(2), "重加")
            ]
        );
        let saved = serde_json::to_value(&library.assets[0]).unwrap();
        assert_eq!(saved, row(1, "新版"));
        let mut bad = row(2, "损坏");
        bad["colors"] = json!(["#12345Ｇ"]);
        write(
            "delta-0000000004.json",
            4,
            json!({"put":[bad,row(2,"忽略前项")]}),
        );
        assert!(Library::reopen(&root).is_err());
    }
}
