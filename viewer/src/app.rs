// SPDX-License-Identifier: AGPL-3.0-only
use crate::{
    assets::Assets,
    media::{Images, Job, Limit},
};
use gpui::{
    App, Application, Bounds, Context, FocusHandle, KeyDownEvent, KeyUpEvent, PathPromptOptions,
    QuitMode, ScrollStrategy, TitlebarOptions, UniformListScrollHandle, Window, WindowBounds,
    WindowOptions, point, prelude::*, px, size,
};
use qitu_view::model::{self, Catalog};
use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

mod gallery;
mod help;
mod preview;

const LIKE: &str = "加入本次收藏";
const UNLIKE: &str = "取消本次收藏";
const PREVIEW_HINT: &str = "滚轮缩放    ·    F 本次收藏    ·    Esc 返回";

#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, flags: u32) -> i32;
    fn MessageBoxW(hwnd: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
}

fn motion_allowed() -> bool {
    let mut value = 0;
    // SPI_GETCLIENTAREAANIMATION writes a Win32 BOOL. Disable effects on query failure.
    unsafe { SystemParametersInfoW(0x1042, 0, &mut value, 0) != 0 && value != 0 }
}

pub fn show_error(error: &str) {
    let message = format!("无法启动栖图速览，请检查显卡驱动和 Direct3D 11 支持。\n{error}\0")
        .encode_utf16()
        .collect::<Vec<_>>();
    let title = "栖图速览\0".encode_utf16().collect::<Vec<_>>();
    // Both strings are NUL-terminated and owned until the native dialog closes.
    unsafe {
        MessageBoxW(0, message.as_ptr(), title.as_ptr(), 0x10);
    }
}

pub fn run() -> anyhow::Result<()> {
    let initial = std::env::args_os().nth(1).map(PathBuf::from);
    let platform = Rc::new(gpui_platform_windows::WindowsPlatform::new(false)?);
    Application::with_platform(platform)
        .with_assets(Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("栖图速览".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(720.), px(480.))),
                ..Default::default()
            };
            let open = cx.open_window(options, move |window, cx| {
                cx.new(|cx| Viewer::new(initial, window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(error) = open.await {
                    show_error(&error.to_string());
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    Ok(())
}

pub struct Viewer {
    focus: FocusHandle,
    motion: bool,
    help: bool,
    help_focus: FocusHandle,
    last_move: Option<std::time::Instant>,
    rapid: bool,
    backwards: bool,
    actual: bool,
    root: Option<PathBuf>,
    library: bool,
    skipped: usize,
    scan: Option<Job>,
    scan_limit: Limit,
    progress: usize,
    error: Option<String>,
    catalog: Catalog,
    pub images: Images,
    scroll: UniformListScrollHandle,
    density: f32,
    columns: usize,
    preview: bool,
    zoom: f32,
    pan: gpui::Point<f32>,
    drag: Option<gpui::Point<gpui::Pixels>>,
}

impl Viewer {
    // The companion shares the image stage but never edits a user's library.
    fn preview_annotations(
        &mut self,
        _: Option<Bounds<f32>>,
        _: Bounds<f32>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> (Option<gpui::AnyElement>, Option<gpui::AnyElement>) {
        (None, None)
    }

    fn new(initial: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut viewer = Self {
            focus,
            motion: motion_allowed(),
            help: false,
            help_focus: cx.focus_handle(),
            last_move: None,
            rapid: false,
            backwards: false,
            actual: false,
            root: None,
            library: false,
            skipped: 0,
            scan: None,
            scan_limit: Limit::new(1),
            progress: 0,
            error: None,
            catalog: Catalog::default(),
            images: Images::new(),
            scroll: UniformListScrollHandle::new(),
            density: 176.,
            columns: 1,
            preview: false,
            zoom: 1.,
            pan: point(0., 0.),
            drag: None,
        };
        if let Some(input) = initial {
            viewer.open(input, false, cx);
        }
        viewer
    }

    fn choose(&mut self, folder: bool, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: Some(
                if folder {
                    "选择图片文件夹"
                } else {
                    "选择一张图片"
                }
                .into(),
            ),
        };
        let dialog = cx.prompt_for_paths(options);
        cx.spawn(async move |weak, cx| {
            let result = dialog.await;
            let _ = weak.update(cx, |viewer, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        viewer.open(path, false, cx);
                    }
                }
                Ok(Ok(None)) => {}
                _ => {
                    viewer.error = Some("无法打开选择窗口，请拖入文件夹或图片。".into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        if let Some(root) = self.root.clone() {
            self.open(root, true, cx);
        }
    }

    fn open(&mut self, input: PathBuf, refresh: bool, cx: &mut Context<Self>) {
        self.scan = None;
        self.progress = 0;
        self.error = None;
        let previous = if refresh {
            self.catalog
                .visible
                .get(self.catalog.selected)
                .map(|&i| self.catalog.entries[i].path.clone())
        } else {
            None
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let limit = self.scan_limit.clone();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |weak, cx| {
            let permit = limit.enter().await;
            let (report, updates) = async_channel::bounded(1);
            let read = token.clone();
            let worker = executor.spawn(async move {
                let _permit = permit;
                let folder = model::scan(&input, &read, |n| {
                    let _ = report.try_send(n);
                    !read.load(Ordering::Relaxed)
                })?;
                let target = previous.as_deref().or(folder.selected.as_deref());
                let catalog = Catalog::new(folder.entries, target);
                let direct = folder.selected.is_some();
                Ok((folder.root, folder.library, folder.skipped, catalog, direct))
            });
            while let Ok(n) = updates.recv().await {
                let _ = weak.update(cx, |viewer, cx| {
                    if !token.load(Ordering::Relaxed) {
                        viewer.progress = n;
                        cx.notify();
                    }
                });
            }
            let result = worker.await;
            let _ = weak.update(cx, |viewer, cx| {
                if token.load(Ordering::Relaxed) {
                    return;
                }
                viewer.scan = None;
                match result {
                    Ok((root, library, skipped, catalog, direct)) => {
                        viewer.images.clear(false, cx);
                        viewer.catalog = catalog;
                        viewer.root = Some(root);
                        viewer.library = library;
                        viewer.skipped = skipped;
                        viewer.preview = (direct || refresh && viewer.preview)
                            && !viewer.catalog.visible.is_empty();
                        viewer.last_move = None;
                        viewer.rapid = false;
                        viewer.reset_zoom();
                        viewer.scroll = UniformListScrollHandle::new();
                        viewer.columns = 0;
                    }
                    Err(error) => viewer.error = Some(error),
                }
                cx.notify();
            });
        });
        self.scan = Some(Job::new(cancel, task));
        cx.notify();
    }

    fn select(&mut self, index: usize) {
        let next = index.min(self.catalog.visible.len().saturating_sub(1));
        if next != self.catalog.selected {
            if self.preview {
                self.backwards = next < self.catalog.selected;
                let now = std::time::Instant::now();
                self.rapid = self
                    .last_move
                    .replace(now)
                    .is_some_and(|last| now.duration_since(last).as_millis() < 135);
            }
            self.reset_zoom();
            self.catalog.selected = next;
        }
        self.scroll
            .scroll_to_item(next / self.columns.max(1), ScrollStrategy::Nearest);
    }

    fn favorite(&mut self, index: usize, cx: &mut Context<Self>) {
        self.catalog.toggle(index);
        if self.catalog.group == 1 {
            self.reset_zoom();
            if self.catalog.visible.is_empty() {
                self.show_preview(false, cx);
            }
        }
    }

    fn reset_zoom(&mut self) {
        self.images.reset_hold();
        self.pan = point(0., 0.);
        self.zoom = 1.;
        self.actual = false;
        self.drag = None;
    }

    fn show_preview(&mut self, show: bool, cx: &mut Context<Self>) {
        self.preview = show && !self.catalog.visible.is_empty();
        self.reset_zoom();
        self.rapid = false;
        self.last_move = None;
        if !self.preview {
            self.images.clear(true, cx);
        }
    }

    fn resize(&mut self, delta: f32) {
        if self.preview {
            self.actual = false;
            self.zoom = (self.zoom * 1.25f32.powf(delta))
                .clamp(0.1f32.min(self.zoom), 12f32.max(self.zoom));
        } else {
            self.density = (self.density + delta * 24.).clamp(140., 320.);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let index = self.catalog.selected;
        let step = if self.preview { 1 } else { self.columns };
        if mods.alt || mods.platform {
            return;
        }
        if !mods.control
            && !event.is_held
            && (key == "?" || key == "/" && mods.shift || key == "f1")
        {
            self.set_help(!self.help, window, cx);
            cx.stop_propagation();
            return;
        }
        if self.help {
            if key == "escape" || key == "enter" || key == "space" {
                self.set_help(false, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        match key {
            "o" | "l" if mods.control && !event.is_held => self.choose(key == "o", cx),
            _ if mods.control => return,
            "escape" if self.scan.is_some() => self.scan = None,
            "escape" if self.error.is_some() => self.error = None,
            "escape" if self.preview => self.show_preview(false, cx),
            "f5" if !event.is_held => self.reload(cx),
            "left" => self.select(index.saturating_sub(1)),
            "right" => self.select(index + 1),
            "up" => self.select(index.saturating_sub(step)),
            "down" => self.select(index + step),
            "home" => self.select(0),
            "end" => self.select(usize::MAX),
            "space" | "enter" if !event.is_held => self.show_preview(!self.preview, cx),
            "f" if !event.is_held => self.favorite(index, cx),
            "+" | "=" => self.resize(1.),
            "-" => self.resize(-1.),
            "0" if self.preview => self.reset_zoom(),
            "1" if self.preview => {
                self.reset_zoom();
                self.actual = true;
            }
            _ => return,
        }
        if event.is_held
            && self.preview
            && index != self.catalog.selected
            && matches!(key, "left" | "right" | "up" | "down")
        {
            self.rapid = true;
            self.images
                .hold_arrow(key, self.catalog.visible[self.catalog.selected]);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if self.preview
            && !self.help
            && let Some(&id) = self.catalog.visible.get(self.catalog.selected)
        {
            self.images.release_arrow(&event.keystroke.key, id);
        }
    }
}
