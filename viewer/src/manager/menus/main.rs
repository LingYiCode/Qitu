// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

const ROWS: usize = 8;
const FOOTER: usize = 2 * ROWS;
const COMMANDS: usize = FOOTER + 3;

#[derive(Debug, PartialEq, Eq)]
enum MainAction {
    Focus(usize),
    Run(usize),
    Close,
    Ignore,
}

fn main_action(
    key: &str,
    current: Option<usize>,
    enabled: impl Fn(usize) -> bool,
) -> Option<MainAction> {
    use MainAction::*;

    // A pointer-opened menu starts without a highlight. Enter must never
    // launch an invisible default action, including over a disabled row.
    let last = COMMANDS - 1;
    let (start, step) = match key {
        "enter" | "space" => {
            return Some(current.filter(|&i| enabled(i)).map_or(Ignore, Run));
        }
        "f10" => return Some(Close),
        "up" => (current.map_or(last, |i| i + last), last),
        "down" => (current.map_or(0, |i| i + 1), 1),
        "home" => (0, 1),
        "end" => (last, last),
        "left" | "right" => {
            if let Some(i) = current.filter(|&i| i >= FOOTER) {
                let count = COMMANDS - FOOTER;
                let step = if key == "left" { count - 1 } else { 1 };
                return Some(
                    (1..=count)
                        .map(|n| FOOTER + (i - FOOTER + n * step) % count)
                        .find(|&i| enabled(i))
                        .map_or(Ignore, Focus),
                );
            }
            let target = current.map_or(if key == "left" { 0 } else { ROWS }, |i| {
                (i + ROWS) % FOOTER
            });
            let column = target / ROWS * ROWS;
            return Some(
                (0..ROWS)
                    .map(|n| column + (target + n) % ROWS)
                    .find(|&i| enabled(i))
                    .map_or(Ignore, Focus),
            );
        }
        _ => return None,
    };
    Some(
        (0..COMMANDS)
            .map(|n| (start + step * n) % COMMANDS)
            .find(|&i| enabled(i))
            .map_or(Ignore, Focus),
    )
}

#[derive(Clone, Copy)]
struct Command {
    name: &'static str,
    icon: &'static str,
    key: &'static str,
    enabled: bool,
    run: fn(&mut Viewer, &mut Window, &mut Context<Viewer>),
}

impl Command {
    fn new(
        name: &'static str,
        icon: &'static str,
        key: &'static str,
        run: fn(&mut Viewer, &mut Window, &mut Context<Viewer>),
    ) -> Self {
        Self {
            name,
            icon,
            key,
            enabled: true,
            run,
        }
    }

    fn when(mut self, available: bool) -> Self {
        self.enabled = available;
        self
    }
}

impl Viewer {
    // Mouse and keyboard share a single list, including command availability.
    fn commands(&self) -> [Command; COMMANDS] {
        let selected = !self.selection.is_empty();
        let is_demo = self.demo.is_some();
        [
            Command::new("打开已有素材库…", "folder-open", "", |s, _, cx| {
                s.choose(Picker::Open, cx)
            }),
            Command::new("新建素材库…", "library-case", "", |s, _, cx| {
                s.choose(Picker::Create, cx)
            }),
            Command::new(
                if is_demo {
                    "返回我的素材库"
                } else {
                    "浏览示例库"
                },
                "library",
                "",
                |s, _, cx| {
                    if s.demo.is_some() {
                        s.personal(Vec::new(), cx)
                    } else {
                        s.open(Destination::Demo, Vec::new(), cx)
                    }
                },
            ),
            Command::new("新建文件夹…", "folder-plus", "", |s, w, cx| {
                s.show_menu(Menu::Folder, Point::default(), w, cx)
            }),
            Command::new("导入文件…", "picture", "Ctrl+O", |s, _, cx| {
                s.choose(Picker::Files, cx)
            }),
            Command::new(
                "导入文件夹…",
                "folder",
                "Ctrl+Shift+O",
                |s, _, cx| s.choose(Picker::Folder, cx),
            ),
            Command::new("从 Eagle 资源库迁入…", "import", "", |s, _, cx| {
                s.choose(Picker::Eagle, cx)
            }),
            Command::new("导出原文件…", "download", "", |s, _, cx| {
                s.choose(Picker::Export, cx)
            })
            .when(selected),
            Command::new("撤销上一步", "undo", "Ctrl+Z", |s, _, cx| s.undo(cx))
                .when(self.catalog.library().can_undo()),
            Command::new("全选", "check", "Ctrl+A", |s, _, cx| {
                s.selection = s.catalog.visible.iter().copied().collect();
                s.sync_inputs(cx);
            })
            .when(!self.catalog.visible.is_empty()),
            Command::new("加入文件夹…", "folder-plus", "", |s, w, cx| {
                s.show_menu(Menu::Assign, Point::default(), w, cx)
            })
            .when(
                self.catalog
                    .selected_asset(&self.selection)
                    .is_some_and(|item| item.removed == 0),
            ),
            Command::new("保存为智能文件夹…", "smart", "", |s, w, cx| {
                s.show_menu(Menu::Smart, Point::default(), w, cx)
            }),
            Command::new("相似图查重", "find", "", |s, _, cx| {
                s.scan_duplicates(duplicates::Level::Balanced, cx)
            })
            .when(self.counts.as_ref().is_some_and(|c| c.all >= 2)),
            Command::new("快速切换…", "quick", "J", |s, w, cx| {
                s.show_menu(Menu::Quick, Point::default(), w, cx)
            }),
            Command::new(
                if self.sidebar || self.details {
                    "隐藏两侧面板"
                } else {
                    "恢复两侧面板"
                },
                "left-panel",
                "Tab",
                |s, _, cx| s.toggle_panels(cx),
            ),
            Command::new(
                if self.details {
                    "隐藏详情"
                } else {
                    "显示详情"
                },
                "right-panel",
                "I",
                |s, _, cx| s.toggle_details(cx),
            ),
            Command::new("偏好设置…", "settings", "Ctrl+,", |s, w, cx| {
                s.open_settings(w, cx)
            }),
            Command::new("快捷键帮助", "help", "F1", |s, w, cx| {
                s.show_menu(Menu::Help, Point::default(), w, cx)
            }),
            Command::new("关于栖图", "info", "", Self::open_about),
        ]
    }

    pub(in crate::app) fn main_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.menu_open(Menu::Main) {
            return false;
        }
        let commands = self.commands();
        match main_action(key, self.navigation.main_index, |i| commands[i].enabled) {
            Some(MainAction::Focus(i)) => self.navigation.main_index = Some(i),
            Some(MainAction::Run(i)) => {
                self.popup = None;
                self.focus.focus(window, cx);
                (commands[i].run)(self, window, cx);
            }
            Some(MainAction::Close) => {
                self.popup = None;
                self.focus.focus(window, cx);
            }
            Some(MainAction::Ignore) => return true,
            None => return false,
        }
        cx.notify();
        true
    }

    pub(super) fn main_menu(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let commands = self.commands();
        let mut item = |i: usize| {
            let cmd = commands[i];
            let focused = cmd.enabled && self.navigation.main_index == Some(i);
            let row = if cmd.enabled {
                self.button_base(("command", i), cmd.name, cx, move |s, _, w, cx| {
                    (cmd.run)(s, w, cx)
                })
                .active(move |d| d.bg(rgb(t.hover)))
                .when(focused, |d| {
                    d.aria_active_descendant()
                        .bg(rgb(t.active))
                        .text_color(rgb(t.accent))
                })
            } else {
                crate::platform::aria_disabled(div().id(("command", i)))
                    .role(gpui::Role::Button)
                    .aria_label(cmd.name)
                    .flex()
                    .items_center()
                    .opacity(0.45)
            };
            row.on_hover(cx.listener(move |s, hovered: &bool, _, cx| {
                let index = cmd.enabled.then_some(i);
                if *hovered && s.menu_open(Menu::Main) && s.navigation.main_index != index {
                    s.navigation.main_index = index;
                    cx.notify();
                }
            }))
            .when(!cmd.key.is_empty(), |d| d.aria_keyshortcuts(cmd.key))
            .h(px(30.))
            .rounded(px(5.))
            .w_full()
            .gap(px(8.))
            .px(px(8.))
            .child(icon(
                cmd.icon,
                16.,
                if focused { t.accent } else { t.muted },
            ))
            .child(div().flex_1().min_w_0().truncate().child(cmd.name))
            .when(!cmd.key.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_color(rgb(if focused { t.accent } else { t.muted }))
                        .text_size(px(12.))
                        .child(cmd.key),
                )
            })
        };
        let mut column = |start: usize, upper: &'static str, lower: &'static str| {
            let mut body = div().flex_1().min_w_0().px(px(6.));
            for i in start..start + ROWS {
                if i == start || i == start + ROWS / 2 {
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(24.))
                            .px(px(8.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(t.muted))
                            .when(i > start, |d| {
                                d.mt(px(4.)).border_t_1().border_color(rgb(t.edge))
                            })
                            .child(if i == start { upper } else { lower }),
                    );
                }
                body = body.child(item(i));
            }
            body
        };
        let columns = div()
            .flex()
            .py(px(6.))
            .child(column(0, "素材库", "导入与导出"))
            .child(div().w(px(1.)).bg(rgb(t.edge)))
            .child(column(ROWS, "编辑与整理", "视图与查找"));
        let mut footer = div()
            .flex()
            .border_t_1()
            .border_color(rgb(t.edge))
            .p(px(6.))
            .gap(px(4.));
        for i in FOOTER..COMMANDS {
            footer = footer.child(div().flex_1().min_w_0().child(item(i)));
        }
        div().child(columns).child(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::{COMMANDS, FOOTER, MainAction::*, ROWS, main_action};

    #[test]
    fn pointer_open_cannot_activate_an_unhighlighted_command() {
        for key in ["enter", "space"] {
            assert_eq!(main_action(key, None, |_| true), Some(Ignore));
            assert_eq!(main_action(key, Some(4), |i| i != 4), Some(Ignore));
        }
    }

    #[test]
    fn first_arrow_after_pointer_open_includes_the_edge_command() {
        assert_eq!(main_action("down", None, |_| true), Some(Focus(0)));
        assert_eq!(main_action("up", None, |_| true), Some(Focus(COMMANDS - 1)));
        assert_eq!(
            main_action("right", None, |i| i != ROWS),
            Some(Focus(ROWS + 1))
        );
    }

    #[test]
    fn arrows_continue_from_hover_and_skip_disabled_commands() {
        assert_eq!(main_action("down", Some(3), |i| i != 4), Some(Focus(5)));
        assert_eq!(
            main_action("left", Some(FOOTER - 1), |i| i != ROWS - 1),
            Some(Focus(0))
        );
        assert_eq!(main_action("enter", Some(5), |_| true), Some(Run(5)));
    }

    #[test]
    fn settings_help_and_about_are_one_keyboard_row_below_both_columns() {
        let about = COMMANDS - 1;
        assert_eq!(
            main_action("down", Some(FOOTER - 1), |_| true),
            Some(Focus(FOOTER))
        );
        assert_eq!(
            main_action("right", Some(FOOTER), |_| true),
            Some(Focus(FOOTER + 1))
        );
        assert_eq!(
            main_action("right", Some(about), |_| true),
            Some(Focus(FOOTER))
        );
        assert_eq!(
            main_action("left", Some(FOOTER), |_| true),
            Some(Focus(about))
        );
        assert_eq!(
            main_action("left", Some(about), |i| i != FOOTER + 1),
            Some(Focus(FOOTER))
        );
        assert_eq!(
            main_action("enter", Some(about), |_| true),
            Some(Run(about))
        );
    }

    #[test]
    fn keyboard_navigation_wraps_and_preserves_escape_handling() {
        assert_eq!(
            main_action("up", Some(0), |_| true),
            Some(Focus(COMMANDS - 1))
        );
        assert_eq!(main_action("home", Some(3), |i| i != 0), Some(Focus(1)));
        assert_eq!(
            main_action("end", Some(3), |_| true),
            Some(Focus(COMMANDS - 1))
        );
        assert_eq!(main_action("f10", Some(0), |_| true), Some(Close));
        assert_eq!(main_action("escape", Some(0), |_| true), None);
    }
}
