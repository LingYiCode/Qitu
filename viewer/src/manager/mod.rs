// SPDX-License-Identifier: AGPL-3.0-only
//! Native Qitu workspace. The read-only companion uses the same preview and bounded decoder.
use crate::{
    layout::{Layout, View},
    media::{Images, Load},
};
use gpui::{
    App, Application, Bounds, ClickEvent, Context, Entity, FocusHandle, KeyDownEvent, KeyUpEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, QuitMode, ScrollEvent,
    ScrollHandle, TitlebarOptions, Window, WindowBounds, WindowOptions, point, prelude::*, px,
    size,
};
use icons::{Icons, Theme, icon};
use input::{Input, InputEvent};
use qitu_view::{
    decode::THUMB_EDGE,
    organizer::{Asset, Counts, Edit, Item, Library, Preferences, Query, Sort},
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

mod annotations;
mod controls;
mod demo;
mod details;
mod duplicates;
mod gallery;
mod icons;
mod input;
mod menus;
#[path = "../app/preview.rs"]
mod preview;
mod quick;
mod review;
mod shell;
mod storage;
use storage::{Destination, Picker, Work};

const LIKE: &str = "加入收藏";
const UNLIKE: &str = "取消收藏";
const PREVIEW_HINT: &str = "滚轮缩放    ·    F 收藏    ·    F5 全屏    ·    Esc 返回";
const SIDEBAR: f32 = 222.;
const DETAILS: f32 = 272.;
const TOP: f32 = 64.;
const BOTTOM: f32 = 38.;
const BANNER: f32 = 32.;
const TOOLBAR: f32 = 72.;
const INSET: f32 = 26.;

#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, flags: u32) -> i32;
    fn MessageBoxW(hwnd: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attr: u32, data: *const i32, len: u32) -> i32;
}

fn appearance(window: &Window, dark: bool) {
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(win) = handle.as_raw()
    {
        // DWMWA_USE_IMMERSIVE_DARK_MODE is optional on older versions of Windows.
        unsafe {
            DwmSetWindowAttribute(win.hwnd.get(), 20, &i32::from(dark), 4);
        }
    }
}

fn motion_allowed() -> bool {
    let mut value = 0;
    // SPI_GETCLIENTAREAANIMATION returns a Win32 BOOL.
    unsafe { SystemParametersInfoW(0x1042, 0, &mut value, 0) != 0 && value != 0 }
}

pub fn show_error(error: &str) {
    let message = format!("无法启动栖图，请检查显卡驱动和 Direct3D 11 支持。\n{error}\0")
        .encode_utf16()
        .collect::<Vec<_>>();
    let title = "栖图\0".encode_utf16().collect::<Vec<_>>();
    unsafe {
        MessageBoxW(0, message.as_ptr(), title.as_ptr(), 0x10);
    }
}

pub fn run() -> anyhow::Result<()> {
    let args = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let platform = Rc::new(gpui_platform_windows::WindowsPlatform::new(false)?);
    Application::with_platform(platform)
        .with_assets(Icons)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let mut extent = size(px(1360.), px(890.));
            if let Some(display) = cx.primary_display() {
                let work = display.visible_bounds().size;
                extent.width = extent.width.min(work.width * 0.9);
                extent.height = extent.height.min(work.height * 0.9);
            }
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, extent, cx))),
                titlebar: Some(TitlebarOptions {
                    title: Some("栖图  Qitu".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(
                    px(720.).min(extent.width),
                    px(480.).min(extent.height),
                )),
                ..Default::default()
            };
            let open = cx.open_window(options, move |window, cx| {
                cx.new(|cx| Viewer::new(args, window, cx))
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

#[derive(Default)]
struct Catalog {
    library: Option<Library>,
    visible: Vec<usize>,
    folders: Vec<quick::FolderRow>,
    selected: usize,
}

impl Catalog {
    // Only the loading screen is rendered while a worker owns the library.
    fn library(&self) -> &Library {
        self.library.as_ref().expect("active workspace")
    }
    fn asset(&self, id: usize) -> &Asset {
        &self.library().assets[id]
    }
    fn entry(&self, id: usize) -> Item<'_> {
        self.library().entry(id)
    }
    fn liked(&self, id: usize) -> bool {
        self.entry(id).favorite
    }
    fn current(&self) -> Option<usize> {
        self.visible.get(self.selected).copied()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Search,
    Title,
    Tags,
    Note,
    Source,
    Prompt,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FolderRef {
    Folder(usize),
    Smart(usize),
}

impl FolderRef {
    fn info(self, lib: &Library) -> (&str, &str) {
        match self {
            Self::Folder(i) => (&lib.folders[i].id, &lib.folders[i].name),
            Self::Smart(i) => (&lib.smart[i].id, &lib.smart[i].name),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Library,
    Import,
    Sort,
    Filter,
    Assign,
    Quick,
    Folder,
    AddFolder,
    Manage(FolderRef),
    Child(usize),
    Rename(usize),
    Remove(FolderRef),
    Smart,
    Help,
    Context,
}

struct Popup {
    menu: Menu,
    anchor: Point<Pixels>,
    quick: quick::Quick,
}

pub struct Viewer {
    focus: FocusHandle,
    fields: [Entity<Input>; 6],
    draft: Option<Field>,
    annotations: annotations::Annotations,
    motion: bool,
    prefs: Preferences,
    theme: Theme,
    catalog: Catalog,
    counts: Option<Counts>,
    formats: Vec<String>,
    demo: Option<demo::DemoDir>,
    work: Option<Work>,
    problem: Option<String>,
    notice: Option<String>,
    notice_key: usize,
    popup: Option<Popup>,
    query: Query,
    history: Vec<Query>,
    forward: Vec<Query>,
    selection: BTreeSet<usize>,
    anchor: usize,
    sidebar: bool,
    details: bool,
    captions: bool,
    side_scroll: ScrollHandle,
    info_scroll: ScrollHandle,
    expanded_tags: bool,
    layout: Layout,
    view: View,
    scroll: f32,
    reveal: bool,
    canvas: Bounds<f32>,
    scroll_drag: Option<f32>,
    pin: Option<(usize, f32, f32)>,
    slider: bool,
    transition: Option<gallery::Transition>,
    pub(crate) images: Images,
    last_move: Option<Instant>,
    rapid: bool,
    backwards: bool,
    actual: bool,
    preview: bool,
    comparison: Option<review::Comparison>,
    duplicates: Option<duplicates::Report>,
    peeking: bool,
    hover: Option<usize>,
    zoom: f32,
    pan: Point<f32>,
    drag: Option<Point<Pixels>>,
}

impl Viewer {
    fn new(args: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = Preferences::load();
        appearance(window, prefs.dark);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let fields = [
            (Field::Search, "搜索名称、标签、备注…"),
            (Field::Title, "素材名称"),
            (Field::Tags, "添加标签"),
            (Field::Note, "添加备注"),
            (Field::Source, "添加来源网址"),
            (Field::Prompt, "输入名称…"),
        ]
        .map(|(field, placeholder)| {
            let input = cx.new(|cx| Input::new("", placeholder, cx).transparent());
            cx.subscribe_in(&input, window, move |s, _, event, window, cx| {
                s.input(field, *event, window, cx);
            })
            .detach();
            input
        });
        let mut state = Self {
            focus,
            fields,
            draft: None,
            annotations: Default::default(),
            motion: motion_allowed(),
            theme: Theme::new(prefs.dark),
            view: View::parse(&prefs.layout),
            prefs,
            catalog: Catalog::default(),
            counts: None,
            formats: Vec::new(),
            demo: None,
            work: None,
            problem: None,
            notice: None,
            notice_key: 0,
            popup: None,
            query: Query::default(),
            history: Vec::new(),
            forward: Vec::new(),
            selection: BTreeSet::new(),
            anchor: 0,
            sidebar: true,
            details: true,
            captions: true,
            side_scroll: ScrollHandle::new(),
            info_scroll: ScrollHandle::new(),
            expanded_tags: false,
            layout: Layout::default(),
            scroll: 0.,
            reveal: false,
            canvas: Bounds::default(),
            scroll_drag: None,
            pin: None,
            slider: false,
            transition: None,
            images: Images::new(),
            last_move: None,
            rapid: false,
            backwards: false,
            actual: false,
            preview: false,
            comparison: None,
            duplicates: None,
            peeking: false,
            hover: None,
            zoom: 1.,
            pan: point(0., 0.),
            drag: None,
        };
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |s, cx| {
                if s.work.is_some() {
                    s.message("请等待当前操作完成后再退出。", cx);
                    return false;
                }
                s.commit_input(cx) && s.work.is_none()
            })
            .unwrap_or(true)
        });
        cx.observe_window_activation(window, |s, w, cx| {
            if !w.is_window_active() {
                s.peeking = false;
                s.images.reset_hold();
                s.slider = false;
                s.scroll_drag = None;
                cx.notify();
            }
        })
        .detach();
        state.launch(args, cx);
        state
    }

    fn message(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = Some(text.into());
        self.notice_key += 1;
        let ticket = self.notice_key;
        let delay = cx.background_executor().timer(Duration::from_millis(3400));
        cx.spawn(async move |weak, cx| {
            delay.await;
            let _ = weak.update(cx, |s, cx| {
                if s.notice_key == ticket {
                    s.notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn sides(&self, width: f32) -> (f32, f32) {
        let left = if self.sidebar && (width >= 900. || !self.details) {
            SIDEBAR
        } else {
            0.
        };
        let right = if self.details && width - left >= 640. {
            DETAILS
        } else {
            0.
        };
        (left, right)
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prefs.dark = !self.prefs.dark;
        self.theme = Theme::new(self.prefs.dark);
        appearance(window, self.prefs.dark);
        self.persist(cx);
    }
}
