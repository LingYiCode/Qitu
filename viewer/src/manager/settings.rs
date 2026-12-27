// SPDX-License-Identifier: AGPL-3.0-only
//! A modeless native window. The workspace owns all changes and the library;
//! the settings view only keeps a display snapshot and built-in previews.
use super::*;
use gpui::{Focusable, Image, WindowAppearance, WindowHandle};

pub(super) mod interaction;
mod preview;
mod view;

const VIEWS: [(View, &str); 4] = [
    (View::Grid, "网格"),
    (View::Justified, "自适应"),
    (View::Masonry, "瀑布流"),
    (View::List, "列表"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThemeMode {
    Dark,
    Light,
    System,
}

const THEMES: [(ThemeMode, &str, &str); 3] = [
    (ThemeMode::Dark, "theme-dark", "深色"),
    (ThemeMode::Light, "theme-light", "浅色"),
    (ThemeMode::System, "theme-system", "跟随系统"),
];

fn system_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

impl ThemeMode {
    fn fixed(dark: bool) -> Self {
        if dark { Self::Dark } else { Self::Light }
    }

    fn selected(prefs: &Preferences) -> Self {
        if prefs.follow_system {
            Self::System
        } else {
            Self::fixed(prefs.dark)
        }
    }

    fn apply(self, prefs: &mut Preferences, appearance: WindowAppearance) -> bool {
        let dark = match self {
            Self::Dark => true,
            Self::Light => false,
            Self::System => system_dark(appearance),
        };
        let changed = self != Self::selected(prefs) || prefs.dark != dark;
        prefs.follow_system = self == Self::System;
        prefs.dark = dark;
        changed
    }
}

// System notifications update the rendered color, never the preference writer.
pub(super) fn sync_system_theme(prefs: &mut Preferences, appearance: WindowAppearance) -> bool {
    prefs.follow_system && ThemeMode::System.apply(prefs, appearance)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MotionMode {
    Enabled,
    Disabled,
}

const MOTIONS: [(MotionMode, &str, &str); 2] = [
    (MotionMode::Enabled, "motion-enabled", "开启动画"),
    (MotionMode::Disabled, "reduce-motion", "关闭动画"),
];

impl MotionMode {
    fn selected(prefs: &Preferences) -> Self {
        if prefs.reduce_motion {
            Self::Disabled
        } else {
            Self::Enabled
        }
    }

    fn apply(self, prefs: &mut Preferences) {
        prefs.reduce_motion = self == Self::Disabled;
    }
}

#[derive(Default)]
pub(super) struct Connection {
    opening: Option<Page>,
    pub narrow: bool,
    window: Option<WindowHandle<Settings>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Appearance,
    Sidebar,
    Gallery,
    Keys,
    About,
}

impl Page {
    const ALL: [Self; 5] = [
        Self::Appearance,
        Self::Sidebar,
        Self::Gallery,
        Self::Keys,
        Self::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "外观",
            Self::Sidebar => "侧栏",
            Self::Gallery => "图片列表",
            Self::Keys => "快捷键",
            Self::About => "关于栖图",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Appearance => "palette",
            Self::Sidebar => "left-panel",
            Self::Gallery => "grid",
            Self::Keys => "keyboard",
            Self::About => "info",
        }
    }
}

#[derive(Clone, Copy)]
enum Change {
    Theme(ThemeMode),
    Background(ImageBackground),
    Motion(MotionMode),
    Sidebar,
    Details,
    Counts,
    Layout(View),
    Zoom(i32),
    Gap(i32),
    Captions,
    Ratings,
    Palette,
    Reset,
    Retry,
}

struct Settings {
    main: WindowHandle<Viewer>,
    prefs: Preferences,
    system_dark: bool,
    pending: bool,
    motion: bool,
    switches: interaction::Switches,
    indicator: interaction::Indicator,
    animate_layout: Option<View>,
    narrow: bool,
    error: Option<String>,
    blocked: Option<&'static str>,
    page: Page,
    page_fade: interaction::PageFade,
    copied_source: bool,
    search: Entity<Input>,
    query: String,
    nav: [FocusHandle; Page::ALL.len()],
    theme_focus: [FocusHandle; THEMES.len()],
    motion_focus: [FocusHandle; MOTIONS.len()],
    background_focus: [FocusHandle; ImageBackground::ALL.len()],
    layout_focus: [FocusHandle; VIEWS.len()],
    groups: Vec<FocusHandle>,
    scroll: ScrollHandle,
    drag: Option<f32>,
    samples: Vec<preview::Sample>,
}

impl Viewer {
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_window(None, window, cx);
    }

    pub(super) fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_window(Some(Page::About), window, cx);
    }

    pub(super) fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_window(Some(Page::Keys), window, cx);
    }

    fn settings_window(
        &mut self,
        target: Option<Page>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.commit_input(window, cx) {
            return;
        }
        self.gif.pause();
        self.popup = None;
        self.peeking = false;
        self.focus.focus(window, cx);
        cx.notify();
        let first = target.unwrap_or_default();
        if self.settings.opening.is_some() {
            // A second request can arrive while the compositor creates the window.
            self.settings.opening = Some(first);
            return;
        }
        if let Some(handle) = self.settings.window.take()
            && handle
                .update(cx, |s, w, cx| {
                    if target.is_some() || (s.page == Page::About && s.query.is_empty()) {
                        s.select(first, w, cx);
                    }
                    w.activate_window();
                })
                .is_ok()
        {
            self.settings.window = Some(handle);
            return;
        }

        let display_id = window.display(cx).map(|display| display.id());
        let mut extent = size(px(828.), px(624.));
        if let Some(display) = window.display(cx) {
            let work = display.visible_bounds().size;
            extent.width = extent.width.min(work.width * 0.94);
            extent.height = extent.height.min(work.height * 0.90);
        }
        let options = WindowOptions {
            display_id,
            #[cfg(target_os = "linux")]
            app_id: Some("Qitu".into()),
            // GPUI cannot guarantee reactivation of a minimized utility
            // window on Wayland. Some compositors omit xdg_activation_v1.
            #[cfg(target_os = "linux")]
            is_minimizable: cx.compositor_name() != "Wayland",
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                display_id, extent, cx,
            ))),
            window_min_size: Some(size(
                px(540.).min(extent.width),
                px(380.).min(extent.height),
            )),
            titlebar: Some(TitlebarOptions {
                title: Some("栖图 · 偏好设置".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        self.settings.opening = Some(first);
        let main = WindowHandle::new(Window::window_handle(window).window_id());
        let open = cx.open_window(options, move |w, cx| {
            cx.new(|cx| Settings::new(main, first, w, cx))
        });
        cx.spawn(async move |weak, cx| {
            let result = open.await;
            let _ = weak.update(cx, |s, cx| {
                let latest = s.settings.opening.take();
                match result {
                    Ok(handle) => {
                        if let Some(page) = latest.filter(|page| *page != first) {
                            let _ = handle.update(cx, |s, w, cx| s.select(page, w, cx));
                        }
                        s.settings.window = Some(handle);
                    }
                    Err(error) => s.message(format!("无法打开偏好设置。{error}"), cx),
                }
            });
        })
        .detach();
    }

    pub(super) fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_theme(ThemeMode::fixed(!self.prefs.dark), window, cx);
    }

    fn choose_theme(&mut self, mode: ThemeMode, window: &Window, cx: &mut Context<Self>) {
        if mode.apply(&mut self.prefs, window.appearance()) {
            self.theme = Theme::new(self.prefs.dark);
            appearance(window, self.prefs.dark);
            self.persist(cx);
        }
    }

    fn apply_setting(
        &mut self,
        change: Change,
        keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        // The main window remains usable, including while this window is open.
        // Never hide an invalid in-progress editor or touch a worker-owned library.
        if !self.commit_input(window, cx) {
            return Err("请先完成主窗口中的操作，再调整设置。");
        }
        match change {
            Change::Theme(mode) => {
                self.choose_theme(mode, window, cx);
                return Ok(());
            }
            Change::Background(mode) => {
                if mode == ImageBackground::selected(&self.prefs) {
                    return Ok(());
                }
                self.prefs.image_background = mode.key().into();
            }
            Change::Motion(mode) => {
                if mode == MotionMode::selected(&self.prefs) {
                    return Ok(());
                }
                mode.apply(&mut self.prefs);
                self.refresh_motion();
            }
            Change::Sidebar => {
                self.toggle_sidebar(window, cx);
                return Ok(());
            }
            Change::Details => {
                self.toggle_details(cx);
                return Ok(());
            }
            Change::Counts => self.prefs.show_counts = !self.prefs.show_counts,
            Change::Layout(view) => {
                self.set_view(view, cx);
                if keyboard {
                    self.transition = None;
                }
                return Ok(());
            }
            Change::Zoom(step) => {
                self.set_density(self.prefs.zoom as f32 + step as f32, None);
            }
            Change::Gap(step) => {
                self.prefs.gap = self.prefs.gap.saturating_add_signed(step).clamp(4, 24);
                self.transition = None;
            }
            Change::Captions => {
                self.toggle_captions(cx);
                return Ok(());
            }
            Change::Ratings => self.prefs.show_ratings = !self.prefs.show_ratings,
            Change::Palette => {
                self.prefs.show_palette = !self.prefs.show_palette;
                self.transition = None;
            }
            Change::Reset => {
                self.prefs.reset_interface();
                self.sidebar = self.prefs.sidebar;
                self.details = self.prefs.details;
                self.captions = self.prefs.captions;
                self.theme = Theme::new(self.prefs.dark);
                appearance(window, self.prefs.dark);
                self.refresh_motion();
                self.view = View::parse(&self.prefs.layout);
                self.transition = None;
            }
            Change::Retry => {}
        }
        self.persist(cx);
        Ok(())
    }
}

impl Settings {
    fn new(
        main: WindowHandle<Viewer>,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| Input::new("", "搜索设置", cx).transparent());
        search.focus_handle(cx).tab_stop(true);
        cx.subscribe_in(&search, window, |s, input, event, w, cx| match event {
            InputEvent::Change => {
                s.stop_motion();
                s.copied_source = false;
                s.query = input.read(cx).text().trim().to_lowercase();
                s.drag = None;
                s.scroll.set_offset(Point::default());
                cx.notify();
            }
            InputEvent::Cancel => s.escape(w, cx),
            InputEvent::Submit => s.focus_content(w, cx),
            InputEvent::Blur => cx.notify(),
        })
        .detach();
        let nav = Page::ALL.map(|_| cx.focus_handle().tab_stop(true));
        nav[page as usize].focus(window, cx);
        let mut state = Self {
            main,
            prefs: Preferences::default(),
            system_dark: system_dark(window.appearance()),
            pending: false,
            motion: false,
            switches: Default::default(),
            indicator: Default::default(),
            animate_layout: None,
            narrow: false,
            error: None,
            blocked: None,
            page,
            page_fade: Default::default(),
            copied_source: false,
            search,
            query: String::new(),
            nav,
            theme_focus: THEMES.map(|_| cx.focus_handle()),
            motion_focus: MOTIONS.map(|_| cx.focus_handle()),
            background_focus: ImageBackground::ALL.map(|_| cx.focus_handle()),
            layout_focus: VIEWS.map(|_| cx.focus_handle()),
            groups: Vec::new(),
            scroll: ScrollHandle::new(),
            drag: None,
            samples: Vec::new(),
        };
        cx.on_release(|s, cx| {
            for sample in s.samples.drain(..) {
                sample.image.release_asset(cx);
            }
        })
        .detach();
        if let Ok(viewer) = main.entity(cx) {
            state.sync(viewer.read(cx), window);
            state.stop_motion();
            cx.observe_in(&viewer, window, |s, main, w, cx| {
                let main = main.read(cx);
                let unblocked =
                    main.work.is_none() && main.draft.is_none() && s.blocked.take().is_some();
                if unblocked
                    || s.prefs != main.prefs
                    || s.motion != main.motion
                    || s.narrow != main.settings.narrow
                    || s.pending != main.preference_writer.pending()
                    || s.error != main.preference_writer.error
                {
                    s.sync(main, w);
                    s.sync_radio_focus(w, cx);
                    cx.notify();
                }
            })
            .detach();
        } else {
            window.remove_window();
        }
        appearance(window, state.prefs.dark);
        cx.observe_window_appearance(window, |s, w, cx| {
            // This window may receive the OS event before or after the workspace.
            // Its palette is always supplied by the workspace via sync().
            let dark = system_dark(w.appearance());
            if s.system_dark != dark {
                s.system_dark = dark;
                cx.notify();
            }
            appearance(w, s.prefs.dark);
        })
        .detach();
        state
    }

    fn sync(&mut self, main: &Viewer, window: &Window) {
        if self.prefs.dark != main.prefs.dark {
            appearance(window, main.prefs.dark);
        }
        let layout_changed = self.prefs.layout != main.prefs.layout;
        self.prefs.clone_from(&main.prefs);
        self.motion = main.motion;
        if !self.motion {
            self.stop_motion();
        } else if layout_changed {
            // Animate only a pointer request accepted by the main window.
            let animate = self.animate_layout.take() == Some(main.view);
            self.indicator
                .select(self.layout_index(), animate, Instant::now());
        }
        self.narrow = main.settings.narrow;
        self.pending = main.preference_writer.pending();
        self.error.clone_from(&main.preference_writer.error);
    }

    fn layout_index(&self) -> usize {
        VIEWS
            .iter()
            .position(|(view, _)| view.key() == self.prefs.layout)
            .unwrap_or(0)
    }

    fn stop_motion(&mut self) {
        self.page_fade = Default::default();
        self.stop_control_motion();
    }

    fn stop_control_motion(&mut self) {
        self.switches = Default::default();
        self.animate_layout = None;
        self.indicator
            .select(self.layout_index(), false, Instant::now());
    }

    fn sync_radio_focus(&self, window: &mut Window, cx: &mut App) {
        // A change in the workspace can also move the selected radio button.
        if self.layout_focus.iter().any(|f| f.is_focused(window)) {
            self.layout_focus[self.layout_index()].focus(window, cx);
        } else if self.theme_focus.iter().any(|f| f.is_focused(window)) {
            self.theme_focus[ThemeMode::selected(&self.prefs) as usize].focus(window, cx);
        } else if self.motion_focus.iter().any(|f| f.is_focused(window)) {
            self.motion_focus[MotionMode::selected(&self.prefs) as usize].focus(window, cx);
        } else if self.background_focus.iter().any(|f| f.is_focused(window)) {
            self.background_focus[ImageBackground::selected(&self.prefs) as usize]
                .focus(window, cx);
        }
    }

    fn sidebar_visible(&self) -> bool {
        self.prefs.sidebar && !self.prefs.panels_hidden && (!self.narrow || !self.prefs.details)
    }

    fn apply(&mut self, change: Change, keyboard: bool, cx: &mut Context<Self>) {
        self.blocked = None;
        if keyboard || matches!(change, Change::Reset | Change::Motion(_)) {
            self.stop_motion();
        } else if let Change::Layout(view) = change {
            self.animate_layout = (self.prefs.layout != view.key() && self.motion).then_some(view);
        }
        let main = self.main;
        let weak = cx.weak_entity();
        // Finish dispatch in this window before entering the main view. Its
        // observer sends the actual result back, including any save failure.
        cx.defer(move |cx| {
            let result = main
                .update(cx, |s, w, cx| s.apply_setting(change, keyboard, w, cx))
                .unwrap_or(Err("主窗口已关闭。"));
            if let Err(message) = result {
                let _ = weak.update(cx, |s, cx| {
                    s.stop_motion();
                    s.blocked = Some(message);
                    cx.notify();
                });
            }
        });
    }

    fn select(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.change_page(page, false, window, cx);
    }

    fn change_page(
        &mut self,
        page: Page,
        pointer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_control_motion();
        let animate = pointer && (self.page != page || !self.query.is_empty()) && self.motion;
        self.page_fade.select(animate, Instant::now());
        self.page = page;
        self.copied_source = false;
        self.drag = None;
        self.query.clear();
        self.search.update(cx, |input, cx| input.set_text("", cx));
        self.scroll.set_offset(Point::default());
        self.nav[page as usize].focus(window, cx);
        cx.notify();
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.read(cx).text().is_empty() {
            self.select(self.page, window, cx);
        } else {
            window.remove_window();
        }
    }

    fn focus_content(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(group) = self.groups.first() {
            group.focus(window, cx);
            window.focus_next(cx);
            self.scroll.scroll_to_top_of_item(0);
            cx.notify();
        }
    }

    fn radio_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let change = if let Some(i) = self.layout_focus.iter().position(|f| f.is_focused(window)) {
            let Some(next) = interaction::radio_key(key, i, VIEWS.len()) else {
                return false;
            };
            self.layout_focus[next].focus(window, cx);
            Change::Layout(VIEWS[next].0)
        } else if let Some(i) = self.theme_focus.iter().position(|f| f.is_focused(window)) {
            let Some(next) = interaction::radio_key(key, i, THEMES.len()) else {
                return false;
            };
            self.theme_focus[next].focus(window, cx);
            Change::Theme(THEMES[next].0)
        } else if let Some(i) = self.motion_focus.iter().position(|f| f.is_focused(window)) {
            let Some(next) = interaction::radio_key(key, i, MOTIONS.len()) else {
                return false;
            };
            self.motion_focus[next].focus(window, cx);
            Change::Motion(MOTIONS[next].0)
        } else if let Some(i) = self
            .background_focus
            .iter()
            .position(|f| f.is_focused(window))
        {
            let Some(next) = interaction::radio_key(key, i, ImageBackground::ALL.len()) else {
                return false;
            };
            self.background_focus[next].focus(window, cx);
            Change::Background(ImageBackground::ALL[next])
        } else {
            return false;
        };
        self.apply(change, true, cx);
        self.reveal_focus(window, cx);
        true
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if mods.alt || mods.platform {
            return;
        }
        let editing = self.search.read(cx).is_focused(window);
        let nav = self.nav.iter().position(|f| f.is_focused(window));
        match key {
            "f1" if !mods.modified() && !event.is_held && !self.search.read(cx).composing() => {
                self.select(Page::Keys, window, cx);
            }
            "f" if mods.control => {
                self.search.update(cx, |input, cx| {
                    input.focus(window, cx);
                    input.select_all(cx);
                });
            }
            "tab" if mods.control => {
                let next = cycle(self.page as usize, mods.shift);
                self.select(next, window, cx);
            }
            "tab" if editing && !mods.shift && !self.query.is_empty() => {
                self.focus_content(window, cx)
            }
            "tab" => self.move_focus(mods.shift, window, cx),
            _ if editing || mods.control => return,
            _ if !mods.shift && self.radio_key(key, window, cx) => {}
            "escape" if !event.is_held => self.escape(window, cx),
            "up" | "down" if nav.is_some() => {
                let page = cycle(nav.unwrap_or_default(), key == "up");
                self.select(page, window, cx);
            }
            "right" if nav.is_some() => self.focus_content(window, cx),
            "left" | "right" | "up" | "down" => {
                self.move_focus(matches!(key, "up" | "left"), window, cx);
            }
            "pageup" | "pagedown" | "home" | "end" => {
                let step = self.scroll.bounds().size.height * 0.85;
                let offset = self.scroll.offset().y;
                let limit = -self.scroll.max_offset().y;
                let y = match key {
                    "pageup" => offset + step,
                    "pagedown" => offset - step,
                    "home" => px(0.),
                    _ => limit,
                };
                self.scroll
                    .set_offset(point(px(0.), y.clamp(limit, px(0.))));
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn move_focus(&self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        self.reveal_focus(window, cx);
    }

    fn reveal_focus(&self, window: &Window, cx: &App) {
        if let Some(index) = self
            .groups
            .iter()
            .position(|f| f.contains_focused(window, cx))
        {
            self.scroll.scroll_to_item(index);
        }
    }
}

fn cycle(index: usize, back: bool) -> Page {
    let n = Page::ALL.len();
    Page::ALL[(index + if back { n - 1 } else { 1 }) % n]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_toggle_reuses_the_saved_flag_and_reset_preserves_library_and_theme_independence() {
        for (legacy, mode) in [
            (serde_json::json!({}), MotionMode::Enabled),
            (
                serde_json::json!({"reduce_motion": false}),
                MotionMode::Enabled,
            ),
            (
                serde_json::json!({"reduce_motion": true}),
                MotionMode::Disabled,
            ),
        ] {
            let mut prefs: Preferences = serde_json::from_value(legacy).unwrap();
            assert_eq!(MotionMode::selected(&prefs), mode);
            prefs.follow_system = true;
            prefs.root = Some("test.library".into());
            let next = interaction::radio_key("right", mode as usize, MOTIONS.len()).unwrap();
            MOTIONS[next].0.apply(&mut prefs);
            assert_ne!(MotionMode::selected(&prefs), mode);
            assert_eq!(next, MotionMode::selected(&prefs) as usize);
            let saved = serde_json::to_value(&prefs).unwrap();
            let mut reopened: Preferences = serde_json::from_value(saved).unwrap();
            assert_eq!(reopened, prefs);
            assert!(reopened.follow_system);
            sync_system_theme(&mut reopened, WindowAppearance::Light);
            assert_eq!(MotionMode::selected(&reopened), MOTIONS[next].0);
            reopened.reset_interface();
            assert_eq!(reopened.root, prefs.root);
            assert_eq!(MotionMode::selected(&reopened), MotionMode::Enabled);
        }
    }

    #[test]
    fn about_follows_shortcuts_and_navigation_wraps_both_ways() {
        for (index, page) in Page::ALL.into_iter().enumerate() {
            assert_eq!(index, page as usize);
            assert_eq!(cycle(cycle(index, false) as usize, true), page);
        }
        assert_eq!(cycle(Page::Keys as usize, false), Page::About);
        assert_eq!(cycle(Page::About as usize, false), Page::Appearance);
        assert_eq!(cycle(Page::Appearance as usize, true), Page::About);
    }

    #[test]
    fn fixed_modes_ignore_desktop_changes_until_explicitly_enabled() {
        for (dark, appearance) in [
            (true, WindowAppearance::Dark),
            (false, WindowAppearance::Light),
        ] {
            let mut prefs = Preferences {
                dark,
                ..Preferences::default()
            };
            let opposite = if dark {
                WindowAppearance::Light
            } else {
                WindowAppearance::Dark
            };
            assert!(!sync_system_theme(&mut prefs, opposite));
            assert_eq!(prefs.dark, dark);
            // An identical palette still needs a preference save in either direction.
            assert!(ThemeMode::System.apply(&mut prefs, appearance));
            assert_eq!(ThemeMode::selected(&prefs), ThemeMode::System);
            assert!(!ThemeMode::System.apply(&mut prefs, appearance));
            assert!(ThemeMode::fixed(dark).apply(&mut prefs, appearance));
            assert!(!prefs.follow_system);
            assert!(!sync_system_theme(&mut prefs, opposite));
            assert_eq!(prefs.dark, dark);
        }
    }

    #[test]
    fn following_reads_current_appearance_on_reopen_and_only_repaints_on_change() {
        let mut prefs = Preferences {
            dark: true,
            follow_system: true,
            ..Preferences::default()
        };
        for (appearance, dark, changed) in [
            (WindowAppearance::Light, false, true),
            (WindowAppearance::VibrantLight, false, false),
            (WindowAppearance::VibrantDark, true, true),
            (WindowAppearance::Dark, true, false),
            (WindowAppearance::VibrantLight, false, true),
        ] {
            assert_eq!(sync_system_theme(&mut prefs, appearance), changed);
            assert_eq!(prefs.dark, dark);
            assert!(prefs.follow_system);
        }
        let manual = ThemeMode::fixed(!prefs.dark);
        assert!(manual.apply(&mut prefs, WindowAppearance::Light));
        assert!(prefs.dark && !prefs.follow_system);
        assert!(!sync_system_theme(&mut prefs, WindowAppearance::Light));
    }

    #[test]
    fn theme_focus_and_arrow_keys_match_the_visible_order() {
        let mut i = ThemeMode::Dark as usize;
        for expected in [ThemeMode::Light, ThemeMode::System, ThemeMode::Dark] {
            i = interaction::radio_key("right", i, THEMES.len()).unwrap();
            assert_eq!(THEMES[i].0, expected);
            assert_eq!(i, expected as usize);
        }
    }
}
