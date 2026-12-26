// SPDX-License-Identifier: AGPL-3.0-only
//! The tag union belongs to one modal and one immutable selection snapshot.
//! Closing it drops the search field, list, and any remaining counting work.
use super::*;
use gpui::{EntityId, Focusable, ScrollStrategy, Subscription, Task, UniformListScrollHandle};
use model::{Checklist, Counter, Targets};

mod model;
#[cfg(test)]
mod tests;
mod view;

pub(in crate::app) struct TagBatch {
    targets: Targets,
    list: Checklist,
    scroll: UniformListScrollHandle,
    search: Entity<Input>,
    review: FocusHandle,
    cancel: FocusHandle,
    confirm: FocusHandle,
    loading: bool,
    _input: Subscription,
    _count: Task<()>,
}

impl TagBatch {
    fn new(targets: Targets, window: &mut Window, cx: &mut Context<Viewer>) -> Self {
        let search = cx.new(|cx| Input::new("", "搜索所选素材的标签…", cx));
        let input = cx.subscribe_in(&search, window, Viewer::tag_batch_input);
        let token = search.entity_id();
        let executor = cx.background_executor().clone();
        let count = cx.spawn(async move |weak, cx| {
            // Borrow the catalog in bounded slices. Do not clone all metadata
            // or hold the UI thread for the entire selection.
            let mut counter = Counter::default();
            let mut position = 0;
            loop {
                let Ok(Some(done)) = weak.update(cx, |s, _| {
                    let batch = s.popup.as_ref()?.tag_batch.as_ref()?;
                    if batch.search.entity_id() != token
                        || batch.targets.session != s.catalog.session
                    {
                        return None;
                    }
                    let lib = s.catalog.library.as_ref()?;
                    let mut budget = 4096_usize;
                    for &id in &batch.targets.ids[position..] {
                        let tags = &lib.assets.get(id)?.tags;
                        counter.add(id, tags);
                        position += 1;
                        budget = budget.saturating_sub(1 + tags.len());
                        if budget == 0 {
                            break;
                        }
                    }
                    Some(position == batch.targets.ids.len())
                }) else {
                    return;
                };
                if done {
                    break;
                }
                executor.timer(Duration::from_millis(1)).await;
            }
            let rows = executor.spawn(async move { counter.finish() }).await;
            let _ = weak.update(cx, |s, cx| {
                if let Some(batch) = s.tag_batch_mut(token) {
                    batch.loading = false;
                    batch.list.tags = rows;
                    batch.list.filter(batch.search.read(cx).text());
                    cx.notify();
                }
            });
        });
        search.update(cx, |field, cx| field.focus(window, cx));
        Self {
            targets,
            list: Checklist::default(),
            scroll: UniformListScrollHandle::new(),
            search,
            review: cx.focus_handle(),
            cancel: cx.focus_handle(),
            confirm: cx.focus_handle(),
            loading: true,
            _input: input,
            _count: count,
        }
    }

    fn reveal(&self) {
        if !self.list.visible.is_empty() {
            self.scroll
                .scroll_to_item(self.list.cursor, ScrollStrategy::Nearest);
        }
    }

    fn toggle(&mut self, position: usize) {
        self.list.toggle(position);
        self.reveal();
    }

    fn review_checked(&mut self, window: &mut Window, cx: &mut Context<Viewer>) {
        self.search.update(cx, |field, cx| {
            field.set_text("", cx);
            field.focus(window, cx);
        });
        self.list.review();
        self.reveal();
        cx.notify();
    }

    fn cycle(&self, back: bool, window: &mut Window, cx: &mut App) {
        let search = self.search.read(cx).focus_handle(cx);
        let mut order = vec![&search];
        if self.list.reviewing || !self.list.checked.is_empty() {
            order.push(&self.review);
        }
        order.push(&self.cancel);
        if !self.list.checked.is_empty() {
            order.push(&self.confirm);
        }
        let current = order.iter().position(|f| f.is_focused(window)).unwrap_or(0);
        let delta = if back { order.len() - 1 } else { 1 };
        order[(current + delta) % order.len()].focus(window, cx);
    }
}

impl Viewer {
    pub(in crate::app) fn open_tag_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.len() < 2 || self.catalog.selected_asset(&self.selection).is_none() {
            return self.message("请先选择至少两项素材。", cx);
        }
        let targets = Targets {
            session: self.catalog.session,
            current: self.catalog.current(),
            ids: self.selected_ids(),
        };
        self.show_menu(Menu::RemoveTags, Point::default(), window, cx);
        if let Some(popup) = self.popup.as_mut() {
            popup.tag_batch = Some(Box::new(TagBatch::new(targets, window, cx)));
        }
    }

    fn tag_batch_mut(&mut self, token: EntityId) -> Option<&mut TagBatch> {
        self.popup
            .as_mut()?
            .tag_batch
            .as_deref_mut()
            .filter(|batch| batch.search.entity_id() == token)
    }

    fn tag_batch_input(
        &mut self,
        input: &Entity<Input>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(batch) = self.tag_batch_mut(input.entity_id()) else {
            return;
        };
        match event {
            InputEvent::Change => {
                batch.list.filter(input.read(cx).text());
                batch.reveal();
            }
            // Enter while searching only checks a row. Writing requires a
            // separate, explicit click or keyboard activation of the button.
            InputEvent::Submit => batch.toggle(batch.list.cursor),
            InputEvent::Cancel => {
                self.popup = None;
                self.focus.focus(window, cx);
            }
            InputEvent::Blur => return,
        }
        cx.notify();
    }

    pub(in crate::app) fn tag_batch_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(batch) = self.popup.as_mut().and_then(|p| p.tag_batch.as_mut()) else {
            return;
        };
        let mods = event.keystroke.modifiers;
        if mods.alt || mods.platform || batch.search.read(cx).composing() {
            return;
        }
        match event.keystroke.key.as_str() {
            "f" if mods.control => batch.search.update(cx, |field, cx| {
                field.focus(window, cx);
                field.select_all(cx);
            }),
            _ if mods.control => return,
            "tab" => batch.cycle(mods.shift, window, cx),
            "up" | "down" | "pageup" | "pagedown" => {
                let step = match event.keystroke.key.as_str() {
                    "up" => -1,
                    "down" => 1,
                    "pageup" => -6,
                    _ => 6,
                };
                batch.search.update(cx, |field, cx| field.focus(window, cx));
                batch.list.move_by(step);
                batch.reveal();
            }
            "escape" if !event.is_held => {
                self.popup = None;
                self.focus.focus(window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn confirm_tag_batch(
        &mut self,
        token: EntityId,
        revision: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(batch) = self.tag_batch_mut(token) else {
            return;
        };
        if revision != batch.list.revision || batch.search.read(cx).composing() {
            return;
        }
        // Expose every hidden check before allowing the final action.
        if batch.list.hidden > 0 {
            return batch.review_checked(window, cx);
        }
        let Some(edit) = batch.list.removal() else {
            return;
        };
        let count = batch.list.checked.len();
        let Some(batch) = self.popup.take().and_then(|p| p.tag_batch) else {
            return;
        };
        self.focus.focus(window, cx);
        cx.notify();
        if self.work.is_some() || !batch.targets.matches(&self.catalog, &self.selection) {
            return self.message("所选素材已变，请重新选择要移除的标签。", cx);
        }
        if matches!(
            self.save_ids(batch.targets.ids, edit, cx),
            storage::EditResult::Applied(_)
        ) {
            self.message(format!("已移除 {count} 个标签，可按 Ctrl+Z 撤销。"), cx);
        }
    }
}
