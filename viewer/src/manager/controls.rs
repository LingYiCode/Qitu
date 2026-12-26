// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{Div, ElementId, Role, SharedString, Stateful, div, rgb};

impl Catalog {
    // Esc leaves the keyboard cursor in place but clears the actual selection.
    fn cursor_selected(&self, selection: &BTreeSet<usize>) -> bool {
        self.current().is_some_and(|id| selection.contains(&id))
    }

    pub(super) fn can_reuse_selection(&self, selection: &BTreeSet<usize>) -> bool {
        selection.is_empty() || self.cursor_selected(selection)
    }

    fn replace_rows(
        &mut self,
        rows: Vec<usize>,
        selection: &mut BTreeSet<usize>,
        target: Option<usize>,
        preserve: bool,
    ) {
        // Capture this before dropping filtered-out IDs. An empty query result
        // had no cursor, so undoing the last removal still selects the restored row.
        let cleared =
            preserve && selection.is_empty() && target.is_some() && target == self.current();
        self.selected = target
            .and_then(|id| rows.iter().position(|&n| n == id))
            .unwrap_or(if preserve {
                self.selected.min(rows.len().saturating_sub(1))
            } else {
                0
            });
        self.visible = rows;
        if cleared {
            return;
        }
        if preserve && selection.len() > 1 {
            *selection = self
                .visible
                .iter()
                .filter(|id| selection.contains(id))
                .copied()
                .collect();
        } else {
            selection.clear();
        }
        if let Some(id) = self.current() {
            if selection.is_empty() {
                selection.insert(id);
            } else if !selection.contains(&id)
                && let Some(active) = self.visible.iter().position(|id| selection.contains(id))
            {
                self.selected = active;
            }
        }
    }
}

impl Viewer {
    pub(super) fn button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let theme = self.theme;
        self.button_base(id, label, cx, action)
            .hover(move |s| s.bg(rgb(theme.hover)))
            .active(move |s| s.bg(rgb(theme.active)))
    }

    // GPUI permits a single hover and active style per element. Controls
    // with custom colors share the interaction path but set their own styles.
    pub(super) fn button_base(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let loading = self.work.is_some();
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .rounded(px(7.))
            .on_click(cx.listener(move |s, e, window, cx| {
                cx.stop_propagation();
                if loading != s.work.is_some() || !loading && !s.commit_input(cx) {
                    return;
                }
                s.focus.focus(window, cx);
                s.popup = None;
                action(s, e, window, cx);
                cx.notify();
            }))
    }

    pub(super) fn tool(
        &self,
        symbol: &'static str,
        label: &'static str,
        active: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let t = self.theme;
        self.button(symbol, label, cx, move |s, _, w, cx| action(s, w, cx))
            .size(px(30.))
            .when(active, |d| d.bg(rgb(t.active)))
            .child(icon(symbol, 16., if active { t.accent } else { t.muted }))
    }

    pub(super) fn field(&self, field: Field) -> Entity<Input> {
        self.fields[field as usize].clone()
    }

    fn field_text(&self, field: Field, cx: &App) -> String {
        self.field(field).read(cx).text().to_owned()
    }

    pub(super) fn set_field(&self, field: Field, text: &str, cx: &mut App) {
        self.field(field)
            .update(cx, |input, cx| input.set_text(text, cx));
    }

    pub(super) fn focus_input(&self, field: Field, window: &mut Window, cx: &mut App) {
        self.reveal_editor(field);
        self.field(field)
            .update(cx, |input, cx| input.focus(window, cx));
    }

    pub(super) fn sync_inputs(&self, cx: &mut App) {
        self.selection_summary.set(None);
        self.set_field(Field::Search, &self.query.text, cx);
        let selected = self
            .catalog
            .current()
            .filter(|_| self.selection.len() == 1)
            .map(|id| self.catalog.asset(id));
        for (field, value) in [
            (Field::Title, selected.map(|a| a.entry.title.as_str())),
            (Field::Note, selected.map(|a| a.note.as_str())),
            (Field::Source, selected.map(|a| a.source.as_str())),
            (Field::Tags, None),
        ] {
            if self.draft != Some(field) {
                self.set_field(field, value.unwrap_or_default(), cx);
            }
        }
    }

    pub(super) fn input(
        &mut self,
        field: Field,
        event: InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.work.is_some() || self.catalog.library.is_none() {
            return;
        }
        match (field, event) {
            (Field::Search, InputEvent::Change | InputEvent::Cancel) => {
                self.query.text = if event == InputEvent::Cancel {
                    String::new()
                } else {
                    self.field_text(field, cx)
                };
                self.rebuild(None, false, cx);
                if event == InputEvent::Cancel {
                    self.focus.focus(window, cx);
                }
            }
            (Field::Search, InputEvent::Submit) => self.focus.focus(window, cx),
            (Field::Search, InputEvent::Blur) => {}
            (Field::Prompt, InputEvent::Submit) => self.submit_prompt(window, cx),
            (Field::Prompt, InputEvent::Cancel) => {
                self.popup = None;
                self.focus.focus(window, cx);
            }
            (Field::Prompt, InputEvent::Change) => self.update_quick(cx),
            (Field::Prompt, InputEvent::Blur) => {}
            (_, InputEvent::Change) => self.draft = Some(field),
            (_, InputEvent::Cancel) => {
                self.draft = None;
                self.sync_inputs(cx);
                self.focus.focus(window, cx);
            }
            (_, InputEvent::Blur | InputEvent::Submit) => {
                if self.draft == Some(field) && !self.commit_input(cx) {
                    self.focus_input(field, window, cx);
                } else if event == InputEvent::Submit {
                    self.focus.focus(window, cx);
                }
            }
        }
        cx.notify();
    }

    // Changing a tag must never rewrite a multiline note through a one-line editor.
    pub(super) fn commit_input(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.draft.take() else {
            return true;
        };
        let value = self.field_text(field, cx);
        let edit = match field {
            Field::Title if value.trim().is_empty() => {
                self.message("素材名称不能为空，按 Esc 取消编辑。", cx);
                self.draft = Some(field);
                return false;
            }
            Field::Title => Edit::Rename(value.trim().to_owned()),
            Field::Tags => Edit::AddTags(
                value
                    .split([',', '，', ';', '；'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            ),
            Field::Source => Edit::Source(value.trim().to_owned()),
            Field::Note => Edit::Note(value),
            _ => return true,
        };
        if !self.edit_ids(self.selected_ids(), edit, cx) {
            self.draft = Some(field);
            return false;
        }
        if self.work.is_some() {
            self.draft = Some(field);
            return false;
        }
        self.message("更改已保存", cx);
        true
    }

    pub(super) fn selected_ids(&self) -> Vec<usize> {
        self.selection.iter().copied().collect()
    }

    pub(super) fn rebuild(
        &mut self,
        target: Option<usize>,
        preserve: bool,
        cx: &mut Context<Self>,
    ) {
        self.peeking = false;
        let lib = self.catalog.library();
        // Deleting an ancestor (or undoing creation) can invalidate the active
        // folder, a smart folder scoped to it, or an older history entry.
        if !self.query.folder.is_empty() && !lib.folders.iter().any(|f| f.id == self.query.folder) {
            self.query.folder.clear();
        }
        if !self.query.smart.is_empty() && !lib.smart.iter().any(|f| f.id == self.query.smart) {
            self.query.smart.clear();
        }
        let previous = self.catalog.current();
        let rows = lib.query(&self.query);
        self.catalog
            .replace_rows(rows, &mut self.selection, target, preserve);
        let current = self.catalog.current();
        if !preserve {
            self.scroll = 0.;
        }
        self.anchor = self.catalog.selected;
        if previous != self.catalog.current() {
            self.expanded_tags = false;
            self.info_scroll = ScrollHandle::new();
        }
        self.reveal = target.is_some() && !self.selection.is_empty();
        self.layout = Layout::default();
        self.pin = None;
        self.transition = None;
        if current.is_none() {
            self.show_preview(false, cx);
        }
        if self.preview && current != target {
            self.annotations = Default::default();
            self.reset_zoom();
        }
        self.sync_inputs(cx);
        cx.notify();
    }

    pub(super) fn change_query(&mut self, query: Query, cx: &mut Context<Self>) {
        if self.history.len() >= 40 {
            self.history.remove(0);
        }
        self.history.push(std::mem::replace(&mut self.query, query));
        self.forward.clear();
        self.rebuild(None, false, cx);
    }

    pub(super) fn browse(&mut self, filter: impl FnOnce(&mut Query), cx: &mut Context<Self>) {
        let mut query = Query {
            sort: self.query.sort,
            descending: self.query.descending,
            ..Query::default()
        };
        filter(&mut query);
        self.change_query(query, cx);
    }

    pub(super) fn history(&mut self, forward: bool, cx: &mut Context<Self>) {
        let (from, to) = if forward {
            (&mut self.forward, &mut self.history)
        } else {
            (&mut self.history, &mut self.forward)
        };
        if let Some(next) = from.pop() {
            to.push(std::mem::replace(&mut self.query, next));
            self.rebuild(None, false, cx);
        }
    }

    pub(super) fn pick(
        &mut self,
        index: usize,
        extend: bool,
        toggle: bool,
        cx: &mut Context<Self>,
    ) {
        if self.catalog.visible.is_empty() {
            return;
        }
        let next = index.min(self.catalog.visible.len() - 1);
        let id = self.catalog.visible[next];
        if extend {
            self.selection = self.catalog.visible[self.anchor.min(next)..=self.anchor.max(next)]
                .iter()
                .copied()
                .collect();
            self.catalog.selected = next;
        } else if toggle {
            if !self.selection.insert(id) {
                self.selection.remove(&id);
                self.catalog.selected = self
                    .catalog
                    .visible
                    .iter()
                    .position(|id| self.selection.contains(id))
                    .unwrap_or(next);
            } else {
                self.catalog.selected = next;
            }
            self.anchor = next;
        } else {
            self.select(next);
        }
        self.info_scroll = ScrollHandle::new();
        self.expanded_tags = false;
        self.sync_inputs(cx);
    }

    pub(super) fn select(&mut self, index: usize) {
        let next = index.min(self.catalog.visible.len().saturating_sub(1));
        if self.preview && next != self.catalog.selected {
            self.annotations = Default::default();
            self.backwards = next < self.catalog.selected;
            let now = Instant::now();
            self.rapid = self
                .last_move
                .replace(now)
                .is_some_and(|prior| now.duration_since(prior).as_millis() < 135);
            self.reset_zoom();
        }
        self.catalog.selected = next;
        self.anchor = next;
        self.selection.clear();
        if let Some(id) = self.catalog.current() {
            self.selection.insert(id);
        }
        self.reveal = true;
    }

    pub(super) fn favorite(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(&id) = self.catalog.visible.get(index) {
            let ids = if self.selection.contains(&id) {
                self.selected_ids()
            } else {
                vec![id]
            };
            self.edit_ids(ids, Edit::Favorite(!self.catalog.liked(id)), cx);
        }
    }

    pub(super) fn similar(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.catalog.current() {
            let key = self.catalog.asset(id).id.clone();
            self.browse(|q| q.similar = key, cx);
        } else {
            self.message("请先选择一张图片", cx);
        }
    }

    pub(super) fn show_preview(&mut self, show: bool, cx: &mut Context<Self>) {
        self.peeking = false;
        self.preview = show && self.catalog.current().is_some();
        self.annotations = Default::default();
        self.reset_zoom();
        self.rapid = false;
        self.last_move = None;
        if self.preview {
            self.notice = None;
            let reveal = self.reveal;
            self.select(self.catalog.selected);
            self.reveal = reveal;
        } else {
            self.images.clear(true, cx);
            if self.catalog.library.is_some() {
                self.sync_inputs(cx);
            }
        }
    }

    pub(super) fn reset_zoom(&mut self) {
        self.images.reset_hold();
        self.pan = point(0., 0.);
        self.zoom = 1.;
        self.actual = false;
        self.drag = None;
    }

    pub(super) fn resize(&mut self, delta: f32) {
        if self.preview {
            self.actual = false;
            self.zoom = (self.zoom * 1.25f32.powf(delta))
                .clamp(0.1f32.min(self.zoom), 12f32.max(self.zoom));
        } else {
            self.set_density(self.prefs.zoom as f32 + 18. * delta, None);
        }
    }

    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(work) = &mut self.work
            && let Some(cancel) = work.cancel.take()
        {
            cancel.store(true, Ordering::Relaxed);
            work.title = "正在停止…";
            cx.notify();
        }
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if self.panel_drag.is_some() {
            if key == "escape" {
                self.finish_panel_drag(false, cx);
                cx.stop_propagation();
                return;
            }
            // Hand the next shortcut a stable geometry without delaying its action.
            self.finish_panel_drag(true, cx);
        }
        if cx.has_active_drag() {
            if key == "escape" {
                cx.stop_active_drag(window);
            }
            cx.stop_propagation();
            return;
        }
        let mods = event.keystroke.modifiers;
        let index = self.catalog.selected;
        let once = !event.is_held;
        if self.work.is_some() {
            if key == "escape" {
                self.cancel(cx);
            }
            return;
        }
        if self.catalog.library.is_none() {
            return;
        }
        if self.comparison.is_some() {
            self.compare_key(key, event.is_held, cx);
            cx.stop_propagation();
            return;
        }
        if self.duplicates.is_some() {
            if once || matches!(key, "left" | "right") {
                self.review_key(key, mods.control, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.preview && self.popup.is_none() && self.annotation_key(event, window, cx) {
            return;
        }
        use super::settings::interaction::{Shortcut, shortcut};
        let action = shortcut(key, mods.control, mods.shift || mods.alt || mods.platform);
        if action == Some(Shortcut::Preferences) {
            if once {
                self.open_settings(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.popup.is_some() {
            if key == "f10" && (!once || action != Some(Shortcut::MainMenu)) {
                cx.stop_propagation();
                return;
            }
            if self.main_key(key, window, cx) || self.quick_key(key, cx) {
                cx.stop_propagation();
            } else if key == "escape" {
                self.popup = None;
                self.focus.focus(window, cx);
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if !self.preview && action == Some(Shortcut::MainMenu) {
            if once && self.commit_input(cx) {
                self.show_menu(Menu::Main, Point::default(), window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if !self.preview && mods.control && matches!(key, "k" | "f") {
            self.focus_input(Field::Search, window, cx);
            self.field(Field::Search)
                .update(cx, |f, cx| f.select_all(cx));
            cx.stop_propagation();
            return;
        }
        if !self.preview && key == "tab" && !mods.control && !mods.alt && !mods.platform {
            if !mods.shift && self.focus.is_focused(window) {
                if once && self.commit_input(cx) {
                    self.toggle_panels(cx);
                }
                cx.stop_propagation();
                return;
            }
            let (_, right) = self.sides(window.viewport_size().width.into());
            let order = details::editor_order(right > 0., self.selection.len());
            let pos = order
                .iter()
                .position(|&f| self.field(f).read(cx).is_focused(window));
            // Tab may still belong to an IME candidate list. Do not blur a composing editor.
            if let Some(index) = pos
                && self.field(order[index]).update(cx, |input, cx| {
                    gpui::EntityInputHandler::marked_text_range(input, window, cx).is_some()
                })
            {
                cx.stop_propagation();
                return;
            }
            let i = if mods.shift {
                (pos.unwrap_or(0) + order.len() - 1) % order.len()
            } else {
                pos.map_or(0, |i| (i + 1) % order.len())
            };
            self.focus_input(order[i], window, cx);
            cx.stop_propagation();
            return;
        }
        if self
            .fields
            .iter()
            .any(|field| field.read(cx).is_focused(window))
        {
            return;
        }
        match key {
            "left" | "right" if mods.alt && !self.preview => self.history(key == "right", cx),
            _ if mods.alt || mods.platform => return,
            "o" if mods.control && once => self.choose(
                if mods.shift {
                    Picker::Folder
                } else {
                    Picker::Files
                },
                cx,
            ),
            "z" if mods.control && once => self.undo(cx),
            "a" if mods.control && !self.preview && once => {
                self.selection = self.catalog.visible.iter().copied().collect();
                self.sync_inputs(cx);
            }
            _ if mods.control => return,
            "?" | "f1" if once => self.show_menu(Menu::Help, point(px(0.), px(0.)), window, cx),
            "/" if mods.shift && once => {
                self.show_menu(Menu::Help, point(px(0.), px(0.)), window, cx)
            }
            "/" if once && !self.preview => self.focus_input(Field::Search, window, cx),
            "z" if once && !self.preview && !mods.shift => {
                self.peeking = true;
                self.hover_at(window.mouse_position(), cx);
            }
            "escape" if self.peeking => self.peeking = false,
            "f2" | "t" if !self.preview && once && !self.selection.is_empty() => {
                if key == "f2" && self.selection.len() != 1 {
                    self.message("请选择一张素材后重命名。", cx);
                } else {
                    if !self.details {
                        self.toggle_details(cx);
                    }
                    self.info_scroll = ScrollHandle::new();
                    let field = if key == "t" {
                        Field::Tags
                    } else {
                        Field::Title
                    };
                    self.focus_input(field, window, cx);
                    self.field(field).update(cx, |f, cx| f.select_all(cx));
                }
            }
            "c" if once && !self.preview => self.compare(cx),
            "escape" if window.is_fullscreen() => window.toggle_fullscreen(),
            "escape" if self.preview => self.show_preview(false, cx),
            "escape" if !self.query.text.is_empty() => {
                self.query.text.clear();
                self.rebuild(None, false, cx);
            }
            "escape" => {
                self.selection.clear();
                self.sync_inputs(cx);
            }
            "f5" if once && self.preview => window.toggle_fullscreen(),
            "space" | "enter" if once => {
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                }
                self.show_preview(!self.preview, cx);
            }
            "left" | "right" | "up" | "down" | "home" | "end" => {
                let next = match key {
                    "home" => 0,
                    "end" => usize::MAX,
                    "left" => index.saturating_sub(1),
                    "right" => index + 1,
                    "up" | "down" if !self.preview => self.layout.neighbor(index, key == "down"),
                    "up" => index.saturating_sub(1),
                    _ => index + 1,
                };
                self.pick(next, mods.shift && !self.preview, false, cx);
                self.reveal = true;
                if event.is_held
                    && self.preview
                    && index != self.catalog.selected
                    && matches!(key, "left" | "right" | "up" | "down")
                {
                    self.rapid = true;
                    self.images
                        .hold_arrow(key, self.catalog.visible[self.catalog.selected]);
                }
            }
            "f" if once && self.catalog.cursor_selected(&self.selection) => {
                self.favorite(index, cx)
            }
            "delete" if once => self.edit(Edit::Trash(!self.query.trash), cx),
            "0" if self.preview => self.reset_zoom(),
            "1" if self.preview => {
                self.reset_zoom();
                self.actual = true;
            }
            "0" | "1" | "2" | "3" | "4" | "5" if once => {
                self.edit(Edit::Rating(key.as_bytes()[0] - b'0'), cx)
            }
            "+" | "=" | "-" => {
                let before = self.prefs.zoom;
                self.resize(if key == "-" { -1. } else { 1. });
                if self.prefs.zoom != before {
                    self.persist(cx);
                }
            }
            "i" if once && !self.preview => self.toggle_details(cx),
            "j" if once && !self.preview => {
                self.show_menu(Menu::Quick, point(px(0.), px(0.)), window, cx)
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.peeking && event.keystroke.key == "z" {
            self.peeking = false;
            cx.notify();
        }
        if self.preview
            && let Some(id) = self.catalog.current()
        {
            self.images.release_arrow(&event.keystroke.key, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleared_selection_survives_quick_favorites_filtering_and_background_rebuilds() {
        let mut catalog = Catalog::default();
        let mut selected = BTreeSet::new();
        catalog.replace_rows(vec![1, 2, 3], &mut selected, None, false);
        assert_eq!(selected, BTreeSet::from([1]));
        assert!(catalog.cursor_selected(&selected));

        // Deselect the last item, then use a different card's heart. The fast
        // path may reuse the rows, but F must not edit the old keyboard cursor.
        selected.clear();
        assert!(catalog.can_reuse_selection(&selected));
        assert!(!catalog.cursor_selected(&selected));
        for rows in [vec![1, 2, 3], vec![3, 1], vec![3]] {
            catalog.replace_rows(rows, &mut selected, catalog.current(), true);
            assert!(selected.is_empty());
            assert!(!catalog.cursor_selected(&selected));
        }
        assert_eq!(catalog.current(), Some(3));
    }

    #[test]
    fn filtered_selections_move_to_survivors_and_undo_can_restore_the_last_row() {
        let mut catalog = Catalog {
            visible: vec![1, 2, 3],
            selected: 1,
            ..Default::default()
        };
        let mut selected = BTreeSet::from([2, 3]);
        catalog.replace_rows(vec![3, 1], &mut selected, Some(2), true);
        assert_eq!(catalog.current(), Some(3));
        assert_eq!(selected, BTreeSet::from([3]));
        catalog.replace_rows(vec![1], &mut selected, Some(3), true);
        assert_eq!(selected, BTreeSet::from([1]));
        catalog.replace_rows(Vec::new(), &mut selected, Some(1), true);
        assert!(selected.is_empty());
        catalog.replace_rows(vec![1], &mut selected, None, true);
        assert_eq!(selected, BTreeSet::from([1]));
    }

    #[test]
    fn explicit_navigation_overrides_a_cleared_selection() {
        let mut catalog = Catalog {
            visible: vec![1, 2],
            ..Default::default()
        };
        let mut selected = BTreeSet::new();
        catalog.replace_rows(vec![1, 2], &mut selected, Some(2), true);
        assert_eq!(selected, BTreeSet::from([2]));
        selected.clear();
        catalog.replace_rows(vec![5, 6], &mut selected, None, false);
        assert_eq!(selected, BTreeSet::from([5]));
        assert!(!catalog.can_reuse_selection(&BTreeSet::from([6])));
    }
}
