// SPDX-License-Identifier: AGPL-3.0-only
//! Read-only dispatch for user-selected paths. Remembered libraries
//! always use strict reopen, even if a new child appears at that location.
use super::{
    INVALID, Library, UNSAFE, child_dir, directory, header, index_name, inspect, io_error, regular,
};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub enum LibraryLocation {
    /// Pass the exact directory to Library::reopen for full index validation.
    Qitu(PathBuf),
    /// A potential source. Migration still requires confirmation.
    Eagle(PathBuf),
    /// A normal drop remains importable. Show this hint for an explicit open.
    Other(&'static str),
}

const FOLDER: &str = "请选择含 qitu.json 的栖图素材库。普通图片文件夹请用「导入文件夹」。";
const FILE: &str = "所选的是单个文件。请打开含 qitu.json 的库文件夹，或用「导入文件」添加图片。";
const PARTIAL: &str = "素材库缺少 qitu.json。请从原设备复制整个库文件夹后重试。";
const UNKNOWN: &str = "栖图库需要 qitu.json 和 index，Eagle 库需要 metadata.json 和 images。请从原设备复制整个库文件夹。";
const INSIDE: &str = "选到栖图素材库内部了。请返回包含 qitu.json 的库文件夹。";
const EAGLE_INSIDE: &str =
    "选到 Eagle 资源库内部了。请选择同时包含 metadata.json 和 images 的库文件夹。";
const NO_IMAGES: &str =
    "只有 metadata.json 无法还原素材库。若来自 Eagle，请一并复制 images 文件夹。";
const NO_METADATA: &str =
    "找到了 images，缺少 Eagle 的 metadata.json。请从原设备复制整个库文件夹。";

impl Library {
    /// Check the selected library or its conventional immediate child.
    pub fn detect(path: &Path) -> Result<LibraryLocation, String> {
        detect(path, true)
    }

    /// Never switch to a child library when dropping a folder of pictures.
    pub fn detect_drop(path: &Path) -> Result<LibraryLocation, String> {
        detect(path, false)
    }
}

fn named(path: &Path, name: &str) -> bool {
    path.file_name()
        .is_some_and(|s| s == name || cfg!(windows) && s.eq_ignore_ascii_case(name))
}

fn library_name(path: &Path) -> bool {
    named(path, ".library")
        || path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("library"))
}

fn qitu(root: &Path) -> Result<LibraryLocation, String> {
    header(root).map_err(|e| {
        if e == INVALID {
            "无法识别 qitu.json。请从原设备重新复制完整的栖图素材库。".to_owned()
        } else {
            e
        }
    })?;
    if !child_dir(&root.join("index"), false)? {
        return Err(
            "缺少 index 目录。单独的 qitu.json 无法还原素材库，请复制整个库文件夹。".into(),
        );
    }
    Ok(LibraryLocation::Qitu(root.to_owned()))
}

fn has_index_records(dir: &Path) -> Result<bool, String> {
    for item in fs::read_dir(dir).map_err(io_error)? {
        if index_name(&item.map_err(io_error)?.file_name().to_string_lossy()).is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn detect(input: &Path, explicit: bool) -> Result<LibraryLocation, String> {
    if input.as_os_str().is_empty() {
        return Err(FOLDER.into());
    }
    if input.components().any(|c| c == Component::ParentDir) {
        return Err(UNSAFE.into());
    }
    // A trailing separator must not make symlink_metadata follow a directory link.
    let path: PathBuf = std::path::absolute(input)
        .map_err(io_error)?
        .components()
        .collect();
    if let Some(parent) = path.parent() {
        directory(parent, false)?;
    }
    let meta = inspect(&path)?.ok_or("找不到所选位置，请检查磁盘连接和文件路径。")?;
    let root = if meta.is_file() {
        let parent = path.parent().ok_or(UNSAFE)?;
        if named(&path, "qitu.json") {
            return qitu(parent);
        }
        if !named(&path, "metadata.json") {
            if named(parent, "index")
                && index_name(&path.file_name().unwrap_or_default().to_string_lossy()).is_some()
            {
                return Err(INSIDE.into());
            }
            if library_name(&path) {
                return Err(
                    "素材库应为文件夹。若下载的是压缩包，请完整解压后再选择库文件夹。".into(),
                );
            }
            return Ok(LibraryLocation::Other(FILE));
        }
        parent
    } else if meta.is_dir() {
        if regular(&path.join("qitu.json"))?.is_some() {
            return qitu(&path);
        }
        path.as_path()
    } else {
        return Err(UNSAFE.into());
    };

    let metadata = regular(&root.join("metadata.json"))?.is_some();
    if root
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("info"))
        && (metadata || root.parent().is_some_and(|p| named(p, "images")))
    {
        return Err(EAGLE_INSIDE.into());
    }
    if metadata && child_dir(&root.join("images"), false)? {
        return Ok(LibraryLocation::Eagle(root.to_owned()));
    }
    if meta.is_file() {
        return Err(NO_IMAGES.into());
    }
    // A sibling marker explains an internal directory. Never use it to
    // open another location, or walk up the tree looking for a marker.
    if named(root, "images") && regular(&root.with_file_name("metadata.json"))?.is_some() {
        return Err(EAGLE_INSIDE.into());
    }
    if named(root, "images") && root.parent().is_some_and(library_name) {
        return Err(NO_METADATA.into());
    }
    if ["index", "originals", "thumbnails"]
        .iter()
        .any(|name| named(root, name))
        && (regular(&root.with_file_name("qitu.json"))?.is_some()
            || named(root, "index") && has_index_records(root)?)
    {
        return Err(INSIDE.into());
    }
    let library = library_name(root);
    let index = root.join("index");
    if inspect(&index)?.is_some_and(|m| m.is_dir()) && (library || has_index_records(&index)?) {
        return Err(PARTIAL.into());
    }
    if library {
        if metadata {
            return Err(NO_IMAGES.into());
        }
        if child_dir(&root.join("images"), false)? {
            return Err(NO_METADATA.into());
        }
        return Err(UNKNOWN.into());
    }
    if explicit {
        let child = root.join("Qitu.library");
        if child_dir(&child, false)? {
            if regular(&child.join("qitu.json"))?.is_none() {
                return Err(UNKNOWN.into());
            }
            return qitu(&child);
        }
    }
    Ok(LibraryLocation::Other(FOLDER))
}
