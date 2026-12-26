// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::app::shell::tip;
use gpui::{ElementId, Role, SharedString, Stateful};

const SHAPES: [(&str, &str, &str); 4] = [
    ("landscape", "横图", "宽大于高"),
    ("portrait", "竖图", "高大于宽"),
    ("square", "正方形", "宽高相同"),
    ("wide", "超宽", "宽高比至少为 2∶1"),
];

const SWATCHES: [(&str, u32); 10] = [
    ("红色", 0xd94446),
    ("橙色", 0xec9134),
    ("黄色", 0xf0d458),
    ("绿色", 0x55ad67),
    ("青色", 0x3cbaba),
    ("蓝色", 0x4982df),
    ("紫色", 0x9866d6),
    ("粉色", 0xe786ac),
    ("白色", 0xfafafa),
    ("黑色", 0x161719),
];

fn tag_label(present: bool) -> &'static str {
    if present { "有标签" } else { "无标签" }
}

fn toggle_tags(q: &mut Query, present: bool) {
    q.has_tags = (q.has_tags != Some(present)).then_some(present);
}

fn toggle(value: &mut String, choice: &str) {
    if value == choice {
        value.clear();
    } else {
        choice.clone_into(value);
    }
}

impl Viewer {
    pub(in crate::app) fn filter_summary(&self) -> (String, Option<&'static str>) {
        let q = &self.query;
        let mut parts = Vec::new();
        let tag = q.has_tags.map(tag_label);
        if let Some(label) = tag {
            parts.push(label.to_owned());
        }
        for (mode, names) in [("包含", &q.required_tags), ("排除", &q.excluded_tags)] {
            match names.as_slice() {
                [] => {}
                [name] if name.trim().is_empty() => parts.push(format!("{mode}空白标签")),
                [name] => parts.push(format!("{mode}「{name}」")),
                _ => parts.push(format!("{mode} {} 个标签", names.len())),
            }
        }
        if let Some((_, name, _)) = SHAPES.iter().find(|(key, ..)| *key == q.shape) {
            parts.push(name.to_string());
        }
        if q.rating > 0 {
            parts.push(format!("至少 {} 星", q.rating));
        }
        if !q.ext.is_empty() {
            parts.push(q.ext.to_ascii_uppercase());
        }
        if !q.color.is_empty() {
            parts.push(q.color.clone());
        }
        let scoped = !q.required_tags.is_empty() || !q.excluded_tags.is_empty();
        (parts.join(" / "), tag.or(scoped.then_some("标签")))
    }

    pub(in crate::app) fn clear_filters(&mut self, cx: &mut Context<Self>) {
        self.change_query(self.query.without_media_filters(), cx);
    }

    // This palette stays open while combining criteria. The popup's outer
    // button already committed any text draft before opening it.
    fn criterion(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        selected: bool,
        cx: &mut Context<Self>,
        update: impl Fn(&mut Query) + 'static,
    ) -> Stateful<Div> {
        let t = self.theme;
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .aria_toggled(selected.into())
            .tab_index(0)
            .focus_visible(move |d| d.border_1().border_color(rgb(t.ink)))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .rounded(px(5.))
            .h(px(28.))
            .border_1()
            .border_color(rgb(if selected { t.accent } else { t.edge }))
            .text_color(rgb(if selected { t.accent } else { t.ink }))
            .when(selected, |d| d.bg(rgb(t.active)))
            .hover(|d| d.bg(rgb(t.hover)))
            .active(|d| d.bg(rgb(t.active)))
            .on_click(cx.listener(move |s, _, _, cx| {
                cx.stop_propagation();
                if s.work.is_some() || s.popup.as_ref().is_none_or(|p| p.menu != Menu::Filter) {
                    return;
                }
                let mut query = s.query.clone();
                update(&mut query);
                s.change_query(query, cx);
            }))
    }

    pub(super) fn filter_menu(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let q = &self.query;
        let heading = |name: &'static str| {
            div()
                .flex()
                .items_center()
                .h(px(27.))
                .text_color(rgb(t.muted))
                .text_size(px(12.))
                .child(name)
        };
        let tag_row = div()
            .flex()
            .items_center()
            .justify_between()
            .mt(px(4.))
            .h(px(28.))
            .child(heading("标签状态"));
        let fixed = self.catalog.library().fixed_tag_state(q);
        let tag_row = if let Some(present) = fixed {
            let state = if present {
                "当前范围均有标签"
            } else {
                "当前范围均无标签"
            };
            tag_row.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(state),
            )
        } else {
            let choices = [false, true].map(|present| {
                let label = tag_label(present);
                let active = q.has_tags == Some(present);
                let help = if active {
                    format!("取消{label}筛选")
                } else {
                    format!("在当前范围内筛选{label}的素材")
                };
                self.criterion(
                    ("filter-tags", usize::from(present)),
                    format!("筛选{label}"),
                    active,
                    cx,
                    move |q| toggle_tags(q, present),
                )
                .aria_description(help.clone())
                .tooltip(tip(t, help))
                .w(px(68.))
                .text_size(px(12.))
                .gap(px(3.))
                .when(active, |d| d.child(icon("check", 14., t.accent)))
                .child(label)
            });
            tag_row.child(div().flex().gap(px(4.)).children(choices))
        };
        let count = q.required_tags.len() + q.excluded_tags.len();
        let tag_row = tag_row.when(fixed != Some(false) || count != 0, |d| {
            let hint = if q.has_tags == Some(false) {
                "应用具体标签会取消「无标签」筛选".to_string()
            } else if count > 0 {
                format!(
                    "包含 {} 个标签，排除 {} 个标签",
                    q.required_tags.len(),
                    q.excluded_tags.len()
                )
            } else {
                "在当前范围内包含或排除指定标签".to_string()
            };
            d.child(
                self.button("select-tags", "选标签…", cx, |s, _, w, cx| {
                    s.open_tag_scope(w, cx)
                })
                .tab_index(0)
                .aria_description(hint.clone())
                .tooltip(tip(t, hint))
                .h(px(28.))
                .w(px(74.))
                .rounded(px(5.))
                .border_1()
                .border_color(rgb(if count > 0 { t.accent } else { t.edge }))
                .focus_visible(move |d| d.border_color(rgb(t.ink)))
                .when(count > 0, |d| d.bg(rgb(t.active)))
                .text_size(px(12.))
                .text_color(rgb(t.accent))
                .child("选标签…"),
            )
        });
        let shapes = SHAPES.map(|(key, label, help)| {
            let active = q.shape == key;
            self.criterion(key, label, active, cx, move |q| toggle(&mut q.shape, key))
                .tooltip(tip(t, help))
                .w(px(67.))
                .gap(px(4.))
                .text_size(px(12.))
                .child(icon(key, 14., if active { t.accent } else { t.muted }))
                .child(label)
        });
        let stars = (1..=5u8)
            .map(|n| {
                self.criterion(
                    ("filter-star", n as usize),
                    format!("至少 {n} 星"),
                    n == q.rating,
                    cx,
                    move |q| {
                        q.rating = if q.rating == n { 0 } else { n };
                    },
                )
                .tooltip(tip(t, format!("至少 {n} 星")))
                .w(px(34.))
                .border_0()
                .child(icon(
                    "star",
                    17.,
                    if n <= q.rating { t.gold } else { t.muted },
                ))
            })
            .collect::<Vec<_>>();
        let colors = SWATCHES.map(|(name, color)| {
            let value = format!("#{color:06x}");
            let active = q.color == value;
            self.criterion(name, format!("筛选{name}"), active, cx, move |q| {
                toggle(&mut q.color, &value)
            })
            .tooltip(tip(t, name))
            .size(px(24.))
            .rounded(px(6.))
            .border_color(if active { rgb(t.accent) } else { rgba(0) })
            .child(
                div()
                    .size(px(18.))
                    .rounded(px(4.))
                    .bg(rgb(color))
                    .border_1()
                    .border_color(rgb(t.edge)),
            )
        });
        let formats = self
            .formats
            .iter()
            .enumerate()
            .map(|(index, ext)| {
                let name = ext.to_ascii_uppercase();
                let value = ext.clone();
                self.criterion(
                    ("format", index),
                    name.clone(),
                    q.ext == *ext,
                    cx,
                    move |q| toggle(&mut q.ext, &value),
                )
                .tooltip(tip(t, name.clone()))
                .w(px(67.))
                .px(px(4.))
                .text_size(px(12.))
                .child(div().min_w_0().truncate().child(name))
            })
            .collect::<Vec<_>>();
        let header = div()
            .flex()
            .items_center()
            .h(px(30.))
            .gap(px(8.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("筛选素材"))
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(format!("{} 项", self.catalog.visible.len())),
            )
            .when(q.has_media_filters(), |d| {
                d.child(
                    self.button("reset-filters", "清除筛选", cx, |s, _, _, cx| {
                        s.clear_filters(cx)
                    })
                    .tab_index(0)
                    .focus_visible(move |d| d.bg(rgb(t.hover)))
                    .h(px(26.))
                    .px(px(5.))
                    .rounded(px(5.))
                    .text_size(px(12.))
                    .text_color(rgb(t.accent))
                    .child("清除筛选"),
                )
            });
        div()
            .tab_group()
            .px(px(12.))
            .py(px(10.))
            .child(header)
            .child(tag_row)
            .child(heading("方向与比例"))
            .child(div().flex().gap(px(4.)).children(shapes))
            .child(
                div()
                    .flex()
                    .items_center()
                    .mt(px(8.))
                    .justify_between()
                    .child(heading("最低评分"))
                    .child(div().flex().children(stars)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(heading("颜色"))
                    .when(!q.color.is_empty(), |d| {
                        d.child(
                            self.criterion("clear-color", "清除颜色筛选", false, cx, |q| {
                                q.color.clear()
                            })
                            .text_size(px(12.))
                            .text_color(rgb(t.accent))
                            .border_0()
                            .h(px(24.))
                            .gap(px(4.))
                            .px(px(4.))
                            .child(q.color.clone())
                            .child(icon("close", 12., t.accent)),
                        )
                    }),
            )
            .child(div().flex().gap(px(4.)).children(colors))
            .child(heading("文件格式"))
            .child(div().flex().flex_wrap().gap(px(4.)).children(formats))
            .child(
                div()
                    .flex()
                    .items_center()
                    .mt(px(12.))
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(rgb(t.edge))
                    .child(
                        self.button(
                            "save-smart",
                            "保存为智能文件夹…",
                            cx,
                            |s, e, w, cx| s.show_menu(Menu::Smart, e.position(), w, cx),
                        )
                        .tab_index(0)
                        .focus_visible(move |d| d.bg(rgb(t.hover)))
                        .px(px(4.))
                        .h(px(28.))
                        .gap(px(6.))
                        .text_size(px(12.))
                        .child(icon("smart", 15., t.accent))
                        .child("保存为智能文件夹…"),
                    )
                    .child(div().flex_1())
                    .child(
                        self.button_base("filter-done", "完成", cx, |_, _, _, _| {})
                            .tab_index(0)
                            .focus_visible(move |d| d.border_1().border_color(rgb(t.ink)))
                            .h(px(28.))
                            .px(px(14.))
                            .rounded(px(5.))
                            .bg(rgb(t.primary))
                            .text_color(rgb(0xffffff))
                            .hover(|d| d.bg(rgb(0x515caa)))
                            .active(|d| d.bg(rgb(0x47529b)))
                            .child("完成"),
                    ),
            )
    }
}

#[test]
fn toggling_tag_state_only_replaces_the_previous_choice() {
    let mut q = Query {
        folder: "album".into(),
        text: "鹤".into(),
        rating: 4,
        ..Default::default()
    };
    for (choice, expected) in [(false, Some(false)), (true, Some(true)), (true, None)] {
        toggle_tags(&mut q, choice);
        assert_eq!(q.has_tags, expected);
        assert_eq!(q.folder, "album");
        assert_eq!(q.text, "鹤");
        assert_eq!(q.rating, 4);
    }
}
