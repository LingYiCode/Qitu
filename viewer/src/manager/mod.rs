// SPDX-License-Identifier: AGPL-3.0-only
//! Native Qitu workspace. The read-only companion uses the same preview and bounded decoder.
use crate::platform::{appearance, motion_allowed};
use crate::{
    layout::{Layout, View},
    media::{Images, Load},
};
use gpui::{
    App, Bounds, ClickEvent, Context, Entity, FocusHandle, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, QuitMode, ScrollEvent, ScrollHandle,
    TitlebarOptions, Window, WindowBounds, WindowOptions, point, prelude::*, px, size,
};
use icons::{Icons, Theme, icon};
use input::{Input, InputEvent};
use qitu_view::organizer::{Asset, Counts, Edit, Item, Library, Preferences, Query, Sort};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

mod annotations;
mod background;
mod controls;
mod demo;
mod details;
mod duplicates;
mod gallery;
mod gif;
mod gif_worker;
mod icons;
mod input;
mod menus;
#[path = "../app/preview.rs"]
mod preview;
mod preview_motion;
mod quick;
mod reference;
mod review;
mod settings;
mod shell;
mod storage;
mod suggestions;
use background::ImageBackground;
use storage::{Destination, Picker, Work};

const LIKE: &str = "加入收藏";
const UNLIKE: &str = "取消收藏";
const PREVIEW_HINT: &str = "滚轮缩放    ·    F 收藏    ·    F5 全屏    ·    Esc 返回";
const SIDEBAR: f32 = Preferences::DEFAULT_SIDEBAR_WIDTH as f32;
const DETAILS: f32 = Preferences::DEFAULT_DETAILS_WIDTH as f32;
const TOP: f32 = 48.;
const BOTTOM: f32 = 30.;
const TOOLBAR: f32 = 44.;
const INSET: f32 = 16.;
const BOTH_PANELS: f32 = 900.;

// Use GPUI's measured content so the thumb stays accurate after a search,
// window resize or text wrap, without a second layout pass.
pub(super) fn scroll_thumb(scroll: &ScrollHandle) -> Option<(f32, f32, f32)> {
    let h = f32::from(scroll.bounds().size.height);
    let limit = f32::from(scroll.max_offset().y);
    if limit <= 0. || h <= 28. {
        return None;
    }
    let length = (h * h / (h + limit)).max(24.);
    let scale = (h - length).max(1.) / limit;
    Some((-f32::from(scroll.offset().y) * scale, length, scale))
}

pub fn show_error(error: &str) {
    crate::platform::show_error("栖图", error);
}

pub fn run() -> anyhow::Result<()> {
    let args = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    crate::platform::application()?
        .with_assets(Icons)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let mut extent = size(px(1360.), px(890.));
            if let Some(display) = cx.primary_display() {
                let work = display.visible_bounds().size;
                extent.width = extent.width.min(work.width * 0.9);
                extent.height = extent.height.min(work.height * 0.9);
            }
            let options = WindowOptions {
                #[cfg(target_os = "linux")]
                app_id: Some("Qitu".into()),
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
    // Asset indices are stable within one open library. Reopening even the
    // same path can assign them to different originals.
    session: u64,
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
    Main,
    Library,
    Import,
    Sort,
    Filter,
    TagScope,
    TagPaths,
    RemoveTags,
    Note,
    Assign,
    Quick,
    Folder,
    AddFolder,
    Manage(FolderRef),
    MoveFolder,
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
    help_scroll: Option<ScrollHandle>,
    note_buttons: Option<[FocusHandle; 2]>,
    tag_batch: Option<Box<menus::TagBatch>>,
    tag_scope: Option<Box<menus::TagScope>>,
    tag_paths: Option<Box<menus::TagPaths>>,
    folder_move: Option<Box<menus::FolderMove>>,
    folder_target: Option<Box<menus::FolderTarget>>,
}

pub struct Viewer {
    focus: FocusHandle,
    fields: [Entity<Input>; 6],
    draft: Option<Field>,
    stale_press: bool,
    annotations: annotations::Annotations,
    gif: gif::Player,
    references: reference::References,
    motion: bool,
    prefs: Preferences,
    settings: settings::Connection,
    preference_writer: storage::PreferenceWriter,
    navigation: shell::Navigation,
    theme: Theme,
    catalog: Catalog,
    counts: Option<Counts>,
    tag_suggestions: suggestions::Suggestions,
    formats: Vec<String>,
    demo: Option<demo::DemoDir>,
    work: Option<Work>,
    pending_pickers: usize,
    problem: Option<String>,
    notice: Option<String>,
    notice_key: usize,
    popup: Option<Popup>,
    query: Query,
    history: Vec<Query>,
    forward: Vec<Query>,
    selection: BTreeSet<usize>,
    selection_summary: std::cell::Cell<Option<details::Summary>>,
    assignments: quick::Assignments,
    anchor: usize,
    sidebar: bool,
    details: bool,
    panel_drag: Option<shell::PanelDrag>,
    captions: bool,
    info_scroll: ScrollHandle,
    expanded_tags: bool,
    layout: Layout,
    view: View,
    scroll: f32,
    reveal: bool,
    canvas: Bounds<f32>,
    scroll_drag: Option<f32>,
    wheel_zoom: Option<gallery::WheelZoom>,
    pin: Option<(usize, f32, f32)>,
    slider: bool,
    transition: Option<gallery::Transition>,
    pub(crate) images: Images,
    last_move: Option<Instant>,
    rapid: bool,
    backwards: bool,
    actual: bool,
    preview: bool,
    preview_motion: preview_motion::Motion,
    comparison: Option<review::Comparison>,
    duplicates: Option<duplicates::Report>,
    peeking: bool,
    hover: review::Peek,
    zoom: f32,
    pan: Point<f32>,
    drag: Option<Point<Pixels>>,
}

impl Viewer {
    fn new(args: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (mut prefs, load_error) = match Preferences::try_load() {
            Ok(prefs) => (prefs, None),
            Err(error) => (Preferences::default(), Some(error)),
        };
        settings::sync_system_theme(&mut prefs, window.appearance());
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
            let input = cx.new(|cx| {
                Input::new("", placeholder, cx)
                    .transparent()
                    .short_placeholder((field == Field::Search).then_some("搜索素材"))
            });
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
            stale_press: false,
            annotations: Default::default(),
            gif: Default::default(),
            references: Default::default(),
            motion: !prefs.reduce_motion && motion_allowed(),
            theme: Theme::new(prefs.dark),
            view: View::parse(&prefs.layout),
            sidebar: prefs.sidebar && !prefs.panels_hidden,
            details: prefs.details && !prefs.panels_hidden,
            panel_drag: None,
            captions: prefs.captions,
            prefs,
            settings: Default::default(),
            preference_writer: Default::default(),
            navigation: Default::default(),
            catalog: Catalog::default(),
            counts: None,
            tag_suggestions: Default::default(),
            formats: Vec::new(),
            demo: None,
            work: None,
            pending_pickers: 0,
            problem: None,
            notice: None,
            notice_key: 0,
            popup: None,
            query: Query::default(),
            history: Vec::new(),
            forward: Vec::new(),
            selection: BTreeSet::new(),
            selection_summary: Default::default(),
            assignments: Default::default(),
            anchor: 0,
            info_scroll: ScrollHandle::new(),
            expanded_tags: false,
            layout: Layout::default(),
            scroll: 0.,
            reveal: false,
            canvas: Bounds::default(),
            scroll_drag: None,
            wheel_zoom: None,
            pin: None,
            slider: false,
            transition: None,
            images: Images::new(),
            last_move: None,
            rapid: false,
            backwards: false,
            actual: false,
            preview: false,
            preview_motion: Default::default(),
            comparison: None,
            duplicates: None,
            peeking: false,
            hover: Default::default(),
            zoom: 1.,
            pan: point(0., 0.),
            drag: None,
        };
        // Closing a settings or reference window must not quit the workspace.
        let main = Window::window_handle(window).window_id();
        cx.on_window_closed(move |cx, closed| {
            if closed == main {
                cx.quit();
            }
        })
        .detach();
        cx.on_release(|s, cx| {
            s.references.close_all(cx);
            s.gif.clear(cx);
            s.preference_writer.flush(&s.prefs);
        })
        .detach();
        cx.observe_window_appearance(window, |s, w, cx| {
            if settings::sync_system_theme(&mut s.prefs, w.appearance()) {
                s.theme = Theme::new(s.prefs.dark);
                cx.notify();
            }
            // GPUI also updates native title bars when Windows changes theme.
            // Reassert the chosen color even when the workspace is pinned.
            appearance(w, s.prefs.dark);
        })
        .detach();
        state.settings.narrow = f32::from(window.viewport_size().width) < BOTH_PANELS;
        cx.observe_window_bounds(window, |s, w, cx| {
            if s.panel_drag.is_some() {
                s.finish_panel_drag(true, cx);
            }
            let narrow = f32::from(w.viewport_size().width) < BOTH_PANELS;
            if narrow != s.settings.narrow {
                s.settings.narrow = narrow;
                cx.notify();
            }
        })
        .detach();
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, Self::can_close).unwrap_or(true)
        });
        cx.observe_window_visibility(window, |s, visibility, _, cx| {
            if !visibility.is_visible() {
                s.wheel_zoom = None;
                s.gif.pause();
                cx.notify();
            }
        })
        .detach();
        cx.observe_window_activation(window, |s, w, cx| {
            if w.is_window_active() {
                s.refresh_motion();
            } else {
                s.gif.pause();
                cx.stop_active_drag(w);
                s.finish_panel_drag(true, cx);
                s.peeking = false;
                s.images.reset_hold();
                if s.slider {
                    s.persist(cx);
                }
                s.slider = false;
                s.scroll_drag = None;
                s.wheel_zoom = None;
            }
            cx.notify();
        })
        .detach();
        #[cfg(target_os = "linux")]
        crate::platform::observe_motion(cx, Self::refresh_motion);
        state.launch(args, cx);
        if let Some(error) = load_error {
            state.preference_writer.error = Some(error.clone());
            state.message(error, cx);
        }
        state
    }

    fn can_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.work.is_some() {
            self.message("请等待当前操作完成后再退出。", cx);
            return false;
        }
        if self.protect_annotation(None, cx) {
            return false;
        }
        let ready = matches!(
            self.save_input(cx),
            controls::Commit::Ready | controls::Commit::SelectionChanged
        ) && self.work.is_none();
        if ready {
            self.references.close_all(cx);
        }
        ready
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

    fn refresh_motion(&mut self) {
        let motion = !self.prefs.reduce_motion && motion_allowed();
        if self.motion && !motion {
            self.gif.pause();
        }
        self.motion = motion;
        if !self.motion {
            self.transition = None;
        }
    }

    fn toggle_panels(&mut self, cx: &mut Context<Self>) {
        // Keep the last individual choices so that Tab restores the same sides after a restart.
        self.prefs.panels_hidden = self.sidebar || self.details;
        if !self.prefs.sidebar && !self.prefs.details {
            self.prefs.sidebar = true;
            self.prefs.details = true;
        }
        self.sidebar = self.prefs.sidebar && !self.prefs.panels_hidden;
        self.details = self.prefs.details && !self.prefs.panels_hidden;
        self.transition = None;
        self.persist(cx);
    }

    fn update_panels(&mut self, sidebar: bool, details: bool, cx: &mut Context<Self>) {
        self.prefs.panels_hidden = false;
        self.sidebar = sidebar;
        self.details = details;
        self.prefs.sidebar = sidebar;
        self.prefs.details = details;
        self.transition = None;
        self.persist(cx);
    }

    fn toggle_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) {
        let width = f32::from(window.viewport_size().width);
        let show = self.sides(width).0 == 0.;
        self.update_panels(show, self.details && (!show || width >= BOTH_PANELS), cx);
    }

    fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.update_panels(self.sidebar, !self.details, cx);
    }

    fn toggle_captions(&mut self, cx: &mut Context<Self>) {
        self.captions = !self.captions;
        self.prefs.captions = self.captions;
        self.transition = None;
        self.persist(cx);
    }
}
