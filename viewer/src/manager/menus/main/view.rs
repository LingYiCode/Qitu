// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{AccessibleAction, Role, Stateful};
use model::GAP;

struct Entry {
    row: Row,
    label: &'static str,
    symbol: &'static str,
    key: &'static str,
    checked: Option<bool>,
    enabled: bool,
    reason: Option<&'static str>,
    divider: bool,
}

impl Panel {
    fn surface(
        self,
        viewer: &Viewer,
        id: &'static str,
        scroll: &ScrollHandle,
        cx: &mut Context<Viewer>,
    ) -> Stateful<Div> {
        let t = viewer.theme;
        div()
            .id(id)
            .role(Role::Menu)
            .occlude()
            .absolute()
            .left(px(self.x))
            .top(px(self.y))
            .w(px(self.width))
            .h(px(self.height))
            .overflow_y_scroll()
            .track_scroll(scroll)
            .p(px(6.))
            .rounded(px(10.))
            .bg(rgb(if viewer.prefs.dark { t.soft } else { t.bg }))
            .border_1()
            .border_color(rgb(t.edge))
            .shadow_xl()
            .on_mouse_move(cx.listener(Viewer::main_outside))
    }
}

fn reveal(panel: Stateful<Div>, id: usize, animate: bool) -> AnyElement {
    if animate {
        panel
            .with_animation(
                ("main-reveal", id),
                Animation::new(Duration::from_millis(110)).with_easing(ease_out_quint()),
                |panel, progress| panel.opacity(0.62 + progress * 0.38),
            )
            .into_any_element()
    } else {
        panel.into_any_element()
    }
}

impl MainMenu {
    fn row(
        &self,
        entry: Entry,
        height: f32,
        child: Option<Panel>,
        t: Theme,
        cx: &mut Context<Viewer>,
    ) -> Div {
        let Entry {
            row,
            label,
            symbol,
            key,
            checked,
            enabled,
            reason,
            divider,
        } = entry;
        let (id, branch, open) = match row {
            Row::Group(i) => (
                ("main-group", i),
                ROOT[i].direct.is_none().then_some(i),
                self.cursor.expanded == Some(i),
            ),
            Row::Command(group, i) => ((ROOT[group].name, i), None, false),
        };
        let hot = enabled && self.cursor.hot == Some(row);
        let selected = open || (hot && !matches!(row, Row::Group(_)));
        let parent = open && matches!(self.cursor.hot, Some(Row::Command(_, _)));
        let color = if selected { t.accent } else { t.muted };
        let base = div()
            .id(id)
            .role(if checked.is_some() {
                Role::MenuItemCheckBox
            } else {
                Role::MenuItem
            })
            .aria_label(label)
            .when_some(branch, |d, group| {
                // Expanded controls receive Expand/Collapse from UIA instead of Click.
                let viewer = cx.weak_entity();
                let action = if open {
                    AccessibleAction::Collapse
                } else {
                    AccessibleAction::Expand
                };
                d.aria_expanded(open)
                    .on_a11y_action(action, move |_, window, cx| {
                        let _ = viewer.update(cx, |s, cx| {
                            let Some(menu) = s.main_mut() else { return };
                            if open && menu.cursor.expanded == Some(group) {
                                menu.pending = None;
                                menu.origin = None;
                                menu.focus(row);
                                cx.notify();
                            } else if !open && menu.cursor.expanded != Some(group) {
                                s.activate_main(row, true, window, cx);
                            }
                        });
                    })
            })
            .when_some(checked, |d, active| d.aria_toggled(active.into()))
            .when(!key.is_empty(), |d| d.aria_keyshortcuts(key))
            .when(hot, |d| d.aria_active_descendant())
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, w, cx| {
                s.main_pointer(enabled.then_some(row), child, e, w, cx)
            }));
        let button = if enabled {
            base.cursor_pointer()
                .capture_any_mouse_down(cx.listener(Viewer::main_press))
                .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    if e.click_count() <= 1 && s.menu_open(Menu::Main) && s.prepare_click(e, w, cx)
                    {
                        s.activate_main(row, false, w, cx);
                    }
                }))
                .when(hot || open, |d| {
                    d.bg(rgb(if selected && !parent {
                        t.active
                    } else {
                        t.hover
                    }))
                })
                .active(move |d| d.bg(rgb(t.active)))
        } else {
            crate::platform::aria_disabled(base)
                .when_some(reason, |d, why| {
                    d.aria_description(why).tooltip(shell::tip(t, why))
                })
                .opacity(0.48)
        };
        let button = button
            .flex()
            .items_center()
            .w_full()
            .h(px(height))
            .px(px(10.))
            .gap(px(9.))
            .rounded(px(6.))
            .when(selected, |d| d.text_color(rgb(t.accent)))
            .child(icon(
                symbol,
                16.,
                if checked == Some(true) {
                    t.accent
                } else {
                    color
                },
            ))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(checked == Some(true), |d| {
                d.child(icon("check", 14., t.accent))
            })
            .when(branch.is_some(), |d| {
                d.child(icon("chevron-right", 14., color))
            })
            .when(!key.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(rgb(color))
                        .child(key),
                )
            });
        // Keep the divider with its row so scroll_to_item always uses catalog indices.
        div()
            .when(divider, |d| {
                d.child(
                    div()
                        .h(px(GAP))
                        .flex()
                        .items_center()
                        .px(px(7.))
                        .child(div().w_full().h(px(1.)).bg(rgb(t.line))),
                )
            })
            .child(button)
    }

    pub(in crate::app::menus) fn render(
        &self,
        viewer: &Viewer,
        layer: Div,
        viewport: (f32, f32),
        cx: &mut Context<Viewer>,
    ) -> AnyElement {
        let root = Panel::place(
            viewport,
            None,
            TOP - 4.,
            ROOT.len(),
            ROOT.iter().filter(|h| h.divider).count(),
        );
        let child = self.cursor.expanded.map(|group| {
            let commands: Vec<Command> = viewer.main_commands(group);
            let gaps = ROOT[..=group].iter().filter(|h| h.divider).count();
            let top = root.y
                + root.row * group as f32
                + gaps as f32 * GAP
                + f32::from(self.root_scroll.offset().y);
            let bounds = Panel::place(
                viewport,
                Some(root),
                top,
                commands.len(),
                commands.iter().filter(|c| c.divider).count(),
            );
            (group, commands, bounds)
        });
        let mut panel = root
            .surface(viewer, "main-menu", &self.root_scroll, cx)
            .aria_label("栖图主菜单");
        for (i, header) in ROOT.iter().enumerate() {
            let entry = Entry {
                row: Row::Group(i),
                label: header.name,
                symbol: header.icon,
                key: header.key,
                checked: None,
                enabled: true,
                reason: None,
                divider: header.divider,
            };
            panel = panel.child(self.row(
                entry,
                root.row,
                child.as_ref().map(|item| item.2),
                viewer.theme,
                cx,
            ));
        }
        let mut layer = layer.child(reveal(panel, ROOT.len(), self.fade_root && viewer.motion));
        if let Some((group, commands, bounds)) = child {
            // The gap is visually open, but moving or pressing here stays inside
            // the menu. The dismiss layer and the workspace must not receive it.
            let (left, width) = bounds.bridge();
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(bounds.y))
                    .w(px(width))
                    .h(px(bounds.height))
                    .occlude()
                    .on_mouse_move(cx.listener(Viewer::main_outside))
                    .on_any_mouse_down(cx.listener(Viewer::main_press)),
            );
            let mut panel = bounds
                .surface(viewer, "main-submenu", &self.child_scroll, cx)
                .aria_label(format!("{}子菜单", ROOT[group].name));
            for (i, cmd) in commands.into_iter().enumerate() {
                let entry = Entry {
                    row: Row::Command(group, i),
                    label: cmd.name,
                    symbol: cmd.icon,
                    key: cmd.key,
                    checked: cmd.checked,
                    enabled: cmd.enabled,
                    reason: cmd.reason,
                    divider: cmd.divider,
                };
                panel = panel.child(self.row(entry, bounds.row, None, viewer.theme, cx));
            }
            layer = layer.child(reveal(panel, group, self.fade_child && viewer.motion));
        }
        layer.into_any_element()
    }
}
