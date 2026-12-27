// SPDX-License-Identifier: AGPL-3.0-only
//! A private, disposable v1 library. All image work was done at build time.
use qitu_view::organizer::Library;
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

include!(concat!(env!("OUT_DIR"), "/sample-files.rs"));
const INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sample-index.json"));

// Constructed only after create_dir succeeds. A dropped/canceled task cannot
// remove a pre-existing folder or the user's real library.
pub struct DemoDir(PathBuf);
impl DemoDir {
    pub(super) fn path(&self) -> PathBuf {
        self.0.clone()
    }
}

impl Drop for DemoDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// Run on the worker before creating anything. Compare the actual directory
// we own, not the library ID or a filename pattern: copies are ordinary libraries.
// Canonical paths are for comparison only. Pass the original paths through the
// store's usual symlink and reparse-point checks.
pub(super) fn check_destination(active: Option<&Path>, target: &Path) -> Result<(), String> {
    let Some(active) = active else {
        return Ok(());
    };
    let error = "无法核对所选位置，请检查目录权限后重试。";
    let active = active.canonicalize().map_err(|_| error)?;
    let target = std::path::absolute(target).map_err(|_| error)?;
    // Creation can target a directory that does not exist yet.
    for ancestor in target.ancestors() {
        let existing = match ancestor.canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(error.into()),
        };
        if existing.ancestors().any(|p| {
            p == active || cfg!(windows) && p.as_os_str().eq_ignore_ascii_case(active.as_os_str())
        }) {
            return Err("示例库的临时目录会在退出示例时清理，请选择其他位置。".into());
        }
        return Ok(());
    }
    Err(error.into())
}

fn write(root: &Path, path: &str, data: &[u8]) -> Result<(), String> {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).map_err(|_| "无法创建示例目录")?;
    File::create_new(target)
        .and_then(|mut file| file.write_all(data))
        .map_err(|_| "无法写入示例库，请检查临时目录和可用空间".into())
}

pub fn open(cancel: &AtomicBool) -> Result<(Library, DemoDir), String> {
    // macOS presents the system temporary directory through /var → /private/var.
    // Resolve that system path before creating our own exclusive demo directory.
    let tmp = std::env::temp_dir();
    #[cfg(target_os = "macos")]
    let tmp = tmp.canonicalize().map_err(|_| "无法定位系统临时目录")?;
    let path = tmp.join(format!("Qitu-demo-{}", Uuid::new_v4()));
    fs::create_dir(&path).map_err(|_| "无法创建示例库，请检查临时目录")?;
    let dir = DemoDir(path);
    let root = dir.0.join("Qitu.library");
    for &(path, data) in FILES {
        if cancel.load(Ordering::Relaxed) {
            return Err("已停止打开示例库".into());
        }
        write(&root, path, data)?;
    }
    // Keep 'recent' relative to opening, including if the example is reloaded.
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let mut index: serde_json::Value =
        serde_json::from_slice(INDEX).map_err(|_| "内置示例索引无效")?;
    for (i, row) in index["change"]["put"]
        .as_array_mut()
        .ok_or("内置示例索引无效")?
        .iter_mut()
        .enumerate()
    {
        let time = now.saturating_sub(i as u64 * 5_400_000);
        row["created"] = time.into();
        row["modified"] = time.into();
    }
    write(
        &root,
        "index/full-0000000001.json",
        index.to_string().as_bytes(),
    )?;
    write(
        &root,
        "qitu.json",
        r#"{"version":1,"id":"builtin-v1","name":"示例素材库"}"#.as_bytes(),
    )?;
    Ok((Library::reopen(&root)?, dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use qitu_view::organizer::MediaSource;
    use sha2::{Digest, Sha256};

    #[test]
    fn samples_open_without_reimport_and_clean_up_on_exit() {
        let (lib, temp) = open(&AtomicBool::new(false)).unwrap();
        assert_eq!(
            (lib.assets.len(), lib.folders.len(), lib.smart.len()),
            (16, 5, 1)
        );
        let first = &lib.assets[0];
        assert_eq!(first.entry.title, "薄暮山谷");
        assert_eq!(first.tags, ["日落", "自然风景"]);
        assert_eq!(first.rating, 5);
        assert!(first.entry.favorite);
        assert_eq!(
            lib.assets
                .iter()
                .filter(|asset| asset.entry.favorite)
                .count(),
            5
        );
        for (i, asset) in lib.assets.iter().enumerate() {
            let (path, thumb) = lib.entry(i).paths();
            let original = fs::read(&path).unwrap();
            assert_eq!(format!("{:x}", Sha256::digest(&original)), asset.id);
            assert_eq!(
                image::image_dimensions(&path).unwrap(),
                (asset.entry.width, asset.entry.height)
            );
            let (w, h) = image::image_dimensions(thumb.unwrap()).unwrap();
            assert_eq!(w.max(h), 360);
            assert!(!asset.colors.is_empty());
        }
        let path = temp.0.clone();
        drop((lib, temp));
        assert!(!path.exists());
        assert!(open(&AtomicBool::new(true)).is_err());
    }
}
