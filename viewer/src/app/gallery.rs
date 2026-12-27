// SPDX-License-Identifier: AGPL-3.0-only
use super::Viewer;
use crate::{assets::*, media::Load};
use gpui::{
    ClickEvent, Context, ExternalPaths, FontWeight, ObjectFit, Role, ScrollStrategy, StyledImage,
    Window, div, img, prelude::*, px, rgb, rgba, uniform_list,
};
use qitu_view::{decode::THUMB_EDGE, model::GROUPS};

const SIDEBAR: f32 = 200.;

impl Viewer {
    fn location_button(&self, folder: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (name, label, shortcut) = if folder {
            ("folder", "打开文件夹", "Ctrl+O")
        } else {
            ("picture", "选择图片", "Ctrl+L")
        };
        div()
            .id(name)
            .role(Role::Button)
            .aria_label(format!("{label} {shortcut}"))
            .h(px(35.))
            .px(px(13.))
            .gap(px(8.))
            .rounded(px(9.))
            .cursor_pointer()
            .flex()
            .items_center()
            .text_size(px(13.))
            .when(folder, |d| {
                d.bg(rgb(ACCENT))
                    .text_color(rgb(0xffffff))
                    .hover(|s| s.bg(rgb(0x4749d0)))
                    .active(|s| s.bg(rgb(0x3c3dbb)))
            })
            .when(!folder, |d| {
                d.bg(rgb(0xf2f3f8))
                    .hover(|s| s.bg(rgb(SOFT)))
                    .active(|s| s.bg(rgb(0xdde0fc)))
            })
            .child(icon(name, if folder { 0xffffff } else { MUTED }))
            .child(label)
            .on_click(cx.listener(move |s, _, _, cx| s.choose(folder, cx)))
    }

    fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(rgb(0xf8f9fc))
            .child(
                div()
                    .size(px(68.))
                    .rounded(px(20.))
                    .bg(rgb(ACCENT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        gpui::svg()
                            .path("logo")
                            .size(px(43.))
                            .text_color(rgb(0xffffff)),
                    ),
            )
            .child(
                div()
                    .text_size(px(27.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .mt(px(18.))
                    .child("栖图速览"),
            )
            .child(
                div()
                    .mt(px(9.))
                    .text_color(rgb(MUTED))
                    .child("拖入图片、文件夹或 Qitu.library，直接在本机浏览"),
            )
            .child(
                div()
                    .mt(px(28.))
                    .gap(px(12.))
                    .flex()
                    .child(self.location_button(true, cx))
                    .child(self.location_button(false, cx)),
            )
            .child(
                div()
                    .mt(px(36.))
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(
                        "Ctrl+O 打开文件夹    ·    Ctrl+L 选择图片    ·    只读浏览，不写入原库",
                    ),
            )
            .child(div().mt(px(10.)).child(self.help_button(cx)))
    }

    fn side(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = self
            .root
            .as_ref()
            .map(|v| {
                v.file_name()
                    .unwrap_or(v.as_os_str())
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_default();
        let heading = div()
            .flex()
            .items_center()
            .h(px(68.))
            .px(px(10.))
            .gap(px(10.))
            .child(
                div()
                    .size(px(31.))
                    .rounded(px(9.))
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
            );
        let location = div()
            .flex()
            .items_center()
            .h(px(56.))
            .px(px(12.))
            .gap(px(10.))
            .mb(px(16.))
            .rounded(px(10.))
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(BORDER))
            .child(icon("folder", ACCENT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().truncate().child(title))
                    .child(div().text_size(px(11.)).text_color(rgb(MUTED)).child(
                        if self.library {
                            "栖图资料库 · 只读"
                        } else {
                            "本层目录 · 只读"
                        },
                    )),
            );
        let groups = GROUPS.iter().enumerate().map(|(i, &label)| {
            let active = self.catalog.group == i;
            let symbol = match i {
                0 => "grid",
                1 => "heart",
                _ => "picture",
            };
            let count = self.catalog.counts[i];
            div()
                .id(("group", i))
                .role(Role::Button)
                .aria_label(format!("{label} {count} 张"))
                .h(px(37.))
                .mt(px(if i == 2 { 17. } else { 3. }))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(11.))
                .rounded(px(8.))
                .cursor_pointer()
                .when(active, |d| {
                    d.bg(rgb(0xe7e8fe))
                        .text_color(rgb(ACCENT))
                        .font_weight(FontWeight::MEDIUM)
                })
                .when(!active, |d| d.hover(|s| s.bg(rgb(0xecedf2))))
                .child(icon(symbol, if active { ACCENT } else { MUTED }))
                .child(div().flex_1().child(label))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(if active { ACCENT } else { MUTED }))
                        .child(count.to_string()),
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.catalog.filter(i);
                    s.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
                    cx.notify();
                }))
        });
        div()
            .w(px(SIDEBAR))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(13.))
            .bg(rgb(0xf6f7fa))
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(heading)
            .child(location)
            .children(groups)
            .child(div().flex_1())
            .child(self.help_button(cx))
            .child(
                div()
                    .h(px(48.))
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(icon("lock", MUTED))
                    .child("刷新或切换后收藏重置"),
            )
    }

    fn toolbar(&self, wide: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sizing = div()
            .flex()
            .gap(px(3.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(BORDER))
            .p(px(3.))
            .children(
                [
                    ("refresh", "刷新 F5", 0.),
                    ("smaller", "缩小缩略图", -1.),
                    ("larger", "放大缩略图", 1.),
                ]
                .map(|(name, label, delta)| {
                    div()
                        .id(name)
                        .role(Role::Button)
                        .aria_label(label)
                        .w(px(28.))
                        .h(px(26.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(SOFT)))
                        .active(|s| s.bg(rgb(0xd8d9ff)))
                        .child(icon(name, MUTED))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if delta == 0. {
                                s.reload(cx);
                            } else {
                                s.resize(delta);
                                cx.notify();
                            }
                        }))
                }),
            );
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(if wide { 12. } else { 7. }))
            .w_full()
            .h(px(68.))
            .px(px(19.))
            .child(
                div()
                    .text_size(px(if wide { 21. } else { 15. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(GROUPS[self.catalog.group]),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .px(px(7.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .bg(rgb(0xf1f2f8))
                    .child(self.catalog.visible.len().to_string()),
            )
            .child(div().flex_1())
            .when(wide, |d| d.child(self.location_button(false, cx)))
            .child(self.location_button(true, cx))
            .child(sizing)
    }

    fn tile(
        &mut self,
        i: usize,
        width: f32,
        picture: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let Some(&id) = self.catalog.visible.get(i) else {
            return div().into_any_element();
        };
        let item = &self.catalog.entries[id];
        let selected = i == self.catalog.selected;
        let favorite = self.catalog.favorites.contains(&id);
        let heart = div()
            .id(("like", id))
            .role(Role::Button)
            .aria_label(if favorite {
                "取消本次收藏"
            } else {
                "加入本次收藏"
            })
            .size(px(23.))
            .flex_none()
            .rounded(px(6.))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .hover(|s| s.bg(rgb(0xffe4eb)))
            .on_click(cx.listener(move |s, _, _, cx| {
                cx.stop_propagation();
                s.favorite(i, cx);
                cx.notify();
            }))
            .child(icon("heart", if favorite { LIKED } else { 0x9198ad }));
        let caption = div()
            .h(px(30.))
            .w_full()
            .px(px(3.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(rgb(if selected { ACCENT } else { DARK }))
                    .child(item.title.clone()),
            )
            .child(heart);
        let frame = div()
            .flex_none()
            .w_full()
            .h(px(picture))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(rgb(0xf0f1f5))
            .flex()
            .items_center()
            .justify_center();
        let frame = match self.images.get(id, item, THUMB_EDGE, false, window, cx) {
            Load::Ready(image, ..) => frame.child(
                img(image.thumbnail())
                    .size_full()
                    .aspect_ratio((width - 12.) / picture)
                    .rounded(px(8.))
                    .object_fit(ObjectFit::Cover),
            ),
            Load::Failed(reason) => frame
                .text_color(rgb(MUTED))
                .text_size(px(12.))
                .px(px(10.))
                .child(reason.text()),
            Load::Pending => frame.child(icon("picture", 0xc4c9d8)),
        };
        div()
            .id(("asset", id))
            .role(Role::Button)
            .aria_label(item.title.clone())
            .flex()
            .flex_col()
            .w(px(width))
            .flex_none()
            .p(px(4.))
            .border_2()
            .rounded(px(12.))
            .when(selected, |s| s.bg(rgb(SOFT)).border_color(rgb(ACCENT)))
            .when(!selected, |s| {
                s.border_color(rgba(0))
                    .hover(|s| s.bg(rgb(0xf4f5fb)).border_color(rgb(0xe0e2fb)))
            })
            .cursor_pointer()
            .child(frame)
            .child(caption)
            .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                s.select(i);
                if e.click_count() >= 2 {
                    s.show_preview(true, cx);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn gallery(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let viewport = window.viewport_size();
        let wide = f32::from(viewport.width) >= 860.;
        let width = (f32::from(viewport.width) - SIDEBAR - 38.).max(250.);
        let gap = 8.;
        let cols = (((width + gap) / (self.density + gap)).floor() as usize).clamp(1, 10);
        if cols != self.columns {
            self.columns = cols;
            self.select(self.catalog.selected);
        }
        let tile = ((width - (cols - 1) as f32 * gap) / cols as f32).floor();
        // Leave room for the list's measurement row as well as partially visible rows.
        let height = (tile * 0.78 + 52.)
            .clamp(152., 332.)
            .max(f32::from(viewport.height) / 9.);
        let list = uniform_list(
            "gallery",
            self.catalog.visible.len().div_ceil(cols),
            cx.processor(move |s, range: std::ops::Range<usize>, window, cx| {
                let len = s.catalog.visible.len();
                if range.len() > 1 {
                    let start = (range.start * cols).min(len);
                    s.images
                        .prioritize(&s.catalog.visible[start..(range.end * cols).min(len)]);
                }
                range
                    .map(|r| {
                        let start = r * cols;
                        div()
                            .w_full()
                            .h(px(height))
                            .flex()
                            .items_start()
                            .gap(px(gap))
                            .children(
                                (start..(start + cols).min(len))
                                    .map(|i| s.tile(i, tile, height - 52., window, cx)),
                            )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let empty = self.catalog.visible.is_empty();
        let hint = if self.catalog.group == 1 {
            "选中图片后按 F 加入本次收藏"
        } else if self.catalog.entries.is_empty() {
            "这里没有支持的图片，请选择其他位置"
        } else {
            "此位置没有该格式的图片"
        };
        let grid = div()
            .px(px(18.))
            .w_full()
            .min_h_0()
            .flex_1()
            .when(!empty, |d| d.child(list))
            .when(empty, |d| {
                d.flex()
                    .flex_col()
                    .gap(px(12.))
                    .items_center()
                    .justify_center()
                    .text_color(rgb(MUTED))
                    .child(
                        div().rounded(px(16.)).p(px(16.)).bg(rgb(SOFT)).child(
                            gpui::svg()
                                .path(if self.catalog.group == 1 {
                                    "heart"
                                } else {
                                    "picture"
                                })
                                .size(px(32.))
                                .text_color(rgb(ACCENT)),
                        ),
                    )
                    .child(hint)
                    .when(self.catalog.entries.is_empty(), |d| {
                        d.child(self.location_button(false, cx))
                    })
            });
        let footer = div()
            .h(px(39.))
            .w_full()
            .flex_none()
            .px(px(21.))
            .border_t_1()
            .border_color(rgb(BORDER))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(12.))
            .text_color(rgb(MUTED))
            .child(if self.skipped > 0 {
                format!("跳过 {} 项", self.skipped)
            } else if let Some(&id) = self.catalog.visible.get(self.catalog.selected) {
                let item = &self.catalog.entries[id];
                if item.width > 0 && item.height > 0 && wide {
                    format!("{} × {} px", item.width, item.height)
                } else {
                    format!("第 {} 张", self.catalog.selected + 1)
                }
            } else {
                String::new()
            })
            .child("方向键切换    ·    空格预览    ·    F 收藏");
        div().size_full().flex().child(self.side(cx)).child(
            div()
                .h_full()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .child(self.toolbar(wide, cx))
                .child(grid)
                .child(footer),
        )
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = if self.preview && !self.catalog.visible.is_empty() {
            self.stage(window, cx, false).0
        } else if self.root.is_some() {
            self.gallery(window, cx).into_any_element()
        } else {
            self.welcome(cx).into_any_element()
        };
        let progress = self.scan.is_some();
        let notice = if progress {
            Some(if self.progress == 0 {
                "正在读取…".to_string()
            } else {
                format!("已读取 {} 张…", self.progress)
            })
        } else {
            self.error.clone()
        };
        let body = div()
            .size_full()
            .font_family(crate::platform::UI_FONT)
            .text_size(px(14.))
            .bg(rgb(0xffffff))
            .text_color(rgb(DARK))
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::key_up))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, _, cx| {
                if !s.help
                    && let Some(path) = paths.paths().first()
                {
                    s.open(path.clone(), false, cx);
                }
            }))
            .child(content)
            .when_some(notice, |d, text| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(15.))
                        .left(px(26.))
                        .right(px(26.))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id("notice")
                                .role(Role::Button)
                                .aria_label(if progress {
                                    "取消读取"
                                } else {
                                    "关闭提示"
                                })
                                .occlude()
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(16.))
                                .bg(rgb(DARK))
                                .text_color(rgb(0xffffff))
                                .rounded(px(10.))
                                .px(px(16.))
                                .py(px(12.))
                                .child(div().min_w_0().child(text))
                                .child(if progress { "取消" } else { "关闭" })
                                .child(icon("close", 0xffffff))
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.scan = None;
                                    s.error = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when(self.help, |d| d.child(self.help_card(cx)));
        #[cfg(target_os = "linux")]
        let body = crate::platform::decorate(body, "栖图速览", false, window, cx, |_, w, _| {
            w.remove_window()
        });
        body
    }
}
