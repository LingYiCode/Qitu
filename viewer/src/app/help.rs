// SPDX-License-Identifier: AGPL-3.0-only
use super::Viewer;
use crate::assets::{ACCENT, DARK, MUTED, SOFT, icon};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, Role, Window, div, ease_in_out,
    prelude::*, px, rgb, rgba,
};
use std::time::Duration;

impl Viewer {
    pub(super) fn set_help(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.help = open;
        if open {
            self.drag = None;
            self.help_focus.focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn help_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("help")
            .role(Role::Button)
            .aria_label("快捷键与关于，按问号打开")
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .h(px(31.))
            .px(px(10.))
            .rounded(px(8.))
            .text_size(px(12.))
            .text_color(rgb(MUTED))
            .hover(|s| s.bg(rgb(SOFT)).text_color(rgb(ACCENT)))
            .child(icon("help", MUTED))
            .child("快捷键与关于    ?")
            .on_click(cx.listener(|s, _, window, cx| s.set_help(true, window, cx)))
    }

    pub(super) fn help_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let title = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .size(px(32.))
                    .rounded(px(10.))
                    .bg(rgb(ACCENT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("logo", 0xffffff)),
            )
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("栖图速览"),
            )
            .child(
                div()
                    .flex_1()
                    .text_color(rgb(MUTED))
                    .text_size(px(12.))
                    .child(env!("CARGO_PKG_VERSION")),
            )
            .child(
                div()
                    .id("dismiss-help")
                    .role(Role::Button)
                    .aria_label("关闭帮助 Esc")
                    .h(px(32.))
                    .flex()
                    .px(px(10.))
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .rounded(px(8.))
                    .bg(rgb(SOFT))
                    .text_color(rgb(ACCENT))
                    .text_size(px(12.))
                    .child("Esc")
                    .child(icon("close", ACCENT))
                    .on_click(cx.listener(|s, _, window, cx| {
                        cx.stop_propagation();
                        s.set_help(false, window, cx);
                    })),
            );
        let lines = [
            (
                "Ctrl+O  /  Ctrl+L",
                "打开文件夹或栖图库  /  从图片进入所在目录",
            ),
            (
                "方向键  /  Home  /  End",
                "移动选中项  /  第一张  /  最后一张",
            ),
            ("空格 / Enter / 双击缩略图", "预览图片，按 Esc 返回原位置"),
            ("+  /  =  /  −", "调整网格大小或缩放预览"),
            ("滚轮  /  拖动大图", "围绕指针缩放，放大后拖动查看细节"),
            ("双击大图", "从适应窗口放大至两倍，再次双击还原"),
            ("0  /  1", "适应窗口  /  原图像素，预览长边最多 4096 px"),
            ("F  /  F5", "切换本次收藏  /  刷新当前位置"),
            (
                "F1 或 ?  /  Esc",
                "显示帮助  /  关闭帮助、取消读取或退出预览",
            ),
        ];
        let table = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .text_size(px(13.))
            .children(lines.map(|(key, action)| {
                div()
                    .flex()
                    .child(div().w(px(204.)).text_color(rgb(ACCENT)).child(key))
                    .child(action)
            }));
        let notes = div()
            .rounded(px(10.))
            .bg(rgb(0xf5f6fa))
            .p(px(13.))
            .text_color(rgb(MUTED))
            .text_size(px(12.))
            .child(
                div().child("只读浏览，不写入图片和索引。刷新、切换位置或退出后，本次收藏重置。"),
            )
            .child(
                div()
                    .mt(px(4.))
                    .child("便携包附源码 Qitu-source.zip、AGPL-3.0-only 许可全文 LICENSE"),
            )
            .child(div().child("及第三方声明 QituView-THIRD-PARTY.txt。"));
        let card = div()
            .id("help-card")
            .role(Role::Dialog)
            .aria_label("栖图速览快捷键与关于")
            .track_focus(&self.help_focus)
            .occlude()
            .w(px(580.))
            .max_h_full()
            .overflow_y_scroll()
            .rounded(px(18.))
            .bg(rgb(0xffffff))
            .text_color(rgb(DARK))
            .p(px(22.))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(title)
            .child(div().my(px(18.)).child(table))
            .child(notes);
        let overlay = div()
            .id("help-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .justify_center()
            .items_center()
            .p(px(12.))
            .bg(rgba(0x10152b66))
            .on_click(cx.listener(|s, _, window, cx| s.set_help(false, window, cx)))
            .child(card);
        if self.motion {
            overlay
                .with_animation(
                    "help-fade",
                    Animation::new(Duration::from_millis(120)).with_easing(ease_in_out),
                    |d, t| d.opacity(t),
                )
                .into_any_element()
        } else {
            overlay.into_any_element()
        }
    }
}
