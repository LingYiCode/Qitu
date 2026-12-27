// SPDX-License-Identifier: AGPL-3.0-only
//! A private, disposable v1 library. All image work was done at build time.
use qitu_view::{model::redirected, organizer::Library};
use std::{
    fs::{self, File, TryLockError},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

include!(concat!(env!("OUT_DIR"), "/sample-files.rs"));
const INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sample-index.json"));
const PREFIX: &str = "Qitu-demo-";
const LOCK: &str = ".qitu-demo.lock";
const CHECK_FAILED: &str = "无法核对所选位置，请检查目录权限后重试。";
const TEMPORARY: &str = "示例库的临时目录会在退出示例时清理，请选择其他位置。";

// Constructed only after create_dir succeeds. A dropped/canceled task cannot
// remove a pre-existing folder or the user's real library.
pub struct DemoDir {
    path: PathBuf,
    lock: Option<File>,
}

impl DemoDir {
    pub(super) fn create() -> Result<Self, String> {
        // macOS presents the system temporary directory through /var → /private/var.
        let tmp = std::env::temp_dir();
        #[cfg(target_os = "macos")]
        let tmp = tmp.canonicalize().map_err(|_| "无法定位系统临时目录")?;
        let path = tmp.join(format!("{PREFIX}{}", Uuid::new_v4()));
        fs::create_dir(&path).map_err(|_| "无法创建示例库，请检查临时目录")?;
        Ok(Self { path, lock: None })
    }

    pub(super) fn path(&self) -> PathBuf {
        self.path.clone()
    }
}

impl Drop for DemoDir {
    fn drop(&mut self) {
        // Windows needs the marker handle closed before recursive cleanup.
        drop(self.lock.take());
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn demo_name(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.split_at_checked(PREFIX.len()))
        .is_some_and(|(prefix, id)| {
            prefix.eq_ignore_ascii_case(PREFIX) && id.len() == 36 && Uuid::try_parse(id).is_ok()
        })
}

// A copied folder can have the same ID, name and marker. Only a live owner
// holds the exclusive lock. Shared probes do not contend with each other.
fn check_marker(root: &Path) -> Result<(), String> {
    let marker = root.join(LOCK);
    match fs::symlink_metadata(&marker) {
        Ok(meta) if meta.is_file() && !redirected(&meta) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        _ => return Err(CHECK_FAILED.into()),
    }
    let file = File::open(marker).map_err(|_| CHECK_FAILED)?;
    match file.try_lock_shared() {
        Ok(()) => Ok(()),
        Err(TryLockError::WouldBlock) => Err(TEMPORARY.into()),
        Err(_) => Err(CHECK_FAILED.into()),
    }
}

// Run on the worker before creating anything. Canonical paths are for comparison
// only. Pass the original paths through the store's symlink and reparse checks.
pub(super) fn check_destination(active: Option<&Path>, target: &Path) -> Result<(), String> {
    let target = std::path::absolute(target).map_err(|_| CHECK_FAILED)?;
    // Skip filesystem probes for ordinary locations. Windows short names can
    // hide a demo directory until GetFinalPathNameByHandle expands them.
    if active.is_none()
        && !target.ancestors().any(|p| {
            demo_name(p)
                || cfg!(windows)
                    && p.file_name()
                        .is_some_and(|s| s.as_encoded_bytes().contains(&b'~'))
        })
    {
        return Ok(());
    }
    let active = active
        .map(Path::canonicalize)
        .transpose()
        .map_err(|_| CHECK_FAILED)?;
    // Creation can target a directory that does not exist yet.
    for ancestor in target.ancestors() {
        let existing = match ancestor.canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(CHECK_FAILED.into()),
        };
        for p in existing.ancestors() {
            if active.as_deref().is_some_and(|a| {
                p == a || cfg!(windows) && p.as_os_str().eq_ignore_ascii_case(a.as_os_str())
            }) {
                return Err(TEMPORARY.into());
            }
            if demo_name(p) {
                check_marker(p)?;
            }
        }
        return Ok(());
    }
    Err(CHECK_FAILED.into())
}

fn write(root: &Path, path: &str, data: &[u8]) -> Result<(), String> {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).map_err(|_| "无法创建示例目录")?;
    File::create_new(target)
        .and_then(|mut file| file.write_all(data))
        .map_err(|_| "无法写入示例库，请检查临时目录和可用空间".into())
}

pub fn open(cancel: &AtomicBool) -> Result<(Library, DemoDir), String> {
    let mut dir = DemoDir::create()?;
    let lock = File::create_new(dir.path.join(LOCK)).map_err(|_| "无法创建示例库锁文件")?;
    lock.try_lock().map_err(|_| "无法锁定示例库临时目录")?;
    dir.lock = Some(lock);
    let root = dir.path.join("Qitu.library");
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
    fn copied_unlocked_marker_does_not_reserve_a_folder() {
        let copy = DemoDir::create().unwrap();
        let root = copy.path();
        let path = root.join("Qitu.library");
        let marker = root.join(LOCK);
        fs::write(&marker, []).unwrap();
        let _library = Library::open_or_create(&path).unwrap();
        let reader = File::open(&marker).unwrap();
        reader.try_lock_shared().unwrap();
        assert!(check_destination(None, &path).is_ok());
        drop(reader);
        fs::remove_file(&marker).unwrap();
        // Our own session remains protected even if the marker disappears.
        assert_eq!(check_destination(Some(&root), &path), Err(TEMPORARY.into()));
        #[cfg(unix)]
        {
            fs::write(root.join("other"), []).unwrap();
            std::os::unix::fs::symlink("other", &marker).unwrap();
            assert_eq!(check_destination(None, &path), Err(CHECK_FAILED.into()));
        }
    }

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
        let path = temp.path();
        drop((lib, temp));
        assert!(!path.exists());
        assert!(open(&AtomicBool::new(true)).is_err());
    }
}
