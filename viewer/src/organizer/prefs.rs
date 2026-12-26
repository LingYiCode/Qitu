// SPDX-License-Identifier: AGPL-3.0-only
use super::store;
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub root: Option<PathBuf>,
    pub dark: bool,
    pub reduce_motion: bool,
    pub sidebar: bool,
    pub details: bool,
    pub panels_hidden: bool,
    pub show_counts: bool,
    pub layout: String,
    #[serde(deserialize_with = "pixels")]
    pub zoom: u32,
    #[serde(deserialize_with = "pixels")]
    pub gap: u32,
    pub captions: bool,
    pub show_ratings: bool,
    pub show_palette: bool,
}

// Read signed legacy sizes without losing the remembered root when a size
// falls outside u32. The actual UI bounds are enforced in validated().
fn pixels<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    i128::deserialize(d).map(|n| n.clamp(0, u32::MAX.into()) as u32)
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            root: None,
            dark: true,
            reduce_motion: false,
            sidebar: true,
            details: true,
            panels_hidden: false,
            show_counts: true,
            layout: "masonry".into(),
            zoom: 188,
            gap: 12,
            captions: true,
            show_ratings: true,
            show_palette: false,
        }
    }
}

pub(super) fn directory() -> Result<PathBuf, String> {
    let dir = if let Some(dir) = env::var_os("QITU_DATA_DIR") {
        PathBuf::from(dir)
    } else {
        #[cfg(windows)]
        let base = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        #[cfg(not(windows))]
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
        base.ok_or("找不到本机用户数据目录。")?.join("Qitu")
    };
    if !dir.is_absolute() {
        return Err("栖图数据目录需要绝对路径。".into());
    }
    Ok(dir)
}
impl Preferences {
    pub fn reset_interface(&mut self) {
        *self = Self {
            root: self.root.take(),
            ..Self::default()
        };
    }

    fn validated(mut self) -> Result<Self, String> {
        if self.root.as_ref().is_some_and(|root| {
            !root.is_absolute()
                || root.components().any(|part| part == Component::ParentDir)
                || root.as_os_str().as_encoded_bytes().contains(&0)
        }) {
            return Err("偏好设置中的素材库路径无效。".into());
        }
        // Old density values and unknown layouts must not discard a valid library.
        self.zoom = self.zoom.clamp(128, 328);
        self.gap = self.gap.clamp(4, 24);
        if !matches!(
            self.layout.as_str(),
            "grid" | "justified" | "masonry" | "list"
        ) {
            self.layout = Self::default().layout;
        }
        Ok(self)
    }

    pub(super) fn read(dir: &Path) -> Result<Self, String> {
        store::directory(dir, false)?;
        let path = dir.join("settings.json");
        if store::regular(&path)?.is_none() {
            return Ok(Self::default());
        }
        let value: Self = store::read_json(&path, 1024 * 1024)
            .map_err(|_| "无法读取偏好设置，请检查 settings.json。".to_owned())?;
        value.validated()
    }

    pub fn try_load() -> Result<Self, String> {
        let dir = directory()?;
        if matches!(fs::symlink_metadata(&dir), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
        {
            return Ok(Self::default());
        }
        Self::read(&dir)
    }

    pub fn load() -> Self {
        Self::try_load().unwrap_or_default()
    }
    pub(super) fn write(&self, dir: &Path) -> Result<(), String> {
        let value = self.clone().validated()?;
        store::directory(dir, true)?;
        let _previous = Self::read(dir)?;
        let path = dir.join("settings.json");
        let mut temp = store::Pending::new(path)?;
        temp.write_json(&value)?;
        // Replace only the application's validated settings, never media.
        fs::rename(&temp.temp, &temp.dest).map_err(|e| format!("保存设置失败，{e}"))
    }
    pub fn save(&self) -> Result<(), String> {
        self.write(&directory()?)
    }
}
