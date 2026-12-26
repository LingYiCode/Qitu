// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{ElementId, Role, SharedString, Stateful, uniform_list};
use std::ops::Range;

impl TagScope {
    fn action(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        action: Action,
        cx: &mut Context<Viewer>,
    ) -> Stateful<Div> {
        let token = self.search.entity_id();
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .h(px(26.))
            .px(px(6.))
            .border_1()
            .border_color(rgba(0))
            .cursor_pointer()
            .capture_any_mouse_down(cx.listener(Viewer::begin_press))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if e.click_count() <= 1 && s.prepare_click(e, w, cx) {
                    s.tag_scope_action(token, action, w, cx);
                }
            }))
    }

    fn row(&self, row: usize, t: Theme, cx: &mut Context<Viewer>) -> Stateful<Div> {
        let list = &self.draft;
        let id = list.visible[row];
        let tag = &list.tags[id];
        let name = SharedString::from(tag.label().to_owned());
        let highlighted = row == list.cursor;
        let choices = [Choice::Require, Choice::Exclude].map(|choice| {
            let (key, label, shortcut, symbol, color) = match choice {
                Choice::Require => ("require", "包含", "Enter", "check", t.accent),
                Choice::Exclude => ("exclude", "排除", "Shift+Enter", "smaller", t.red),
            };
            let active = list.picked.get(&id) == Some(&choice);
            let help = if active {
                format!("取消{label}「{name}」")
            } else {
                format!("{label}「{name}」")
            };
            self.action(
                (key, id),
                format!("{label}标签 {name}"),
                Action::Pick { row, id, choice },
                cx,
            )
            .aria_toggled(active.into())
            .when(highlighted, |d| d.aria_keyshortcuts(shortcut))
            .tooltip(shell::tip(t, help))
            .w(px(72.))
            .gap(px(4.))
            .text_size(px(12.))
            .border_color(rgb(if active { color } else { t.edge }))
            .text_color(rgb(if active { color } else { t.ink }))
            .when(active, |d| d.bg(rgb(t.bar)).child(icon(symbol, 14., color)))
            .hover(move |d| d.bg(rgb(t.hover)))
            .active(move |d| d.bg(rgb(t.active)))
            .child(label)
        });
        div()
            .id(("tag-option", id))
            .role(Role::Group)
            .aria_label(name.clone())
            .aria_position_in_set(row + 1)
            .aria_size_of_set(list.visible.len())
            .when(highlighted, |d| {
                d.aria_active_descendant().bg(rgb(t.active))
            })
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .h(px(36.))
            .px(px(6.))
            .gap(px(6.))
            .rounded(px(5.))
            .child(
                div()
                    .id(("scope-label", id))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .tooltip(shell::tip(t, name.clone()))
                    .child(name.clone()),
            )
            .when(tag.missing, |d| {
                d.aria_description("当前范围内未找到此标签").child(
                    div()
                        .flex_none()
                        .text_color(rgb(t.muted))
                        .text_size(px(12.))
                        .child("未找到"),
                )
            })
            .children(choices)
    }

    fn rows(&self, t: Theme, cx: &mut Context<Viewer>) -> Div {
        if self.draft.visible.is_empty() {
            return tag_list::empty(
                t,
                if self.loading {
                    "正在读取当前范围内的标签…"
                } else if self.draft.tags.is_empty() {
                    "当前范围内没有标签"
                } else if self.draft.review {
                    "尚未选择标签"
                } else {
                    "没有匹配的标签"
                },
            );
        }
        let token = self.search.entity_id();
        let list = uniform_list(
            "tag-options",
            self.draft.visible.len(),
            cx.processor(move |s, range: Range<usize>, _, cx| {
                let t = s.theme;
                let Some(scope) = s.tag_scope(token) else {
                    return vec![];
                };
                range
                    .take_while(|&i| i < scope.draft.visible.len())
                    .map(|i| scope.row(i, t, cx))
                    .collect()
            }),
        );
        tag_list::rows(t, &self.scroll, list)
    }

    fn tools(&self, t: Theme, cx: &mut Context<Viewer>) -> Div {
        let count = self.draft.picked.len();
        let label = if self.draft.review {
            "查看全部标签".to_owned()
        } else {
            format!("只看已选 {count}")
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(36.))
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .child(
                div()
                    .flex_1()
                    .child(format!("标签  {}", self.draft.visible.len())),
            )
            .when(count > 0 || self.draft.review, |d| {
                d.child(
                    self.action("review-scope", label.clone(), Action::Review, cx)
                        .track_focus(&self.review)
                        .aria_toggled(self.draft.review.into())
                        .focus_visible(move |d| d.border_color(rgb(t.accent)))
                        .text_color(rgb(t.accent))
                        .hover(move |d| d.bg(rgb(t.hover)))
                        .child(label),
                )
            })
            .when(count > 0, |d| {
                d.child(
                    self.action("clear-scope", "清空标签条件", Action::Clear, cx)
                        .track_focus(&self.clear)
                        .focus_visible(move |d| d.border_color(rgb(t.accent)))
                        .text_color(rgb(t.accent))
                        .hover(move |d| d.bg(rgb(t.hover)))
                        .child("清空"),
                )
            })
    }

    pub(in crate::app::menus) fn panel(
        &self,
        height: f32,
        viewer: &Viewer,
        cx: &mut Context<Viewer>,
    ) -> Stateful<Div> {
        let t = viewer.theme;
        let token = self.search.entity_id();
        let description = if viewer.query.has_tags == Some(false) {
            "应用具体标签时会取消当前的「无标签」筛选。"
        } else {
            "标签按原文匹配。须包含全部指定标签，且不含任一排除标签。"
        };
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(32.))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(17.))
                    .child("按标签筛选"),
            )
            .child(viewer.tool("close", "关闭", false, cx, |_, _, _| {}));
        let search = div()
            .flex_none()
            .capture_key_down(cx.listener(move |s, event: &KeyDownEvent, w, cx| {
                let key = &event.keystroke;
                let mods = key.modifiers;
                if key.key == "enter"
                    && mods.shift
                    && !mods.control
                    && !mods.platform
                    && !mods.alt
                    && let Some(scope) = s.tag_scope(token)
                    && !scope.search.read(cx).composing()
                {
                    cx.stop_propagation();
                    w.prevent_default();
                    if !event.is_held {
                        scope.draft.toggle(scope.draft.cursor, Choice::Exclude);
                        scope.reveal();
                        cx.notify();
                    }
                }
            }))
            .child(self.search.clone());
        let footer = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .pt(px(12.))
            .border_t_1()
            .border_color(rgb(t.line))
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child("↑ ↓ 选择    Enter 包含    Shift+Enter 排除"),
            )
            .child(
                viewer
                    .button("cancel-tag-scope", "取消", cx, |_, _, _, _| {})
                    .track_focus(&self.cancel)
                    .h(px(32.))
                    .px(px(14.))
                    .border_1()
                    .border_color(rgba(0))
                    .focus_visible(move |d| d.border_color(rgb(t.accent)))
                    .bg(rgb(t.bar))
                    .child("取消"),
            )
            .when_else(
                self.loading,
                |d| d.child(div().px(px(15.)).text_color(rgb(t.muted)).child("应用")),
                |d| {
                    d.child(
                        self.action("apply-tag-scope", "应用标签筛选", Action::Apply, cx)
                            .track_focus(&self.apply)
                            .aria_keyshortcuts("Control+Enter")
                            .tooltip(shell::tip(t, "应用标签筛选    Ctrl+Enter"))
                            .focus_visible(move |d| d.border_color(rgb(t.ink)))
                            .h(px(32.))
                            .px(px(14.))
                            .bg(rgb(t.primary))
                            .text_color(rgb(0xffffff))
                            .hover(|d| d.opacity(0.9))
                            .active(|d| d.opacity(0.76))
                            .child("应用"),
                    )
                },
            );
        div()
            .id("tag-scope-dialog")
            .role(Role::Dialog)
            .aria_label("按标签筛选")
            .aria_description(description)
            .h(px(height - 2.))
            .w_full()
            .flex()
            .flex_col()
            .p(px(20.))
            .child(head)
            .child(
                div()
                    .flex_none()
                    .mt(px(4.))
                    .mb(px(12.))
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(description),
            )
            .child(search)
            .child(self.tools(t, cx))
            .child(self.rows(t, cx))
            .child(footer)
    }
}
