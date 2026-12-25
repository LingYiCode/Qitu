// SPDX-License-Identifier: AGPL-3.0-only
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub const MAX_ITEMS: usize = 200_000;
pub const GROUPS: [&str; 6] = ["全部图片", "本次收藏", "JPEG", "PNG", "WebP", "其他格式"];

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub thumb: Option<PathBuf>,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub favorite: bool,
}

pub fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|ext| {
            [
                "jpg", "jpeg", "png", "webp", "gif", "bmp", "ico", "tif", "tiff",
            ]
            .iter()
            .any(|format| ext.eq_ignore_ascii_case(format))
        })
}

fn group(path: &Path) -> usize {
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
        2
    } else if ext.eq_ignore_ascii_case("png") {
        3
    } else if ext.eq_ignore_ascii_case("webp") {
        4
    } else {
        5
    }
}

pub fn redirected(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

#[derive(Debug)]
pub struct Folder {
    pub root: PathBuf,
    pub selected: Option<PathBuf>,
    pub library: bool,
    pub entries: Vec<Entry>,
    pub skipped: usize,
}

pub fn scan(
    input: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize) -> bool,
) -> Result<Folder, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("已停止读取。".into());
    }
    if input.as_os_str().is_empty() {
        return Err("请选择文件夹或图片。".into());
    }
    let path = std::path::absolute(input).map_err(|_| "路径无效，请重新选择。")?;
    let metadata =
        fs::symlink_metadata(&path).map_err(|_| "无法打开所选位置，请检查路径和读取权限。")?;
    if redirected(&metadata) {
        return Err("请选择实际目录或图片，不支持链接和重解析点。".into());
    }
    let selected = if metadata.is_dir() {
        None
    } else if metadata.is_file() && supported(&path) {
        Some(path.clone())
    } else {
        return Err("不支持此文件，请选择图片或文件夹。".into());
    };
    let root = if selected.is_some() {
        path.parent().ok_or("未找到图片所在目录。")?.to_owned()
    } else {
        path
    };
    if selected.is_some()
        && redirected(&fs::symlink_metadata(&root).map_err(|_| "无法读取图片所在目录。")?)
    {
        return Err("请选择实际图片目录，不支持链接和重解析点。".into());
    }
    let library = selected.is_none()
        && (root
            .file_name()
            .is_some_and(|v| v.eq_ignore_ascii_case("Qitu.library"))
            || root
                .join("qitu.json")
                .try_exists()
                .map_err(|_| "无法读取库配置，请检查目录权限。")?);
    let mut entries = Vec::new();
    let skipped = if library {
        crate::library::scan(&root, cancel, &mut |batch| {
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            entries.extend(batch);
            progress(entries.len())
        })?
    } else {
        let dir = fs::read_dir(&root).map_err(|_| "无法读取目录，请检查权限。")?;
        let mut skipped = 0;
        for entry in dir {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let Ok(entry) = entry else {
                skipped += 1;
                continue;
            };
            let file = entry.path();
            if !supported(&file) {
                continue;
            }
            match entry.metadata() {
                Ok(info) if info.is_file() && !redirected(&info) => {}
                _ => {
                    skipped += 1;
                    continue;
                }
            }
            if entries.len() >= MAX_ITEMS {
                return Err("此目录超过 20 万张图片，请选择较小的目录。".into());
            }
            entries.push(Entry {
                path: file,
                thumb: None,
                title: entry.file_name().to_string_lossy().into_owned(),
                width: 0,
                height: 0,
                favorite: false,
            });
            if entries.len().is_multiple_of(512) && !progress(entries.len()) {
                return Err("已停止读取。".into());
            }
        }
        if !cancel.load(Ordering::Relaxed) {
            entries.sort_unstable_by(|a, b| a.title.cmp(&b.title));
        }
        skipped
    };
    if cancel.load(Ordering::Relaxed) {
        return Err("已停止读取。".into());
    }
    // A command-line path may differ only by extension case on Windows.
    // Never replace a disappeared target with the first photo in its directory.
    let selected = if let Some(requested) = selected {
        let exact = entries.iter().find(|item| item.path == requested);
        #[cfg(windows)]
        let exact = exact.or_else(|| {
            entries.iter().find(|item| {
                item.path
                    .as_os_str()
                    .eq_ignore_ascii_case(requested.as_os_str())
            })
        });
        Some(
            exact
                .ok_or("所选图片已不在此目录，请重新选择。")?
                .path
                .clone(),
        )
    } else {
        None
    };
    Ok(Folder {
        root,
        selected,
        library,
        entries,
        skipped,
    })
}

#[derive(Default)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    pub visible: Vec<usize>,
    pub favorites: BTreeSet<usize>,
    pub counts: [usize; 6],
    pub group: usize,
    pub selected: usize,
    // Entries keep their original order. Parse each extension only at load time.
    formats: Vec<u8>,
}

impl Catalog {
    pub fn entry(&self, id: usize) -> &Entry {
        &self.entries[id]
    }

    pub fn liked(&self, id: usize) -> bool {
        self.favorites.contains(&id)
    }

    pub fn new(entries: Vec<Entry>, selected: Option<&Path>) -> Self {
        let mut out = Self {
            formats: Vec::with_capacity(entries.len()),
            ..Self::default()
        };
        for (i, item) in entries.iter().enumerate() {
            let format = group(&item.path);
            out.formats.push(format as u8);
            out.counts[format] += 1;
            if item.favorite {
                out.favorites.insert(i);
                out.counts[1] += 1;
            }
            if selected == Some(&item.path) {
                out.selected = i;
            }
        }
        out.counts[0] = entries.len();
        out.visible = (0..entries.len()).collect();
        out.entries = entries;
        out
    }
    pub fn filter(&mut self, next: usize) {
        self.group = next;
        self.selected = 0;
        self.visible.clear();
        match next {
            0 => self.visible.extend(0..self.entries.len()),
            1 => self.visible.extend(self.favorites.iter().copied()),
            _ => self.visible.extend(
                self.formats
                    .iter()
                    .enumerate()
                    .filter_map(|(id, &kind)| (usize::from(kind) == next).then_some(id)),
            ),
        }
    }
    pub fn toggle(&mut self, index: usize) {
        let Some(&id) = self.visible.get(index) else {
            return;
        };
        if !self.favorites.insert(id) {
            self.favorites.remove(&id);
            if self.group == 1 {
                self.visible.remove(index);
                if self.selected > index {
                    self.selected -= 1;
                }
                self.selected = self.selected.min(self.visible.len().saturating_sub(1));
            }
        }
        self.counts[1] = self.favorites.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "栖图 速览-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn write(&self, name: &str) -> PathBuf {
            let file = self.0.join(name);
            fs::write(&file, b"fixture").unwrap();
            file
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn read(path: &Path) -> Result<Folder, String> {
        scan(path, &AtomicBool::new(false), |_| true)
    }

    #[test]
    fn direct_image_opens_only_its_own_directory_and_keeps_selection() {
        let dir = Directory::new();
        let target = dir.write("03 夏日 风景.JpEg");
        dir.write("01 远山.png");
        dir.write("02 晚霞.WEBP");
        let unsupported = dir.write("忽略.txt");
        fs::create_dir(dir.0.join("旅行")).unwrap();
        dir.write("旅行/外层不可见.png");
        let folder = read(&target).unwrap();
        assert_eq!(folder.root, dir.0);
        assert!(!folder.library);
        assert_eq!(folder.entries.len(), 3);
        let catalog = Catalog::new(folder.entries, folder.selected.as_deref());
        assert_eq!(catalog.selected, 2);
        assert_eq!(catalog.entries[2].path, target);
        assert_eq!(catalog.counts, [3, 0, 1, 1, 1, 0]);
        assert!(read(&unsupported).is_err());
        assert_eq!(fs::read(target).unwrap(), b"fixture");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 5);
    }

    #[test]
    fn temporary_favorites_clamp_selection_and_never_change_source_rows() {
        let dir = Directory::new();
        for name in ["a.jpg", "b.png", "c.tiff"] {
            dir.write(name);
        }
        let mut entries = read(&dir.0).unwrap().entries;
        entries[0].favorite = true;
        let mut catalog = Catalog::new(entries, None);
        catalog.toggle(1);
        catalog.toggle(2);
        catalog.filter(1);
        catalog.selected = 2;
        catalog.toggle(0);
        assert_eq!(catalog.visible, [1, 2]);
        assert_eq!(catalog.selected, 1);
        catalog.toggle(1);
        catalog.toggle(0);
        assert_eq!(catalog.selected, 0);
        assert!(catalog.visible.is_empty());
        catalog.toggle(0);
        assert_eq!(catalog.counts[1], 0);
        assert!(catalog.entries[0].favorite);
        assert!(!catalog.entries[1].favorite);
        catalog.filter(5);
        assert_eq!(catalog.visible, [2]);
        catalog.filter(0);
        assert_eq!(catalog.visible, [0, 1, 2]);
    }

    #[test]
    fn filters_keep_catalog_order_when_favorites_change_in_other_groups() {
        let dir = Directory::new();
        for name in ["6.jpg", "2.PnG", "1.JPEG", "4.png", "3.GIF", "5.WebP"] {
            dir.write(name);
        }
        let mut entries = read(&dir.0).unwrap().entries;
        assert_eq!(
            entries.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(),
            ["1.JPEG", "2.PnG", "3.GIF", "4.png", "5.WebP", "6.jpg"]
        );
        // A library can arrive in creation order instead of file name order.
        entries.reverse();
        entries[4].favorite = true;
        let mut catalog = Catalog::new(entries, None);
        assert_eq!(catalog.counts, [6, 1, 2, 2, 1, 1]);
        catalog.filter(2);
        assert_eq!(catalog.visible, [0, 5]);
        catalog.toggle(1);
        catalog.toggle(0);
        catalog.filter(3);
        assert_eq!(catalog.visible, [2, 4]);
        catalog.toggle(0);
        catalog.filter(1);
        assert_eq!(catalog.visible, [0, 2, 4, 5]);
        catalog.selected = 2;
        catalog.toggle(2);
        assert_eq!(catalog.visible, [0, 2, 5]);
        assert_eq!(catalog.selected, 2);
        catalog.filter(4);
        assert_eq!(catalog.visible, [1]);
        assert_eq!(catalog.selected, 0);
        catalog.filter(5);
        assert_eq!(catalog.visible, [3]);
        catalog.filter(1);
        assert_eq!(catalog.visible, [0, 2, 5]);
        catalog.filter(0);
        assert_eq!(catalog.visible, [0, 1, 2, 3, 4, 5]);
        assert_eq!(catalog.counts, [6, 3, 2, 2, 1, 1]);
    }

    #[test]
    fn empty_catalog_stays_empty_across_filters_and_toggles() {
        let mut catalog = Catalog::new(Vec::new(), None);
        for group in 0..GROUPS.len() {
            catalog.filter(group);
            catalog.toggle(0);
            assert!(catalog.visible.is_empty());
            assert_eq!(catalog.selected, 0);
            assert_eq!(catalog.counts, [0; GROUPS.len()]);
        }
    }

    #[test]
    fn empty_missing_and_cancelled_locations_are_distinct() {
        let dir = Directory::new();
        assert!(read(&dir.0).unwrap().entries.is_empty());
        assert!(read(Path::new("")).is_err());
        assert!(read(&dir.0.join("missing")).is_err());
        let cancelled = AtomicBool::new(true);
        assert_eq!(
            scan(&dir.0, &cancelled, |_| panic!("unexpected progress")).unwrap_err(),
            "已停止读取。"
        );
    }

    #[cfg(unix)]
    #[test]
    fn redirected_images_and_directories_are_skipped() {
        use std::os::unix::fs::symlink;
        let dir = Directory::new();
        let source = dir.write("image.png");
        let link = dir.0.join("link.png");
        symlink(&source, &link).unwrap();
        let folder = read(&dir.0).unwrap();
        assert_eq!(folder.entries.len(), 1);
        assert_eq!(folder.skipped, 1);
        assert!(read(&link).is_err());
        let redirected = dir.0.join("sub");
        symlink(&dir.0, &redirected).unwrap();
        assert!(read(&redirected).is_err());
        assert!(read(&redirected.join("image.png")).is_err());
    }
}
