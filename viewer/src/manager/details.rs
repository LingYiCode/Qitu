// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{ClipboardItem, Div, FontWeight, Stateful, div, rgb, uniform_list};
use qitu_view::organizer::MediaSource;
use std::ops::Range;

impl Viewer {
    // Keep the focused row in the scrollable body, above the fixed export bar.
    // Indices refer to the direct children of info-scroll in inspector().
    pub(super) fn reveal_editor(&self, field: Field) {
        let tags = if self.selection.len() == 1 {
            let Some(id) = self.catalog.current() else {
                return;
            };
            let Some(lib) = &self.catalog.library else {
                return;
            };
            3 + usize::from(!lib.assets[id].colors.is_empty())
        } else {
            2
        };
        self.info_scroll.scroll_to_item(match field {
            Field::Title => 1,
            Field::Tags => tags,
            Field::Note => tags + 3,
            Field::Source => tags + 5,
            _ => return,
        });
    }

    fn label(&self, text: &'static str) -> Div {
        div()
            .flex()
            .items_center()
            .h(px(30.))
            .gap(px(6.))
            .text_size(px(12.))
            .mt(px(8.))
            .child(div().flex_1().child(text))
    }

    pub(super) fn line_editor(&self, field: Field) -> Div {
        let t = self.theme;
        div()
            .rounded(px(7.))
            .h(px(34.))
            .border_1()
            .border_color(rgb(t.edge))
            .bg(rgb(t.bg))
            .px(px(8.))
            .text_color(rgb(t.ink))
            .child(self.field(field))
    }

    fn palette(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let count = self.catalog.asset(id).colors.len().min(8);
        let chips = self
            .catalog
            .asset(id)
            .colors
            .iter()
            .take(8)
            .enumerate()
            .filter_map(|(i, value)| {
                let color = u32::from_str_radix(value.trim_start_matches('#'), 16).ok()?;
                let copy = value.to_owned();
                let match_color = value.to_owned();
                Some(
                    div()
                        .id(("color", i))
                        .flex_1()
                        .h_full()
                        .bg(rgb(color))
                        .when(i == 0, |d| d.rounded_l(px(6.)))
                        .when(i + 1 == count, |d| d.rounded_r(px(6.)))
                        .cursor_pointer()
                        .aria_label(value.clone())
                        .hover(|s| s.opacity(0.8))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                            s.message(format!("已复制 {copy}"), cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |s, _, _, cx| {
                                if s.commit_input(cx) {
                                    s.browse(|q| q.color = match_color.clone(), cx);
                                }
                            }),
                        ),
                )
            });
        div()
            .mt(px(12.))
            .pt(px(1.))
            .pb(px(15.))
            .border_y_1()
            .border_color(rgb(t.line))
            .child(
                self.label("主色调").child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(t.muted))
                        .child("单击复制 · 右键筛选"),
                ),
            )
            .child(
                div()
                    .flex()
                    .h(px(28.))
                    .mt(px(3.))
                    .w_full()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .children(chips),
            )
    }

    fn tag_chip(&self, tag: &str, i: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let remove = tag.to_owned();
        self.button(
            ("remove-tag", i),
            format!("移除标签 {tag}"),
            cx,
            move |s, _, _, cx| s.edit(Edit::RemoveTags(vec![remove.clone()]), cx),
        )
        .max_w(px(206.))
        .h(px(26.))
        .gap(px(5.))
        .px(px(7.))
        .text_color(rgb(t.accent))
        .bg(rgb(t.active))
        .child(div().min_w_0().truncate().child(tag.to_owned()))
        .child(icon("close", 11., t.accent))
    }

    fn tags(&self, id: usize, cx: &mut Context<Self>) -> Div {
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
                .max_w(px(204.))
                .gap(px(2.))
                .px(px(2.))
                .h(px(21.))
                .text_color(rgb(t.muted))
                .text_size(px(11.))
                .child(icon("larger", 10., t.muted))
                .child(div().min_w_0().truncate().child(name.clone()))
            })
            .collect::<Vec<_>>();
        div()
            .text_size(px(12.))
            .pb(px(13.))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(heading)
            .child(
                div()
                    .p(px(5.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(rgb(t.edge))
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
                                            div().h(px(29.)).child(s.tag_chip(&tags[i], i, cx))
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
                                .gap(px(5.))
                                .children(
                                    row.tags
                                        .iter()
                                        .take(SHOWN)
                                        .enumerate()
                                        .map(|(i, tag)| self.tag_chip(tag, i, cx)),
                                ),
                        )
                    })
                    .child(div().text_color(rgb(t.ink)).child(self.field(Field::Tags))),
            )
            .child(
                div()
                    .flex()
                    .mt(px(5.))
                    .flex_wrap()
                    .gap(px(3.))
                    .children(suggestions),
            )
    }

    fn folders(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let row = self.catalog.asset(id);
        let labels = row
            .folders
            .iter()
            .enumerate()
            .filter_map(|(i, id)| {
                let folder = self
                    .catalog
                    .library()
                    .folders
                    .iter()
                    .find(|f| &f.id == id)?;
                let key = folder.id.clone();
                Some(
                    self.button(
                        ("unfile", i),
                        format!("移出文件夹 {}", folder.name),
                        cx,
                        move |s, _, _, cx| s.edit(Edit::RemoveFolder(key.clone()), cx),
                    )
                    .w_full()
                    .h(px(30.))
                    .gap(px(6.))
                    .child(icon("folder-line", 15., t.muted))
                    .child(div().flex_1().truncate().child(folder.name.clone()))
                    .child(icon("close", 12., t.muted)),
                )
            })
            .collect::<Vec<_>>();
        div()
            .text_size(px(12.))
            .pb(px(10.))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                self.button("assign", "加入文件夹", cx, |s, e, w, cx| {
                    s.show_menu(Menu::Assign, e.position(), w, cx)
                })
                .h(px(33.))
                .w_full()
                .mt(px(7.))
                .child(div().flex_1().child("文件夹"))
                .child(icon("larger", 15., t.muted)),
            )
            .when(self.selection.len() == 1, |d| d.children(labels))
    }

    pub(super) fn inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let head = div()
            .h(px(52.))
            .flex_none()
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(14.))
                    .child("素材详情"),
            )
            .child(self.tool("right-panel", "收起详情", false, cx, |s, _, _| {
                s.details = false
            }));
        let panel = div()
            .w(px(DETAILS))
            .flex_none()
            .h_full()
            .bg(rgb(t.bar))
            .border_l_1()
            .border_color(rgb(t.line))
            .flex()
            .flex_col()
            .px(px(18.))
            .child(head);
        let Some(id) = self
            .catalog
            .current()
            .filter(|_| !self.selection.is_empty())
        else {
            return panel.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(t.muted))
                    .child("选择素材以查看详情"),
            );
        };
        let single = self.selection.len() == 1;
        let photo = self.thumbnail(id, DETAILS - 37., 170., false, window, cx);
        let item = self.catalog.asset(id);
        let rating = item.rating;
        let liked = item.entry.favorite;
        let mut body = div()
            .id("info-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.info_scroll)
            .when(single, |d| {
                d.child(
                    self.button("details-preview", "预览图片", cx, |s, _, _, cx| {
                        s.show_preview(true, cx)
                    })
                    .child(photo),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .h(px(34.))
                        .text_color(rgb(t.ink))
                        .child(self.field(Field::Title)),
                )
            })
            .when(!single, |d| {
                d.child(
                    div()
                        .text_size(px(16.))
                        .mb(px(15.))
                        .child(format!("已选择 {} 项素材", self.selection.len())),
                )
            });
        let stars = (1u8..=5)
            .map(|n| {
                self.button(
                    ("star", n as usize),
                    format!("评分 {n} 星"),
                    cx,
                    move |s, _, _, cx| {
                        s.edit(Edit::Rating(if rating == n && single { 0 } else { n }), cx);
                    },
                )
                .w(px(25.))
                .h(px(28.))
                .child(icon(
                    if single && n <= rating {
                        "rated"
                    } else {
                        "star"
                    },
                    19.,
                    if single && n <= rating {
                        t.gold
                    } else {
                        t.muted
                    },
                ))
            })
            .collect::<Vec<_>>();
        let rate = div()
            .flex()
            .items_center()
            .h(px(32.))
            .gap(px(1.))
            .children(stars)
            .child(div().flex_1())
            .child(
                self.button(
                    "like",
                    if liked { UNLIKE } else { LIKE },
                    cx,
                    |s, _, _, cx| s.favorite(s.catalog.selected, cx),
                )
                .size(px(30.))
                .when(liked, |d| {
                    d.bg(rgb(if self.prefs.dark { 0x341d29 } else { 0xffe9ed }))
                })
                .child(icon("heart", 18., if liked { t.red } else { t.muted })),
            );
        body = body
            .child(rate)
            .when(single && !item.colors.is_empty(), |d| {
                d.child(self.palette(id, cx))
            })
            .child(self.tags(id, cx))
            .child(self.folders(id, cx))
            .when(single, |d| {
                d.child(self.label("备注"))
                    .child(self.line_editor(Field::Note))
                    .child(self.label("来源"))
                    .child(self.line_editor(Field::Source))
                    .when(
                        !item.marks.is_empty() && !self.catalog.entry(id).thumbnail_only(),
                        |mut d| {
                            let marks = item.marks.iter().filter(|m| m["kind"] == "area");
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
                                    self.button(
                                        ("annotation", i),
                                        note.clone(),
                                        cx,
                                        move |s, _, _, cx| s.reveal_annotation(id, &key, cx),
                                    )
                                    .w_full()
                                    .h(px(30.))
                                    .gap(px(7.))
                                    .px(px(6.))
                                    .child(icon("find", 15., t.accent))
                                    .child(div().flex_1().truncate().child(note)),
                                );
                            }
                            d
                        },
                    )
                    .child(
                        div()
                            .py(px(14.))
                            .text_color(rgb(t.muted))
                            .text_size(px(12.))
                            .child(format!(
                                "{}   ·   {} × {}   ·   {}",
                                item.ext.to_ascii_uppercase(),
                                item.entry.width,
                                item.entry.height,
                                super::shell::bytes(item.size)
                            ))
                            .when(self.catalog.entry(id).thumbnail_only(), |d| {
                                d.child(div().mt(px(4.)).child("仅显示缩略图，可导出原文件"))
                            }),
                    )
                    .child(
                        self.button("related", "查找相似素材", cx, |s, _, _, cx| {
                            s.similar(cx)
                        })
                        .h(px(32.))
                        .w_full()
                        .gap(px(7.))
                        .mb(px(12.))
                        .bg(rgb(t.soft))
                        .child(icon("find", 16., t.muted))
                        .child("查找相似素材"),
                    )
            });
        let restore = item.removed > 0;
        let actions = div()
            .flex()
            .h(px(58.))
            .flex_none()
            .gap(px(7.))
            .items_center()
            .text_size(px(12.))
            .child(
                self.button("export", "导出原文件", cx, |s, _, _, cx| {
                    s.choose(Picker::Export, cx)
                })
                .flex_1()
                .h(px(33.))
                .gap(px(7.))
                .border_1()
                .border_color(rgb(t.edge))
                .bg(rgb(t.bg))
                .child(icon("download", 15., t.muted))
                .child("导出原文件"),
            )
            .child(
                self.button(
                    "remove",
                    if restore {
                        "恢复素材"
                    } else {
                        "移入回收站"
                    },
                    cx,
                    move |s, _, _, cx| s.edit(Edit::Trash(!restore), cx),
                )
                .h(px(34.))
                .px(px(7.))
                .gap(px(5.))
                .child(icon(
                    if restore { "undo" } else { "trash" },
                    17.,
                    if restore { t.accent } else { t.red },
                ))
                .when(restore, |d| d.child("恢复")),
            );
        panel.child(body).child(actions)
    }
}
