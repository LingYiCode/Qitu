// SPDX-License-Identifier: AGPL-3.0-only
use super::shell::WorkspaceTip;
use super::shell::bytes;
use super::*;
use gpui::{Div, FontWeight, Toggled, div, rgb, rgba};

mod organize;
mod properties;
mod scroll;

#[derive(Clone, Copy, Default)]
pub(super) struct Summary {
    bytes: u64,
    liked: usize,
    rating: Option<u8>,
}

impl Summary {
    fn favorite_state(self, count: usize) -> Toggled {
        match self.liked {
            0 => Toggled::False,
            n if n == count => Toggled::True,
            _ => Toggled::Mixed,
        }
    }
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
            .mt(px(8.))
            .gap(px(4.))
            .text_size(px(12.))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(self.theme.muted))
                    .child(text),
            )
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
            .aria_keyshortcuts("Space")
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
                    .child(self.title_editor(window, cx))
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
                        .when(width < 56. && count > 10_000, |d| d.text_size(px(11.)))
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
                    .mt(px(8.))
                    .gap(px(6.))
                    .bg(rgb(t.active))
                    .text_color(rgb(t.accent))
                    .aria_keyshortcuts("C")
                    .workspace_tip(self, "并排对比    C")
                    .child(icon("compare", 16., t.accent))
                    .child("并排对比"),
                )
            })
            .child(self.label("评分与收藏").when(stats.rating.is_none(), |d| {
                d.child(div().text_color(rgb(t.muted)).child("评分不同"))
            }))
    }

    fn rating_controls(&self, compact: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let stats = self.selection_stats();
        let count = self.selection.len();
        let state = stats.favorite_state(count);
        let liked = state == Toggled::True;
        let label = if liked { UNLIKE } else { LIKE };
        let single = count == 1;
        // The gallery shortcut toggles from the cursor item. For a mixed selection
        // that can differ from this button, which always adds the whole selection.
        let favorite_hint = gpui::SharedString::from(if state == Toggled::Mixed {
            format!("已收藏 {} 项，点击收藏所选 {count} 项", stats.liked)
        } else if single {
            format!("{label}    F")
        } else {
            format!("将所选 {count} 项{label}    F")
        });
        let stars = (1u8..=5).map(|n| {
            const RATINGS: [(&str, &str); 6] = [
                ("清除评分", "0"),
                ("评分 1 星", "1"),
                ("评分 2 星", "2"),
                ("评分 3 星", "3"),
                ("评分 4 星", "4"),
                ("评分 5 星", "5"),
            ];
            let rated = stats.rating.is_some_and(|score| n <= score);
            let clear = stats.rating == Some(n) && single;
            let score = if clear { 0 } else { n };
            let (action, key) = RATINGS[score as usize];
            let hint = if single {
                format!("{action}    {key}")
            } else {
                format!("将所选 {count} 项评为 {n} 星    {n}")
            };
            self.button(
                ("star", n as usize),
                RATINGS[n as usize].0,
                cx,
                move |s, _, _, cx| s.edit(Edit::Rating(score), cx),
            )
            .size(px(if compact { 22. } else { 26. }))
            .aria_selected(stats.rating == Some(n))
            .aria_keyshortcuts(key)
            .when(clear, |d| d.aria_description("当前评分，点击清除"))
            .when(!single, |d| d.aria_description("为全部已选素材评分"))
            .workspace_tip(self, hint)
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
                    .aria_keyshortcuts("0")
                    .workspace_tip(self, format!("清除所选 {count} 项的评分    0"))
                    .child(icon("close", 13., t.muted)),
                )
            })
            .child(div().flex_1())
            .child(
                self.button("like", label, cx, move |s, _, _, cx| {
                    s.edit(Edit::Favorite(!liked), cx)
                })
                .size(px(28.))
                .aria_toggled(state)
                .when(state != Toggled::Mixed, |d| d.aria_keyshortcuts("F"))
                .when(!single, |d| d.aria_description(favorite_hint.clone()))
                .workspace_tip(self, favorite_hint)
                .when(liked, |d| d.bg(rgba((t.red << 8) | 0x1c)))
                .child(icon(
                    "heart",
                    17.,
                    if stats.liked > 0 { t.red } else { t.muted },
                )),
            )
    }

    fn inspector_actions(&self, restore: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let count = self.selection.len();
        let action = if restore {
            "恢复素材"
        } else {
            "移入回收站"
        };
        let remove_hint = if count == 1 {
            if restore {
                "恢复素材    Delete".into()
            } else {
                "移入回收站    Delete".into()
            }
        } else if restore {
            gpui::SharedString::from(format!("恢复所选 {count} 项    Delete"))
        } else {
            gpui::SharedString::from(format!("将所选 {count} 项移入回收站    Delete"))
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
                .when(count > 1, |d| {
                    d.aria_description("导出全部已选素材")
                        .workspace_tip(self, format!("导出所选 {count} 项的原文件"))
                })
                .bg(rgb(t.soft))
                .child(icon("download", 15., t.muted))
                .child("导出原文件"),
            )
            .child(
                self.button_base("remove", action, cx, move |s, _, _, cx| {
                    s.edit(Edit::Trash(!restore), cx)
                })
                .h(px(32.))
                .px(px(6.))
                .gap(px(4.))
                .text_size(px(12.))
                .aria_keyshortcuts("Delete")
                .when(count > 1, |d| d.aria_description(remove_hint.clone()))
                .workspace_tip(self, remove_hint)
                .text_color(rgb(if restore { t.accent } else { t.muted }))
                .hover(move |d| {
                    if restore {
                        d.bg(rgb(t.active))
                    } else {
                        d.bg(rgba((t.red << 8) | 0x18)).text_color(rgb(t.red))
                    }
                })
                .active(|d| d.opacity(0.75))
                .child(icon(
                    if restore { "undo" } else { "trash" },
                    16.,
                    if restore { t.accent } else { t.red },
                ))
                .child(if restore { "恢复" } else { action }),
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
                    .when(count > 1, |d| {
                        d.text_color(rgb(t.accent)).font_weight(FontWeight::MEDIUM)
                    })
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
                d.child(self.property_editor(id, Field::Note, window, cx))
                    .child(self.property_editor(id, Field::Source, window, cx))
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
    use super::{Field::*, Summary, Toggled, editor_order};

    #[test]
    fn partial_favorites_are_distinct_from_none_and_all() {
        let state = |liked, count| {
            Summary {
                liked,
                ..Summary::default()
            }
            .favorite_state(count)
        };
        assert_eq!(state(0, 1), Toggled::False);
        assert_eq!(state(1, 1), Toggled::True);
        assert_eq!(state(1, 2), Toggled::Mixed);
        assert_eq!(state(99_999, 100_000), Toggled::Mixed);
        assert_eq!(state(100_000, 100_000), Toggled::True);
    }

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
