// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{ClipboardItem, Role};
use qitu_view::organizer::MediaSource;

impl Viewer {
    pub(in crate::app) fn line_editor(&self, field: Field) -> Div {
        let t = self.theme;
        div()
            .rounded(px(4.))
            .when(field != Field::Note, |d| d.h(px(34.)))
            .border_1()
            .border_color(rgb(if self.draft == Some(field) {
                t.accent
            } else {
                t.line
            }))
            .bg(rgb(t.bg))
            .px(px(8.))
            .text_color(rgb(t.ink))
            .child(self.field(field))
    }

    pub(in crate::app) fn color_strip(
        &self,
        id: usize,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let palette = &self.catalog.asset(id).colors;
        let radius = if compact { 2. } else { 4. };
        let chips = palette.iter().take(8).enumerate().filter_map(|(i, value)| {
            let color = u32::from_str_radix(value.trim_start_matches('#'), 16).ok()?;
            let shade = gpui::SharedString::from(value.to_string());
            let copy = shade.clone();
            Some(
                div()
                    .id(("color", i))
                    .role(Role::Button)
                    .aria_label(shade.clone())
                    .when(!compact, |d| {
                        d.aria_description("单击复制颜色，右键按颜色筛选")
                    })
                    .flex_1()
                    .h_full()
                    .bg(rgb(color))
                    .when(i == 0, |d| d.rounded_l(px(radius)))
                    .when(i + 1 == palette.len().min(8), |d| d.rounded_r(px(radius)))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.78))
                    .active(|s| s.opacity(0.6))
                    .workspace_tip(self, format!("{value}   单击复制，右键筛选"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.to_string()));
                        s.message(format!("已复制 {copy}"), cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            if s.commit_input(w, cx) {
                                s.focus.focus(w, cx);
                                s.browse(|q| q.color = shade.to_string(), cx);
                            }
                        }),
                    ),
            )
        });
        div()
            .flex_none()
            .w_full()
            .when(compact, |d| d.h(px(crate::layout::PALETTE)).pt(px(4.)))
            .when(!compact, |d| d.h(px(24.)))
            .child(
                div()
                    .id((
                        if compact {
                            "mini-colors"
                        } else {
                            "inspector-colors"
                        },
                        id,
                    ))
                    .size_full()
                    .flex()
                    .rounded(px(radius))
                    .overflow_hidden()
                    .children(chips),
            )
    }

    pub(super) fn palette(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        div()
            .child(
                self.label("主色调").child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(t.muted))
                        .child("单击复制，右键筛选"),
                ),
            )
            .child(self.color_strip(id, false, cx))
    }

    pub(super) fn title_editor(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let title = self.field(Field::Title);
        let focused = title.read(cx).is_focused(window);
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .h(px(34.))
            .mt(px(4.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .border_b_1()
                    .border_color(rgba(0))
                    .when(focused, |d| d.border_color(rgb(t.accent)))
                    .child(title),
            )
            .child(
                self.button("edit-title", "重命名素材", cx, |s, _, window, cx| {
                    s.focus_input(Field::Title, window, cx);
                    s.field(Field::Title)
                        .update(cx, |input, cx| input.select_all(cx));
                })
                .size(px(26.))
                .aria_keyshortcuts("F2")
                .workspace_tip(self, "重命名    F2")
                .child(icon(
                    "edit",
                    15.,
                    if focused { t.accent } else { t.muted },
                )),
            )
    }

    pub(super) fn property_editor(
        &self,
        id: usize,
        field: Field,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let item = self.catalog.asset(id);
        let focused = self.field(field).read(cx).is_focused(window);
        let (label, copy, visible) = if field == Field::Source {
            ("来源", "复制来源", !item.source.is_empty())
        } else {
            ("备注", "复制备注", !item.note.is_empty())
        };
        div()
            .when(focused, scroll::focus_clearance)
            .child(
                self.label(label)
                    .when(visible, |d| {
                        d.child(
                            self.button(copy, copy, cx, move |s, _, _, cx| {
                                let a = s.catalog.asset(id);
                                let value = if field == Field::Source {
                                    &a.source
                                } else {
                                    &a.note
                                };
                                cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                                s.message(format!("已{copy}"), cx);
                            })
                            .size(px(24.))
                            .workspace_tip(self, copy)
                            .child(icon("copy", 14., t.muted)),
                        )
                    })
                    .when(field == Field::Note, |d| {
                        d.child(self.expand_note_button(cx).aria_keyshortcuts("Control+M"))
                    }),
            )
            .when_else(
                field == Field::Note && self.menu_open(Menu::Note),
                |d| {
                    d.child(
                        div()
                            .h(px(self.field(Field::Note).read(cx).compact_height()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .bg(rgb(t.bg))
                            .text_color(rgb(t.muted))
                            .child("正在编辑备注"),
                    )
                },
                |d| {
                    d.child(
                        self.line_editor(field)
                            .rounded(px(6.))
                            .when(focused, |d| d.border_color(rgb(t.accent))),
                    )
                },
            )
    }

    pub(super) fn annotations_list(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let mut d = div();
        if self.catalog.entry(id).thumbnail_only() {
            return d;
        }
        let marks = self
            .catalog
            .asset(id)
            .marks
            .iter()
            .filter(|m| m["kind"] == "area");
        let count = marks.clone().count();
        if count > 0 {
            d = d.child(self.label("区域标注").child(count.to_string()));
        }
        for (i, mark) in marks.take(8).enumerate() {
            let Some(key) = mark["id"].as_str().map(str::to_owned) else {
                continue;
            };
            let note = mark["text"].as_str().unwrap_or("区域标注").to_owned();
            d = d.child(
                self.button(("annotation", i), note.clone(), cx, move |s, _, _, cx| {
                    s.reveal_annotation(id, &key, cx)
                })
                .w_full()
                .h(px(28.))
                .gap(px(6.))
                .px(px(4.))
                .child(icon("find", 15., t.accent))
                .child(div().flex_1().min_w_0().truncate().child(note)),
            );
        }
        d
    }

    pub(super) fn file_info(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let asset = self.catalog.asset(id);
        let dimensions = format!("{} × {}", asset.entry.width, asset.entry.height);
        let record = |title: &'static str, value: String, cx: &mut Context<Self>| {
            let label = format!("复制{title}");
            let copy = value.clone();
            self.button(title, label.clone(), cx, move |s, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                s.message(format!("已复制{title}"), cx);
            })
            .h(px(24.))
            .w_full()
            .gap(px(6.))
            .workspace_tip(self, label)
            .child(div().text_color(rgb(t.muted)).child(title))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_right()
                    .truncate()
                    .child(value),
            )
        };
        div()
            .mt(px(12.))
            .pb(px(12.))
            .border_t_1()
            .border_color(rgb(t.line))
            .text_size(px(12.))
            .child(
                self.label("文件信息").child(
                    self.button(
                        "copy-file-path",
                        "复制文件路径",
                        cx,
                        move |s, _, _, cx| {
                            let (path, _) = s.catalog.entry(id).paths();
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                path.to_string_lossy().into_owned(),
                            ));
                            s.message("已复制文件路径", cx);
                        },
                    )
                    .size(px(24.))
                    .workspace_tip(self, "复制文件路径")
                    .child(icon("copy", 14., t.muted)),
                ),
            )
            .child(record("格式", asset.ext.to_ascii_uppercase(), cx))
            .child(record("尺寸", dimensions, cx))
            .child(record("文件大小", bytes(asset.size), cx))
            .when(self.catalog.entry(id).thumbnail_only(), |d| {
                d.child(
                    div()
                        .mt(px(4.))
                        .text_color(rgb(t.muted))
                        .child("仅显示缩略图，可导出原文件"),
                )
            })
            .child(
                self.button("related", "查找相似素材", cx, |s, _, _, cx| {
                    s.similar(cx)
                })
                .h(px(32.))
                .w_full()
                .gap(px(6.))
                .mt(px(8.))
                .bg(rgb(t.soft))
                .child(icon("find", 16., t.muted))
                .child("查找相似素材"),
            )
    }
}
