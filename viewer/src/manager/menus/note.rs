// SPDX-License-Identifier: AGPL-3.0-only
//! Expand the existing note entity. Switching views must not commit a draft
//! or create a second editor with a different IME selection or undo history.
use super::*;
use crate::app::shell::WorkspaceTip;
use gpui::{Focusable, Role, Stateful};

impl Viewer {
    pub(in crate::app) fn open_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .fields
            .iter()
            .any(|f| f.read(cx).is_focused(window) && f.read(cx).composing())
        {
            return;
        }
        if self.draft != Some(Field::Note) && !self.commit_input(window, cx) {
            return;
        }
        if self.selection.len() != 1 || self.catalog.selected_asset(&self.selection).is_none() {
            self.message("请先选择一张素材", cx);
            return;
        }
        self.peeking = false;
        self.notice = None;
        let mut popup = Popup::new(Menu::Note, Point::default());
        popup.note_buttons = Some([cx.focus_handle(), cx.focus_handle()]);
        self.popup = Some(popup);
        self.field(Field::Note).update(cx, |input, cx| {
            input.expand_note(true, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(in crate::app) fn close_note(
        &mut self,
        save: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.menu_open(Menu::Note) {
            return;
        }
        let field = self.field(Field::Note);
        if field.read(cx).composing() {
            field.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        if save {
            if !self.commit_input(window, cx) && self.menu_open(Menu::Note) {
                return;
            }
        } else {
            self.draft = None;
            self.sync_inputs(cx);
        }
        self.popup = None;
        field.update(cx, |input, cx| input.expand_note(false, window, cx));
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(in crate::app) fn note_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some([cancel, save]) = self.popup.as_ref().and_then(|p| p.note_buttons.as_ref()) else {
            return;
        };
        let field = self.field(Field::Note);
        let input = field.read(cx);
        let mods = event.keystroke.modifiers;
        if input.composing() || mods.alt || mods.platform {
            return;
        }
        let save_focused = save.is_focused(window);
        match event.keystroke.key.as_str() {
            "tab" if !mods.control => {
                if !event.is_held {
                    tag_list::cycle(
                        &[&input.focus_handle(cx), cancel, save],
                        mods.shift,
                        window,
                        cx,
                    );
                    cx.notify();
                }
            }
            "escape" if !event.is_held => self.close_note(false, window, cx),
            "enter" if mods.control && !event.is_held => self.close_note(true, window, cx),
            "enter" | "space" if !event.is_held && (save_focused || cancel.is_focused(window)) => {
                self.close_note(save_focused, window, cx)
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(in crate::app) fn expand_note_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        div()
            .id("expand-note")
            .role(Role::Button)
            .aria_label("展开备注 Ctrl+M")
            .workspace_tip(self, "展开备注    Ctrl+M")
            .h(px(26.))
            .px(px(6.))
            .rounded(px(5.))
            .flex()
            .items_center()
            .gap(px(4.))
            .cursor_pointer()
            .text_color(rgb(t.accent))
            .hover(move |d| d.bg(rgb(t.hover)))
            .active(move |d| d.bg(rgb(t.active)))
            .capture_any_mouse_down(cx.listener(Self::begin_press))
            .on_click(cx.listener(|s, event: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if !s.stale_press || !matches!(event, ClickEvent::Mouse(_)) {
                    s.open_note(w, cx);
                }
            }))
            .child(icon("fit", 14., t.accent))
            .child("展开")
    }

    pub(super) fn note_panel(
        &self,
        height: f32,
        buttons: &[FocusHandle; 2],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let name = self
            .catalog
            .selected_asset(&self.selection)
            .map_or("", |a| a.entry.title.as_str());
        let button = |save: bool| {
            let focus = &buttons[usize::from(save)];
            let (label, text) = if save {
                ("保存备注 Ctrl+Enter", "保存")
            } else {
                ("取消编辑备注 Esc", "取消")
            };
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(label)
                .track_focus(focus)
                .h(px(32.))
                .px(px(16.))
                .rounded(px(6.))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .when_else(
                    save,
                    |d| d.bg(rgb(t.primary)).text_color(rgb(0xffffff)),
                    |d| d.border_1().border_color(rgb(t.edge)),
                )
                .when(focus.is_focused(window), |d| {
                    d.border_2().border_color(rgb(t.accent))
                })
                .hover(move |d| {
                    if save {
                        d.opacity(0.86)
                    } else {
                        d.bg(rgb(t.hover))
                    }
                })
                .active(|d| d.opacity(0.7))
                .on_click(cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    s.close_note(save, w, cx);
                }))
                .child(text)
        };
        div()
            .id("note-dialog")
            .role(Role::Dialog)
            .aria_label("编辑备注")
            .capture_any_mouse_down(cx.listener(Self::begin_press))
            .w_full()
            .h(px(height - 2.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .child("备注"),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_color(rgb(t.muted))
                            .child(name.to_owned()),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(t.accent))
                    .bg(rgb(t.bg))
                    .px(px(10.))
                    .py(px(4.))
                    .child(self.field(Field::Note)),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(rgb(t.muted))
                            .child("Enter 换行    Ctrl+Tab 制表符    Ctrl+Enter 保存    Esc 取消"),
                    )
                    .child(button(false))
                    .child(button(true)),
            )
    }
}
