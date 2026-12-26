// SPDX-License-Identifier: AGPL-3.0-only
//! One destination list for a folder subtree, independent of the gallery selection.
use super::*;
use gpui::{EntityId, Role, ScrollStrategy, Subscription, UniformListScrollHandle, uniform_list};
use qitu_view::organizer::{Folder, FolderTargets};
use std::ops::Range;

#[cfg(test)]
mod tests;

const ROOT: &str = "根目录";

struct Choices {
    session: u64,
    source: usize,
    id: String,
    allowed: FolderTargets,
    parents: Vec<Option<usize>>,
    // None represents the library root, never a synthetic folder index.
    rows: Vec<Option<usize>>,
    cursor: usize,
}

impl Choices {
    fn new(catalog: &Catalog, source: usize) -> Result<Self, String> {
        let lib = catalog.library();
        let id = lib.folders[source].id.clone();
        let allowed = lib.folder_move_targets(&id)?;
        let mut parents = vec![None; lib.folders.len()];
        for row in &catalog.folders {
            parents[row.index] = row.parent;
        }
        let mut choices = Self {
            session: catalog.session,
            source,
            id,
            allowed,
            parents,
            rows: Vec::new(),
            cursor: 0,
        };
        choices.filter(catalog, "");
        Ok(choices)
    }

    fn filter(&mut self, catalog: &Catalog, text: &str) {
        let folders = &catalog.library().folders;
        let text = text.trim().to_lowercase();
        self.rows.clear();
        self.cursor = 0;
        if self.allowed.root && ROOT.contains(&text) {
            self.rows.push(None);
        }
        for row in &catalog.folders {
            let i = row.index;
            if self.allowed.folders[i]
                && (text.is_empty() || folders[i].name.to_lowercase().contains(&text))
            {
                self.rows.push(Some(i));
            }
        }
    }

    fn step(&mut self, delta: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.rows.len().saturating_sub(1));
    }

    // Only materialize the breadcrumbs of visible destinations. A deeply
    // nested import must not allocate a full path string per folder.
    fn path(&self, folders: &[Folder], mut index: Option<usize>) -> String {
        let mut parts = Vec::new();
        while let Some(i) = index {
            if parts.len() == 16 {
                parts.push("…");
                break;
            }
            parts.push(folders[i].name.as_str());
            index = self.parents[i];
        }
        if parts.is_empty() {
            return ROOT.to_owned();
        }
        parts.reverse();
        parts.join(" / ")
    }

    fn destination<'a>(&self, catalog: &'a Catalog, position: usize) -> Option<&'a str> {
        let folders = &catalog.library.as_ref()?.folders;
        if self.session != catalog.session || folders.get(self.source)?.id != self.id {
            return None;
        }
        match *self.rows.get(position)? {
            Some(i) => Some(folders.get(i)?.id.as_str()),
            None => Some(""),
        }
    }
}

pub(in crate::app) struct FolderMove {
    choices: Choices,
    search: Entity<Input>,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

impl Catalog {
    pub(in crate::app) fn movable_folder(&self, query: &Query) -> Option<usize> {
        // A smart folder may filter on a physical folder. It has no parent of its own.
        if query.folder.is_empty() || query.trash || !query.smart.is_empty() {
            return None;
        }
        self.library
            .as_ref()?
            .folders
            .iter()
            .position(|f| f.id == query.folder)
    }
}

impl Viewer {
    pub(in crate::app) fn open_folder_move(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let choices = match Choices::new(&self.catalog, index) {
            Ok(choices) => choices,
            Err(reason) => return self.message(reason, cx),
        };
        self.show_menu(Menu::MoveFolder, Point::default(), window, cx);
        let search = cx.new(|cx| Input::new("", "搜索目标文件夹名称…", cx));
        let subscription = cx.subscribe_in(&search, window, Self::folder_move_input);
        search.update(cx, |input, cx| input.focus(window, cx));
        if let Some(popup) = &mut self.popup {
            popup.folder_move = Some(Box::new(FolderMove {
                choices,
                search,
                scroll: UniformListScrollHandle::new(),
                _subscription: subscription,
            }));
        }
    }

    fn folder_move_input(
        &mut self,
        input: &Entity<Input>,
        event: &InputEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self.popup.as_mut().and_then(|p| p.folder_move.as_mut()) else {
            return;
        };
        if input.entity_id() != picker.search.entity_id() || self.work.is_some() {
            return;
        }
        match event {
            InputEvent::Change => {
                picker.choices.filter(&self.catalog, input.read(cx).text());
                picker.reveal();
            }
            InputEvent::Submit => {
                let pos = picker.choices.cursor;
                if let Some(id) = picker
                    .choices
                    .destination(&self.catalog, pos)
                    .map(str::to_owned)
                {
                    self.confirm_move(input.entity_id(), pos, id, w, cx);
                }
            }
            InputEvent::Cancel => {
                self.popup = None;
                self.focus.focus(w, cx);
            }
            InputEvent::Blur => return,
        }
        cx.notify();
    }

    pub(in crate::app) fn folder_move_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self.popup.as_mut().and_then(|p| p.folder_move.as_mut()) else {
            return;
        };
        let mods = event.keystroke.modifiers;
        if mods.alt || mods.platform || picker.search.read(cx).composing() {
            return;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "f" if mods.control => picker.search.update(cx, |field, cx| {
                field.focus(w, cx);
                field.select_all(cx);
            }),
            _ if mods.control => return,
            "up" | "down" | "pageup" | "pagedown" | "tab" => {
                let step = match key {
                    "up" => -1,
                    "down" => 1,
                    "pageup" => -6,
                    "pagedown" => 6,
                    _ => 0,
                };
                picker.search.update(cx, |input, cx| input.focus(w, cx));
                picker.choices.step(step);
                picker.reveal();
            }
            "escape" if !event.is_held => {
                self.popup = None;
                self.focus.focus(w, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn confirm_move(
        &mut self,
        token: EntityId,
        pos: usize,
        expected: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self.popup.as_ref().and_then(|p| p.folder_move.as_ref()) else {
            return;
        };
        if self.work.is_some()
            || self.draft.is_some()
            || picker.search.entity_id() != token
            || picker.search.read(cx).composing()
            || picker.choices.destination(&self.catalog, pos) != Some(expected.as_str())
        {
            return;
        }
        let source = picker.choices.id.clone();
        self.focus.focus(w, cx);
        self.move_folder(source, expected, cx);
    }
}

impl FolderMove {
    fn reveal(&self) {
        if !self.choices.rows.is_empty() {
            self.scroll
                .scroll_to_item(self.choices.cursor, ScrollStrategy::Nearest);
        }
    }

    fn row(
        &self,
        catalog: &Catalog,
        pos: usize,
        t: Theme,
        cx: &mut Context<Viewer>,
    ) -> Option<gpui::Stateful<Div>> {
        let token = self.search.entity_id();
        let choices = &self.choices;
        let folders = &catalog.library.as_ref()?.folders;
        let target = *choices.rows.get(pos)?;
        let (name, path, symbol) = match target {
            Some(i) => (
                folders[i].name.as_str(),
                choices.path(folders, choices.parents[i]),
                "folder-line",
            ),
            None => (ROOT, "不设上级".to_owned(), "library-case"),
        };
        let expected = choices.destination(catalog, pos)?.to_owned();
        let active = pos == choices.cursor;
        let full = if target.is_none() {
            "移到根目录，不设上级".to_owned()
        } else {
            format!("移到 {path} / {name}")
        };
        Some(
            div()
                .id(("move-here", target.map_or(0, |i| i + 1)))
                .role(Role::Button)
                .aria_label(full.clone())
                .aria_position_in_set(pos + 1)
                .aria_size_of_set(choices.rows.len())
                .aria_selected(active)
                .when(active, |d| d.aria_active_descendant())
                .tooltip(shell::tip(t, full))
                .w_full()
                .min_w_0()
                .h(px(36.))
                .rounded(px(5.))
                .px(px(9.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .when(active, |d| d.bg(rgb(t.active)).text_color(rgb(t.accent)))
                .hover(move |d| d.bg(rgb(t.hover)))
                .active(move |d| d.bg(rgb(t.active)))
                .capture_any_mouse_down(cx.listener(Viewer::begin_press))
                .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    if e.click_count() <= 1 && !(s.stale_press && matches!(e, ClickEvent::Mouse(_)))
                    {
                        s.confirm_move(token, pos, expected.clone(), w, cx);
                    }
                }))
                .child(icon(symbol, 16., if active { t.accent } else { t.muted }))
                .child(div().min_w_0().flex_1().truncate().child(name.to_owned()))
                .child(
                    div()
                        .min_w_0()
                        .max_w(px(220.))
                        .truncate()
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child(path),
                )
                .child(icon(
                    "chevron-right",
                    14.,
                    if active { t.accent } else { t.muted },
                )),
        )
    }

    fn rows(&self, t: Theme, cx: &mut Context<Viewer>) -> Div {
        let token = self.search.entity_id();
        let count = self.choices.rows.len();
        if count == 0 {
            return tag_list::empty(
                t,
                if self.search.read(cx).text().trim().is_empty() {
                    "没有可用的上级文件夹"
                } else {
                    "没有匹配的可用位置"
                },
            );
        }
        tag_list::rows(
            t,
            &self.scroll,
            uniform_list(
                "folder-destinations",
                count,
                cx.processor(move |s, range: Range<usize>, _, cx| {
                    let Some(picker) = s
                        .popup
                        .as_ref()
                        .and_then(|p| p.folder_move.as_ref())
                        .filter(|p| p.search.entity_id() == token)
                    else {
                        return Vec::new();
                    };
                    range
                        .filter_map(|pos| picker.row(&s.catalog, pos, t, cx))
                        .collect()
                }),
            ),
        )
    }

    pub(super) fn panel(
        &self,
        height: f32,
        viewer: &Viewer,
        cx: &mut Context<Viewer>,
    ) -> gpui::Stateful<Div> {
        let t = viewer.theme;
        let folders = &viewer.catalog.library().folders;
        let source = &folders[self.choices.source].name;
        let parent = self
            .choices
            .path(folders, self.choices.parents[self.choices.source]);
        let title = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(30.))
            .child(
                div()
                    .flex_none()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("移动文件夹"),
            )
            .child(
                div()
                    .id("move-source-name")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .mx(px(10.))
                    .text_size(px(15.))
                    .text_color(rgb(t.accent))
                    .tooltip(shell::tip(t, source.clone()))
                    .child(source.clone()),
            )
            .child(viewer.tool("close", "取消移动文件夹", false, cx, |_, _, _| {}));
        div()
            .id("folder-move-dialog")
            .role(Role::Dialog)
            .aria_label("移动文件夹")
            .aria_description(format!("将「{parent} / {source}」及其子文件夹移到所选位置"))
            .w_full()
            .h(px(height - 2.))
            .flex()
            .flex_col()
            .p(px(18.))
            .child(title)
            .child(
                div()
                    .id("move-source")
                    .flex_none()
                    .mt(px(4.))
                    .mb(px(12.))
                    .truncate()
                    .text_color(rgb(t.muted))
                    .tooltip(shell::tip(t, parent.clone()))
                    .child(format!("当前上级   {parent}")),
            )
            .child(div().flex_none().child(self.search.clone()))
            .child(
                div()
                    .h(px(34.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(format!("可用位置  {}", self.choices.rows.len()))
                    .child("↑ ↓ 选择    Enter 移动    Esc 取消"),
            )
            .child(self.rows(t, cx))
            .child(
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .mt(px(6.))
                    .pt(px(10.))
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child("已隐藏当前上级、自身及子文件夹、存在同名文件夹的位置。"),
            )
    }
}
