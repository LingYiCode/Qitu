// SPDX-License-Identifier: AGPL-3.0-only
use super::{
    Asset, Change, Color, Folder, Library, now,
    query::normalize,
    store::{self, Pending},
    visual,
};
use crate::{
    decode,
    model::{MAX_ITEMS, redirected},
};
use image::{ExtendedColorType, ImageFormat, RgbaImage, codecs::webp::WebPEncoder};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
};
use uuid::Uuid;

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const BATCH: usize = 32;

#[derive(Debug, Default)]
pub struct ImportReport {
    pub added: usize,
    pub duplicates: usize,
    pub restored: usize,
    pub skipped: usize,
    pub cancelled: bool,
    pub first: Option<usize>,
}

struct Source {
    eagle: Option<Arc<super::eagle::Collection>>,
    path: PathBuf,
    base: Option<PathBuf>,
}

fn svg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

pub(super) fn supported(path: &Path) -> bool {
    svg(path) || crate::model::supported(path)
}

fn sources(
    paths: &[PathBuf],
    cancel: &AtomicBool,
    stats: &mut ImportReport,
) -> Result<Vec<Source>, String> {
    let mut pending = Vec::new();
    let mut result = Vec::new();
    for p in paths.iter().rev() {
        let path = std::path::absolute(p).map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            store::directory(parent, false)?
        }
        pending.push(Source {
            path,
            base: None,
            eagle: None,
        });
    }
    while let Some(source) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if result.len() + pending.len() > MAX_ITEMS {
            return Err("请选择不超过 20 万项的导入批次。".into());
        }
        let path = &source.path;
        let Ok(meta) = fs::symlink_metadata(path) else {
            stats.skipped += 1;
            continue;
        };
        if redirected(&meta) {
            stats.skipped += 1;
            continue;
        }
        if meta.is_dir() {
            if path.join("qitu.json").try_exists().unwrap_or(true) {
                stats.skipped += 1;
                continue;
            }
            if source.base.is_none()
                && path.join("metadata.json").try_exists().unwrap_or(false)
                && path.join("images").try_exists().unwrap_or(false)
            {
                let (collection, groups) = super::eagle::Collection::open(path, cancel)?;
                let collection = Arc::new(collection);
                if groups.len() + result.len() + pending.len() > MAX_ITEMS {
                    return Err("请选择不超过 20 万项的导入批次。".into());
                }
                result.extend(groups.into_iter().map(|path| Source {
                    path,
                    base: None,
                    eagle: Some(collection.clone()),
                }));
                continue;
            }
            if path.extension().is_some_and(|s| {
                s.eq_ignore_ascii_case("library") || s.eq_ignore_ascii_case("info")
            }) || (path.join("metadata.json").exists() && path.join("images").is_dir())
            {
                stats.skipped += 1;
                continue;
            }
            let Ok(entries) = fs::read_dir(path) else {
                stats.skipped += 1;
                continue;
            };
            let base = source.base.or_else(|| path.parent().map(Path::to_path_buf));
            let start = pending.len();
            for entry in entries {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(item) = entry else {
                    stats.skipped += 1;
                    continue;
                };
                if item.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                if result.len() + pending.len() >= MAX_ITEMS {
                    return Err("请选择不超过 20 万项的导入批次。".into());
                }
                pending.push(Source {
                    path: item.path(),
                    eagle: None,
                    base: base.clone(),
                });
            }
            pending[start..].sort_unstable_by(|a, b| b.path.cmp(&a.path));
        } else if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_BYTES && supported(path) {
            result.push(source);
        } else {
            stats.skipped += 1;
        }
    }
    Ok(result)
}

fn attach(
    row: &mut Asset,
    source: &Source,
    metadata: Option<&super::eagle::Record>,
    new: bool,
    root: &str,
    folders: &mut Vec<Folder>,
    lookup: &mut HashMap<(String, String), String>,
) -> bool {
    let mut changed = false;
    let mut include = |parts: Vec<String>| {
        let mut parent = root.to_owned();
        for part in parts {
            let name = part.trim().chars().take(120).collect::<String>();
            if name.is_empty() {
                continue;
            }
            let key = (parent.clone(), normalize(&name));
            parent = lookup
                .entry(key)
                .or_insert_with(|| {
                    let id = Uuid::new_v4().to_string();
                    folders.push(Folder {
                        id: id.clone(),
                        name,
                        parent,
                        ..Default::default()
                    });
                    id
                })
                .clone();
        }
        if !parent.is_empty() && !row.folders.contains(&parent) {
            row.folders.push(parent);
            changed = true;
        }
    };
    if let Some(info) = metadata {
        for path in &info.folders {
            include(path.to_vec());
        }
        if new {
            if !info.name.is_empty() {
                row.entry.title.clone_from(&info.name);
            }
            row.note.clone_from(&info.note);
            row.source.clone_from(&info.source);
            row.rating = info.rating;
        }
        let additions = super::edit::new_tags(&row.tags, &info.tags);
        changed |= !additions.is_empty();
        row.tags.extend(additions);
    } else {
        let path = source
            .base
            .as_ref()
            .and_then(|base| source.path.parent()?.strip_prefix(base).ok());
        include(
            path.into_iter()
                .flatten()
                .map(|s| s.to_string_lossy().into_owned())
                .collect(),
        );
    }
    changed
}

fn bytes(path: &Path) -> Option<Vec<u8>> {
    let len = store::regular(path).ok()??.len();
    if !(1..=MAX_BYTES).contains(&len) || (svg(path) && len > super::svg::MAX_BYTES) {
        return None;
    }
    let mut data = Vec::with_capacity(len as usize);
    File::open(path)
        .ok()?
        .take(len + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() == len as usize).then_some(data)
}

fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

struct Thumbnail {
    index: usize,
    path: PathBuf,
    rgba: RgbaImage,
}

struct Analysis {
    index: usize,
    colors: Vec<Color>,
    fingerprint: String,
    file: Option<Pending>,
}

impl Thumbnail {
    fn finish(self) -> Result<Analysis, String> {
        let Self { index, path, rgba } = self;
        let (hex, fingerprint) = visual::analyze(&rgba);
        let mut colors = Vec::with_capacity(hex.len());
        for value in hex {
            colors.push(value.parse()?);
        }
        let file = if store::regular(&path)?.is_none() {
            let mut pending = Pending::new(path)?;
            pending.write(|out| {
                WebPEncoder::new_lossless(out)
                    .encode(
                        rgba.as_raw(),
                        rgba.width(),
                        rgba.height(),
                        ExtendedColorType::Rgba8,
                    )
                    .map_err(|e| format!("无法创建缩略图，{e}"))
            })?;
            Some(pending)
        } else {
            None
        };
        Ok(Analysis {
            index,
            colors,
            fingerprint,
            file,
        })
    }
}

// Overlap the next read/decode with the previous thumbnail. At most one
// 512 px frame can wait in the queue; never decode two large originals at
// once. Nothing is published until both halves of the entire batch succeed.
fn analyze_batch(
    fill: impl FnOnce(&SyncSender<Thumbnail>) -> Result<(), String>,
) -> Result<Vec<Analysis>, String> {
    std::thread::scope(|scope| {
        let (sender, receiver) = sync_channel::<Thumbnail>(1);
        let worker = scope.spawn(move || {
            receiver
                .into_iter()
                .map(Thumbnail::finish)
                .collect::<Result<Vec<_>, _>>()
        });
        let result = fill(&sender);
        drop(sender);
        let output = worker
            .join()
            .map_err(|_| "缩略图生成中断，当前批次未保存。")??;
        result?;
        Ok(output)
    })
}

fn stage(
    root: &Path,
    source: &Path,
    (id, index): (&str, usize),
    data: Vec<u8>,
    files: &mut Vec<Pending>,
    thumbs: &SyncSender<Thumbnail>,
    cancel: &AtomicBool,
) -> Result<Option<Asset>, String> {
    let ext = match image::guess_format(&data) {
        Err(_) if svg(source) => "svg",
        Ok(ImageFormat::Jpeg) => {
            if source
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("jpeg"))
            {
                "jpeg"
            } else {
                "jpg"
            }
        }
        Ok(ImageFormat::Png) => "png",
        Ok(ImageFormat::Gif) => "gif",
        Ok(ImageFormat::WebP) => "webp",
        Ok(ImageFormat::Bmp) => "bmp",
        Ok(ImageFormat::Ico) => "ico",
        _ => return Ok(None),
    };
    let (path, thumb) = store::paths(root, id, ext);
    store::directory(path.parent().unwrap(), true)?;
    store::directory(thumb.parent().unwrap(), true)?;
    let size = data.len() as u64;
    // Decode exactly the bytes just hashed. Retrying an interrupted import
    // may reuse an existing identical file, but can never overwrite it.
    let original = if store::regular(&path)?.is_some() {
        if bytes(&path).as_ref() != Some(&data) {
            return Err("原件位置已有不同内容的文件，请检查素材库。".into());
        }
        None
    } else {
        let mut pending = Pending::new(path.clone())?;
        pending.write(|out| {
            out.write_all(&data)
                .map_err(|e| format!("无法保存原件，{e}"))
        })?;
        Some(pending)
    };
    let picture = if ext == "gif" {
        decode::gif_cover::decode(std::io::Cursor::new(data), 512, cancel)
    } else {
        let token = Arc::new(AtomicBool::new(false));
        if ext == "svg" {
            super::svg::render(&data, 512, &token)
        } else {
            decode::load_bytes(data, 512, &token)
        }
    };
    let Ok(mut picture) = picture else {
        return Ok(None);
    };
    for p in picture.bgra.pixels_mut() {
        p.0.swap(0, 2);
    }
    thumbs
        .send(Thumbnail {
            index,
            path: thumb,
            rgba: picture.bgra,
        })
        .map_err(|_| "缩略图处理已停止。")?;
    if let Some(original) = original {
        files.push(original);
    }
    let title = source
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let entry = super::Details {
        title,
        width: picture.width,
        height: picture.height,
        favorite: false,
    };
    let timestamp = now();
    Ok(Some(Asset {
        entry,
        id: id.into(),
        ext: ext.into(),
        size,
        created: timestamp,
        modified: timestamp,
        removed: 0,
        rating: 0,
        tags: vec![],
        folders: vec![],
        note: String::new(),
        source: String::new(),
        colors: Vec::new(),
        fingerprint: String::new(),
        duration: 0.0,
        marks: vec![],
        extra: if ext == "svg" {
            BTreeMap::from([("staticSvg".into(), true.into())])
        } else {
            BTreeMap::new()
        },
    }))
}

impl Library {
    pub fn import(
        &mut self,
        paths: &[PathBuf],
        cancel: &AtomicBool,
        progress: impl FnMut(usize, usize),
    ) -> Result<ImportReport, String> {
        self.import_into(paths, "", cancel, progress)
    }
    pub fn import_into(
        &mut self,
        paths: &[PathBuf],
        folder: &str,
        cancel: &AtomicBool,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<ImportReport, String> {
        if !folder.is_empty() && !self.folders.iter().any(|f| f.id == folder) {
            return Err("找不到导入目标文件夹。".into());
        }
        let mut stats = ImportReport::default();
        let sources = sources(paths, cancel, &mut stats)?;
        if cancel.load(Ordering::Relaxed) {
            stats.cancelled = true;
            return Ok(stats);
        }
        if sources.is_empty() {
            return Ok(stats);
        }
        store::prepare_import(self)?;
        let mut ids: HashMap<_, _> = self
            .assets
            .iter()
            .enumerate()
            .map(|(i, a)| (a.id.clone(), i))
            .collect();
        let mut folders = self.folders.clone();
        let mut lookup = folders
            .iter()
            .map(|f| ((f.parent.clone(), normalize(&f.name)), f.id.clone()))
            .collect();
        let mut done = 0;
        progress(done, sources.len());
        for chunk in sources.chunks(BATCH) {
            let mut changes: BTreeMap<usize, Asset> = BTreeMap::new();
            let mut files = Vec::new();
            let results = analyze_batch(|thumbs| {
                for source in chunk {
                    if cancel.load(Ordering::Relaxed) {
                        stats.cancelled = true;
                        break;
                    }
                    let metadata = source
                        .eagle
                        .as_ref()
                        .and_then(|library| library.read(&source.path));
                    let path = metadata
                        .as_ref()
                        .map_or(source.path.as_path(), |info| info.path.as_path());
                    if let Some(data) = bytes(path) {
                        let id = digest(&data);
                        let item = if let Some(&index) = ids.get(&id) {
                            let old = changes.get(&index).unwrap_or_else(|| &self.assets[index]);
                            if old.removed != 0 {
                                stats.restored += 1;
                                stats.first.get_or_insert(index);
                            } else {
                                stats.duplicates += 1;
                            }
                            Some((index, old.clone(), false))
                        } else {
                            if ids.len() >= MAX_ITEMS {
                                return Err("素材库已达到 20 万项上限。".into());
                            }
                            let index = ids.len();
                            stage(
                                &self.root,
                                path,
                                (&id, index),
                                data,
                                &mut files,
                                thumbs,
                                cancel,
                            )?
                            .map(|a| {
                                ids.insert(id, index);
                                stats.added += 1;
                                stats.first.get_or_insert(index);
                                (index, a, true)
                            })
                        };
                        if let Some((index, mut row, new)) = item {
                            let changed = attach(
                                &mut row,
                                source,
                                metadata.as_ref(),
                                new,
                                folder,
                                &mut folders,
                                &mut lookup,
                            );
                            if new || row.removed != 0 || changed {
                                row.removed = 0;
                                row.modified = now();
                                changes.insert(index, row);
                            }
                        } else if cancel.load(Ordering::Relaxed) {
                            stats.cancelled = true;
                            break;
                        } else {
                            stats.skipped += 1;
                        }
                    } else {
                        stats.skipped += 1;
                    }
                    done += 1;
                    progress(done, sources.len());
                }
                Ok(())
            })?;
            for result in results {
                let row = changes.get_mut(&result.index).ok_or("缺少待导入素材。")?;
                row.colors = result.colors;
                row.fingerprint = result.fingerprint;
                files.extend(result.file);
            }
            if !changes.is_empty() {
                let next = (folders.len() != self.folders.len()).then(|| folders.clone());
                self.commit(
                    Change {
                        put: changes.into_iter().collect(),
                        folders: next,
                        smart: None,
                    },
                    &mut files,
                    false,
                )?;
                // Older folder undo entries cannot safely remove folders now
                // referenced by the newly imported files.
                self.clear_undo();
            }
            if stats.cancelled {
                break;
            }
        }
        Ok(stats)
    }

    pub fn export(
        &self,
        ids: &[usize],
        dir: &Path,
        cancel: &AtomicBool,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<usize, String> {
        let dir = std::path::absolute(dir).map_err(|e| e.to_string())?;
        store::directory(&dir, false)?;
        if dir.ancestors().any(|dir| dir.join("qitu.json").is_file()) {
            return Err("请导出到素材库目录之外。".into());
        }
        let mut exported = 0;
        let mut buffer = vec![0u8; 256 * 1024];
        let mut seen = HashSet::new();
        for &index in ids {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if !seen.insert(index) {
                continue;
            }
            let a = self.assets.get(index).ok_or("选择的素材不存在。")?;
            store::validate(a)?;
            let (path, _) = store::paths(&self.root, &a.id, &a.ext);
            store::directory(path.parent().unwrap(), false)?;
            if store::regular(&path)?.is_none_or(|meta| meta.len() != a.size) {
                return Err(format!("原件缺失或大小已变化，{}", a.entry.title));
            }
            let mut file = File::open(path)
                .map_err(|e| format!("无法读取原件，{e}"))?
                .take(a.size.saturating_add(1));
            let stem = safe_name(&a.entry.title);
            let mut dest = dir.join(format!("{stem}.{}", a.ext));
            let mut number = 2;
            while dest.try_exists().map_err(|e| e.to_string())? {
                dest = dir.join(format!("{stem} ({number}).{}", a.ext));
                number += 1;
            }
            let mut pending = Pending::new(dest)?;
            let mut hash = Sha256::new();
            pending.write(|w| {
                while !cancel.load(Ordering::Relaxed) {
                    let len = file
                        .read(&mut buffer)
                        .map_err(|e| format!("无法读取原件，{e}"))?;
                    if len == 0 {
                        break;
                    }
                    hash.update(&buffer[..len]);
                    w.write_all(&buffer[..len])
                        .map_err(|e| format!("无法保存导出的原件，{e}"))?;
                }
                Ok(())
            })?;
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if format!("{:x}", hash.finalize()) != a.id {
                return Err(format!("原件校验失败，{}", a.entry.title));
            }
            pending.publish()?;
            exported += 1;
            progress(exported, ids.len());
        }
        Ok(exported)
    }
}

fn safe_name(title: &str) -> String {
    let mut result = String::new();
    for c in title.trim().chars().take(160) {
        if result.len() + c.len_utf8() > 220 {
            break;
        }
        result.push(if c.is_control() || "\\/:*?\"<>|".contains(c) {
            '_'
        } else {
            c
        });
    }
    let result = result.trim_end_matches(['.', ' ']);
    let stem = result
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if result.is_empty() {
        return "未命名".into();
    }
    if matches!(
        stem.as_str(),
        "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p)
            .is_some_and(|s| s.chars().count() == 1 && "123456789¹²³".contains(s))
    }) {
        return format!("_{result}");
    }
    result.into()
}
