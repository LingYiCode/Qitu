// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{
    Animation, AnimationExt, AnyElement, Div, FontWeight, Role, div, ease_out_quint, rgb, rgba,
};

enum Action {
    Retry(Picker),
    Migrate {
        destination: PathBuf,
        folder: String,
        session: u64,
        skipped: usize,
    },
}

pub(in crate::app) struct Dialog {
    title: &'static str,
    message: String,
    source: Option<PathBuf>,
    action: Action,
    buttons: [FocusHandle; 2],
}

fn location(id: &'static str, path: &Path, t: Theme) -> Div {
    let full = path.to_string_lossy().into_owned();
    div()
        .flex()
        .gap(px(12.))
        .items_center()
        .child(
            div()
                .flex_none()
                .w(px(68.))
                .text_color(rgb(t.muted))
                .child(id),
        )
        .child(
            div()
                .id(id)
                .min_w_0()
                .flex_1()
                .truncate()
                .text_ellipsis_start()
                .role(Role::Label)
                .aria_value(full.clone())
                .tooltip(shell::tip(t, full.clone()))
                .child(full),
        )
}

impl Viewer {
    pub(in crate::app) fn entry_error(
        &mut self,
        path: Option<PathBuf>,
        message: String,
        retry: Picker,
        cx: &mut Context<Self>,
    ) {
        self.entry = Some(Box::new(Dialog {
            title: match retry {
                Picker::Eagle => "无法迁入 Eagle 资源库",
                Picker::Folder => "无法导入所选文件夹",
                _ => "无法打开素材库",
            },
            message,
            source: path,
            action: Action::Retry(retry),
            buttons: [cx.focus_handle(), cx.focus_handle()],
        }));
        cx.notify();
    }

    pub(super) fn confirm_migration(
        &mut self,
        source: PathBuf,
        destination: PathBuf,
        skipped: usize,
        cx: &mut Context<Self>,
    ) {
        self.entry = Some(Box::new(Dialog {
            title: "迁入 Eagle 资源库？",
            message: "栖图会复制支持的素材，保留 Eagle 原库不变。重复文件不再复制，会合并标签和文件夹归属，已移入回收站的重复项会恢复。".into(),
            source: Some(source),
            action: Action::Migrate {
                destination,
                folder: self.query.folder.clone(),
                session: self.catalog.session,
                skipped,
            },
            buttons: [cx.focus_handle(), cx.focus_handle()],
        }));
        cx.notify();
    }

    fn finish_entry(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.entry.take() else {
            return;
        };
        self.focus.focus(window, cx);
        cx.notify();
        if !accept || self.work.is_some() {
            return;
        }
        match dialog.action {
            Action::Retry(kind) => self.choose(kind, cx),
            Action::Migrate {
                folder, session, ..
            } => {
                if self.catalog.session != session
                    || self.query.folder != folder
                    || self.draft.is_some()
                {
                    self.message("目标库或当前状态已变，请重新选择要迁入的库。", cx);
                    return;
                }
                // Check the source again before consenting to an import. A
                // removed marker must never turn this into a recursive folder scan.
                if let Some(source) = dialog.source {
                    self.inspect_entry(vec![source], Intent::Eagle, cx);
                }
            }
        }
    }

    pub(in crate::app) fn entry_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = &self.entry else { return };
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if event.is_held || mods.control || mods.platform || mods.alt {
            return;
        }
        let focused = dialog.buttons.iter().position(|b| b.is_focused(window));
        match key {
            "escape" => self.finish_entry(false, window, cx),
            "tab" | "left" | "right" => {
                let next = match key {
                    "left" => 0,
                    "right" => 1,
                    _ => focused.map_or(usize::from(mods.shift), |n| 1 - n),
                };
                dialog.buttons[next].focus(window, cx);
                cx.notify();
            }
            // An Enter released by the native picker cannot accept migration.
            "enter" | "space" => {
                if let Some(index) = focused {
                    self.finish_entry(index == 1, window, cx);
                }
            }
            _ => {}
        }
    }

    pub(in crate::app) fn entry_panel(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let d = self.entry.as_ref().expect("entry dialog");
        let t = self.theme;
        let migrate = matches!(d.action, Action::Migrate { .. });
        let confirm = if migrate {
            "确认迁入"
        } else {
            "重新选择"
        };
        let button = |accept: bool| {
            let focus = &d.buttons[usize::from(accept)];
            let label = if accept { confirm } else { "取消" };
            div()
                .id(if accept {
                    "entry-confirm"
                } else {
                    "entry-cancel"
                })
                .role(Role::Button)
                .aria_label(label)
                .track_focus(focus)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .h(px(34.))
                .px(px(17.))
                .rounded(px(7.))
                .border_1()
                .border_color(rgb(if accept { t.primary } else { t.edge }))
                .when(accept, |d| d.bg(rgb(t.primary)).text_color(rgb(0xffffff)))
                .when(focus.is_focused(window), |d| {
                    d.border_2().border_color(rgb(t.accent))
                })
                .hover(move |d| {
                    if accept {
                        d.opacity(0.87)
                    } else {
                        d.bg(rgb(t.hover))
                    }
                })
                .active(|d| d.opacity(0.7))
                .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    if e.click_count() <= 1 {
                        s.finish_entry(accept, w, cx);
                    }
                }))
                .child(label)
        };
        let mut paths = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(9.))
            .rounded(px(7.))
            .p(px(12.))
            .bg(rgb(t.bar));
        if let Some(source) = &d.source {
            paths = paths.child(location(
                if migrate { "来源" } else { "所选位置" },
                source,
                t,
            ));
        }
        let mut body = div()
            .id("entry-body")
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .id("entry-explanation")
                    .flex_none()
                    .role(Role::Label)
                    .aria_value(d.message.clone())
                    .line_height(px(21.))
                    .child(d.message.clone()),
            );
        if let Action::Migrate {
            destination,
            skipped,
            folder,
            ..
        } = &d.action
        {
            let target = if self.catalog.library.is_some() && self.demo.is_none() {
                "当前库"
            } else if self.prefs.root.is_some() {
                "上次的库"
            } else {
                "个人库"
            };
            paths = paths.child(location(target, destination, t));
            if self.demo.is_none()
                && !folder.is_empty()
                && let Some(row) = self
                    .catalog
                    .library
                    .as_ref()
                    .and_then(|lib| lib.folders.iter().find(|f| f.id == *folder))
            {
                paths = paths.child(location("库内文件夹", Path::new(&row.name), t));
            }
            if *skipped > 0 {
                let warning = format!("本次仅迁入这个 Eagle 库，另外 {skipped} 个项目不会导入。");
                body = body.child(
                    div()
                        .id("entry-ignored-items")
                        .flex_none()
                        .role(Role::Label)
                        .aria_value(warning.clone())
                        .text_color(rgb(t.accent))
                        .child(warning),
                );
            }
        }
        if d.source.is_some() {
            body = body.child(paths);
        }
        let panel = div()
            .id("library-entry")
            .role(Role::Dialog)
            .aria_label(d.title)
            .aria_description("用 Tab 选择操作，回车确认，Esc 取消。")
            .occlude()
            .flex()
            .flex_col()
            .w(px(
                (f32::from(window.viewport_size().width) - 32.).clamp(260., 488.)
            ))
            .max_h(px((crate::platform::content_height(window) - 28.).max(180.)))
            .overflow_hidden()
            .gap(px(16.))
            .p(px(20.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(t.edge))
            .bg(rgb(if self.prefs.dark { t.soft } else { t.bg }))
            .shadow_xl()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(10.))
                    .items_center()
                    .child(icon(
                        if migrate { "import" } else { "folder-open" },
                        19.,
                        t.accent,
                    ))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(17.))
                            .child(d.title),
                    ),
            )
            .child(body)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(10.))
                    .child(button(false))
                    .child(button(true)),
            );
        let panel = if self.motion {
            panel
                .with_animation(
                    "show-library-entry",
                    Animation::new(Duration::from_millis(128)).with_easing(ease_out_quint()),
                    |d, p| d.opacity(0.55 + 0.45 * p),
                )
                .into_any_element()
        } else {
            panel.into_any_element()
        };
        div()
            .absolute()
            .size_full()
            .left_0()
            .top_0()
            .occlude()
            .bg(rgba(0x080c186b))
            .flex()
            .items_center()
            .justify_center()
            .child(panel)
            .into_any_element()
    }
}
