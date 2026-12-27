// SPDX-License-Identifier: AGPL-3.0-only
//! Only explicit selections go through discovery. Remembered paths are always
//! reopened as-is, even when another library appears inside the old directory.
use super::*;
use qitu_view::{model, organizer::LibraryLocation};
use std::path::Path;

mod dialog;
pub(super) use dialog::Dialog;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
    Open,
    Drop,
    Folder,
    Eagle,
}

#[derive(Debug, PartialEq, Eq)]
enum Route {
    Open(PathBuf),
    Import(Vec<PathBuf>),
    Confirm {
        source: PathBuf,
        destination: PathBuf,
        skipped: usize,
    },
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || cfg!(windows) && a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

fn ordinary_image(path: &Path) -> bool {
    (model::supported(path)
        || path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("svg")))
        && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !model::redirected(&m))
}

fn resolve(
    paths: Vec<PathBuf>,
    intent: Intent,
    current: Option<&Path>,
    remembered: Option<&Path>,
    cancel: &AtomicBool,
) -> Result<Route, String> {
    let mut eagle = None;
    let mut checked_parent = None;
    for path in &paths {
        if cancel.load(Ordering::Relaxed) {
            return Err("已取消。".into());
        }
        // Large file drops often share a parent. Check the parent chain once,
        // but never let a link or a directory named like a picture bypass discovery.
        if checked_parent.is_some() && path.parent() == checked_parent && ordinary_image(path) {
            continue;
        }
        let location = if intent == Intent::Open {
            Library::detect(path)?
        } else {
            Library::detect_drop(path)?
        };
        match location {
            LibraryLocation::Qitu(root) => {
                if intent == Intent::Eagle {
                    return Err("所选的是栖图素材库，请使用「打开已有素材库」。".into());
                }
                if paths.len() != 1 || intent == Intent::Folder {
                    return Err("栖图素材库不能作为图片文件夹导入。请单独打开素材库。".into());
                }
                if current.is_some_and(|active| same(active, &root)) {
                    return Err("这个素材库已打开，当前选择和撤销记录均已保留。".into());
                }
                return Ok(Route::Open(root));
            }
            LibraryLocation::Eagle(root) => {
                if eagle.replace(root).is_some() {
                    return Err("一次只能迁入一个 Eagle 资源库。请单独选择要迁入的库。".into());
                }
            }
            LibraryLocation::Other(hint) => match intent {
                Intent::Open => return Err(hint.into()),
                Intent::Eagle => {
                    return Err("请选择包含 metadata.json 和 images 的 Eagle 资源库根目录。".into());
                }
                Intent::Drop | Intent::Folder => checked_parent = path.parent(),
            },
        }
    }
    let Some(source) = eagle else {
        return Ok(Route::Import(paths));
    };
    // Showing a confirmation must not open or create the personal library.
    let destination = match current.or(remembered) {
        Some(root) => root.to_owned(),
        None => Library::default_path()?,
    };
    if source.ancestors().any(|p| same(p, &destination))
        || destination.ancestors().any(|p| same(p, &source))
    {
        return Err("Eagle 资源库和栖图素材库不能互相包含。请选择独立的库目录。".into());
    }
    if intent == Intent::Eagle {
        Ok(Route::Import(vec![source]))
    } else {
        Ok(Route::Confirm {
            source,
            destination,
            skipped: paths.len() - 1,
        })
    }
}

impl Viewer {
    pub(super) fn inspect_entry(
        &mut self,
        paths: Vec<PathBuf>,
        intent: Intent,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || self.work.is_some() || self.entry.is_some() {
            return;
        }
        self.gif.pause();
        self.notice = None;
        let session = self.catalog.session;
        let current = self
            .catalog
            .library
            .as_ref()
            .filter(|_| self.demo.is_none())
            .map(|lib| lib.root.clone());
        let remembered = self.prefs.root.clone();
        let attempted = (paths.len() == 1).then(|| paths[0].clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.work = Some(Work {
            title: "正在识别所选内容…",
            progress: None,
            cancel: Some(cancel.clone()),
        });
        let executor = cx.background_executor().clone();
        cx.spawn(async move |weak, cx| {
            let stopped = cancel.clone();
            let result = executor
                .spawn(async move {
                    resolve(
                        paths,
                        intent,
                        current.as_deref(),
                        remembered.as_deref(),
                        &stopped,
                    )
                })
                .await;
            let _ = weak.update(cx, |s, cx| {
                s.work = None;
                if !cancel.load(Ordering::Relaxed) && s.catalog.session == session {
                    match result {
                        Ok(Route::Open(root)) => s.open(Destination::Existing(root), vec![], cx),
                        Ok(Route::Import(files)) => s.import(files, intent == Intent::Eagle, cx),
                        Ok(Route::Confirm {
                            source,
                            destination,
                            skipped,
                        }) => {
                            s.confirm_migration(source, destination, skipped, cx);
                        }
                        Err(error) => {
                            let retry = match intent {
                                Intent::Open | Intent::Drop => Picker::Open,
                                Intent::Eagle => Picker::Eagle,
                                Intent::Folder => Picker::Folder,
                            };
                            s.entry_error(attempted, error, retry, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
