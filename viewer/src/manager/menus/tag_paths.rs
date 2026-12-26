// SPDX-License-Identifier: AGPL-3.0-only
//! Browse one level at a time. No tag tree is kept in the workspace.
use super::*;
use gpui::{EntityId, ScrollStrategy, Subscription, UniformListScrollHandle};
use qitu_view::organizer::TagPath;

#[cfg(test)]
mod tests;
mod view;

struct Entry {
    name: String,
    exact: Option<usize>,
    descendants: usize,
}

impl Entry {
    fn label(&self) -> &str {
        if self.name.trim().is_empty() {
            "空白标签"
        } else {
            &self.name
        }
    }
}

#[derive(Default)]
struct Level {
    parent: String,
    entries: Vec<Entry>,
    keys: Vec<String>,
    rows: Vec<usize>,
    cursor: usize,
    // Restore the previous search on ascent. Parent paths come from the
    // organizer so literal labels (such as URLs) are never split by the UI.
    searches: Vec<String>,
}

impl Level {
    fn new(counts: &Counts, query: &Query) -> Self {
        let selected = if query.tag_path.is_empty() {
            query.tags.first().map_or("", String::as_str)
        } else {
            &query.tag_path
        };
        let parent = TagPath::parent(selected).unwrap_or_default();
        let mut level = Self::default();
        level.load(counts, parent, "", selected);
        if !parent.is_empty() && level.entries.is_empty() {
            level.load(counts, "", "", "");
        }
        level
    }

    fn load(&mut self, counts: &Counts, parent: &str, search: &str, highlight: &str) {
        let prefix = parent.len() + usize::from(!parent.is_empty());
        self.parent = parent.to_owned();
        self.entries = counts
            .tag_paths(parent)
            .into_iter()
            .map(|entry| Entry {
                name: entry.path[prefix..].to_owned(),
                exact: entry.exact,
                descendants: entry.descendants,
            })
            .collect();
        self.keys.clear();
        self.filter(search);
        if !highlight.is_empty()
            && let Some(name) = highlight.get(prefix..)
        {
            self.cursor = self
                .rows
                .iter()
                .position(|&id| self.entries[id].name == name)
                .unwrap_or(0);
        }
    }

    fn filter(&mut self, text: &str) {
        self.rows.clear();
        self.cursor = 0;
        let needle = suggestions::key(text);
        if needle.is_empty() {
            self.rows.extend(0..self.entries.len());
        } else {
            if self.keys.is_empty() {
                self.keys = self
                    .entries
                    .iter()
                    .map(|e| suggestions::key(e.label()))
                    .collect();
            }
            self.rows
                .extend((0..self.entries.len()).filter(|&id| self.keys[id].contains(&needle)));
        }
    }

    fn entry(&self, pos: usize) -> Option<&Entry> {
        self.entries.get(*self.rows.get(pos)?)
    }

    fn path(&self, entry: &Entry) -> String {
        if self.parent.is_empty() {
            entry.name.clone()
        } else {
            format!("{}/{}", self.parent, entry.name)
        }
    }

    fn down(&mut self, counts: &Counts, pos: usize, search: &str) -> bool {
        let Some(entry) = self.entry(pos).filter(|entry| entry.descendants > 0) else {
            return false;
        };
        let parent = self.path(entry);
        self.searches.push(search.to_owned());
        self.load(counts, &parent, "", "");
        true
    }

    fn up(&mut self, counts: &Counts) -> Option<String> {
        if self.parent.is_empty() {
            return None;
        }
        let previous = std::mem::take(&mut self.parent);
        let parent = TagPath::parent(&previous).unwrap_or_default();
        let text = self.searches.pop().unwrap_or_default();
        self.load(counts, parent, &text, &previous);
        Some(text)
    }

    fn target(&self, pos: usize, exact: bool) -> Option<Target> {
        let entry = self.entry(pos)?;
        if entry.descendants > 0 && !exact {
            Some(Target::Branch(self.path(entry)))
        } else {
            entry.exact.map(|_| Target::Tag(self.path(entry)))
        }
    }
}

enum Target {
    Branch(String),
    Tag(String),
}

impl Target {
    fn apply(self, query: &mut Query) {
        match self {
            Self::Branch(path) => query.tag_path = path,
            Self::Tag(name) => query.tags = vec![name],
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Up,
    Down(usize),
    Show { pos: usize, exact: bool },
}

pub(in crate::app) struct TagPaths {
    level: Level,
    search: Entity<Input>,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

impl TagPaths {
    fn reveal(&self) {
        if !self.level.rows.is_empty() {
            self.scroll
                .scroll_to_item(self.level.cursor, ScrollStrategy::Nearest);
        }
    }
}

impl Viewer {
    pub(in crate::app) fn open_tag_paths(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(counts) = &self.counts else { return };
        if !self.tag_suggestions.has_paths(counts) {
            return self.message(
                "当前没有层级标签。添加如「风景/山川」的标签后即可分层浏览。",
                cx,
            );
        }
        let level = Level::new(counts, &self.query);
        self.show_menu(Menu::TagPaths, Point::default(), w, cx);
        let search = cx.new(|cx| Input::new("", "搜索本层标签…", cx));
        let subscription = cx.subscribe_in(&search, w, Self::tag_paths_input);
        search.update(cx, |input, cx| input.focus(w, cx));
        let picker = Box::new(TagPaths {
            level,
            search,
            scroll: UniformListScrollHandle::new(),
            _subscription: subscription,
        });
        picker.reveal();
        if let Some(popup) = &mut self.popup {
            popup.tag_paths = Some(picker);
        }
    }

    fn tag_paths_input(
        &mut self,
        input: &Entity<Input>,
        event: &InputEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.popup.as_mut().and_then(|p| p.tag_paths.as_mut()) else {
            return;
        };
        if p.search.entity_id() != input.entity_id() || self.work.is_some() {
            return;
        }
        match event {
            InputEvent::Change => {
                p.level.filter(input.read(cx).text());
                p.reveal();
            }
            InputEvent::Submit => {
                let action = Action::Show {
                    pos: p.level.cursor,
                    exact: false,
                };
                self.tag_path_action(input.entity_id(), action, w, cx);
            }
            InputEvent::Cancel => {
                self.popup = None;
                self.focus.focus(w, cx);
            }
            InputEvent::Blur => return,
        }
        cx.notify();
    }

    fn tag_path_action(
        &mut self,
        token: EntityId,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.popup.as_mut().and_then(|p| p.tag_paths.as_mut()) else {
            return;
        };
        if self.work.is_some() || p.search.entity_id() != token || p.search.read(cx).composing() {
            return;
        }
        let Some(counts) = &self.counts else { return };
        let text = match action {
            Action::Show { pos, exact } => {
                if let Some(target) = p.level.target(pos, exact) {
                    self.popup = None;
                    self.focus.focus(w, cx);
                    self.browse(|q| target.apply(q), cx);
                }
                return;
            }
            Action::Up => p.level.up(counts),
            Action::Down(pos) => p
                .level
                .down(counts, pos, p.search.read(cx).text())
                .then(String::new),
        };
        if let Some(text) = text {
            p.search.update(cx, |input, cx| {
                input.set_text(&text, cx);
                input.focus(w, cx);
            });
            p.reveal();
            cx.notify();
        }
    }

    pub(in crate::app) fn tag_paths_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.popup.as_mut().and_then(|p| p.tag_paths.as_mut()) else {
            return;
        };
        let mods = e.keystroke.modifiers;
        if mods.platform || p.search.read(cx).composing() {
            return;
        }
        let token = p.search.entity_id();
        let pos = p.level.cursor;
        let key = e.keystroke.key.as_str();
        match key {
            "f" if mods.control && !mods.alt => p.search.update(cx, |field, cx| {
                field.focus(w, cx);
                field.select_all(cx);
            }),
            _ if mods.control => return,
            "left" | "right"
                if !mods.shift && (mods.alt || p.search.read(cx).text().is_empty()) =>
            {
                if !e.is_held {
                    self.tag_path_action(
                        token,
                        if key == "left" {
                            Action::Up
                        } else {
                            Action::Down(pos)
                        },
                        w,
                        cx,
                    );
                }
            }
            _ if mods.alt => return,
            "enter" if !e.is_held => self.tag_path_action(
                token,
                Action::Show {
                    pos,
                    exact: mods.shift,
                },
                w,
                cx,
            ),
            "up" | "down" | "pageup" | "pagedown" | "tab" => {
                let step = match key {
                    "up" => -1,
                    "down" => 1,
                    "pageup" => -6,
                    "pagedown" => 6,
                    _ => 0,
                };
                p.search.update(cx, |input, cx| input.focus(w, cx));
                p.level.cursor = pos
                    .saturating_add_signed(step)
                    .min(p.level.rows.len().saturating_sub(1));
                p.reveal();
            }
            "escape" if !e.is_held => {
                self.popup = None;
                self.focus.focus(w, cx);
            }
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
