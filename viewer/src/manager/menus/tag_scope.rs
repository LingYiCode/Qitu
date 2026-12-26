// SPDX-License-Identifier: AGPL-3.0-only
//! A temporary checklist. Only Apply can change the gallery or its history.
use super::*;
use gpui::{EntityId, Focusable, ScrollStrategy, Subscription, Task, UniformListScrollHandle};
use model::{Choice, Draft};
use std::collections::HashSet;

mod model;
#[cfg(test)]
mod tests;
mod view;

pub(in crate::app) struct TagScope {
    session: u64,
    draft: Draft,
    loading: bool,
    scroll: UniformListScrollHandle,
    search: Entity<Input>,
    review: FocusHandle,
    clear: FocusHandle,
    cancel: FocusHandle,
    apply: FocusHandle,
    _input: Subscription,
    _collect: Task<()>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Pick {
        row: usize,
        id: usize,
        choice: Choice,
    },
    Review,
    Clear,
    Apply,
}

impl TagScope {
    fn reveal(&self) {
        if !self.draft.visible.is_empty() {
            self.scroll
                .scroll_to_item(self.draft.cursor, ScrollStrategy::Nearest);
        }
    }

    fn cycle(&self, back: bool, w: &mut Window, cx: &mut App) {
        let search = self.search.read(cx).focus_handle(cx);
        let mut order = vec![&search];
        if self.draft.review || !self.draft.picked.is_empty() {
            order.push(&self.review);
        }
        if !self.draft.picked.is_empty() {
            order.push(&self.clear);
        }
        order.push(&self.cancel);
        if !self.loading {
            order.push(&self.apply);
        }
        tag_list::cycle(&order, back, w, cx);
    }
}

impl Viewer {
    pub(super) fn open_tag_scope(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_menu(Menu::TagScope, Point::default(), window, cx);
        let search = cx.new(|cx| Input::new("", "搜索当前范围内的标签…", cx));
        let input = cx.subscribe_in(&search, window, Self::tag_scope_input);
        let token = search.entity_id();
        let session = self.catalog.session;
        let mut ordered = (self.counts.is_some() && model::all_tags(&self.query)).then(Vec::new);
        let mut base = if ordered.is_none() {
            model::candidate_query(&self.query)
        } else {
            None
        };
        let required = self.query.required_tags.clone();
        let excluded = self.query.excluded_tags.clone();
        let executor = cx.background_executor().clone();
        let collect = cx.spawn(async move |weak, cx| {
            let mut names = HashSet::new();
            let mut position = 0;
            let mut ids = None;
            loop {
                let Ok(Some(done)) = weak.update(cx, |s, _| {
                    s.tag_scope(token)?;
                    let started = Instant::now();
                    let lib = s.catalog.library.as_ref()?;
                    if let Some(tags) = &mut ordered {
                        return Some(model::copy_counts(tags, &s.counts.as_ref()?.tags, started));
                    }
                    if let Some(q) = base.take() {
                        ids = Some(lib.query(&q));
                    }
                    let rows = ids.as_deref().unwrap_or(&s.catalog.visible);
                    let mut budget = 1024_usize;
                    for &id in rows.get(position..)? {
                        let tags = &lib.assets.get(id)?.tags;
                        for tag in tags {
                            if !names.contains(tag) {
                                names.insert(tag.clone());
                            }
                        }
                        position += 1;
                        budget = budget.saturating_sub(1 + tags.len());
                        if budget == 0 {
                            if started.elapsed() >= Duration::from_millis(5) {
                                break;
                            }
                            budget = 1024;
                        }
                    }
                    let done = position == rows.len();
                    // Most scopes finish in one pass without copying any IDs.
                    // If we yield, snapshot only the unvisited tail. The next
                    // slice never indexes into a different gallery result.
                    if !done && ids.is_none() {
                        ids = Some(rows.get(position..)?.to_vec());
                        position = 0;
                    }
                    Some(done)
                }) else {
                    let _ = weak.update(cx, |s, cx| {
                        if s.tag_scope(token).is_some() {
                            s.popup = None;
                            s.message("素材范围已变，请重新选择标签。", cx);
                        }
                    });
                    return;
                };
                if done {
                    break;
                }
                executor.timer(Duration::from_millis(1)).await;
            }
            drop(ids);
            let draft = executor
                .spawn(async move {
                    match ordered {
                        Some(tags) => Draft::from_sorted(tags, &required, &excluded),
                        None => Draft::new(names, &required, &excluded),
                    }
                })
                .await;
            let _ = weak.update(cx, |s, cx| {
                if let Some(scope) = s.tag_scope(token) {
                    scope.loading = false;
                    scope.draft = draft;
                    scope.draft.filter(scope.search.read(cx).text());
                    cx.notify();
                }
            });
        });
        search.update(cx, |field, cx| field.focus(window, cx));
        if let Some(popup) = &mut self.popup {
            popup.tag_scope = Some(Box::new(TagScope {
                session,
                draft: Draft::default(),
                loading: true,
                search,
                review: cx.focus_handle(),
                clear: cx.focus_handle(),
                cancel: cx.focus_handle(),
                apply: cx.focus_handle(),
                scroll: UniformListScrollHandle::new(),
                _input: input,
                _collect: collect,
            }));
        }
    }

    fn tag_scope(&mut self, token: EntityId) -> Option<&mut TagScope> {
        let scope = self.popup.as_mut()?.tag_scope.as_deref_mut()?;
        (scope.search.entity_id() == token && scope.session == self.catalog.session)
            .then_some(scope)
    }

    fn tag_scope_input(
        &mut self,
        input: &Entity<Input>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(scope) = self.tag_scope(input.entity_id()) else {
            return;
        };
        match event {
            InputEvent::Change => {
                scope.draft.filter(input.read(cx).text());
                scope.reveal();
            }
            InputEvent::Submit => {
                scope.draft.toggle(scope.draft.cursor, Choice::Require);
                scope.reveal();
            }
            InputEvent::Cancel => {
                self.popup = None;
                self.focus.focus(window, cx);
            }
            InputEvent::Blur => return,
        }
        cx.notify();
    }

    fn tag_scope_action(
        &mut self,
        token: EntityId,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(scope) = self.tag_scope(token) else {
            return;
        };
        if scope.loading || scope.search.read(cx).composing() {
            return;
        }
        match action {
            Action::Apply => {
                let Some(scope) = self.popup.take().and_then(|p| p.tag_scope) else {
                    return;
                };
                self.focus.focus(w, cx);
                if let Some(next) = scope.draft.updated(&self.query) {
                    self.change_query(next, cx);
                }
                cx.notify();
                return;
            }
            Action::Pick { row, id, choice } => {
                if scope.draft.visible.get(row) != Some(&id) {
                    return;
                }
                scope.draft.toggle(row, choice);
            }
            Action::Review | Action::Clear => {
                scope.search.update(cx, |field, cx| field.set_text("", cx));
                if action == Action::Clear {
                    scope.draft.picked.clear();
                    scope.draft.filter("");
                } else {
                    scope.draft.toggle_review();
                }
            }
        }
        scope.search.update(cx, |field, cx| field.focus(w, cx));
        scope.reveal();
        cx.notify();
    }

    pub(in crate::app) fn tag_scope_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(scope) = self.popup.as_mut().and_then(|p| p.tag_scope.as_mut()) else {
            return;
        };
        let mods = event.keystroke.modifiers;
        if mods.alt || mods.platform || scope.search.read(cx).composing() {
            return;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "f" if mods.control => scope.search.update(cx, |field, cx| {
                field.focus(window, cx);
                field.select_all(cx);
            }),
            "enter" if mods.control && !event.is_held => {
                let token = scope.search.entity_id();
                self.tag_scope_action(token, Action::Apply, window, cx);
            }
            _ if mods.control => return,
            "tab" => scope.cycle(mods.shift, window, cx),
            "up" | "down" | "pageup" | "pagedown" => {
                let step = match key {
                    "up" => -1,
                    "down" => 1,
                    "pageup" => -6,
                    _ => 6,
                };
                scope.search.update(cx, |field, cx| field.focus(window, cx));
                scope.draft.move_by(step);
                scope.reveal();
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
}
