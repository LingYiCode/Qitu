// SPDX-License-Identifier: AGPL-3.0-only
use super::shell::WorkspaceTip;
use super::shell::bytes;
use super::*;
use gpui::{Div, FontWeight, div, rgb, rgba};

mod organize;
mod properties;
mod scroll;

#[derive(Clone, Copy, Default)]
pub(super) struct Summary {
    bytes: u64,
    liked: usize,
    rating: Option<u8>,
}

pub(super) fn editor_order(visible: bool, selected: usize) -> &'static [Field] {
    use Field::*;
    match (visible, selected) {
        (false, _) | (_, 0) => &[Search],
        (true, 1) => &[Search, Title, Tags, Note, Source],
        _ => &[Search, Tags],
    }
}

impl Viewer {
    // sync_inputs invalidates this small aggregate whenever the selection or catalog changes.
    fn selection_stats(&self) -> Summary {
        if let Some(summary) = self.selection_summary.get() {
            return summary;
        }
        let mut summary = Summary {
            rating: self
                .selection
                .first()
                .map(|&id| self.catalog.asset(id).rating),
            ..Summary::default()
        };
        for &id in &self.selection {
            let asset = self.catalog.asset(id);
            summary.bytes = summary.bytes.saturating_add(asset.size);
            summary.liked += usize::from(asset.entry.favorite);
            summary.rating = summary.rating.filter(|n| *n == asset.rating);
        }
        self.selection_summary.set(Some(summary));
        summary
    }

    pub(super) fn samples(&self) -> impl Iterator<Item = usize> + '_ {
        let current = self
            .catalog
            .current()
            .filter(|_| !self.selection.is_empty());
        current
            .into_iter()
            .chain(
                self.selection
                    .iter()
                    .copied()
                    .filter(move |&id| Some(id) != current),
            )
            .take(4)
    }

    // Indices match the direct children of info-scroll. The title and every field
    // stay above the fixed actions even on short windows and after F2, T or Tab.
    pub(super) fn reveal_editor(&self, field: Field) {
        let tags = if self.selection.len() == 1 {
            let (Some(id), Some(lib)) = (self.catalog.current(), &self.catalog.library) else {
                return;
            };
            1 + usize::from(!lib.assets[id].colors.is_empty())
        } else {
            2
        };
        self.info_scroll.scroll_to_item(match field {
            Field::Title => 0,
            Field::Tags => tags,
            Field::Note => tags + 2,
            Field::Source => tags + 3,
            _ => return,
        });
    }

    fn label(&self, text: &'static str) -> Div {
        div()
            .flex()
            .items_center()
            .h(px(28.))
            .mt(px(4.))
            .gap(px(4.))
            .text_size(px(12.))
            .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(text))
    }

    fn single_preview(
        &mut self,
        id: usize,
        content_width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        // On a short screen leave room for the full palette and the inline tag editor.
        let compact = self.canvas.size.height < 460. && content_width >= 180.;
        let (width, height) = if compact {
            // Leave five 22 px stars, the 28 px heart and the 8 px gutter.
            let edge = (content_width - 146.).min(68.);
            (edge, edge)
        } else {
            (content_width, (self.canvas.size.height * 0.22).min(148.))
        };
        let photo = self.thumbnail(id, width, height, false, window, cx);
        let preview = self
            .button_base("details-preview", "预览图片", cx, |s, _, _, cx| {
                s.show_preview(true, cx)
            })
            .w(px(width))
            .h(px(height))
            .rounded(px(4.))
            .workspace_tip(self, "预览图片    空格")
            .hover(|d| d.bg(rgb(self.theme.hover)))
            .active(|d| d.opacity(0.82))
            .child(photo);
        div()
            .w_full()
            .when(compact, |d| d.flex().items_center().gap(px(8.)))
            .child(preview)
            .child(
                div()
                    .min_w_0()
                    .when(compact, |d| d.flex_1())
                    .child(self.title_editor(cx))
                    .child(self.rating_controls(compact, cx)),
            )
    }

    fn selection_preview(
        &mut self,
        content_width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let count = self.selection.len();
        let stats = self.selection_stats();
        let ids = self.samples().collect::<Vec<_>>();
        let width = (content_width + 4.) / ids.len() as f32 - 4.;
        let height = if count == 2 { 80. } else { 56. };
        let mut samples = div().flex().gap(px(4.));
        for (index, id) in ids.into_iter().enumerate() {
            let thumb = self.thumbnail(id, width, height, true, window, cx);
            samples = samples.child(thumb.relative().when(index == 3 && count > 4, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgba(0x111217ad))
                        .text_color(rgb(0xffffff))
                        .child(format!("+{}", count - 3)),
                )
            }));
        }
        div()
            .child(samples)
            .child(
                div()
                    .mt(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(format!("共 {}", bytes(stats.bytes))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .child(format!("已收藏 {} 项", stats.liked)),
                    ),
            )
            .when(count == 2, |d| {
                d.child(
                    self.button(
                        "compare-selection",
                        "对比所选素材",
                        cx,
                        |s, _, _, cx| s.compare(cx),
                    )
                    .w_full()
                    .h(px(32.))
                    .mt(px(12.))
                    .gap(px(6.))
                    .bg(rgb(t.active))
                    .text_color(rgb(t.accent))
                    .workspace_tip(self, "并排对比    C")
                    .child(icon("compare", 16., t.accent))
                    .child("并排对比"),
                )
            })
            .child(
                self.label("批量评分与收藏")
                    .when(stats.rating.is_none(), |d| {
                        d.child(div().text_color(rgb(t.muted)).child("评分不同"))
                    }),
            )
    }

    fn rating_controls(&self, compact: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let stats = self.selection_stats();
        let liked = stats.liked == self.selection.len();
        let label = if liked { UNLIKE } else { LIKE };
        let single = self.selection.len() == 1;
        let stars = (1u8..=5).map(|n| {
            let rated = stats.rating.is_some_and(|score| n <= score);
            let clear = stats.rating == Some(n) && single;
            let text = format!("评分 {n} 星");
            self.button(
                ("star", n as usize),
                text.clone(),
                cx,
                move |s, _, _, cx| {
                    s.edit(Edit::Rating(if clear { 0 } else { n }), cx);
                },
            )
            .size(px(if compact { 22. } else { 26. }))
            .aria_selected(rated)
            .workspace_tip(self, if clear { "清除评分".into() } else { text })
            .child(icon(
                if rated { "rated" } else { "star" },
                if compact { 16. } else { 18. },
                if rated { t.gold } else { t.muted },
            ))
        });
        div()
            .flex()
            .items_center()
            .h(px(28.))
            .children(stars)
            .when(!single && stats.rating != Some(0), |d| {
                d.child(
                    self.button("clear-rating", "清除评分", cx, |s, _, _, cx| {
                        s.edit(Edit::Rating(0), cx)
                    })
                    .size(px(24.))
                    .workspace_tip(self, "清除评分    0")
                    .child(icon("close", 13., t.muted)),
                )
            })
            .child(div().flex_1())
            .child(
                self.button("like", label, cx, move |s, _, _, cx| {
                    s.edit(Edit::Favorite(!liked), cx)
                })
                .size(px(28.))
                .aria_selected(liked)
                .workspace_tip(
                    self,
                    if single {
                        label.to_owned()
                    } else {
                        format!("全部{label}")
                    },
                )
                .when(liked, |d| {
                    d.bg(rgb(if self.prefs.dark { 0x412833 } else { 0xffe9ed }))
                })
                .child(icon("heart", 17., if liked { t.red } else { t.muted })),
            )
    }

    fn inspector_actions(&self, restore: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let action = if restore {
            "恢复素材"
        } else {
            "移入回收站"
        };
        div()
            .flex()
            .h(px(52.))
            .flex_none()
            .gap(px(8.))
            .border_t_1()
            .border_color(rgb(t.line))
            .items_center()
            .text_size(px(13.))
            .child(
                self.button("export", "导出原文件", cx, |s, _, _, cx| {
                    s.choose(Picker::Export, cx)
                })
                .flex_1()
                .h(px(32.))
                .gap(px(6.))
                .border_1()
                .border_color(rgb(t.edge))
                .bg(rgb(t.soft))
                .child(icon("download", 15., t.muted))
                .child("导出原文件"),
            )
            .child(
                self.button("remove", action, cx, move |s, _, _, cx| {
                    s.edit(Edit::Trash(!restore), cx)
                })
                .h(px(32.))
                .px(px(8.))
                .gap(px(4.))
                .workspace_tip(self, action)
                .child(icon(
                    if restore { "undo" } else { "trash" },
                    16.,
                    if restore { t.accent } else { t.red },
                ))
                .when(restore, |d| d.text_color(rgb(t.accent)).child("恢复")),
            )
    }

    pub(super) fn inspector(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let content_width = width - 2. * INSET - 1.;
        let count = self.selection.len();
        let selected = self.catalog.current().filter(|_| count > 0);
        let summary = selected.map(|id| {
            if count > 1 {
                return format!("已选择 {count} 项");
            }
            let asset = self.catalog.asset(id);
            let (w, h) = (asset.entry.width, asset.entry.height);
            if w > 0 && h > 0 {
                format!("{w} × {h}")
            } else {
                asset.ext.to_ascii_uppercase()
            }
        });
        let head = div()
            .h(px(TOOLBAR))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(15.))
                    .child(if count > 1 {
                        "批量编辑"
                    } else {
                        "素材详情"
                    }),
            )
            .children(summary.map(|text| {
                div()
                    .id("inspector-summary")
                    .role(gpui::Role::Label)
                    .aria_value(text.clone())
                    .min_w_0()
                    .flex_1()
                    .text_right()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(text)
            }));
        let panel = div()
            .w(px(width))
            .flex_none()
            .h_full()
            .bg(rgb(t.bar))
            .border_l_1()
            .border_color(rgb(t.line))
            .flex()
            .flex_col()
            .px(px(INSET))
            .child(head);
        let Some(id) = selected else {
            return panel.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .items_center()
                    .justify_center()
                    .text_color(rgb(t.muted))
                    .child(icon("picture", 24., t.muted))
                    .child(if self.catalog.visible.is_empty() {
                        "当前没有可查看的素材"
                    } else {
                        "选择素材以查看详情"
                    }),
            );
        };
        let single = count == 1;
        let mut body = div()
            .id("info-scroll")
            .flex_1()
            .min_h_0()
            .pt(px(4.))
            .overflow_y_scroll()
            .track_scroll(&self.info_scroll);
        if single {
            body = body.child(self.single_preview(id, content_width, window, cx));
        } else {
            body = body
                .child(self.selection_preview(content_width, window, cx))
                .child(self.rating_controls(false, cx));
        }
        let tags = self.tags(id, content_width, window, cx);
        let item = self.catalog.asset(id);
        body = body
            .when(single && !item.colors.is_empty(), |d| {
                d.child(self.palette(id, cx))
            })
            .child(tags)
            .child(self.folders(id, cx))
            .when(single, |d| {
                d.child(self.property_editor(id, Field::Note, cx))
                    .child(self.property_editor(id, Field::Source, cx))
                    .child(self.annotations_list(id, cx))
                    .child(self.file_info(id, cx))
            })
            .when(!single && item.removed == 0, |d| {
                d.child(
                    self.button(
                        "new-from-selection",
                        "用所选素材新建文件夹",
                        cx,
                        |s, e, window, cx| {
                            s.show_menu(Menu::AddFolder, e.position(), window, cx);
                        },
                    )
                    .mt(px(12.))
                    .w_full()
                    .h(px(32.))
                    .gap(px(6.))
                    .bg(rgb(t.soft))
                    .child(icon("folder-line", 16., t.muted))
                    .child("用所选素材新建文件夹"),
                )
            });
        panel
            .child(self.scrollable_info(body, cx))
            .child(self.inspector_actions(item.removed > 0, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Field::*, editor_order};

    #[test]
    fn tab_only_visits_visible_editors() {
        assert!(matches!(editor_order(true, 0), [Search]));
        assert!(matches!(editor_order(false, 1), [Search]));
        assert!(matches!(editor_order(false, 2), [Search]));
        assert!(matches!(
            editor_order(true, 1),
            [Search, Title, Tags, Note, Source]
        ));
        assert!(matches!(editor_order(true, 2), [Search, Tags]));
        assert!(matches!(editor_order(true, 100_000), [Search, Tags]));
    }
}
