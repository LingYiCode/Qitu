// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::Task;

mod catalog;
mod model;
mod view;

use catalog::{Command, ROOT};
use model::{Action as Intent, Cursor, Panel, Row};

struct Pending {
    group: usize,
    guarded: bool,
    until: Instant,
    _task: Task<()>,
}

pub(in crate::app) struct MainMenu {
    cursor: Cursor,
    root_scroll: ScrollHandle,
    child_scroll: ScrollHandle,
    pointer: Option<(f32, f32)>,
    origin: Option<(f32, f32)>,
    pending: Option<Pending>,
    fade_root: bool,
    fade_child: bool,
}

impl MainMenu {
    pub(super) fn new(keyboard: bool) -> Self {
        Self {
            cursor: Cursor {
                hot: keyboard.then_some(Row::Group(0)),
                expanded: None,
            },
            root_scroll: ScrollHandle::new(),
            child_scroll: ScrollHandle::new(),
            pointer: None,
            origin: None,
            pending: None,
            fade_root: !keyboard,
            fade_child: false,
        }
    }

    fn expand(&mut self, group: usize, mouse: bool) {
        if self.cursor.expanded != Some(group) {
            self.child_scroll = ScrollHandle::new();
            self.fade_child = mouse;
        }
        self.cursor.expanded = ROOT[group].direct.is_none().then_some(group);
        self.origin = if mouse { self.pointer } else { None };
        self.cursor.hot = Some(Row::Group(group));
    }

    fn focus(&mut self, row: Row) {
        match row {
            Row::Group(i) => {
                self.cursor.expanded = None;
                self.root_scroll.scroll_to_item(i);
            }
            Row::Command(_, i) => self.child_scroll.scroll_to_item(i),
        }
        self.cursor.hot = Some(row);
    }

    fn hover(
        &mut self,
        target: Option<Row>,
        child: Option<Panel>,
        position: (f32, f32),
        cx: &mut Context<Viewer>,
    ) {
        let old = self.cursor;
        match target {
            Some(Row::Group(group)) if old.expanded != Some(group) => {
                let guarded = self
                    .origin
                    .zip(child)
                    .is_some_and(|(origin, panel)| panel.aims_at(origin, position));
                if guarded {
                    self.cursor.hot = old.expanded.map(Row::Group);
                } else {
                    self.cursor.hot = target;
                    self.origin = None;
                }
                if old.expanded.is_none() && ROOT[group].direct.is_some() {
                    self.pending = None;
                } else {
                    self.schedule(group, guarded, cx);
                }
            }
            _ => {
                self.pending = None;
                if matches!(target, Some(Row::Group(_))) {
                    self.origin = Some(position);
                } else if matches!(target, Some(Row::Command(_, _))) {
                    self.origin = None;
                }
                self.cursor.hot = target;
            }
        }
        if self.cursor != old {
            cx.notify();
        }
    }

    fn schedule(&mut self, group: usize, guarded: bool, cx: &mut Context<Viewer>) {
        let delay = Duration::from_millis(if guarded {
            190
        } else if self.cursor.expanded.is_some() {
            85
        } else {
            130
        });
        if let Some(p) = &mut self.pending
            && p.group == group
            && p.guarded == guarded
        {
            // Keep one timer alive while crossing this sibling slowly. Once the
            // pointer rests, the hovered sibling becomes the intended branch.
            if guarded {
                p.until = Instant::now() + delay;
            }
            return;
        }
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |weak, cx| {
            let mut remaining = delay;
            loop {
                executor.timer(remaining).await;
                let Ok(Some(wait)) = weak.update(cx, |s, cx| {
                    let menu = s.main_mut()?;
                    let pending = menu.pending.as_ref().filter(|p| p.group == group)?;
                    if let Some(wait) = pending.until.checked_duration_since(Instant::now()) {
                        return Some(wait);
                    }
                    menu.pending = None;
                    menu.expand(group, true);
                    cx.notify();
                    None
                }) else {
                    break;
                };
                remaining = wait;
            }
        });
        self.pending = Some(Pending {
            group,
            guarded,
            until: Instant::now() + delay,
            _task: task,
        });
    }
}

impl Viewer {
    fn main_mut(&mut self) -> Option<&mut MainMenu> {
        self.popup.as_mut()?.main.as_deref_mut()
    }

    pub(super) fn main_outside(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.main_pointer(None, None, event, window, cx);
    }

    fn main_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_press(event, window, cx);
        if let Some(menu) = self.main_mut() {
            menu.pending = None;
        }
    }

    fn main_pointer(
        &mut self,
        row: Option<Row>,
        child: Option<Panel>,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let Some(menu) = self.main_mut() else { return };
        let position = menu_point(event.position, window);
        if menu.pointer == Some(position) || event.pressed_button.is_some() {
            return;
        }
        menu.pointer = Some(position);
        menu.hover(row, child, position, cx);
    }

    fn activate_main(
        &mut self,
        row: Row,
        keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.main_mut() else { return };
        menu.pending = None;
        let action = match row {
            Row::Group(group) => {
                if let Some(run) = ROOT[group].direct {
                    run
                } else {
                    menu.pointer = Some(menu_point(window.mouse_position(), window));
                    menu.expand(group, !keyboard);
                    if keyboard {
                        let first = self.main_commands(group).iter().position(|cmd| cmd.enabled);
                        if let Some(i) = first
                            && let Some(menu) = self.main_mut()
                        {
                            menu.focus(Row::Command(group, i));
                        }
                    }
                    cx.notify();
                    return;
                }
            }
            Row::Command(group, row) => {
                if menu.cursor.expanded != Some(group) {
                    return;
                }
                let commands = self.main_commands(group);
                let Some(cmd) = commands.get(row).filter(|cmd| cmd.enabled) else {
                    return;
                };
                cmd.run
            }
        };
        self.popup = None;
        self.focus.focus(window, cx);
        action(self, window, cx);
        cx.notify();
    }

    pub(in crate::app) fn main_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(menu) = self.main_mut() else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        menu.pointer = Some(menu_point(window.mouse_position(), window));
        menu.origin = None;
        menu.pending = None;
        let cursor = menu.cursor;
        let commands = cursor
            .expanded
            .map(|i| self.main_commands(i))
            .unwrap_or_default();
        let mods = event.keystroke.modifiers;
        let modified = mods.control || mods.platform || mods.alt || (mods.shift && key != "tab");
        let groups = ROOT.map(|header| header.direct.is_none());
        match cursor.key(key, event.is_held, modified, &groups, commands.len(), |i| {
            commands[i].enabled
        }) {
            Some(Intent::Focus(row)) => {
                if let Some(menu) = self.main_mut() {
                    menu.focus(row);
                }
            }
            Some(Intent::Activate(row)) => {
                self.activate_main(row, true, window, cx);
                return true;
            }
            Some(Intent::Close) => {
                self.popup = None;
                self.focus.focus(window, cx);
            }
            Some(Intent::Ignore) => return true,
            None => return false,
        }
        cx.notify();
        true
    }
}

fn menu_point(position: Point<Pixels>, window: &Window) -> (f32, f32) {
    (
        f32::from(position.x),
        f32::from(position.y) - crate::platform::title_height(window),
    )
}
