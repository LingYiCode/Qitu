// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{Role, Stateful, canvas, fill, uniform_list};
use std::ops::Range;

// Keep the scroll cue outside the rows' click targets, without shifting
// either column when a search reduces the list to one page.
const SCROLL_GUTTER: f32 = 8.;
const VARIANT_NOTE: &str = "大小写、全半角等不同写法会一并移除。";

fn coverage_column() -> Div {
    div()
        .flex_none()
        .w(px(148.))
        .pr(px(6.))
        .whitespace_nowrap()
        .text_right()
}

impl TagBatch {
    fn row(&self, position: usize, t: Theme, cx: &mut Context<Viewer>) -> Stateful<Div> {
        let id = self.list.visible[position];
        let tag = &self.list.tags[id];
        let checked = self.list.checked.contains(&id);
        let cursor = self.list.cursor == position;
        let total = self.targets.ids.len();
        let all = tag.count == total;
        let coverage = format!(
            "{}   {} / {total}",
            if all { "全部" } else { "部分" },
            tag.count
        );
        let token = self.search.entity_id();
        let checkbox = div()
            .flex_none()
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(if checked { t.accent } else { t.muted }))
            .when(checked, |d| {
                d.bg(rgb(t.primary)).child(icon("check", 14., 0xffffff))
            });
        div()
            .id(("batch-tag", id))
            .role(Role::CheckBox)
            .aria_label(format!("{}，{coverage}", tag.label))
            .when(tag.has_variants, |d| {
                d.aria_description(VARIANT_NOTE)
                    .tooltip(shell::tip(t, format!("{}\n{VARIANT_NOTE}", tag.label)))
            })
            .aria_toggled(checked.into())
            .aria_position_in_set(position + 1)
            .aria_size_of_set(self.list.visible.len())
            .when(cursor, |d| d.aria_active_descendant())
            .flex()
            .items_center()
            // GPUI lays out each virtual item as its own root.
            .w_full()
            .min_w_0()
            .h(px(34.))
            .pl(px(8.))
            .gap(px(10.))
            .rounded(px(5.))
            .cursor_pointer()
            .when(cursor, |d| d.bg(rgb(t.active)))
            .hover(move |d| d.bg(rgb(t.hover)))
            .active(move |d| d.bg(rgb(t.active)))
            .capture_any_mouse_down(cx.listener(Viewer::begin_press))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if e.click_count() > 1 || !s.prepare_click(e, w, cx) {
                    return;
                }
                if let Some(batch) = s.tag_batch_mut(token)
                    && batch.list.visible.get(position) == Some(&id)
                    && !batch.search.read(cx).composing()
                {
                    batch.toggle(position);
                    batch.search.update(cx, |field, cx| field.focus(w, cx));
                    cx.notify();
                }
            }))
            .child(checkbox)
            .child(
                div()
                    .id(("batch-label", id))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(!tag.has_variants, |d| {
                        d.tooltip(shell::tip(t, tag.label.clone()))
                    })
                    .child(tag.label.clone()),
            )
            .when(tag.has_variants, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(rgb(t.accent))
                        .child("多种写法"),
                )
            })
            .child(
                coverage_column()
                    .text_size(px(12.))
                    .text_color(rgb(if all { t.ink } else { t.muted }))
                    .child(coverage),
            )
    }

    fn rows(&self, t: Theme, cx: &mut Context<Viewer>) -> Div {
        let list = div().relative().w_full().flex_1().min_h_0();
        if self.list.visible.is_empty() {
            let empty = if self.loading {
                "正在统计所选素材的标签…"
            } else if self.list.tags.is_empty() {
                "所选素材都没有标签"
            } else if self.list.reviewing {
                "尚未勾选标签"
            } else {
                "没有匹配的标签"
            };
            return list
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(t.muted))
                .child(empty);
        }
        let token = self.search.entity_id();
        let scroll = self.scroll.0.borrow().base_handle.clone();
        let indicator = canvas(
            |_, _, _| (),
            move |area, (), window, _| {
                if let Some((top, length, _)) = scroll_thumb(&scroll) {
                    let bar = Bounds {
                        origin: point(area.left(), area.top() + px(top)),
                        size: size(area.size.width, px(length)),
                    };
                    window.paint_quad(fill(bar, rgb(t.muted)).corner_radii(px(2.)));
                }
            },
        )
        .absolute()
        .right(px(2.))
        .top_0()
        .bottom_0()
        .w(px(4.));
        list.child(
            uniform_list(
                "batch-list",
                self.list.visible.len(),
                cx.processor(move |s, range: Range<usize>, _, cx| {
                    let t = s.theme;
                    let Some(batch) = s.tag_batch_mut(token) else {
                        return vec![];
                    };
                    range.map(|i| batch.row(i, t, cx)).collect()
                }),
            )
            .size_full()
            .min_w_0()
            .pr(px(SCROLL_GUTTER))
            .track_scroll(&self.scroll),
        )
        .child(indicator)
    }

    fn review_button(&self, t: Theme, cx: &mut Context<Viewer>) -> Stateful<Div> {
        let token = self.search.entity_id();
        let title = if self.list.reviewing {
            "查看全部标签".to_owned()
        } else {
            format!("只看已勾选 {}", self.list.checked.len())
        };
        div()
            .id("review-tags")
            .role(Role::Button)
            .aria_label(title.clone())
            .aria_toggled(self.list.reviewing.into())
            .track_focus(&self.review)
            .border_1()
            .border_color(rgba(0))
            .focus_visible(move |d| d.border_color(rgb(t.accent)))
            .h(px(26.))
            .px(px(6.))
            .rounded(px(5.))
            .text_color(rgb(t.accent))
            .flex()
            .items_center()
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(t.hover)))
            .active(move |d| d.bg(rgb(t.active)))
            .capture_any_mouse_down(cx.listener(Viewer::begin_press))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if e.click_count() <= 1
                    && s.prepare_click(e, w, cx)
                    && let Some(batch) = s.tag_batch_mut(token)
                    && !batch.search.read(cx).composing()
                {
                    batch.review_checked(w, cx);
                }
            }))
            .child(title)
    }

    fn confirm_button(&self, t: Theme, cx: &mut Context<Viewer>) -> Stateful<Div> {
        let token = self.search.entity_id();
        let revision = self.list.revision;
        let count = self.list.checked.len();
        let label = if count == 0 {
            "移除标签".to_owned()
        } else if self.list.hidden != 0 {
            format!("核对 {count} 个标签")
        } else {
            format!("移除 {count} 个标签")
        };
        let button = div()
            .id(("remove-checked-tags", revision))
            .role(Role::Button)
            .aria_label(label.clone())
            .h(px(32.))
            .px(px(14.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .child(label);
        if count == 0 {
            return button
                .aria_description("请先勾选要移除的标签")
                .bg(rgb(t.hover))
                .text_color(rgb(t.muted));
        }
        let mut scope = format!("仅处理所选 {} 项素材", self.targets.ids.len());
        if self.list.checked_with_variants > 0 {
            scope.push('。');
            scope.push_str(VARIANT_NOTE);
        }
        button
            .aria_description(scope)
            .track_focus(&self.confirm)
            .border_2()
            .border_color(rgba(0))
            .focus_visible(move |d| d.border_color(rgb(t.ink)))
            .cursor_pointer()
            .bg(rgb(t.primary))
            .text_color(rgb(0xffffff))
            .hover(|d| d.opacity(0.9))
            .active(|d| d.opacity(0.76))
            .capture_any_mouse_down(cx.listener(Viewer::begin_press))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if e.click_count() <= 1 && s.prepare_click(e, w, cx) {
                    s.confirm_tag_batch(token, revision, w, cx);
                }
            }))
    }

    pub(in crate::app::menus) fn panel(
        &self,
        height: f32,
        window: &Window,
        viewer: &Viewer,
        cx: &mut Context<Viewer>,
    ) -> Stateful<Div> {
        let t = viewer.theme;
        let title = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(32.))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(17.))
                    .child("批量移除标签"),
            )
            .child(viewer.tool("close", "关闭", false, cx, |_, _, _| {}));
        let total = self.targets.ids.len();
        let description = if self.list.checked_with_variants > 0 {
            format!("仅限所选 {total} 项。{VARIANT_NOTE}Ctrl+Z 撤销。")
        } else {
            format!("仅从所选 {total} 项素材移除勾选的标签，可按 Ctrl+Z 撤销。")
        };
        let headings = div()
            .w_full()
            .pr(px(SCROLL_GUTTER))
            .flex_none()
            .flex()
            .items_center()
            .h(px(36.))
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(format!("标签  {}", self.list.visible.len())),
            )
            .when(!self.list.checked.is_empty() || self.list.reviewing, |d| {
                d.child(self.review_button(t, cx))
            })
            .child(coverage_column().child("覆盖范围"));
        let hint = if self.list.hidden != 0 {
            format!("还有 {} 个勾选项未显示", self.list.hidden)
        } else {
            "↑ ↓ 选择    Enter 勾选".to_owned()
        };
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
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(hint),
            )
            .child(
                viewer
                    .button("cancel-batch-tags", "取消", cx, |_, _, _, _| {})
                    .track_focus(&self.cancel)
                    .border_1()
                    .border_color(rgba(0))
                    .focus_visible(move |d| d.border_color(rgb(t.accent)))
                    .h(px(32.))
                    .px(px(14.))
                    .bg(rgb(t.bar))
                    .child("取消"),
            )
            .child(self.confirm_button(t, cx));
        div()
            .id("tag-batch-dialog")
            .role(Role::Dialog)
            .aria_label("批量移除标签")
            .aria_description(description.clone())
            .h(px(height - 2.))
            .w_full()
            .flex()
            .flex_col()
            .p(px(20.))
            .child(title)
            .child(
                div()
                    .flex_none()
                    .mt(px(4.))
                    .mb(px(12.))
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(description),
            )
            .child(
                div()
                    .flex_none()
                    .rounded(px(6.))
                    .when(self.search.read(cx).is_focused(window), |d| {
                        d.bg(rgb(t.active))
                    })
                    .child(self.search.clone()),
            )
            .child(headings)
            .child(self.rows(t, cx))
            .child(footer)
    }
}
