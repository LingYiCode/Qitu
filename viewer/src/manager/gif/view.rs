// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{AnyElement, Role, div, rgb};
use qitu_view::decode::Failure;

fn status(text: &'static str) -> AnyElement {
    div()
        .w_full()
        .truncate()
        .text_right()
        .child(text)
        .into_any_element()
}

impl Viewer {
    pub(in crate::app) fn gif_footer(
        &mut self,
        ready: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.catalog.current()?;
        if !self.catalog.asset(id).ext.eq_ignore_ascii_case("gif") {
            return None;
        }
        if !self.annotations.idle() {
            return Some(status("标注使用 GIF 首帧"));
        }
        let source = self.gif_source()?;
        if !ready && self.gif.active.is_none() {
            self.gif.ready = None;
            return None;
        }
        self.gif.ready = Some(source);
        let (mode, number) = self
            .gif
            .active
            .as_ref()
            .map_or((Mode::Paused, 1), |p| (p.clock.mode, p.clock.number));
        let (play, title) = match mode {
            Mode::Single => return Some(status("GIF 只有一帧")),
            Mode::Failed(Failure::TooLarge) => return Some(status("GIF 超出播放限制")),
            Mode::Failed(_) => return Some(status("无法播放 GIF，已返回首帧")),
            Mode::Playing => ("pause", "暂停 GIF    P"),
            Mode::Ended | Mode::Limited => ("play", "重播 GIF    P"),
            Mode::Paused if number > 1 => ("play", "继续播放 GIF    P"),
            Mode::Paused | Mode::Stepping => ("play", "播放 GIF    P"),
        };
        let text = match mode {
            Mode::Ended => format!("已播完 · {number} 帧"),
            Mode::Limited => format!("已达上限 · {number} 帧"),
            _ => format!("GIF  第 {number} 帧"),
        };
        let (step, hint) = if mode.can_replay() {
            ("回到 GIF 首帧    N", "P 重播，N 回到首帧")
        } else {
            ("GIF 下一帧    N", "P 播放或暂停，N 逐帧查看")
        };
        let t = preview::bars::INK;
        let button = |command: Command, symbol: &'static str, label: &'static str| {
            let toggle = command == Command::Toggle;
            div()
                .id((if toggle { "gif-toggle" } else { "gif-step" }, id))
                .role(Role::Button)
                .aria_label(label)
                .aria_keyshortcuts(if toggle { "P" } else { "N" })
                .when(self.popup.is_none(), |d| d.tooltip(shell::tip(t, label)))
                .size(px(32.))
                .flex_none()
                .rounded(px(7.))
                .when(toggle, |d| d.bg(rgb(t.soft)))
                .hover(|s| s.bg(rgb(t.hover)))
                .active(|s| s.bg(rgb(t.active)))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(symbol, 18., t.ink))
                .on_click(cx.listener(move |s, _, w, cx| {
                    if s.gif.ready == Some(source) {
                        s.gif_command(command, w, cx);
                    }
                }))
        };
        Some(
            div()
                .id("gif-controls")
                .role(Role::Group)
                .aria_label("GIF 播放")
                .aria_description(hint)
                .flex()
                .w_full()
                .min_w_0()
                .items_center()
                .justify_end()
                .gap(px(5.))
                .child(div().min_w_0().truncate().mr(px(3.)).child(text))
                .child(button(Command::Toggle, play, title))
                .child(button(Command::Step, "next-frame", step))
                .into_any_element(),
        )
    }
}
