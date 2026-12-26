// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{ElementId, Role, SharedString, Stateful, uniform_list};
use std::ops::Range;

impl TagPaths {
    fn button(
        &self,
        id: impl Into<ElementId>,
        label: String,
        action: Action,
        t: Theme,
        cx: &mut Context<Viewer>,
    ) -> Stateful<Div> {
        let token = self.search.entity_id();
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .tooltip(shell::tip(t, label))
            .flex()
            .items_center()
            .rounded(px(5.))
            .h(px(30.))
            .px(px(7.))
            .gap(px(5.))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(t.hover)))
            .active(move |d| d.bg(rgb(t.active)))
            .capture_any_mouse_down(cx.listener(Viewer::begin_press))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if e.click_count() <= 1 && s.prepare_click(e, w, cx) {
                    s.tag_path_action(token, action, w, cx);
                }
            }))
    }

    fn row(&self, pos: usize, t: Theme, cx: &mut Context<Viewer>) -> Option<Stateful<Div>> {
        let entry = self.level.entry(pos)?;
        let name = entry.label();
        let path = if entry.name.trim().is_empty() {
            name.to_owned()
        } else {
            self.level.path(entry)
        };
        let branch = entry.descendants > 0;
        let active = pos == self.level.cursor;
        let color = if active { t.accent } else { t.muted };
        let hint = if branch {
            format!("查看「{path}」及全部下级标签的素材")
        } else {
            format!("查看「{path}」的 {} 张素材", entry.exact?)
        };
        let open = self
            .button("browse", hint, Action::Show { pos, exact: false }, t, cx)
            .h(px(36.))
            .flex_1()
            .min_w_0()
            .when(active, |d| {
                d.aria_keyshortcuts("Enter").text_color(rgb(color))
            })
            .child(icon(if branch { "tag-tree" } else { "tag" }, 16., color))
            .child(div().min_w_0().truncate().child(name.to_owned()))
            .when(branch, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child("含下级"),
                )
            })
            .when(!branch, |d| {
                d.child(div().flex_1()).child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(rgb(t.muted))
                        .child(format!("{} 张", entry.exact.unwrap_or_default())),
                )
            });
        let row = div()
            .id(SharedString::from(format!("tag-path-{path}")))
            .role(Role::Group)
            .aria_label(path.clone())
            .aria_position_in_set(pos + 1)
            .aria_size_of_set(self.level.rows.len())
            .w_full()
            .min_w_0()
            .h(px(36.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(5.))
            .when(active, |d| d.aria_active_descendant().bg(rgb(t.active)))
            .child(open);
        if !branch {
            return Some(row);
        }
        let down = self
            .button(
                "descendants",
                format!("展开「{path}」，查看下级标签 {} 种", entry.descendants),
                Action::Down(pos),
                t,
                cx,
            )
            .flex_none()
            .text_size(px(12.))
            .text_color(rgb(color))
            .child(format!("下级标签 {} 种", entry.descendants))
            .child(icon("chevron-right", 14., color));
        Some(
            row.when_some(entry.exact, |d, n| {
                d.child(
                    self.button(
                        "exact",
                        format!("仅查看「{path}」本标签的 {n} 张素材"),
                        Action::Show { pos, exact: true },
                        t,
                        cx,
                    )
                    .when(active, |d| d.aria_keyshortcuts("Shift+Enter"))
                    .text_size(px(12.))
                    .flex_none()
                    .border_1()
                    .border_color(rgb(t.edge))
                    .child(format!("仅本标签 · {n} 张")),
                )
            })
            .child(down),
        )
    }

    fn rows(&self, t: Theme, cx: &mut Context<Viewer>) -> Div {
        let count = self.level.rows.len();
        if count == 0 {
            return tag_list::empty(t, "本层没有匹配的标签");
        }
        let token = self.search.entity_id();
        tag_list::rows(
            t,
            &self.scroll,
            uniform_list(
                "tag-path-options",
                count,
                cx.processor(move |s, range: Range<usize>, _, cx| {
                    let Some(picker) = s
                        .popup
                        .as_ref()
                        .and_then(|p| p.tag_paths.as_ref())
                        .filter(|p| p.search.entity_id() == token)
                    else {
                        return Vec::new();
                    };
                    range.filter_map(|pos| picker.row(pos, t, cx)).collect()
                }),
            ),
        )
    }

    pub(in crate::app::menus) fn panel(
        &self,
        height: f32,
        viewer: &Viewer,
        cx: &mut Context<Viewer>,
    ) -> Stateful<Div> {
        let t = viewer.theme;
        let position = &self.level.parent;
        let arrows = if self.search.read(cx).text().is_empty() {
            "↑ ↓ 选择    ← 上级    → 下级"
        } else {
            "↑ ↓ 选择    Alt+← 上级    Alt+→ 下级"
        };
        let shortcuts = match self.level.entry(self.level.cursor) {
            Some(entry) if entry.descendants == 0 => "Enter 查看此标签    Esc 取消",
            Some(entry) if entry.exact.is_some() => {
                "Enter 查看（含下级）    Shift+Enter 仅本标签    Esc 取消"
            }
            Some(_) => "Enter 查看全部下级标签的素材    Esc 取消",
            None => "修改搜索词    Esc 取消",
        };
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(30.))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(17.))
                    .child("按层级浏览标签"),
            )
            .child(viewer.tool("close", "关闭标签层级", false, cx, |_, _, _| {}));
        let location = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(40.))
            .text_color(rgb(t.muted))
            .when_else(
                position.is_empty(),
                |d| d.child(icon("tag-tree", 16., t.muted)).child("全部标签"),
                |d| {
                    d.child(
                        self.button("tag-path-up", "返回上级标签".into(), Action::Up, t, cx)
                            .flex_none()
                            .child(icon("previous", 14., t.muted))
                            .child("上级"),
                    )
                    .child(
                        div()
                            .id("tag-parent")
                            .min_w_0()
                            .truncate()
                            .tooltip(shell::tip(t, position.clone()))
                            .text_color(rgb(t.ink))
                            .child(position.clone()),
                    )
                },
            );
        div()
            .id("tag-paths-dialog")
            .role(Role::Dialog)
            .aria_label("按层级浏览标签")
            .aria_description("按 Enter 查看，分支包含下级。按 Shift+Enter 仅查看本标签。搜索时按 Alt 加左右键切换层级。")
            .w_full()
            .h(px(height - 2.))
            .flex()
            .flex_col()
            .p(px(18.))
            .child(header)
            .child(location)
            .child(div().flex_none().capture_key_down(cx.listener(Viewer::tag_paths_key)).child(self.search.clone()))
            .child(div().flex_none().h(px(34.)).flex().items_center().justify_between()
                .text_size(px(12.)).text_color(rgb(t.muted))
                .child(format!("本层 {} 项", self.level.rows.len())).child(arrows))
            .child(self.rows(t, cx))
            .child(div().flex_none().border_t_1().border_color(rgb(t.line)).mt(px(6.)).pt(px(10.))
                .text_size(px(12.)).text_color(rgb(t.muted))
                .child(shortcuts))
    }
}
