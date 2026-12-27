// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{Role, SharedString, uniform_list};
use std::ops::Range;

// A second click may land on the next tag or folder after reflow. Committing another
// editor can also change the selected asset before the button action runs.
fn can_remove_entry(
    id: usize,
    current: Option<usize>,
    selected: &BTreeSet<usize>,
    clicks: usize,
) -> bool {
    clicks <= 1 && current == Some(id) && selected.len() == 1 && selected.contains(&id)
}

impl Viewer {
    fn tag_chip(&self, id: usize, i: usize, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tag = SharedString::from(self.catalog.asset(id).tags[i].clone());
        let remove = tag.clone();
        let session = self.catalog.session;
        // Only the trailing button is actionable. Long labels yield to its fixed hit area.
        div()
            .flex()
            .flex_none()
            .items_center()
            .max_w(px(width - 16.))
            .h(px(24.))
            .rounded(px(5.))
            .pl(px(6.))
            .text_color(rgb(t.accent))
            .bg(rgb(t.active))
            .child(
                div()
                    .id(("tag-label", i))
                    .role(Role::Label)
                    .aria_value(tag.clone())
                    .min_w_0()
                    .max_w(px(width - 46.))
                    .truncate()
                    .workspace_tip(self, tag.clone())
                    .child(tag.clone()),
            )
            .child(
                self.button_base(
                    ("remove-tag", i),
                    format!("移除标签 {tag}"),
                    cx,
                    move |s, e, _, cx| {
                        if s.catalog.session == session
                            && can_remove_entry(
                                id,
                                s.catalog.current(),
                                &s.selection,
                                e.click_count(),
                            )
                        {
                            s.edit(
                                Edit::RemoveTagAt {
                                    index: i,
                                    expected: remove.to_string(),
                                },
                                cx,
                            );
                        }
                    },
                )
                .size(px(24.))
                .rounded(px(5.))
                .workspace_tip(self, format!("仅移除此项「{tag}」"))
                .hover(move |d| d.bg(rgba((t.accent << 8) | 0x22)))
                .active(move |d| d.bg(rgb(t.edge)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon("close", 12., t.accent)),
            )
    }

    fn recommended_tags(&mut self, cx: &App) -> &[SharedString] {
        let input = self.field(Field::Tags);
        self.tag_suggestions.list(
            &self.counts.as_ref().expect("active library").tags,
            self.selection
                .iter()
                .map(|&id| self.catalog.asset(id).tags.as_slice()),
            input.read(cx).text(),
        )
    }

    fn complete_tag(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.field(Field::Tags);
        let text = input.read(cx).text();
        let start = text.len() - suggestions::fragment(text).len();
        input.update(cx, |field, cx| {
            field.complete_suffix(start, &format!("{name}，"), window, cx);
        });
    }

    fn completion_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let input = self.field(Field::Tags);
        let field = input.read(cx);
        if key.key == "right"
            && !event.is_held
            && key.modifiers == Default::default()
            && self.work.is_none()
            && self.draft == Some(Field::Tags)
            && field.is_focused(window)
            && field.at_end()
            && !suggestions::fragment(field.text()).is_empty()
            && let Some(name) = self.recommended_tags(cx).first().cloned()
        {
            cx.stop_propagation();
            window.prevent_default();
            self.complete_tag(&name, window, cx);
        }
    }

    // button_base commits open editors. While completing a tag the draft must
    // stay focused and editable, even when the active filter depends on tags.
    fn suggestion_click(
        &mut self,
        name: &str,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.work.is_some()
            || self.selection.is_empty()
            || event.click_count() > 1
            || self.stale_press && matches!(event, ClickEvent::Mouse(_))
        {
            return;
        }
        let input = self.field(Field::Tags);
        let field = input.read(cx);
        if field.composing() {
            return;
        }
        if self.draft == Some(Field::Tags) && !field.text().is_empty() {
            if field.is_focused(window)
                && field.at_end()
                && self
                    .recommended_tags(cx)
                    .iter()
                    .any(|tag| tag.as_ref() == name)
            {
                self.complete_tag(name, window, cx);
            }
        } else if self.prepare_click(event, window, cx) {
            self.focus.focus(window, cx);
            self.popup = None;
            self.edit(Edit::AddTags(vec![name.to_owned()]), cx);
        }
    }

    pub(super) fn tags(
        &mut self,
        id: usize,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        const SHOWN: usize = 6;
        let t = self.theme;
        let row = self.catalog.asset(id);
        let selected = self.selection.len();
        let single = selected == 1;
        let count = if single { row.tags.len() } else { 0 };
        let expanded = count > SHOWN && self.expanded_tags;
        let input = self.field(Field::Tags);
        let focused = input.read(cx).is_focused(window);
        let mut heading = self.label(if single { "标签" } else { "批量标签" });
        if count > SHOWN {
            let label = if expanded {
                "收起".to_owned()
            } else {
                format!("查看全部 {count}")
            };
            heading = heading.child(
                self.button("show-all-tags", label.clone(), cx, |s, _, _, _| {
                    s.expanded_tags = !s.expanded_tags;
                })
                .aria_expanded(expanded)
                .workspace_tip(
                    self,
                    if expanded {
                        "收起标签"
                    } else {
                        "滚动查看全部标签"
                    },
                )
                .text_color(rgb(t.accent))
                .px(px(4.))
                .h(px(24.))
                .child(label),
            );
        } else if !focused {
            heading = heading.child(
                self.button("focus-tags", "编辑标签", cx, |s, _, window, cx| {
                    s.focus_input(Field::Tags, window, cx);
                })
                .size(px(24.))
                .aria_keyshortcuts("T")
                .workspace_tip(self, "添加标签    T")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(17.))
                        .rounded(px(4.))
                        .bg(rgb(t.soft))
                        .text_color(rgb(t.muted))
                        .child("T"),
                ),
            );
        }
        let field = input.read(cx);
        let draft = self.draft == Some(Field::Tags) && !field.text().is_empty();
        let paused = draft && !field.at_end();
        let keyboard =
            draft && focused && !paused && !suggestions::fragment(field.text()).is_empty();
        let session = self.catalog.session;
        let action = if draft {
            "补全标签"
        } else {
            "添加标签"
        };
        let composing = field.composing();
        let names = if composing {
            Vec::new()
        } else {
            self.recommended_tags(cx).to_vec()
        };
        let suggestions = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let chip = div()
                    .id(("suggest", i))
                    .flex()
                    .items_center()
                    .justify_center()
                    .capture_any_mouse_down(cx.listener(Self::begin_press))
                    .min_w_0()
                    .max_w(px(width - 2.))
                    .overflow_hidden()
                    .gap(px(3.))
                    .px(px(5.))
                    .h(px(24.))
                    .rounded(px(5.))
                    .text_color(rgb(t.muted))
                    .text_size(px(12.))
                    .child(icon(
                        if paused { "tag" } else { "larger" },
                        11.,
                        if paused { t.muted } else { t.accent },
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .max_w(px(width - 30.))
                            .truncate()
                            .child(name.clone()),
                    );
                // Keep chip positions stable and prevent a click from committing
                // the draft while its caret is away from the last token.
                if paused {
                    let tip = format!("按 End 移到末尾后可补全「{name}」");
                    return chip
                        .role(Role::Label)
                        .aria_label(tip.clone())
                        .workspace_tip(self, tip);
                }
                let tag = name.clone();
                chip.role(Role::Button)
                    .aria_label(format!("{action} {name}"))
                    .when(i == 0 && keyboard, |d| {
                        d.aria_keyshortcuts("ArrowRight")
                            .text_color(rgb(t.accent))
                            .bg(rgb(t.active))
                    })
                    .workspace_tip(
                        self,
                        if !single && !draft {
                            format!("为所选 {selected} 项添加「{name}」")
                        } else {
                            format!("{action}「{name}」")
                        },
                    )
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)).text_color(rgb(t.ink)))
                    .active(move |d| d.bg(rgb(t.active)))
                    .on_click(cx.listener(move |s, event: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        if s.catalog.session == session && s.catalog.current() == Some(id) {
                            s.suggestion_click(&tag, event, window, cx);
                        }
                    }))
            })
            .collect::<Vec<_>>();
        if (paused || keyboard) && !suggestions.is_empty() {
            let hint = if paused {
                "End 到末尾"
            } else if width < 210. && (!single || count > SHOWN) {
                "→ 补全"
            } else {
                "→ 补全首项"
            };
            heading = heading.child(
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .text_color(rgb(t.muted))
                    .child(hint),
            );
        }
        if !single {
            // Keep this last so focusing the editor or showing a completion
            // hint never shifts the removal button under the pointer.
            heading = heading.child(
                self.button(
                    "batch-tags",
                    "批量移除标签",
                    cx,
                    |s, _, window, cx| {
                        s.open_tag_batch(window, cx);
                    },
                )
                .aria_keyshortcuts("Control+Shift+T")
                .workspace_tip(
                    self,
                    format!("从所选 {selected} 项批量移除标签    Ctrl+Shift+T"),
                )
                .h(px(28.))
                .px(px(4.))
                .gap(px(4.))
                .text_color(rgb(t.accent))
                .child(icon("smaller", 13., t.accent))
                .child("移除…"),
            );
        }
        div()
            .text_size(px(12.))
            .when(focused, scroll::focus_clearance)
            .child(heading)
            .child(
                div()
                    .px(px(6.))
                    .when(count > 0, |d| d.pt(px(6.)))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(if focused || self.draft == Some(Field::Tags) {
                        t.accent
                    } else {
                        t.line
                    }))
                    .bg(rgb(t.bg))
                    .when(expanded, |d| {
                        d.child(
                            uniform_list(
                                ("asset-tags", id),
                                count,
                                cx.processor(move |s, range: Range<usize>, _, cx| {
                                    range
                                        .map(|i| {
                                            div()
                                                .flex()
                                                .items_center()
                                                .h(px(29.))
                                                .child(s.tag_chip(id, i, width, cx))
                                        })
                                        .collect()
                                }),
                            )
                            .h(px(87.))
                            .w_full(),
                        )
                    })
                    .when(!expanded && count > 0, |d| {
                        d.child(
                            div()
                                .id(("existing-tags", id))
                                .max_h(px(88.))
                                .overflow_y_scroll()
                                .flex()
                                .flex_wrap()
                                .gap(px(4.))
                                .children(
                                    (0..count.min(SHOWN)).map(|i| self.tag_chip(id, i, width, cx)),
                                ),
                        )
                    })
                    .child(
                        div()
                            .text_color(rgb(t.ink))
                            .capture_key_down(cx.listener(Self::completion_key))
                            .child(input),
                    ),
            )
            // Keep controls below the editor still as the query changes
            // between two, one and zero rows. Collapse again on blur.
            .when(focused || !suggestions.is_empty(), |d| {
                let hint = self
                    .tag_suggestions
                    .draft_hint
                    .filter(|_| focused && draft && !composing && suggestions.is_empty());
                d.child(
                    div()
                        .id(("suggested-tags", id))
                        .track_scroll(&self.tag_suggestions.scroll)
                        .flex()
                        .mt(px(4.))
                        .max_h(px(52.))
                        .when(focused, |d| d.h(px(52.)))
                        .overflow_y_scroll()
                        .flex_wrap()
                        .content_start()
                        .gap(px(4.))
                        .children(suggestions)
                        .when_some(hint, |d, text| {
                            d.child(
                                div()
                                    .h(px(24.))
                                    .flex()
                                    .items_center()
                                    .text_color(rgb(t.muted))
                                    .child(text),
                            )
                        }),
                )
            })
    }

    fn assigned_folder(&self, id: usize, i: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let row = div().flex().items_center().w_full().h(px(28.)).gap(px(4.));
        let Some(key) = self.catalog.asset(id).folders.get(i) else {
            return row;
        };
        let Some(label) = self.assignments.label(&self.catalog, key) else {
            return row;
        };
        let key = key.clone();
        let remove = key.clone();
        let session = self.catalog.session;
        let remove_label = format!("移出文件夹 {}", label.full);
        row.child(
            self.button(
                ("open-assigned", label.index),
                format!("查看文件夹 {}", label.full),
                cx,
                move |s, _, _, cx| {
                    s.browse(|q| q.folder = key.clone(), cx);
                },
            )
            .min_w_0()
            .flex_1()
            .h(px(26.))
            .gap(px(6.))
            .workspace_tip(self, label.full)
            .child(icon("folder-line", 15., t.muted))
            .child(div().flex_1().min_w_0().truncate().child(label.name))
            .when_some(label.hint, |d, hint| {
                d.child(
                    div()
                        .max_w(px(76.))
                        .min_w_0()
                        .text_color(rgb(t.muted))
                        .truncate()
                        .child(hint),
                )
            }),
        )
        .child(
            self.button(
                ("unfile", label.index),
                remove_label.clone(),
                cx,
                move |s, e, _, cx| {
                    if s.catalog.session == session
                        && can_remove_entry(id, s.catalog.current(), &s.selection, e.click_count())
                        && s.catalog.asset(id).folders.get(i) == Some(&remove)
                    {
                        s.edit(Edit::RemoveFolder(remove.clone()), cx);
                    }
                },
            )
            .size(px(24.))
            .workspace_tip(self, remove_label)
            .child(icon("close", 12., t.muted)),
        )
    }

    pub(super) fn folders(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let selected = self.selection.len();
        let count = if selected == 1 {
            self.catalog.asset(id).folders.len()
        } else {
            0
        };
        div()
            .text_size(px(12.))
            .mt(px(8.))
            .child(
                self.button("assign", "加入文件夹", cx, |s, e, w, cx| {
                    s.show_menu(Menu::Assign, e.position(), w, cx)
                })
                .h(px(28.))
                .w_full()
                .gap(px(4.))
                .pr(px(4.))
                .aria_expanded(self.menu_open(Menu::Assign))
                .workspace_tip(self, format!("将所选 {selected} 项加入文件夹"))
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(t.muted))
                        .child("文件夹"),
                )
                .child(icon("larger", 13., t.accent))
                .child(div().text_color(rgb(t.accent)).child(if selected == 1 {
                    "添加"
                } else {
                    "批量添加"
                })),
            )
            .when(count > 4, |d| {
                d.child(
                    uniform_list(
                        ("asset-folders", id),
                        count,
                        cx.processor(move |s, range: Range<usize>, _, cx| {
                            range.map(|i| s.assigned_folder(id, i, cx)).collect()
                        }),
                    )
                    .w_full()
                    .h(px(112.)),
                )
            })
            .when(count <= 4, |d| {
                d.children((0..count).map(|i| self.assigned_folder(id, i, cx)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{BTreeSet, can_remove_entry};

    #[test]
    fn double_click_and_selection_changes_cannot_remove_a_second_tag() {
        let selected = BTreeSet::from([3]);
        assert!(can_remove_entry(3, Some(3), &selected, 1));
        assert!(!can_remove_entry(3, Some(3), &selected, 2));
        assert!(!can_remove_entry(3, Some(3), &selected, 3));
        assert!(!can_remove_entry(3, Some(4), &selected, 1));
        assert!(!can_remove_entry(3, Some(3), &BTreeSet::from([4]), 1));
        assert!(!can_remove_entry(3, Some(3), &BTreeSet::from([3, 4]), 1));
        assert!(!can_remove_entry(3, None, &BTreeSet::new(), 1));
    }
}
