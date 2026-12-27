// SPDX-License-Identifier: AGPL-3.0-only
use super::store;
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub root: Option<PathBuf>,
    // Keep the effective color readable by earlier versions. Only an explicit
    // opt-in should override it with the desktop appearance on launch.
    pub dark: bool,
    pub follow_system: bool,
    pub reduce_motion: bool,
    pub sidebar: bool,
    pub details: bool,
    #[serde(deserialize_with = "pixels")]
    pub sidebar_width: u32,
    #[serde(deserialize_with = "pixels")]
    pub details_width: u32,
    pub panels_hidden: bool,
    pub show_counts: bool,
    pub layout: String,
    pub image_background: String,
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
            follow_system: false,
            reduce_motion: false,
            sidebar: true,
            details: true,
            sidebar_width: Self::DEFAULT_SIDEBAR_WIDTH,
            details_width: Self::DEFAULT_DETAILS_WIDTH,
            panels_hidden: false,
            show_counts: true,
            layout: "masonry".into(),
            image_background: "default".into(),
            zoom: 188,
            gap: 12,
            captions: true,
            show_ratings: true,
            show_palette: false,
        }
    }
}

const MARKER: &[u8] = b"Qitu portable v1\n";
const BAD_MARKER: &str = "无法验证 Qitu.portable。请从便携包恢复原标记，再重启栖图。";
const DEFAULT_LIBRARY: &str = "Qitu.library";

fn safe_absolute(path: &Path) -> bool {
    path.is_absolute()
        && !path.components().any(|part| part == Component::ParentDir)
        && !path.as_os_str().as_encoded_bytes().contains(&0)
}

// A disconnected external library is still a valid preference. Check the
// existing portion of the path for redirections without creating anything.
fn check_existing(path: &Path) -> Result<(), String> {
    for parent in path.ancestors().take_while(|p| p.is_absolute()) {
        match fs::symlink_metadata(parent) {
            Ok(_) => return store::directory(parent, false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(format!("无法检查数据目录，{error}")),
        }
    }
    Ok(())
}

#[cfg(windows)]
fn single_link(file: &fs::File) -> bool {
    use std::os::windows::io::{AsRawHandle, RawHandle};
    #[repr(C)]
    #[derive(Default)]
    struct FileStandardInfo {
        allocated: i64,
        size: i64,
        links: u32,
        deleting: u8,
        directory: u8,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandleEx(
            file: RawHandle,
            class: i32,
            info: *mut FileStandardInfo,
            size: u32,
        ) -> i32;
    }
    let mut info = FileStandardInfo::default();
    // SAFETY: FileStandardInfo = 1. The borrowed handle and the correctly
    // sized, writable FILE_STANDARD_INFO buffer live through this call.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            1,
            &mut info,
            size_of::<FileStandardInfo>() as u32,
        )
    };
    ok != 0 && info.links == 1
}

fn portable_file(path: &Path, limit: u64) -> Result<Vec<u8>, ()> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(path).map_err(|_| ())?;
    let metadata = file.metadata().map_err(|_| ())?;
    if !metadata.is_file() || crate::model::redirected(&metadata) || metadata.len() > limit {
        return Err(());
    }
    #[cfg(windows)]
    if !single_link(&file) {
        return Err(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return Err(());
        }
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    if bytes.len() as u64 > limit {
        return Err(());
    }
    Ok(bytes)
}

pub(super) struct Profile {
    dir: PathBuf,
    marker: Option<PathBuf>,
}

// Pre-native Linux portable releases stored absolute paths. The launcher
// bound settings to this inode, directory and exact JSON on a clean exit.
#[cfg(target_os = "linux")]
fn legacy_moved(dir: &Path, bytes: &[u8]) -> Result<bool, String> {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::MetadataExt;

    let stamp = dir.join(".qitu-location");
    if store::regular(&stamp)?.is_none() {
        return Ok(false);
    }
    #[derive(Deserialize)]
    struct Binding {
        #[serde(default)]
        portable_external: bool,
    }
    let binding: Binding = serde_json::from_slice(bytes).map_err(|_| "无法读取便携库选择。")?;
    if binding.portable_external {
        return Ok(false);
    }
    let meta = fs::metadata(dir).map_err(|_| "无法检查便携版数据目录。")?;
    let mut hash = Sha256::new();
    hash.update(format!("{}:{}\n", meta.dev(), meta.ino()));
    hash.update(dir.as_os_str().as_encoded_bytes());
    // sha256sum reading stdin includes two spaces followed by a hyphen.
    hash.update(format!("\n{:x}  -\n", Sha256::digest(bytes)));
    let expected = format!("Qitu location v1 {:x}\n", hash.finalize());
    Ok(portable_file(&stamp, expected.len() as u64).as_deref() != Ok(expected.as_bytes()))
}

impl Profile {
    pub(super) fn select(
        override_dir: Option<PathBuf>,
        executable: Option<&Path>,
        base: Option<PathBuf>,
    ) -> Result<Self, String> {
        let dir = if let Some(dir) = override_dir {
            dir
        } else {
            if let Some(exe) = executable {
                let parent = exe
                    .parent()
                    .filter(|p| safe_absolute(p))
                    .ok_or(BAD_MARKER)?;
                let marker = parent.join("Qitu.portable");
                if store::regular(&marker).map_err(|_| BAD_MARKER)?.is_some() {
                    let location = Self {
                        dir: parent.join("Data"),
                        marker: Some(marker),
                    };
                    location.checked_dir()?;
                    return Ok(location);
                }
            }
            base.ok_or("找不到本机用户数据目录。")?.join("Qitu")
        };
        if !safe_absolute(&dir) {
            return Err("栖图数据目录需要不含上级跳转的绝对路径。".into());
        }
        Ok(Self { dir, marker: None })
    }

    fn current() -> Result<&'static Self, String> {
        // Lock the choice for this process. Removing or corrupting a marker
        // while running must never redirect a pending save to the user profile.
        static PROFILE: OnceLock<Result<Profile, String>> = OnceLock::new();
        PROFILE
            .get_or_init(|| {
                let explicit = env::var_os("QITU_DATA_DIR").map(PathBuf::from);
                #[cfg(not(target_os = "macos"))]
                let exe = if cfg!(any(windows, target_os = "linux")) && explicit.is_none() {
                    Some(env::current_exe().map_err(|_| "无法确定栖图程序所在目录。")?)
                } else {
                    None
                };
                #[cfg(windows)]
                let base = env::var_os("LOCALAPPDATA").map(PathBuf::from);
                #[cfg(target_os = "macos")]
                let (exe, base) = (
                    None::<PathBuf>,
                    env::var_os("HOME")
                        .map(|p| PathBuf::from(p).join("Library/Application Support")),
                );
                #[cfg(not(any(windows, target_os = "macos")))]
                let base = env::var_os("XDG_DATA_HOME")
                    .map(PathBuf::from)
                    .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
                Self::select(explicit, exe.as_deref(), base)
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    pub(super) fn checked_dir(&self) -> Result<&Path, String> {
        if let Some(marker) = &self.marker {
            store::directory(marker.parent().ok_or(BAD_MARKER)?, false)?;
            if store::regular(marker).map_err(|_| BAD_MARKER)?.is_none()
                || portable_file(marker, MARKER.len() as u64).as_deref() != Ok(MARKER)
            {
                return Err(BAD_MARKER.into());
            }
        }
        check_existing(&self.dir)?;
        Ok(&self.dir)
    }

    pub(super) fn read(&self) -> Result<Preferences, String> {
        let (prefs, notice) = self.read_for_startup()?;
        match notice {
            Some(reason) => Err(reason),
            None => Ok(prefs),
        }
    }

    pub(super) fn read_for_startup(&self) -> Result<(Preferences, Option<String>), String> {
        let dir = self.checked_dir()?;
        let path = dir.join("settings.json");
        if store::regular(&path)?.is_none() {
            return Ok((Preferences::default(), None));
        }
        const INVALID: &str = "无法读取偏好设置，请检查 settings.json。";
        let mut value: Preferences = if self.marker.is_some() {
            let bytes = portable_file(&path, 1024 * 1024).map_err(|_| INVALID)?;
            let value: Preferences = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
            #[cfg(target_os = "linux")]
            if value
                .root
                .as_deref()
                .is_some_and(|p| safe_absolute(p) && p != dir.join(DEFAULT_LIBRARY))
                && legacy_moved(dir, &bytes)?
            {
                const RESELECT: &str =
                    "便携资料位置已变。请在窗口底部或主菜单（F10）重新选择素材库。";
                // Only the old root is ambiguous. Discard it before validation
                // to avoid probing another copy, but keep the user's interface.
                let prefs = Preferences {
                    root: None,
                    ..value
                };
                return Ok((prefs.validated(true)?, Some(RESELECT.into())));
            }
            value
        } else {
            store::read_json(&path, 1024 * 1024).map_err(|_| INVALID)?
        };
        // Only this exact token is relative. Never join a settings-provided
        // path to Data, even if it appears to refer to a child of Data.
        if self.marker.is_some()
            && value
                .root
                .as_ref()
                .is_some_and(|p| p.as_os_str() == DEFAULT_LIBRARY)
        {
            value.root = Some(dir.join(DEFAULT_LIBRARY));
        }
        Ok((value.validated(self.marker.is_some())?, None))
    }

    pub(super) fn write(&self, prefs: &Preferences) -> Result<(), String> {
        let dir = self.checked_dir()?;
        let mut value = prefs.clone().validated(self.marker.is_some())?;
        if self.marker.is_some() && value.root.as_deref() == Some(&dir.join(DEFAULT_LIBRARY)) {
            value.root = Some(DEFAULT_LIBRARY.into());
        }
        store::directory(dir, true)?;
        if let Some(reason) = self.read_for_startup()?.1 {
            // A theme or layout change alone cannot confirm a new library.
            let Some(opened) = prefs.root.as_deref() else {
                return Err(reason);
            };
            if store::regular(&opened.join("qitu.json"))?.is_none() {
                return Err(reason);
            }
        }
        let mut temp = store::Pending::new(dir.join("settings.json"))?;
        if cfg!(target_os = "linux")
            && self.marker.is_some()
            && value.root.as_deref().is_some_and(Path::is_absolute)
            && store::regular(&dir.join(".qitu-location"))?.is_some()
        {
            // Confirm an external choice atomically with the settings. Leave
            // the previous launcher's location stamp untouched.
            #[derive(Serialize)]
            struct Confirmed<'a> {
                #[serde(flatten)]
                prefs: &'a Preferences,
                portable_external: bool,
            }
            temp.write_json(&Confirmed {
                prefs: &value,
                portable_external: true,
            })?;
        } else {
            temp.write_json(&value)?;
        }
        // Replace only the application's validated settings, never media.
        fs::rename(&temp.temp, &temp.dest).map_err(|e| format!("保存设置失败，{e}"))
    }
}

pub(super) fn directory() -> Result<PathBuf, String> {
    Ok(Profile::current()?.checked_dir()?.to_owned())
}

impl Preferences {
    pub const DEFAULT_SIDEBAR_WIDTH: u32 = 220;
    pub const DEFAULT_DETAILS_WIDTH: u32 = 254;

    pub fn sidebar_pixels(width: u32) -> u32 {
        width.clamp(188, 420)
    }

    pub fn details_pixels(width: u32) -> u32 {
        width.clamp(228, 480)
    }

    pub fn reset_interface(&mut self) {
        *self = Self {
            root: self.root.take(),
            ..Self::default()
        };
    }

    fn validated(mut self, portable: bool) -> Result<Self, String> {
        if let Some(root) = &self.root {
            if !safe_absolute(root) {
                return Err("偏好设置中的素材库路径无效。".into());
            }
            if portable {
                check_existing(root)?;
            }
        }
        // Old density values and unknown layouts must not discard a valid library.
        self.zoom = self.zoom.clamp(128, 328);
        self.gap = self.gap.clamp(4, 24);
        self.sidebar_width = Self::sidebar_pixels(self.sidebar_width);
        self.details_width = Self::details_pixels(self.details_width);
        if !matches!(
            self.layout.as_str(),
            "grid" | "justified" | "masonry" | "list"
        ) {
            self.layout = Self::default().layout;
        }
        if !matches!(
            self.image_background.as_str(),
            "default" | "light" | "dark" | "checkerboard"
        ) {
            self.image_background = Self::default().image_background;
        }
        Ok(self)
    }

    #[cfg(test)]
    pub(super) fn read(dir: &Path) -> Result<Self, String> {
        Profile::select(Some(dir.to_owned()), None, None)?.read()
    }

    pub fn try_load() -> Result<Self, String> {
        Profile::current()?.read()
    }

    pub fn load_for_startup() -> (Self, Option<String>) {
        Profile::current()
            .and_then(Profile::read_for_startup)
            .unwrap_or_else(|error| (Self::default(), Some(error)))
    }

    pub fn load() -> Self {
        Self::load_for_startup().0
    }

    #[cfg(test)]
    pub(super) fn write(&self, dir: &Path) -> Result<(), String> {
        Profile::select(Some(dir.to_owned()), None, None)?.write(self)
    }

    pub fn save(&self) -> Result<(), String> {
        Profile::current()?.write(self)
    }
}

#[cfg(test)]
mod background_tests {
    use super::*;

    #[test]
    fn old_or_unrecognized_background_preserves_library_and_theme() {
        let root = std::env::temp_dir().join("preferences-only.library");
        let legacy = serde_json::json!({"root": root, "dark": false, "layout": "grid"});
        let read = |value| {
            serde_json::from_value::<Preferences>(value)
                .unwrap()
                .validated(false)
                .unwrap()
        };
        let mut prefs = read(legacy.clone());
        assert_eq!(prefs.image_background, "default");
        let mut unknown = legacy;
        unknown["image_background"] = "future-mode".into();
        assert_eq!(read(unknown), prefs);
        assert_eq!(prefs.root.as_ref(), Some(&root));
        assert_eq!(prefs.layout, "grid");
        assert!(!prefs.dark);
        for mode in ["light", "dark", "checkerboard"] {
            prefs.image_background = mode.into();
            assert_eq!(read(serde_json::to_value(&prefs).unwrap()), prefs);
        }
        prefs.reset_interface();
        assert_eq!(prefs.root, Some(root));
        assert_eq!(prefs.image_background, "default");
    }
}
