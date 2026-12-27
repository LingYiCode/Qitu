// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, Div, ExternalPaths, FontWeight, Role,
    SharedString, Stateful, div, ease_out_quint, rgb, rgba,
};

pub(super) fn bytes(n: u64) -> String {
    let mut value = n as f64;
    for label in ["B", "KB", "MB", "GB", "TB"] {
        if value < 1024. || label == "TB" {
            return if label == "B" {
                format!("{n} B")
            } else {
                format!("{value:.1} {label}")
            };
        }
        value /= 1024.;
    }
    unreachable!()
}

pub(super) fn sort_name(sort: Sort) -> &'static str {
    match sort {
        Sort::Created => "添加时间",
        Sort::Modified => "修改时间",
        Sort::Name => "名称",
        Sort::Size => "文件大小",
        Sort::Rating => "评分",
        Sort::Area => "像素面积",
    }
}

mod panels;
mod sidebar;
mod toolbar;

pub(super) use panels::PanelDrag;
pub(super) use sidebar::Navigation;

struct Tip {
    theme: Theme,
    label: SharedString,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .px(px(9.))
            .py(px(5.))
            .max_w(px(420.))
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(t.edge))
            .bg(rgb(t.soft))
            .shadow_md()
            .font_family(crate::platform::UI_FONT)
            .text_size(px(12.))
            .text_color(rgb(t.ink))
            .child(self.label.clone())
    }
}

pub(super) fn tip(
    theme: Theme,
    label: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let label = label.into();
    move |_, cx| {
        cx.new(|_| Tip {
            theme,
            label: label.clone(),
        })
        .into()
    }
}

// GPUI keeps a pending or visible tooltip while the pointer remains in the
// original bounds, even after a popup covers that control. Omitting its
// builder drops both states without affecting hints inside the popup.
pub(super) trait WorkspaceTip {
    fn workspace_tip(self, viewer: &Viewer, label: impl Into<SharedString>) -> Self;
}

impl WorkspaceTip for Stateful<Div> {
    fn workspace_tip(self, viewer: &Viewer, label: impl Into<SharedString>) -> Self {
        self.when(
            viewer.popup.is_none() && viewer.entry.is_none() && viewer.panel_drag.is_none(),
            |d| d.tooltip(tip(viewer.theme, label.into())),
        )
    }
}

impl Viewer {
    fn workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let width = f32::from(window.viewport_size().width);
        let height = crate::platform::content_height(window);
        let (left, right) = self.sides(width);
        let center = width - left - right;
        // Large catalogs keep the measured tiles clipped to the live surface.
        // The final width reflows once when the gesture ends.
        let layout_width = self
            .panel_drag
            .and_then(|drag| drag.preview_width)
            .unwrap_or_else(|| (center - 2. * INSET).max(1.));
        self.canvas = Bounds {
            // The gallery reserves four pixels above the first thumbnail for its selection ring.
            origin: point(
                left + INSET,
                crate::platform::title_height(window) + TOP + TOOLBAR + 4.,
            ),
            size: size(layout_width, (height - TOP - TOOLBAR - BOTTOM).max(1.)),
        };
        let middle = div()
            .flex_1()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(self.toolbar(center, cx))
            .child(self.gallery(window, cx));
        let line = div()
            .w_full()
            .min_h_0()
            .flex_1()
            .flex()
            .child(middle)
            .when(right > 0., |d| d.child(self.inspector(right, window, cx)));
        let content = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(line)
            .child(self.bottom(width - left, cx));
        let body = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(self.top(width, window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .when(left > 0., |d| d.child(self.side(left, cx)))
                    .child(content),
            );
        self.panel_edges(body, left, right, cx)
    }

    fn loading(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let base = div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(18.))
            .items_center()
            .justify_center()
            .child(icon("logo", 48., t.accent));
        if let Some(work) = &self.work {
            let mut body = base.child(div().text_size(px(16.)).child(work.title));
            if let Some((n, total)) = work.progress {
                body = body
                    .child(
                        div()
                            .text_color(rgb(t.muted))
                            .child(format!("{n} / {total} 项")),
                    )
                    .child(
                        div()
                            .w(px(280.))
                            .rounded(px(3.))
                            .h(px(4.))
                            .bg(rgb(t.line))
                            .child(
                                div()
                                    .w(px(280. * (n as f32 / total.max(1) as f32).min(1.)))
                                    .h_full()
                                    .bg(rgb(t.primary)),
                            ),
                    );
            }
            body.when(work.cancel.is_some(), |d| {
                d.child(
                    self.button("stop", "取消操作", cx, |s, _, _, cx| s.cancel(cx))
                        .h(px(34.))
                        .px(px(15.))
                        .bg(rgb(t.soft))
                        .child("取消"),
                )
            })
        } else {
            base.child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("栖图"),
            )
            .child(
                div()
                    .max_w(px(550.))
                    .text_color(rgb(t.muted))
                    .child("打开已有素材库，或创建一个新库。"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(
                        self.button("open", "打开素材库", cx, |s, _, _, cx| {
                            s.choose(Picker::Open, cx)
                        })
                        .px(px(15.))
                        .h(px(36.))
                        .bg(rgb(t.primary))
                        .text_color(rgb(0xffffff))
                        .child("打开素材库"),
                    )
                    .child(
                        self.button("create", "新建素材库", cx, |s, _, _, cx| {
                            s.choose(Picker::Create, cx)
                        })
                        .px(px(15.))
                        .h(px(36.))
                        .bg(rgb(t.soft))
                        .child("新建素材库"),
                    )
                    .child(
                        self.button("demo", "浏览示例", cx, |s, _, _, cx| {
                            s.open(Destination::Demo, Vec::new(), cx)
                        })
                        .px(px(15.))
                        .h(px(36.))
                        .bg(rgb(t.soft))
                        .child("浏览示例"),
                    ),
            )
        }
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        self.sync_gif(window, cx);
        let active = self.work.is_none() && self.catalog.library.is_some();
        let moving = self.advance_preview_motion(
            active && self.comparison.is_none() && self.duplicates.is_none(),
            window,
            cx,
        );
        let content = if !active {
            self.loading(cx).into_any_element()
        } else if self.comparison.is_some() {
            self.comparison(window, cx)
        } else if self.duplicates.is_some() {
            self.review(window, cx).into_any_element()
        } else if moving {
            let gallery = self.workspace(window, cx);
            self.preview_over_gallery(gallery, window, cx)
        } else if self.preview && self.catalog.current().is_some() {
            self.render_preview(false, window, cx)
        } else {
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            self.workspace(window, cx).into_any_element()
        };
        self.images
            .load_requested(|id| self.catalog.entry(id), window, cx);
        let release =
            |s: &mut Viewer, e: &gpui::MouseUpEvent, _: &mut Window, cx: &mut Context<Viewer>| {
                if s.panel_drag.is_some() {
                    s.move_panel(e.position.x, cx);
                    s.finish_panel_drag(true, cx);
                    cx.stop_propagation();
                } else {
                    s.finish_zoom(cx);
                }
            };
        let mut body = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(crate::platform::UI_FONT)
            .text_size(px(13.))
            .text_color(rgb(t.ink))
            .bg(rgb(t.bg))
            .track_focus(&self.focus)
            // A slider press can land on the same integer as the last zoom.
            .capture_any_mouse_down(cx.listener(|s, _, _, _| s.wheel_zoom = None))
            .on_modifiers_changed(cx.listener(|s, _, _, _| s.wheel_zoom = None))
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::key_up))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| s.dropped(paths.paths(), w, cx)))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if s.panel_drag.is_some() && e.pressed_button == Some(MouseButton::Left) {
                    s.move_panel(e.position.x, cx);
                    return;
                }
                if s.peeking {
                    s.hover_at(e.position, cx);
                }
                if s.slider && e.pressed_button == Some(MouseButton::Left) {
                    s.zoom_at(e.position.x, w, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release))
            .child(content);
        if active
            && self.peeking
            && let Some(peek) = self.peek_panel(window)
        {
            body = body.child(peek);
        }
        if active && self.popup.is_some() {
            body = body.child(self.overlay(window, cx));
        }
        if let Some(text) = self.notice.clone() {
            let toast = div()
                .max_w(px(580.))
                .px(px(18.))
                .py(px(12.))
                .rounded(px(7.))
                .bg(rgb(t.soft))
                .border_1()
                .border_color(rgb(t.edge))
                .shadow_lg()
                .child(text);
            let toast: AnyElement = if self.motion {
                toast
                    .with_animation(
                        ("notice", self.notice_key),
                        Animation::new(Duration::from_millis(150)).with_easing(ease_out_quint()),
                        |d, t| d.opacity(t),
                    )
                    .into_any_element()
            } else {
                toast.into_any_element()
            };
            body = body.child(
                div()
                    .absolute()
                    .when(self.duplicates.is_some(), |d| d.top(px(76.)))
                    .when(self.duplicates.is_none(), |d| d.bottom(px(BOTTOM + 12.)))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(toast),
            );
        }
        if self.entry.is_some() {
            body = body.child(self.entry_panel(window, cx));
        }
        #[cfg(target_os = "linux")]
        let body = crate::platform::decorate(
            body,
            "栖图  Qitu",
            self.prefs.dark,
            window,
            cx,
            cx.listener(|s, _, w, cx| {
                if s.can_close(cx) {
                    w.remove_window();
                }
            }),
        );
        body
    }
}
