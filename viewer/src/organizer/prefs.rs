// SPDX-License-Identifier: AGPL-3.0-only
use super::store;
use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub root: Option<PathBuf>,
    pub dark: bool,
    pub layout: String,
    pub zoom: u32,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            root: None,
            dark: true,
            layout: "masonry".into(),
            zoom: 188,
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
    pub(super) fn read(dir: &std::path::Path) -> Result<Self, String> {
        store::directory(dir, false)?;
        let path = dir.join("settings.json");
        if store::regular(&path)?.is_none() {
            return Ok(Self::default());
        }
        let value: Self = store::read_json(&path, 1024 * 1024)?;
        if value.root.as_ref().is_some_and(|p| !p.is_absolute())
            || value.zoom == 0
            || value.zoom > 4096
            || value.layout.len() > 128
        {
            return Err("界面偏好设置无效。".into());
        }
        Ok(value)
    }

    pub fn load() -> Self {
        directory()
            .and_then(|dir| Self::read(&dir))
            .unwrap_or_default()
    }
    pub(super) fn write(&self, dir: &std::path::Path) -> Result<(), String> {
        store::directory(dir, true)?;
        let _previous = Self::read(dir)?;
        let path = dir.join("settings.json");
        let mut temp = store::Pending::new(path)?;
        temp.write_json(self)?;
        // Replace only the application's validated settings, never media.
        fs::rename(&temp.temp, &temp.dest).map_err(|e| format!("保存设置失败，{e}"))
    }
    pub fn save(&self) -> Result<(), String> {
        self.write(&directory()?)
    }
}
