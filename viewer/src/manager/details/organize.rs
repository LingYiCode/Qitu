// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{Stateful, uniform_list};
use std::ops::Range;

impl Viewer {
    fn tag_chip(&self, tag: &str, i: usize, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let remove = tag.to_owned();
        self.button(
            ("remove-tag", i),
            format!("移除标签 {tag}"),
            cx,
            move |s, _, _, cx| s.edit(Edit::RemoveTags(vec![remove.clone()]), cx),
        )
        .min_w_0()
        .max_w(px(width - 16.))
        .overflow_hidden()
        .workspace_tip(self, format!("移除标签「{tag}」"))
        .h(px(24.))
        .rounded(px(4.))
        .gap(px(4.))
        .px(px(6.))
        .text_color(rgb(t.accent))
        .bg(rgb(t.active))
        .child(
            div()
                .min_w_0()
                .max_w(px(width - 44.))
                .truncate()
                .child(tag.to_owned()),
        )
        .child(icon("close", 11., t.accent))
    }

    pub(super) fn tags(&self, id: usize, width: f32, cx: &mut Context<Self>) -> Div {
        const SHOWN: usize = 6;
        let t = self.theme;
        let row = self.catalog.asset(id);
        let single = self.selection.len() == 1;
        let count = if single { row.tags.len() } else { 0 };
        let expanded = count > SHOWN && self.expanded_tags;
        let mut heading = self.label(if single {
            "标签"
        } else {
            "为所选素材添加标签"
        });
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
                .text_color(rgb(t.accent))
                .px(px(6.))
                .h(px(23.))
                .child(label),
            );
        }
        let suggestions = self
            .counts
            .as_ref()
            .unwrap()
            .tags
            .keys()
            .take(32)
            .filter(|name| !single || !row.tags.contains(name))
            .take(5)
            .enumerate()
            .map(|(i, name)| {
                let tag = name.clone();
                self.button(
                    ("suggest", i),
                    format!("添加标签 {name}"),
                    cx,
                    move |s, _, _, cx| s.edit(Edit::AddTags(vec![tag.clone()]), cx),
                )
                .min_w_0()
                .max_w(px(width - 12.))
                .overflow_hidden()
                .workspace_tip(self, format!("添加标签「{name}」"))
                .gap(px(2.))
                .px(px(2.))
                .h(px(22.))
                .text_color(rgb(t.muted))
                .text_size(px(12.))
                .child(icon("larger", 10., t.muted))
                .child(
                    div()
                        .min_w_0()
                        .max_w(px(width - 32.))
                        .truncate()
                        .child(name.clone()),
                )
            })
            .collect::<Vec<_>>();
        div()
            .text_size(px(12.))
            .pb(px(8.))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(heading)
            .child(
                div()
                    .px(px(6.))
                    .when(count > 0, |d| d.pt(px(6.)))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(if self.draft == Some(Field::Tags) {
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
                                    let tags = &s.catalog.asset(id).tags;
                                    range
                                        .map(|i| {
                                            div()
                                                .h(px(29.))
                                                .child(s.tag_chip(&tags[i], i, width, cx))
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
                                    row.tags
                                        .iter()
                                        .take(SHOWN)
                                        .enumerate()
                                        .map(|(i, tag)| self.tag_chip(tag, i, width, cx)),
                                ),
                        )
                    })
                    .child(div().text_color(rgb(t.ink)).child(self.field(Field::Tags))),
            )
            .when(!suggestions.is_empty(), |d| {
                d.child(
                    div()
                        .id(("suggested-tags", id))
                        .flex()
                        .mt(px(4.))
                        .max_h(px(48.))
                        .overflow_y_scroll()
                        .flex_wrap()
                        .gap(px(2.))
                        .children(suggestions),
                )
            })
    }

    fn assigned_folder(&self, id: usize, i: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let row = div().flex().items_center().w_full().h(px(28.)).gap(px(4.));
        let Some(key) = self.catalog.asset(id).folders.get(i) else {
            return row;
        };
        let Some(folder) = self.catalog.library().folders.iter().find(|f| &f.id == key) else {
            return row;
        };
        let key = folder.id.clone();
        let remove = key.clone();
        let name = folder.name.clone();
        row.child(
            self.button(
                ("open-assigned", i),
                format!("查看文件夹 {name}"),
                cx,
                move |s, _, _, cx| {
                    s.browse(|q| q.folder = key.clone(), cx);
                },
            )
            .min_w_0()
            .flex_1()
            .h(px(26.))
            .gap(px(6.))
            .workspace_tip(self, name.clone())
            .child(icon("folder-line", 15., t.muted))
            .child(div().flex_1().min_w_0().truncate().child(name)),
        )
        .child(
            self.button(
                ("unfile", i),
                format!("移出文件夹 {}", folder.name),
                cx,
                move |s, _, _, cx| s.edit(Edit::RemoveFolder(remove.clone()), cx),
            )
            .size(px(24.))
            .workspace_tip(self, "从文件夹移出")
            .child(icon("close", 12., t.muted)),
        )
    }

    pub(super) fn folders(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let count = if self.selection.len() == 1 {
            self.catalog.asset(id).folders.len()
        } else {
            0
        };
        div()
            .text_size(px(12.))
            .py(px(4.))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                self.button("assign", "加入文件夹", cx, |s, e, w, cx| {
                    s.show_menu(Menu::Assign, e.position(), w, cx)
                })
                .h(px(28.))
                .w_full()
                .gap(px(6.))
                .workspace_tip(self, "加入文件夹")
                .child(div().flex_1().child("文件夹"))
                .when(count == 0, |d| {
                    d.child(
                        div()
                            .text_color(rgb(t.muted))
                            .child(if self.selection.len() == 1 {
                                "添加"
                            } else {
                                "批量添加"
                            }),
                    )
                })
                .child(icon("larger", 15., t.muted)),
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
