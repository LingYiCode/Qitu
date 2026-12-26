// SPDX-License-Identifier: AGPL-3.0-only
//! Read the same v1 journal as FolderStore, without creating files or walking
//! the originals directory as an ordinary photo folder.
use crate::model::{Entry, MAX_ITEMS, redirected, supported};
use serde::{
    Deserialize,
    de::{self, DeserializeOwned, IgnoredAny, SeqAccess, Visitor},
};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU8, Ordering},
};

const INVALID: &str = "栖图素材库索引损坏或不完整，请检查备份。";
const UNSAFE: &str = "素材库包含链接、重解析点或不安全的文件名，已停止读取。";
const STOPPED: &str = "已停止读取。";
const LIMIT: &str = "素材库索引过大，速览最多支持 20 万项。";
const MAX_INDEX: u64 = 128 * 1024 * 1024;
const BATCH: usize = 256;

fn check(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err(STOPPED.into())
    } else {
        Ok(())
    }
}

// Every component below the chosen root is either fixed by the format or
// derived from a checked ID. Never follow a link at any of those components.
fn metadata(path: &Path, directory: bool) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if redirected(&m) => Err(UNSAFE.into()),
        Ok(m) if (directory && m.is_dir()) || (!directory && m.is_file()) => Ok(Some(m)),
        Ok(_) => Err(INVALID.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("无法读取素材库，请检查访问权限。".into()),
    }
}

struct Reader<'a> {
    file: File,
    cancel: &'a AtomicBool,
}
impl Read for Reader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other(STOPPED));
        }
        self.file.read(buf)
    }
}

fn parse<T: DeserializeOwned>(path: &Path, limit: u64, cancel: &AtomicBool) -> Result<T, String> {
    let len = metadata(path, false)?.ok_or(INVALID)?.len();
    if len > limit {
        return Err(LIMIT.into());
    }
    let file = File::open(path).map_err(|_| INVALID)?;
    let reader = BufReader::with_capacity(64 * 1024, Reader { file, cancel }.take(len + 1));
    let value = serde_json::from_reader(reader);
    check(cancel)?;
    value.map_err(|_| INVALID.into())
}

#[derive(Deserialize)]
struct Header {
    version: u64,
    id: String,
    #[serde(rename = "name")]
    _name: String,
}
#[derive(Deserialize)]
struct Record {
    rev: u64,
    change: Change,
}

// Limit the array during deserialization, including a malicious remove list.
// Unknown fields (notes, tags, palettes and marks) are not materialized.
fn list<'de, D: de::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Vec<T>>, D::Error> {
    struct Rows<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Rows<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("索引数组")
        }
        fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
            let mut out = Vec::new();
            while let Some(item) = seq.next_element()? {
                if out.len() == MAX_ITEMS {
                    return Err(de::Error::custom(LIMIT));
                }
                out.push(item);
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Rows(std::marker::PhantomData)).map(Some)
}
fn present<'de, D: de::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Vec::<IgnoredAny>::deserialize(d).map(|_| true)
}
#[derive(Deserialize)]
struct Change {
    #[serde(default, deserialize_with = "list")]
    put: Option<Vec<Row>>,
    #[serde(default, deserialize_with = "list")]
    remove: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    folders: bool,
    #[serde(default, deserialize_with = "present")]
    smart: bool,
}
#[derive(Deserialize)]
struct Row {
    id: String,
    name: String,
    ext: String,
    created: u64,
    removed: u64,
    width: u32,
    height: u32,
    favorite: bool,
    #[serde(skip)]
    order: usize,
    #[serde(skip)]
    files: AtomicU8,
}

fn valid_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

// Preserve legacy library entries even if only the stored thumbnail can be shown.
fn media_extension(ext: &str) -> bool {
    matches!(
        ext,
        "jpg"
            | "jpeg"
            | "webp"
            | "png"
            | "gif"
            | "ico"
            | "bmp"
            | "svg"
            | "avif"
            | "mp4"
            | "webm"
            | "m4v"
            | "mov"
    )
}

struct Index {
    path: PathBuf,
    rev: u64,
    full: bool,
    empty: bool,
}
fn records(root: &Path, cancel: &AtomicBool) -> Result<Vec<Index>, String> {
    let dir = root.join("index");
    metadata(&dir, true)?.ok_or(INVALID)?;
    let mut files = Vec::new();
    for item in fs::read_dir(dir).map_err(|_| INVALID)? {
        check(cancel)?;
        let item = item.map_err(|_| INVALID)?;
        let name = item.file_name();
        let Some((kind, num)) = name
            .to_str()
            .and_then(|s| s.strip_suffix(".json"))
            .and_then(|s| s.split_once('-'))
        else {
            continue;
        };
        if !matches!(kind, "full" | "delta")
            || num.len() != 10
            || !num.bytes().all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let path = item.path();
        let empty = metadata(&path, false)?.ok_or(INVALID)?.len() == 0;
        if files.len() >= 4096 {
            return Err(LIMIT.into());
        }
        files.push(Index {
            path,
            rev: num.parse().map_err(|_| INVALID)?,
            full: kind == "full",
            empty,
        });
    }
    files.sort_unstable_by_key(|f| f.rev);
    // As in FolderStore, an empty file is unpublished only at the tip or
    // beside a same-revision retry. A hole inside the live chain is corruption.
    let newest = files.last().map(|f| f.rev);
    let retries: HashSet<_> = files
        .windows(2)
        .filter_map(|pair| (pair[0].rev == pair[1].rev).then_some(pair[0].rev))
        .collect();
    files.retain(|f| !f.empty || (Some(f.rev) != newest && !retries.contains(&f.rev)));
    if files.windows(2).any(|w| w[0].rev == w[1].rev) {
        return Err(INVALID.into());
    }
    if let Some(start) = files.iter().rposition(|f| f.full) {
        files.drain(..start);
    }
    Ok(files)
}

fn replay(records: Vec<Index>, cancel: &AtomicBool) -> Result<HashMap<String, Row>, String> {
    let mut catalog = HashMap::<String, Row>::new();
    let (mut revision, mut sequence, mut text) = (0, 0, 0);
    for file in records {
        check(cancel)?;
        if !file.full && file.rev != revision + 1 {
            return Err(INVALID.into());
        }
        let Record { rev, change } = parse(&file.path, MAX_INDEX, cancel)?;
        if rev != file.rev
            || (file.full && (change.put.is_none() || !change.folders || !change.smart))
        {
            return Err(INVALID.into());
        }
        for mut row in change.put.unwrap_or_default() {
            check(cancel)?;
            let id = std::mem::take(&mut row.id);
            if !valid_id(&id) || !media_extension(&row.ext) {
                return Err(UNSAFE.into());
            }
            if row.width == 0 || row.height == 0 {
                return Err(INVALID.into());
            }
            row.order = if let Some(old) = catalog.get(&id) {
                text -= old.name.len();
                old.order
            } else {
                if catalog.len() >= MAX_ITEMS {
                    return Err(LIMIT.into());
                }
                sequence += 1;
                sequence
            };
            text += row.name.len();
            if text > 64 * 1024 * 1024 {
                return Err(LIMIT.into());
            }
            catalog.insert(id, row);
        }
        for id in change.remove.unwrap_or_default() {
            if !valid_id(&id) {
                return Err(UNSAFE.into());
            }
            if let Some(old) = catalog.remove(&id) {
                text -= old.name.len();
            }
        }
        revision = rev;
    }
    Ok(catalog)
}

const ORIGINAL: u8 = 1;
const THUMBNAIL: u8 = 2;

struct Shard {
    path: PathBuf,
    prefix: String,
    kind: u8,
}

fn local(entry: &fs::DirEntry) -> Result<fs::Metadata, String> {
    // A directory entry reports the link itself, including Windows reparse points.
    let info = entry.metadata().map_err(|_| INVALID)?;
    if redirected(&info) {
        return Err(UNSAFE.into());
    }
    Ok(info)
}

fn inspect(
    shard: &Shard,
    rows: &HashMap<String, Row>,
    published: bool,
    cancel: &AtomicBool,
) -> Result<(), String> {
    for file in fs::read_dir(&shard.path).map_err(|_| INVALID)? {
        check(cancel)?;
        let file = file.map_err(|_| INVALID)?;
        if !published {
            if local(&file)?.len() > 0 {
                return Err(INVALID.into());
            }
            continue;
        }
        let name = file.file_name();
        let Some((id, ext)) = name.to_str().and_then(|s| s.split_once('.')) else {
            continue;
        };
        let Some(row) = rows.get(id) else { continue };
        let expected = if shard.kind == ORIGINAL {
            &row.ext
        } else {
            "webp"
        };
        if ext != expected || !id.starts_with(&shard.prefix) {
            continue;
        }
        let info = local(&file)?;
        if info.is_file() && info.len() > 0 {
            row.files.fetch_or(shard.kind, Ordering::Relaxed);
        }
    }
    Ok(())
}

// Enumerate each shard once. On Windows the directory listing already contains
// file attributes. Each record needs just two presence bits, no second path map.
fn check_media(
    root: &Path,
    rows: &HashMap<String, Row>,
    published: bool,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut shards = Vec::new();
    for (area, kind) in [("originals", ORIGINAL), ("thumbnails", THUMBNAIL)] {
        let dir = root.join(area);
        if metadata(&dir, true)?.is_none() {
            continue;
        }
        for entry in fs::read_dir(dir).map_err(|_| INVALID)? {
            check(cancel)?;
            let entry = entry.map_err(|_| INVALID)?;
            let prefix = entry.file_name().to_string_lossy().into_owned();
            let info = local(&entry)?;
            if !published
                && info.is_file()
                && info.len() > 0
                && media_extension(
                    &prefix
                        .rsplit('.')
                        .next()
                        .unwrap_or_default()
                        .to_ascii_lowercase(),
                )
            {
                return Err(INVALID.into());
            }
            if info.is_dir()
                && prefix.len() == 2
                && prefix
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && (!published || !b.is_ascii_uppercase()))
            {
                shards.push(Shard {
                    path: entry.path(),
                    prefix,
                    kind,
                });
            }
        }
    }
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for part in shards.chunks(shards.len().div_ceil(8).max(1)) {
            workers.push(
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        for shard in part {
                            check(cancel)?;
                            inspect(shard, rows, published, cancel)?;
                        }
                        Ok::<(), String>(())
                    })
                    .map_err(|_| "无法启动索引读取线程。")?,
            );
        }
        for worker in workers {
            worker.join().map_err(|_| INVALID)??;
        }
        Ok(())
    })
}

pub fn scan(
    root: &Path,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Vec<Entry>) -> bool,
) -> Result<usize, String> {
    check(cancel)?;
    metadata(root, true)?.ok_or(INVALID)?;
    let header: Header = parse(&root.join("qitu.json"), 1024 * 1024, cancel)?;
    if header.version != 1 || header.id.is_empty() {
        return Err("不支持的栖图素材库版本。".into());
    }
    let records = records(root, cancel)?;
    let published = !records.is_empty();
    let catalog = replay(records, cancel)?;
    check_media(root, &catalog, published, cancel)?;
    let mut rows: Vec<_> = catalog
        .into_iter()
        .filter(|(_, row)| row.removed == 0)
        .collect();
    rows.sort_unstable_by(|(_, a), (_, b)| b.created.cmp(&a.created).then(a.order.cmp(&b.order)));
    let originals = root.join("originals");
    let thumbnails = root.join("thumbnails");
    let mut skipped = 0;
    let mut batch = Vec::with_capacity(BATCH);
    for (id, row) in rows {
        check(cancel)?;
        let files = row.files.load(Ordering::Relaxed);
        let filename = format!("{id}.{}", row.ext);
        if files & ORIGINAL == 0 || !supported(Path::new(&filename)) {
            skipped += 1;
            continue;
        }
        let path = originals.join(&id[..2]).join(&filename);
        let thumb =
            (files & THUMBNAIL != 0).then(|| thumbnails.join(&id[..2]).join(format!("{id}.webp")));
        let title = if row.name.is_empty() {
            filename
        } else {
            row.name
        };
        batch.push(Entry {
            path,
            thumb,
            title,
            width: row.width,
            height: row.height,
            favorite: row.favorite,
        });
        if batch.len() == BATCH && !emit(std::mem::replace(&mut batch, Vec::with_capacity(BATCH))) {
            return Err(STOPPED.into());
        }
    }
    if !batch.is_empty() && !emit(batch) {
        return Err(STOPPED.into());
    }
    Ok(skipped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::sync::atomic::AtomicUsize;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "qitu-index-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            let fixture = Self(dir);
            fixture.write("qitu.json", json!({"version":1,"id":"abc","name":"离线库"}));
            fs::create_dir(fixture.0.join("index")).unwrap();
            fixture
        }
        fn write(&self, path: &str, value: Value) {
            fs::write(self.0.join(path), value.to_string()).unwrap();
        }
        fn media(&self, i: usize) {
            let dir = self.0.join("originals/00");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(format!("{i:064x}.jpg")), b"fixture").unwrap();
        }
        fn read(&self) -> Result<(Vec<Entry>, usize), String> {
            let mut all = Vec::new();
            let skipped = scan(&self.0, &AtomicBool::new(false), &mut |batch| {
                all.extend(batch);
                true
            })?;
            Ok((all, skipped))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    fn row(i: usize) -> Value {
        json!({"id":format!("{i:064x}"),"ext":"jpg","name":format!("风景 {i}"),"width":10,"height":12,"created":100,"removed":0,"favorite":false,"note":"\r\n \u{2603}","marks":[{"text":"嵌套\"汉字"}]})
    }
    fn full(rev: u64, rows: Vec<Value>) -> Value {
        json!({"rev":rev,"change":{"put":rows,"folders":[],"smart":[]}})
    }

    #[test]
    fn replay_keeps_stable_order_and_uses_only_the_latest_snapshot() {
        let dir = Fixture::new();
        for i in 0..5 {
            dir.media(i)
        }
        fs::create_dir_all(dir.0.join("thumbnails/00")).unwrap();
        let thumb = dir.0.join(format!("thumbnails/00/{:064x}.webp", 1));
        fs::write(&thumb, b"webp").unwrap();
        dir.write("index/delta-0000000001.json", json!({"old":"被快照替代"}));
        dir.write(
            "index/full-0000000005.json",
            full(5, (0..6).map(row).collect()),
        );
        let mut updated = row(1);
        updated["name"] = json!("星轨");
        updated["favorite"] = json!(true);
        let mut trash = row(2);
        trash["removed"] = json!(7);
        let mut first = row(3);
        first["created"] = json!(101);
        let mut video = row(6);
        video["ext"] = json!("webm");
        dir.write("index/delta-0000000006.json",json!({"rev":6,"change":{"put":[updated,trash,first,video],"remove":[format!("{:064x}",4)]}}));
        fs::write(dir.0.join("index/full-0000000006.json"), []).unwrap();
        fs::write(dir.0.join("index/delta-0000000007.json"), []).unwrap();
        let (entries, skipped) = dir.read().unwrap();
        assert_eq!(skipped, 2);
        assert_eq!(
            entries.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(),
            ["风景 3", "风景 0", "星轨"]
        );
        assert!(entries[2].favorite);
        assert!(entries[0].thumb.is_none());
        assert_eq!(entries[2].thumb.as_ref(), Some(&thumb));
        assert_eq!(
            entries[2].path,
            dir.0.join(format!("originals/00/{:064x}.jpg", 1))
        );
    }

    #[test]
    fn empty_library_and_delta_only_history_are_valid_but_orphans_are_not() {
        let dir = Fixture::new();
        assert!(dir.read().unwrap().0.is_empty());
        dir.media(0);
        assert!(dir.read().is_err());
        dir.write(
            "index/delta-0000000001.json",
            json!({"rev":1,"change":{"put":[row(0)]}}),
        );
        assert_eq!(dir.read().unwrap().0.len(), 1);
        dir.write("index/delta-0000000003.json", json!({"rev":3,"change":{}}));
        assert!(dir.read().is_err());
        dir.write(
            "index/delta-0000000002.json",
            json!({"rev":2,"change":{"remove":[format!("{:064x}",0)]}}),
        );
        assert!(dir.read().unwrap().0.is_empty());
        dir.write("index/full-0000000003.json", full(3, vec![]));
        assert!(dir.read().is_err());
    }

    #[test]
    fn only_unpublished_files_and_unrelated_metadata_are_ignored() {
        let dir = Fixture::new();
        let originals = dir.0.join("originals");
        fs::create_dir_all(originals.join("AF")).unwrap();
        fs::write(originals.join("desktop.ini"), b"metadata").unwrap();
        fs::write(dir.0.join("index/delta-0000000001.json"), []).unwrap();
        assert!(dir.read().unwrap().0.is_empty());
        fs::write(originals.join("AF/partial.webp"), b"orphan").unwrap();
        assert!(dir.read().is_err());
        fs::write(originals.join("AF/partial.webp"), []).unwrap();
        assert!(dir.read().unwrap().0.is_empty());
        fs::write(dir.0.join("index/delta-0000000002.json"), []).unwrap();
        assert!(dir.read().is_err());
        dir.write("index/full-0000000003.json", full(3, vec![]));
        assert!(dir.read().unwrap().0.is_empty());
    }

    #[test]
    fn renamed_library_uses_its_marker_and_keeps_favorites_once_across_folders() {
        let dir = Fixture::new();
        dir.media(0);
        let mut item = row(0);
        item["folders"] = json!(["a", "b"]);
        item["favorite"] = json!(true);
        let mut snapshot = full(42, vec![item]);
        snapshot["change"]["folders"] = json!([
            {"id":"a","name":"旅行","parent":""},{"id":"b","name":"人像","parent":"a"}
        ]);
        dir.write("index/full-0000000042.json", snapshot);
        fs::write(dir.0.join("unrelated.jpg"), b"other").unwrap();
        let folder = crate::model::scan(&dir.0, &AtomicBool::new(false), |_| true).unwrap();
        assert!(folder.library);
        assert_eq!(folder.entries.len(), 1);
        assert!(folder.entries[0].favorite);
    }

    #[test]
    fn invalid_paths_records_and_oversized_indexes_fail_before_emitting() {
        let dir = Fixture::new();
        dir.media(0);
        let file = "index/full-0000000001.json";
        for (field, bad) in [
            ("id", "../invalid"),
            ("id", &"A".repeat(64)),
            ("ext", "jpg/../x"),
            ("ext", "jpg:stream"),
        ] {
            let mut broken = row(0);
            broken[field] = json!(bad);
            dir.write(file, full(1, vec![broken]));
            assert_eq!(dir.read().unwrap_err(), UNSAFE);
        }
        for invalid in [
            full(2, vec![]),
            json!({"rev":1,"change":{"put":[]}}),
            json!({"rev":1,"change":{"put":null,"smart":[],"folders":[]}}),
        ] {
            dir.write(file, invalid);
            assert!(dir.read().is_err());
        }
        File::create(dir.0.join(file))
            .unwrap()
            .set_len(MAX_INDEX + 1)
            .unwrap();
        assert_eq!(dir.read().unwrap_err(), LIMIT);
        dir.write(file, full(1, vec![row(0)]));
        dir.write("qitu.json", json!({"version":2,"name":"","id":"abc"}));
        assert!(dir.read().is_err());
    }

    #[test]
    fn cancellation_and_batch_rejection_stop_reading() {
        let dir = Fixture::new();
        assert_eq!(
            scan(&dir.0, &AtomicBool::new(true), &mut |_| panic!()).unwrap_err(),
            STOPPED
        );
        for i in 0..=BATCH {
            dir.media(i)
        }
        dir.write(
            "index/full-0000000001.json",
            full(1, (0..=BATCH).map(row).collect()),
        );
        let mut calls = 0;
        let result = scan(&dir.0, &AtomicBool::new(false), &mut |batch| {
            calls += 1;
            assert_eq!(batch.len(), BATCH);
            false
        });
        assert_eq!(result.unwrap_err(), STOPPED);
        assert_eq!(calls, 1);
    }

    #[cfg(unix)]
    #[test]
    fn no_links_at_any_path_component() {
        use std::os::unix::fs::symlink;
        let dir = Fixture::new();
        dir.write("index/full-0000000001.json", full(1, vec![row(0)]));
        dir.media(0);
        for rel in [
            "qitu.json",
            "index",
            "index/full-0000000001.json",
            "originals",
            "originals/00",
            &format!("originals/00/{:064x}.jpg", 0),
        ] {
            let p = dir.0.join(rel);
            let other = dir.0.join("outside");
            fs::rename(&p, &other).unwrap();
            symlink(&other, &p).unwrap();
            assert_eq!(dir.read().unwrap_err(), UNSAFE);
            fs::remove_file(&p).unwrap();
            fs::rename(&other, &p).unwrap();
        }
    }
}
