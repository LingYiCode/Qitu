// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{Div, ElementId, Role, SharedString, Stateful, div, rgb};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Commit {
    Ready,
    SelectionChanged,
    Pending,
    Failed,
}

impl Commit {
    fn after_edit(
        result: storage::EditResult,
        previous: Option<usize>,
        catalog: &Catalog,
        selected: &BTreeSet<usize>,
    ) -> Self {
        use storage::EditResult;
        match result {
            EditResult::Failed => Self::Failed,
            EditResult::Pending => Self::Pending,
            // A filter can drop the edited asset and put another at the same
            // index. Sorting alone can also move it to a different index.
            EditResult::Applied(ids) if catalog.same_selection(selected, previous, &ids) => {
                Self::Ready
            }
            EditResult::Applied(_) => Self::SelectionChanged,
        }
    }
}

impl Catalog {
    fn owns_note(&self, selected: &BTreeSet<usize>, owner: Option<(u64, usize)>) -> bool {
        selected.len() == 1
            && owner.is_some_and(|(session, id)| {
                self.session == session && self.current() == Some(id) && selected.contains(&id)
            })
    }

    pub(super) fn same_selection(
        &self,
        selected: &BTreeSet<usize>,
        previous: Option<usize>,
        ids: &[usize],
    ) -> bool {
        previous == self.current() && selected.len() == ids.len() && ids.iter().eq(selected.iter())
    }

    // Esc leaves the keyboard cursor in place but clears the actual selection.
    fn cursor_selected(&self, selection: &BTreeSet<usize>) -> bool {
        self.current().is_some_and(|id| selection.contains(&id))
    }

    // Smart folders can inherit the trash scope. Library::query never mixes
    // live and removed rows, so the selected cursor represents the whole batch.
    pub(super) fn selected_asset(&self, selection: &BTreeSet<usize>) -> Option<&Asset> {
        let id = self.current().filter(|id| selection.contains(id))?;
        self.library.as_ref()?.assets.get(id)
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

// A comparison opened from duplicate review keeps the report underneath
// for Esc. Only the frontmost view decides whether B is available.
fn review_allows_shortcut(background: bool, comparing: bool, report: bool) -> bool {
    if comparing { background } else { !report }
}

fn visit(current: &mut Query, next: Query, history: &mut Vec<Query>) {
    if history.len() >= 40 {
        history.remove(0);
    }
    history.push(std::mem::replace(current, next));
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
            .capture_any_mouse_down(cx.listener(Self::begin_press))
            .on_click(cx.listener(move |s, e, window, cx| {
                cx.stop_propagation();
                if loading != s.work.is_some() || !loading && !s.prepare_click(e, window, cx) {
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

    pub(super) fn sync_inputs(&mut self, cx: &mut App) {
        // A control with the same GPUI id may now describe another selection.
        // Do not deliver a held mouse press to its replacement on mouse-up.
        self.stale_press = true;
        self.selection_summary.set(None);
        self.assignments.clear();
        self.tag_suggestions.selection_changed();
        if let Some(lib) = &self.catalog.library {
            self.references.retain_live(&lib.assets, cx);
        }
        self.set_field(Field::Search, &self.query.text, cx);
        let selected = self
            .catalog
            .current()
            .filter(|_| self.selection.len() == 1)
            .map(|id| self.catalog.asset(id));
        if self.draft != Some(Field::Note) {
            let owner = self
                .catalog
                .current()
                .filter(|_| selected.is_some())
                .map(|id| (self.catalog.session, id));
            self.field(Field::Note).update(cx, |input, cx| {
                input.set_note(owner, selected.map_or("", |a| a.note.as_str()), cx)
            });
        }
        for (field, value) in [
            (Field::Title, selected.map(|a| a.entry.title.as_str())),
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
        if field == Field::Note && self.menu_open(Menu::Note) {
            match event {
                InputEvent::Submit | InputEvent::Cancel => {
                    self.close_note(event == InputEvent::Submit, window, cx)
                }
                InputEvent::Change => self.draft = Some(field),
                InputEvent::Blur => {}
            }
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
            (_, InputEvent::Change) => {
                if field == Field::Tags {
                    self.tag_suggestions.invalidate();
                    self.stale_press = true;
                } else if field == Field::Note && self.field(field).read(cx).is_focused(window) {
                    self.reveal_editor(field);
                }
                self.draft = Some(field);
            }
            (_, InputEvent::Cancel) => {
                self.draft = None;
                self.sync_inputs(cx);
                self.focus.focus(window, cx);
            }
            (_, InputEvent::Blur | InputEvent::Submit) => {
                if self.draft == Some(field) && !self.commit_input(window, cx) {
                    return;
                }
                if event == InputEvent::Submit {
                    self.focus.focus(window, cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn begin_press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Left {
            // The workspace tracks focus. Let click commit the editor, instead
            // of GPUI blurring it and rebuilding the inspector on mouse-down.
            window.prevent_default();
            self.stale_press = false;
        }
    }

    pub(super) fn prepare_click(
        &mut self,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.entry.is_none()
            && !(self.stale_press && matches!(event, ClickEvent::Mouse(_)))
            && self.commit_input(window, cx)
    }

    // A successful save is not permission to run the next command against a
    // different selection. Only a failed save should refocus the old editor.
    pub(super) fn commit_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.work.is_some() {
            return false;
        }
        match self.save_input(cx) {
            Commit::Ready if self.work.is_none() => return true,
            Commit::Failed => {
                if let Some(field) = self.draft {
                    self.focus_input(field, window, cx);
                }
            }
            _ => {
                self.popup = None;
                self.stale_press = true;
                self.focus.focus(window, cx);
            }
        }
        false
    }

    // Only the active field is written, after validating the owner of a note.
    pub(super) fn save_input(&mut self, cx: &mut Context<Self>) -> Commit {
        if self.field(Field::Note).read(cx).composing() {
            self.message("请先完成备注中的输入法选字。", cx);
            return Commit::Failed;
        }
        let Some(field) = self.draft.take() else {
            return Commit::Ready;
        };
        if field == Field::Note {
            let owner = self.field(field).read(cx).note_owner();
            if !self.catalog.owns_note(&self.selection, owner) {
                self.sync_inputs(cx);
                self.message("所选素材已变，未将备注写入其他图片。", cx);
                return Commit::SelectionChanged;
            }
        }
        let value = self.field_text(field, cx);
        let edit = match field {
            Field::Title if value.trim().is_empty() => {
                self.message("素材名称不能为空，按 Esc 取消编辑。", cx);
                self.draft = Some(field);
                return Commit::Failed;
            }
            Field::Title => Edit::Rename(value.trim().to_owned()),
            Field::Tags => Edit::AddTags(
                value
                    .split(suggestions::SEPARATORS)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            ),
            Field::Source => Edit::Source(value.trim().to_owned()),
            Field::Note => Edit::Note(value),
            _ => return Commit::Ready,
        };
        let previous = self.catalog.current();
        let stale = self.stale_press;
        let result = self.save_ids(self.selected_ids(), edit, cx);
        let outcome = Commit::after_edit(result, previous, &self.catalog, &self.selection);
        match outcome {
            Commit::Ready => {
                // An editor blur may have synced the fields before mouse-up.
                // Preserve a valid press only after checking every target.
                self.stale_press = stale;
                self.message("更改已保存", cx);
            }
            Commit::SelectionChanged => {
                self.message("更改已保存，所选素材已变，请确认后再操作。", cx)
            }
            Commit::Failed | Commit::Pending => self.draft = Some(field),
        }
        outcome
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
        self.layout.update_rows(&self.catalog.visible, &rows);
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
        visit(&mut self.query, query, &mut self.history);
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
            visit(&mut self.query, next, to);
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
        let show = show && self.catalog.current().is_some();
        self.begin_preview_motion(show);
        self.gif.clear(cx);
        self.preview = show;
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
            if !self.preview_motion.active() {
                self.images.clear(true, cx);
            }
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
        let once = !event.is_held;
        if self.work.is_some() {
            if key == "escape" {
                self.cancel(cx);
            }
            return;
        }
        if self.entry.is_some() {
            self.entry_key(event, window, cx);
            cx.stop_propagation();
            return;
        }
        if self.catalog.library.is_none() {
            return;
        }
        let reference = key == "r" && !mods.shift;
        let move_folder = key == "m" && mods.shift && !self.preview;
        let tag_paths = key == "j" && mods.shift && !self.preview;
        let background =
            key == "b" && !mods.modified() && (self.preview || self.comparison.is_some());
        if background
            || (reference || move_folder || tag_paths)
                && mods.control
                && !mods.alt
                && !mods.platform
        {
            // These shortcuts must never commit an editor, close a menu or
            // act on the next item revealed by a pending edit.
            if once
                && self.focus.is_focused(window)
                && self.pending_pickers == 0
                && !window.has_active_prompt()
                && self.popup.is_none()
                && review_allows_shortcut(
                    background,
                    self.comparison.is_some(),
                    self.duplicates.is_some(),
                )
                && !self.peeking
                && self.annotations.idle()
                && self.draft.is_none()
                && !self.fields.iter().any(|input| input.read(cx).composing())
            {
                if background {
                    self.cycle_background(cx);
                } else if reference {
                    self.open_reference(window, cx);
                } else if tag_paths {
                    self.open_tag_paths(window, cx);
                } else if let Some(index) = self.catalog.movable_folder(&self.query) {
                    self.open_folder_move(index, window, cx);
                } else {
                    self.message("请先进入一个普通文件夹。", cx);
                }
                cx.stop_propagation();
            }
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
        if self.menu_open(Menu::TagPaths) {
            self.tag_paths_key(event, window, cx);
            return;
        }
        if self.menu_open(Menu::MoveFolder) {
            self.folder_move_key(event, window, cx);
            return;
        }
        if self.menu_open(Menu::Note) {
            self.note_key(event, window, cx);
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
        if self.menu_open(Menu::TagScope) {
            self.tag_scope_key(event, window, cx);
            return;
        }
        if self.menu_open(Menu::RemoveTags) {
            self.tag_batch_key(event, window, cx);
            return;
        }
        if let Some(popup) = &self.popup {
            if !mods.modified() && popup.scroll_content(key) {
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if !self.commit_input(window, cx) {
                cx.stop_propagation();
                return;
            }
            if key == "f10" && (!once || action != Some(Shortcut::MainMenu)) {
                cx.stop_propagation();
                return;
            }
            if (self.menu_open(Menu::Filter) || self.menu_open(Menu::Help))
                && key == "tab"
                && !mods.control
                && !mods.alt
                && !mods.platform
            {
                if mods.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                cx.notify();
                cx.stop_propagation();
            } else if self.main_key(event, window, cx) || self.quick_key(key, cx) {
                cx.stop_propagation();
            } else if key == "escape" {
                self.popup = None;
                self.focus.focus(window, cx);
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if !self.preview && key == "m" && mods.control && !mods.alt && !mods.platform && !mods.shift
        {
            if once {
                self.open_note(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if !self.preview && action == Some(Shortcut::MainMenu) {
            if once && self.commit_input(window, cx) {
                self.show_menu(Menu::Main, Point::default(), window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if !self.preview
            && matches!(key, "f" | "t")
            && mods.control
            && mods.shift
            && !mods.alt
            && !mods.platform
        {
            if once && self.commit_input(window, cx) {
                if key == "t" {
                    self.open_tag_batch(window, cx);
                } else {
                    self.show_filter(window, cx);
                }
            }
            cx.stop_propagation();
            return;
        }
        if !self.preview && mods.control && matches!(key, "k" | "f") {
            cx.stop_propagation();
            if !self.commit_input(window, cx) {
                return;
            }
            self.focus_input(Field::Search, window, cx);
            self.field(Field::Search)
                .update(cx, |f, cx| f.select_all(cx));
            return;
        }
        if !self.preview && key == "tab" && !mods.control && !mods.alt && !mods.platform {
            if !mods.shift && self.focus.is_focused(window) {
                if once && self.commit_input(window, cx) {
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
            if !self.commit_input(window, cx) {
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
        if !self.commit_input(window, cx) {
            cx.stop_propagation();
            return;
        }
        let index = self.catalog.selected;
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
            "escape" if window.is_fullscreen() => self.toggle_preview_screen(window),
            "escape" if self.preview => self.show_preview(false, cx),
            "escape" if !self.query.text.is_empty() => {
                self.query.text.clear();
                self.rebuild(None, false, cx);
            }
            "escape" => {
                self.selection.clear();
                self.sync_inputs(cx);
            }
            "f5" if once && self.preview => self.toggle_preview_screen(window),
            "p" | "n" if self.preview && !mods.shift && once => {
                let command = if key == "p" {
                    gif::Command::Toggle
                } else {
                    gif::Command::Step
                };
                self.gif_command(command, window, cx);
            }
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
            "delete" if once => {
                if let Some(item) = self.catalog.selected_asset(&self.selection) {
                    self.edit(Edit::Trash(item.removed == 0), cx);
                }
            }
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
    use storage::EditResult;

    #[test]
    fn only_background_is_available_in_comparisons_from_either_entry() {
        for report in [false, true] {
            assert!(review_allows_shortcut(true, true, report));
            assert!(!review_allows_shortcut(false, true, report));
        }
        for background in [false, true] {
            assert!(!review_allows_shortcut(background, false, true));
            assert!(review_allows_shortcut(background, false, false));
        }
    }

    #[test]
    fn a_note_belongs_to_one_asset_in_one_library_even_after_selection_or_scope_changes() {
        let mut catalog = Catalog {
            session: 4,
            visible: vec![7, 9],
            ..Default::default()
        };
        let owner = Some((4, 7));
        assert!(catalog.owns_note(&BTreeSet::from([7]), owner));
        assert!(!catalog.owns_note(&BTreeSet::new(), owner));
        assert!(!catalog.owns_note(&BTreeSet::from([7, 9]), owner));
        assert!(!catalog.owns_note(&BTreeSet::from([9]), owner));
        catalog.selected = 1;
        assert!(!catalog.owns_note(&BTreeSet::from([9]), owner));
        catalog.selected = 0;
        catalog.session += 1;
        assert!(!catalog.owns_note(&BTreeSet::from([7]), owner));
    }

    #[test]
    fn clearing_and_revisiting_a_scoped_filter_preserves_membership_search_and_sort() {
        let mut current = Query {
            folder: "folder".into(),
            text: "白鹭".into(),
            sort: Sort::Name,
            descending: false,
            has_tags: Some(false),
            ..Default::default()
        };
        let (mut back, mut forward) = (Vec::new(), Vec::new());
        let clear = current.without_media_filters();
        visit(&mut current, clear, &mut back);
        assert_eq!(current.has_tags, None);
        visit(&mut current, back.pop().unwrap(), &mut forward);
        assert_eq!(current.has_tags, Some(false));
        visit(&mut current, forward.pop().unwrap(), &mut back);
        assert_eq!(current.has_tags, None);
        assert_eq!(current.folder, "folder");
        assert_eq!(current.text, "白鹭");
        assert_eq!((current.sort, current.descending), (Sort::Name, false));
    }

    #[test]
    fn branch_history_keeps_scope_separate_from_local_tag_criteria() {
        let mut q = Query {
            tag_path: "旅行/山川".into(),
            text: "雪".into(),
            excluded_tags: vec!["人物".into()],
            sort: Sort::Name,
            ..Default::default()
        };
        let (mut back, mut forward) = (Vec::new(), Vec::new());
        let clear = q.without_media_filters();
        visit(&mut q, clear, &mut back);
        assert_eq!(q.tag_path, "旅行/山川");
        assert!(q.excluded_tags.is_empty());
        visit(&mut q, back.pop().unwrap(), &mut forward);
        assert_eq!(q.excluded_tags, ["人物"]);
        visit(&mut q, forward.pop().unwrap(), &mut back);
        assert_eq!(q.tag_path, "旅行/山川");
        assert_eq!(q.text, "雪");
        assert_eq!(q.sort, Sort::Name);
    }

    #[test]
    fn direct_and_saved_trash_actions_follow_the_selected_rows() {
        let (mut library, _temporary) = demo::open(&AtomicBool::new(false)).unwrap();
        library.apply(&[0, 1], Edit::Tags(Vec::new())).unwrap();
        library.apply(&[0, 1], Edit::Trash(true)).unwrap();
        let trash = Query {
            trash: true,
            has_tags: Some(false),
            ..Query::default()
        };
        let filters = library.filters_for_save(&trash).unwrap();
        let smart = library.save_smart("回收站未标记素材", filters).unwrap();
        let mut catalog = Catalog {
            library: Some(Library::reopen(&library.root).unwrap()),
            ..Default::default()
        };
        for query in [
            trash,
            Query {
                smart,
                ..Query::default()
            },
        ] {
            let ids = catalog.library().query(&query);
            assert_eq!(ids.len(), 2);
            let mut selection = ids.iter().copied().collect();
            catalog.replace_rows(ids.clone(), &mut selection, Some(ids[0]), true);
            assert!(catalog.selected_asset(&BTreeSet::new()).is_none());
            assert!(catalog.selected_asset(&BTreeSet::from([ids[1]])).is_none());
            let restore = catalog.selected_asset(&selection).unwrap().removed != 0;
            assert!(restore);
            catalog
                .library
                .as_mut()
                .unwrap()
                .apply(&ids, Edit::Trash(!restore))
                .unwrap();
            assert!(catalog.library().query(&query).is_empty());

            let live = catalog.library().query(&Query::default());
            catalog.replace_rows(live, &mut selection, Some(ids[0]), true);
            assert_eq!(selection.len(), 2);
            assert_eq!(catalog.selected_asset(&selection).unwrap().removed, 0);
            catalog.library.as_mut().unwrap().undo().unwrap();
        }
    }

    #[test]
    fn saving_in_untagged_does_not_redirect_the_click_to_the_next_row() {
        let (mut library, _temporary) = demo::open(&AtomicBool::new(false)).unwrap();
        library.apply(&[0, 1, 2], Edit::Tags(Vec::new())).unwrap();
        let mut counts = Some(library.counts());
        for (global, n) in [(true, 1), (true, 2), (false, 1), (false, 2)] {
            let filter = Query {
                untagged: global,
                has_tags: (!global).then_some(false),
                ..Query::default()
            };
            let mut catalog = Catalog {
                visible: library.query(&filter),
                ..Default::default()
            };
            let mut selected = catalog.visible[..n]
                .iter()
                .copied()
                .collect::<BTreeSet<_>>();
            let previous = catalog.current();
            let ids = selected.iter().copied().collect::<Vec<_>>();
            let edit = Edit::AddTags(vec!["北".to_owned()]);
            assert!(
                !library
                    .apply_and_refresh(&ids, edit, &filter, &mut counts)
                    .unwrap()
            );
            catalog.replace_rows(library.query(&filter), &mut selected, previous, true);
            assert_eq!(selected.len(), 1);
            assert!(!ids.contains(&catalog.current().unwrap()));
            assert_eq!(
                Commit::after_edit(EditResult::Applied(ids), previous, &catalog, &selected),
                Commit::SelectionChanged
            );
            assert_eq!(library.undo_len(), n);
            library.undo().unwrap();
            counts = Some(library.counts());
        }
    }

    #[test]
    fn drafts_require_the_same_cursor_and_all_targets_even_when_counts_match() {
        let mut catalog = Catalog {
            visible: vec![10, 20, 30],
            ..Default::default()
        };
        let mut selected = BTreeSet::from([10, 20]);
        let saved = |c: &Catalog, s: &BTreeSet<usize>| {
            Commit::after_edit(EditResult::Applied(vec![10, 20]), Some(10), c, s)
        };
        // A sort changed both indices, but neither the target nor the cursor.
        catalog.replace_rows(vec![30, 20, 10], &mut selected, Some(10), true);
        assert_eq!(saved(&catalog, &selected), Commit::Ready);
        assert_eq!(
            saved(&catalog, &BTreeSet::from([10, 30])),
            Commit::SelectionChanged
        );
        assert_eq!(
            saved(&catalog, &BTreeSet::from([10])),
            Commit::SelectionChanged
        );
        catalog.selected = 1;
        assert_eq!(saved(&catalog, &selected), Commit::SelectionChanged);
        catalog.replace_rows(Vec::new(), &mut selected, Some(20), true);
        assert_eq!(saved(&catalog, &selected), Commit::SelectionChanged);
    }

    #[test]
    fn a_pending_checkpoint_or_failed_save_stops_even_an_unchanged_selection() {
        let catalog = Catalog {
            visible: vec![4],
            ..Default::default()
        };
        let selected = BTreeSet::from([4]);
        let result = |edit| Commit::after_edit(edit, Some(4), &catalog, &selected);
        assert_eq!(result(EditResult::Pending), Commit::Pending);
        assert_eq!(result(EditResult::Failed), Commit::Failed);
        assert_eq!(result(EditResult::Applied(vec![4])), Commit::Ready);
    }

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
