// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

const ROWS: usize = 9;
const COMMANDS: usize = 2 * ROWS;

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
            Command::new("保存为智能文件夹…", "smart", "", |s, w, cx| {
                s.show_menu(Menu::Smart, Point::default(), w, cx)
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
            .when(selected && !self.query.trash),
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
            Command::new("快捷键与关于", "help", "F1", |s, w, cx| {
                s.show_menu(Menu::Help, Point::default(), w, cx)
            }),
        ]
    }

    pub(in crate::app) fn main_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.popup.as_ref().is_none_or(|p| p.menu != Menu::Main) {
            return false;
        }
        let commands = self.commands();
        let current = self.navigation.main_index.unwrap_or(0);
        let (start, delta) = match key {
            "up" => ((current + COMMANDS - 1) % COMMANDS, COMMANDS - 1),
            "down" => ((current + 1) % COMMANDS, 1),
            "left" | "right" => ((current + ROWS) % COMMANDS, 1),
            "home" => (0, 1),
            "end" => (COMMANDS - 1, COMMANDS - 1),
            "enter" | "space" => {
                let command = commands[current];
                if command.enabled {
                    self.popup = None;
                    self.focus.focus(window, cx);
                    (command.run)(self, window, cx);
                    cx.notify();
                }
                return true;
            }
            "f10" => {
                self.popup = None;
                self.focus.focus(window, cx);
                cx.notify();
                return true;
            }
            _ => return false,
        };
        self.navigation.main_index = (0..COMMANDS)
            .map(|n| (start + delta * n) % COMMANDS)
            .find(|&i| commands[i].enabled);
        cx.notify();
        true
    }

    pub(super) fn main_menu(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let commands = self.commands();
        let mut column = |start: usize, upper: &'static str, lower: &'static str| {
            let mut body = div().flex_1().min_w_0().px(px(6.));
            for (i, &cmd) in commands.iter().enumerate().skip(start).take(ROWS) {
                if i == start || i == start + 5 {
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(26.))
                            .px(px(8.))
                            .text_size(px(12.))
                            .text_color(rgb(t.muted))
                            .when(i > start, |d| {
                                d.mt(px(4.)).border_t_1().border_color(rgb(t.edge))
                            })
                            .child(if i == start { upper } else { lower }),
                    );
                }
                let focused = self.navigation.main_index == Some(i);
                let row = if cmd.enabled {
                    self.button(("command", i), cmd.name, cx, move |s, _, w, cx| {
                        (cmd.run)(s, w, cx)
                    })
                    .when(focused, |d| {
                        d.aria_active_descendant()
                            .bg(rgb(t.active))
                            .text_color(rgb(t.accent))
                    })
                    .when(!cmd.key.is_empty(), |d| d.aria_keyshortcuts(cmd.key))
                } else {
                    div().id(("command", i)).flex().items_center().opacity(0.45)
                };
                body = body.child(
                    row.h(px(30.))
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
                                    .text_color(rgb(t.muted))
                                    .text_size(px(12.))
                                    .child(cmd.key),
                            )
                        }),
                );
            }
            body
        };
        div()
            .flex()
            .py(px(6.))
            .child(column(0, "素材库", "导入与导出"))
            .child(div().w(px(1.)).bg(rgb(t.edge)))
            .child(column(ROWS, "编辑与整理", "视图与帮助"))
    }
}
