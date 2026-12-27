// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use entry::Intent;
use gpui::PathPromptOptions;
use std::{path::Path, sync::Mutex};

#[derive(Default)]
pub(super) struct PreferenceWriter {
    revision: u64,
    task: Option<gpui::Task<()>>,
    written: Arc<Mutex<u64>>,
    pub error: Option<String>,
}

impl PreferenceWriter {
    // A cancelled task may have started its atomic rename already. Serialize the
    // writes, including the final flush, to prevent stale snapshots winning.
    fn write(prefs: &Preferences, revision: u64, written: &Mutex<u64>) -> Result<(), String> {
        let mut saved = written.lock().map_err(|_| "保存偏好设置失败。")?;
        if *saved < revision {
            prefs.save()?;
            *saved = revision;
        }
        Ok(())
    }

    pub(super) fn pending(&self) -> bool {
        self.task.is_some()
    }

    pub(super) fn flush(&mut self, prefs: &Preferences) {
        if self.task.take().is_some() {
            let _ = Self::write(prefs, self.revision, &self.written);
        }
    }
}

pub(super) enum Destination {
    Demo,
    Personal,
    Existing(PathBuf),
    Create(PathBuf),
}

impl Destination {
    fn load(
        self,
        active_demo: Option<&Path>,
        cancel: &AtomicBool,
    ) -> Result<(Library, Option<demo::DemoDir>), String> {
        let root = match self {
            Self::Demo => return demo::open(cancel).map(|(lib, dir)| (lib, Some(dir))),
            Self::Personal => Library::default_path()?,
            Self::Create(path) => path,
            Self::Existing(path) => {
                demo::check_destination(active_demo, &path)?;
                return Ok((Library::reopen(&path)?, None));
            }
        };
        demo::check_destination(active_demo, &root)?;
        Ok((Library::open_or_create(&root)?, None))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Picker {
    Open,
    Create,
    Files,
    Folder,
    Eagle,
    Export,
}

impl Picker {
    fn targets_match(
        self,
        catalog: &Catalog,
        selection: &BTreeSet<usize>,
        session: u64,
        current: Option<usize>,
        ids: &[usize],
    ) -> bool {
        catalog.session == session
            && (self != Self::Export || catalog.same_selection(selection, current, ids))
    }
}

pub(super) struct Work {
    pub title: &'static str,
    pub progress: Option<(usize, usize)>,
    pub cancel: Option<Arc<AtomicBool>>,
}

enum Operation {
    Import(Vec<PathBuf>, bool),
    Export(Vec<usize>, PathBuf),
    Apply(Vec<usize>, Edit),
    Undo,
    Create(Menu, String, Vec<usize>, serde_json::Value),
    Rename(String, String),
    Move(String, String),
    Remove(FolderRef),
}

pub(super) enum EditResult {
    Failed,
    Pending,
    // Return the original target list so the editor can check the refreshed
    // selection without taking a second snapshot, even for a bulk edit.
    Applied(Vec<usize>),
}

fn formats(lib: &Library) -> Vec<String> {
    let defaults = ["jpg", "png", "webp", "gif", "bmp", "ico"];
    let others = lib
        .assets
        .iter()
        .map(|a| a.ext.as_str())
        .filter(|e| !defaults.contains(e))
        .collect::<BTreeSet<_>>();
    defaults
        .into_iter()
        .chain(others)
        .map(str::to_owned)
        .collect()
}

impl Viewer {
    pub(super) fn persist(&mut self, cx: &mut Context<Self>) {
        let writer = &mut self.preference_writer;
        writer.revision += 1;
        let revision = writer.revision;
        let written = writer.written.clone();
        let prefs = self.prefs.clone();
        let executor = cx.background_executor().clone();
        // Coalesce key repeats, wheel zoom and slider drags. The workspace
        // always reflects the live value while disk I/O runs off the UI thread.
        writer.task = Some(cx.spawn(async move |weak, cx| {
            executor.timer(Duration::from_millis(160)).await;
            let result = executor
                .spawn(async move { PreferenceWriter::write(&prefs, revision, &written) })
                .await;
            let _ = weak.update(cx, |s, cx| {
                if s.preference_writer.revision != revision {
                    return;
                }
                s.preference_writer.task = None;
                s.preference_writer.error = result.err();
                if let Some(error) = s.preference_writer.error.clone() {
                    s.message(format!("偏好设置未保存。{error}"), cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn launch(&mut self, args: Vec<PathBuf>, cx: &mut Context<Self>) {
        let open = |path: &PathBuf| Destination::Existing(path.clone());
        let target = match args.as_slice() {
            [] => self
                .prefs
                .root
                .as_ref()
                .map(open)
                .unwrap_or(Destination::Demo),
            [flag] if flag.as_os_str() == "--demo" => Destination::Demo,
            [flag] if flag.as_os_str() == "--personal" => Destination::Personal,
            [flag, path] if flag.as_os_str() == "--library" => Destination::Create(path.clone()),
            _ => {
                self.inspect_entry(args, Intent::Drop, cx);
                return;
            }
        };
        self.open(target, Vec::new(), cx);
    }

    fn personal_destination(&self) -> Destination {
        self.prefs
            .root
            .clone()
            .map(Destination::Existing)
            .unwrap_or(Destination::Personal)
    }

    pub(super) fn personal(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.open(self.personal_destination(), files, cx);
    }

    pub(super) fn open(
        &mut self,
        target: Destination,
        files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.open_then(target, files, false, cx);
    }

    fn open_then(
        &mut self,
        target: Destination,
        files: Vec<PathBuf>,
        migration: bool,
        cx: &mut Context<Self>,
    ) {
        if self.work.is_some()
            || self.entry.is_some()
            || self.save_input(cx) != controls::Commit::Ready
        {
            return;
        }
        self.gif.clear(cx);
        self.popup = None;
        self.notice = None;
        let active_demo = self.demo.as_ref().map(demo::DemoDir::path);
        let retry = if matches!(target, Destination::Create(_)) {
            Picker::Create
        } else {
            Picker::Open
        };
        let attempted = match &target {
            Destination::Existing(path) | Destination::Create(path) => Some(path.clone()),
            _ => None,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.work = Some(Work {
            title: if matches!(target, Destination::Demo) {
                "正在准备示例素材…"
            } else {
                "正在打开素材库…"
            },
            progress: None,
            cancel: Some(cancel.clone()),
        });
        let executor = cx.background_executor().clone();
        cx.spawn(async move |weak, cx| {
            let stopped = cancel.clone();
            let result = executor
                .spawn(async move {
                    let (lib, dir) = target.load(active_demo.as_deref(), &stopped)?;
                    let counts = lib.counts();
                    let formats = formats(&lib);
                    let rows = quick::folder_rows(&lib.folders);
                    Ok::<_, String>((lib, dir, counts, formats, rows))
                })
                .await;
            let _ = weak.update(cx, |s, cx| {
                s.work = None;
                if cancel.load(Ordering::Relaxed) {
                    cx.notify();
                    return;
                }
                match result {
                    Ok((lib, demo, counts, formats, rows)) => {
                        s.references.close_all(cx);
                        s.images.clear(false, cx);
                        s.show_preview(false, cx);
                        s.query = Query::default();
                        s.history.clear();
                        s.forward.clear();
                        s.selection.clear();
                        s.catalog = Catalog {
                            session: s.catalog.session.wrapping_add(1),
                            ..Catalog::default()
                        };
                        s.demo = demo;
                        if s.demo.is_none() && s.prefs.root.as_ref() != Some(&lib.root) {
                            s.prefs.root = Some(lib.root.clone());
                            s.persist(cx);
                        }
                        s.counts = Some(counts);
                        s.tag_suggestions = Default::default();
                        s.formats = formats;
                        s.catalog.folders = rows;
                        s.catalog.library = Some(lib);
                        s.rebuild(None, false, cx);
                        if !files.is_empty() {
                            s.import(files, migration, cx);
                        }
                    }
                    Err(error) => s.entry_error(attempted, error, retry, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn choose(&mut self, kind: Picker, cx: &mut Context<Self>) {
        if self.work.is_some() || self.entry.is_some() || self.pending_pickers > 0 {
            return;
        }
        self.gif.pause();
        self.popup = None;
        let session = self.catalog.session;
        // A native folder picker need not block input to the main window.
        // Reuse this list for export, never look up a fresh selection on return.
        let current = self.catalog.current();
        let ids = if kind == Picker::Export {
            self.selected_ids()
        } else {
            Vec::new()
        };
        self.pending_pickers += 1;
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: kind == Picker::Files,
            directories: kind != Picker::Files,
            multiple: matches!(kind, Picker::Files | Picker::Folder),
            prompt: Some(
                match kind {
                    Picker::Open => "打开栖图素材库",
                    Picker::Create => "在此创建或打开 Qitu.library",
                    Picker::Files => "导入图片",
                    Picker::Folder => "导入文件夹",
                    Picker::Eagle => "选择 Eagle 资源库根目录（.library）",
                    Picker::Export => "导出到此文件夹",
                }
                .into(),
            ),
        });
        cx.spawn(async move |weak, cx| {
            let selected = paths.await;
            let _ = weak.update(cx, |s, cx| {
                s.pending_pickers -= 1;
                if s.work.is_some()
                    || s.entry.is_some()
                    || s.popup.is_some()
                    || s.draft.is_some()
                    || !kind.targets_match(&s.catalog, &s.selection, session, current, &ids)
                {
                    if matches!(selected, Ok(Ok(Some(_)))) {
                        s.message("当前状态已变，请确认选择后重试。", cx);
                    }
                    return;
                }
                if matches!(&selected, Ok(Ok(Some(paths))) if !paths.is_empty())
                    && s.protect_annotation(None, cx)
                {
                    return;
                }
                match selected {
                    Ok(Ok(Some(paths))) if !paths.is_empty() => match kind {
                        Picker::Open => s.inspect_entry(paths, Intent::Open, cx),
                        Picker::Create => s.open(Destination::Create(paths[0].clone()), vec![], cx),
                        Picker::Files => s.import(paths, false, cx),
                        Picker::Folder => s.inspect_entry(paths, Intent::Folder, cx),
                        Picker::Eagle => s.inspect_entry(paths, Intent::Eagle, cx),
                        Picker::Export => s.run_work(Operation::Export(ids, paths[0].clone()), cx),
                    },
                    Ok(Ok(_)) => {}
                    _ => s.message("无法打开文件选择窗口，请重试。", cx),
                }
            });
        })
        .detach();
    }

    pub(super) fn dropped(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty()
            || self.work.is_some()
            || self.entry.is_some()
            || self.popup.is_some()
            || self.pending_pickers > 0
            || self.protect_annotation(Some(window), cx)
            || !self.commit_input(window, cx)
        {
            return;
        }
        self.close_compare(cx);
        self.duplicates = None;
        self.peeking = false;
        self.focus.focus(window, cx);
        self.inspect_entry(paths.to_vec(), Intent::Drop, cx);
    }

    pub(super) fn import(&mut self, paths: Vec<PathBuf>, migration: bool, cx: &mut Context<Self>) {
        if paths.is_empty() || self.work.is_some() {
            return;
        }
        // Imported files must never land in a temporary sample directory.
        if self.catalog.library.is_none() || self.demo.is_some() {
            self.open_then(self.personal_destination(), paths, migration, cx);
        } else {
            self.run_work(Operation::Import(paths, migration), cx);
        }
    }

    fn run_work(&mut self, task: Operation, cx: &mut Context<Self>) {
        if self.work.is_some() {
            return;
        }
        self.gif.clear(cx);
        let Some(mut lib) = self.catalog.library.take() else {
            return;
        };
        self.popup = None;
        self.notice = None;
        let migration = match &task {
            Operation::Import(paths, true) => paths.first().cloned(),
            _ => None,
        };
        let (title, interruptible) = match task {
            Operation::Import(_, true) => ("正在迁入 Eagle 资源库…", true),
            Operation::Import(_, false) => ("正在导入素材…", true),
            Operation::Export(..) => ("正在导出原文件…", true),
            Operation::Undo => ("正在撤销上一步…", false),
            Operation::Create(..)
            | Operation::Apply(..)
            | Operation::Rename(..)
            | Operation::Move(..)
            | Operation::Remove(_) => ("正在保存更改…", false),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.work = Some(Work {
            title,
            progress: None,
            cancel: interruptible.then(|| cancel.clone()),
        });
        let executor = cx.background_executor().clone();
        let folder = self.query.folder.clone();
        let active_demo = self.demo.as_ref().map(demo::DemoDir::path);
        cx.spawn(async move |weak, cx| {
            let (progress, updates) = async_channel::bounded(1);
            let worker = executor.spawn(async move {
                let old_count = lib.folders.len();
                let may_move = matches!(task, Operation::Move(..))
                    || matches!(task, Operation::Undo) && lib.undo_len() == 0;
                let mut last_update = Instant::now();
                let report = move |n, total| {
                    if n == total || last_update.elapsed() >= Duration::from_millis(40) {
                        let _ = progress.try_send((n, total));
                        last_update = Instant::now();
                    }
                };
                let importing = matches!(task, Operation::Import(..));
                let mut created = None;
                let mut added = None;
                let result = match task {
                    Operation::Import(paths, _) => {
                        lib.import_into(&paths, &folder, &cancel, report).map(|r| {
                            added = r.first;
                            format!(
                                "{} {} 项 · 恢复 {} · 重复 {} · 跳过 {}",
                                if r.cancelled {
                                    "已停止，导入"
                                } else {
                                    "已导入"
                                },
                                r.added,
                                r.restored,
                                r.duplicates,
                                r.skipped
                            )
                        })
                    }
                    Operation::Export(ids, path) => {
                        demo::check_destination(active_demo.as_deref(), &path)
                            .and_then(|()| lib.export(&ids, &path, &cancel, report))
                            .map(|n| format!("已导出 {n} 个原文件"))
                    }
                    Operation::Undo => lib.undo().map(|_| "已撤销上一步".to_string()),
                    Operation::Move(id, parent) => lib
                        .move_folder(&id, &parent)
                        .map(|_| "文件夹已移动，可用 Ctrl+Z 撤销。".to_owned()),
                    Operation::Rename(id, name) => lib
                        .rename_folder(&id, &name)
                        .map(|_| "文件夹已重命名".to_string()),
                    Operation::Remove(folder) => {
                        let id = folder.info(&lib).0.to_owned();
                        match folder {
                            FolderRef::Folder(_) => lib.remove_folder(&id),
                            FolderRef::Smart(_) => lib.remove_smart(&id),
                        }
                        .map(|_| "文件夹已删除，素材已保留。可用 Ctrl+Z 撤销。".to_owned())
                    }
                    Operation::Create(menu, name, ids, filters) => {
                        let new = match menu {
                            Menu::Smart => lib.save_smart(&name, filters),
                            Menu::Child(i) => {
                                let parent = lib.folders[i].id.clone();
                                lib.create_folder(&name, &parent)
                            }
                            _ => lib.create_folder_with_assets(&name, "", &ids),
                        };
                        new.map(|id| {
                            created = Some((menu, id));
                            if ids.is_empty() {
                                "已创建文件夹".to_string()
                            } else {
                                format!("已创建文件夹并加入 {} 项素材", ids.len())
                            }
                        })
                    }
                    Operation::Apply(ids, edit) => {
                        lib.apply(&ids, edit).map(|n| format!("已更新 {n} 项素材"))
                    }
                };
                let counts = lib.counts();
                let formats = importing.then(|| formats(&lib));
                let rows = (lib.folders.len() != old_count || may_move && result.is_ok())
                    .then(|| quick::folder_rows(&lib.folders));
                (lib, result, added, created, counts, formats, rows)
            });
            while let Ok(progress) = updates.recv().await {
                let _ = weak.update(cx, |s, cx| {
                    if let Some(work) = &mut s.work {
                        work.progress = Some(progress);
                        cx.notify();
                    }
                });
            }
            let (lib, result, added, created, counts, formats, rows) = worker.await;
            let _ = weak.update(cx, |s, cx| {
                s.work = None;
                s.catalog.library = Some(lib);
                if let Some(rows) = rows {
                    let moved =
                        quick::moved_folder(&s.catalog.folders, &s.catalog.library().folders);
                    s.catalog.folders = rows;
                    if let Some(index) = moved {
                        s.navigation.reveal_move(&s.catalog, &counts, index);
                    }
                }
                s.counts = Some(counts);
                s.tag_suggestions = Default::default();
                let saved_draft = result.is_ok() && s.draft.take().is_some();
                if let Some(formats) = formats {
                    s.formats = formats;
                }
                if let Some((menu, id)) = created {
                    s.browse(
                        |q| {
                            if menu == Menu::Smart {
                                q.smart = id
                            } else {
                                q.folder = id
                            }
                        },
                        cx,
                    );
                } else if let Some(first) = added {
                    s.query = Query::default();
                    s.show_preview(false, cx);
                    s.rebuild(Some(first), false, cx);
                } else {
                    s.rebuild(s.catalog.current(), true, cx);
                }
                if result.is_ok()
                    && let Some(report) = s.duplicates.as_ref()
                {
                    s.scan_duplicates(report.level, cx);
                }
                if saved_draft {
                    s.message("更改已保存，请确认所选素材后再操作。", cx);
                } else if let (Err(error), Some(source)) = (&result, migration) {
                    s.entry_error(Some(source), error.clone(), Picker::Eagle, cx);
                } else {
                    s.message(result.unwrap_or_else(|e| e), cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn create(&mut self, menu: Menu, name: String, cx: &mut Context<Self>) {
        if let Menu::Rename(i) = menu {
            let id = self.catalog.library().folders[i].id.clone();
            self.run_work(Operation::Rename(id, name), cx);
            return;
        }
        let ids = if menu == Menu::AddFolder {
            self.selected_ids()
        } else {
            Vec::new()
        };
        let filters = if menu == Menu::Smart {
            match self.catalog.library().filters_for_save(&self.query) {
                Ok(filters) => filters,
                Err(reason) => return self.message(reason, cx),
            }
        } else {
            serde_json::Value::Null
        };
        self.run_work(Operation::Create(menu, name, ids, filters), cx);
    }

    pub(super) fn move_folder(&mut self, id: String, parent: String, cx: &mut Context<Self>) {
        self.run_work(Operation::Move(id, parent), cx);
    }

    pub(super) fn remove_folder(&mut self, folder: FolderRef, cx: &mut Context<Self>) {
        self.run_work(Operation::Remove(folder), cx);
    }

    pub(super) fn edit_ids(&mut self, ids: Vec<usize>, edit: Edit, cx: &mut Context<Self>) -> bool {
        !matches!(self.save_ids(ids, edit, cx), EditResult::Failed)
    }

    pub(super) fn save_ids(
        &mut self,
        ids: Vec<usize>,
        edit: Edit,
        cx: &mut Context<Self>,
    ) -> EditResult {
        if ids.is_empty() || self.work.is_some() {
            return EditResult::Failed;
        }
        if ids.len() > 128 || self.catalog.library().needs_snapshot() {
            self.run_work(Operation::Apply(ids, edit), cx);
            return EditResult::Pending;
        }
        let Some(lib) = self.catalog.library.as_mut() else {
            return EditResult::Failed;
        };
        let changes_tags = matches!(
            edit,
            Edit::AddTags(_)
                | Edit::Tags(_)
                | Edit::RemoveTags(_)
                | Edit::RemoveTagAt { .. }
                | Edit::Trash(_)
        );
        match lib.apply_and_refresh(&ids, edit, &self.query, &mut self.counts) {
            Ok(same_rows) => {
                if changes_tags {
                    self.tag_suggestions = Default::default();
                }
                let current = self.catalog.current();
                if same_rows && self.catalog.can_reuse_selection(&self.selection) {
                    // Keep the existing tiles and selection. Mirror rebuild's
                    // focus and editor updates, including the multi-item summary.
                    self.peeking = false;
                    self.anchor = self.catalog.selected;
                    self.reveal = !self.selection.is_empty();
                    self.pin = None;
                    self.transition = None;
                    self.sync_inputs(cx);
                    cx.notify();
                } else {
                    self.rebuild(current, true, cx);
                }
                if let Some(report) = self.duplicates.as_ref() {
                    self.scan_duplicates(report.level, cx);
                }
                EditResult::Applied(ids)
            }
            Err(error) => {
                self.message(error, cx);
                EditResult::Failed
            }
        }
    }

    pub(super) fn edit(&mut self, edit: Edit, cx: &mut Context<Self>) {
        self.edit_ids(self.selected_ids(), edit, cx);
    }

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(lib) = self.catalog.library.as_mut()
            && lib.can_undo()
        {
            // A metadata-only undo may reparent a large subtree. Rebuild that
            // tree on the worker even though no asset rows changed.
            if !(1..=128).contains(&lib.undo_len()) || lib.needs_snapshot() {
                self.run_work(Operation::Undo, cx);
                return;
            }
            match lib.undo() {
                Ok(_) => {
                    self.counts = Some(lib.counts());
                    self.tag_suggestions = Default::default();
                    if self.catalog.folders.len() != lib.folders.len() {
                        self.catalog.folders = quick::folder_rows(&lib.folders);
                    }
                    self.rebuild(self.catalog.current(), true, cx);
                    if let Some(report) = self.duplicates.as_ref() {
                        self.scan_duplicates(report.level, cx);
                    }
                    self.message("已撤销上一步", cx);
                }
                Err(error) => self.message(error, cx),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_demo_is_not_a_persistent_destination() {
        use qitu_view::organizer::LibraryLocation;

        let cancel = AtomicBool::new(false);
        let (library, dir) = demo::open(&cancel).unwrap();
        let outer = dir.path();
        let active = Some(outer.as_path());
        for path in [&outer, &library.root, &library.root.join("qitu.json")] {
            let LibraryLocation::Qitu(root) = Library::detect(path).unwrap() else {
                panic!("expected a library");
            };
            assert!(Destination::Existing(root).load(active, &cancel).is_err());
        }
        let thumbnails = library.root.join("thumbnails");
        let missing = outer.join("尚未创建");
        for path in [&outer, &library.root, &thumbnails, &missing] {
            assert!(demo::check_destination(active, path).is_err());
            assert!(
                Destination::Create(path.to_owned())
                    .load(active, &cancel)
                    .is_err()
            );
        }
        assert!(!missing.exists());
        assert!(!thumbnails.join("Qitu.library").exists());
        assert!(Library::reopen(&library.root).is_ok());
        #[cfg(windows)]
        {
            let upper = outer.with_file_name(outer.file_name().unwrap().to_ascii_uppercase());
            assert!(demo::check_destination(active, &upper.join("qitu.library")).is_err());
            assert!(demo::check_destination(None, &upper.join("qitu.library")).is_err());
        }
    }

    #[test]
    fn another_session_cannot_reopen_or_write_into_an_active_demo() {
        let cancel = AtomicBool::new(false);
        let (library, owner) = demo::open(&cancel).unwrap();
        let root = owner.path();
        let (other, session) = demo::open(&cancel).unwrap();
        let active = session.path();
        for current in [None, Some(active.as_path())] {
            assert!(
                Destination::Existing(library.root.clone())
                    .load(current, &cancel)
                    .is_err()
            );
            for path in [&root, &library.root, &root.join("新位置")] {
                assert!(demo::check_destination(current, path).is_err());
                assert!(
                    Destination::Create(path.clone())
                        .load(current, &cancel)
                        .is_err()
                );
            }
        }
        assert!(!root.join("新位置").exists());
        assert!(Library::reopen(&other.root).is_ok());
        drop(owner);
        assert!(!root.exists());
    }

    #[test]
    fn copied_demo_and_same_named_user_folders_remain_available() {
        let cancel = AtomicBool::new(false);
        let (original, dir) = demo::open(&cancel).unwrap();
        let outer = dir.path();
        let active = Some(outer.as_path());
        let elsewhere = demo::DemoDir::create().unwrap();
        let parent = elsewhere.path().join(outer.file_name().unwrap());
        assert!(demo::check_destination(active, &elsewhere.path()).is_ok());
        let (ordinary, _) = Destination::Create(parent).load(active, &cancel).unwrap();
        assert!(ordinary.assets.is_empty());
        for name in ["qitu.json", "index/full-0000000001.json"] {
            std::fs::copy(original.root.join(name), ordinary.root.join(name)).unwrap();
        }
        let (opened, temporary) = Destination::Existing(ordinary.root)
            .load(active, &cancel)
            .unwrap();
        assert!(temporary.is_none());
        assert_eq!(opened.assets.len(), original.assets.len());
    }

    #[test]
    fn export_picker_never_adopts_another_selection_or_reopened_library() {
        let mut catalog = Catalog {
            session: 1,
            visible: vec![3, 4, 5],
            ..Default::default()
        };
        let selected = BTreeSet::from([3, 4]);
        let changed = BTreeSet::from([3, 5]);
        let accepts = |picker: Picker, c: &Catalog, ids: &BTreeSet<usize>| {
            picker.targets_match(c, ids, 1, Some(3), &[3, 4])
        };
        assert!(accepts(Picker::Export, &catalog, &selected));
        assert!(!accepts(Picker::Export, &catalog, &changed));
        assert!(accepts(Picker::Files, &catalog, &changed));
        catalog.session += 1;
        assert!(!accepts(Picker::Export, &catalog, &selected));
        assert!(!accepts(Picker::Files, &catalog, &selected));
    }
}
