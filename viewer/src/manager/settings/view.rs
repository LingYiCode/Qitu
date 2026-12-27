// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{Div, FontWeight, Role, Stateful, canvas, div, fill, rgb, rgba};

const THEME_KEYWORDS: &str = "界面主题 深色 浅色 跟随系统主题 自动切换 白色 黑色 夜间 配色 明暗";
const MOTION_KEYWORDS: &str = "动效 开启动画 关闭动画 减少动态效果 过渡";
const ABOUT_KEYWORDS: &str = concat!(
    "版本 栖图 关于 许可证 授权 开源 源码 github agpl-3.0-only license qitu-source.zip 下载 链接 ",
    env!("CARGO_PKG_VERSION")
);

fn search_matches(page: Page, keywords: &str, query: &str) -> bool {
    query
        .split_whitespace()
        .all(|word| page.label().contains(word) || keywords.contains(word))
}

type Keys = (&'static str, &'static [(&'static str, &'static str)]);
const SHORTCUTS: &[Keys] = &[
    (
        "工作区",
        &[
            ("打开主菜单", "F10"),
            ("在菜单中选择命令", "↑ / ↓"),
            ("展开子菜单", "→"),
            ("返回上级菜单", "← / Esc"),
            ("执行菜单命令", "Enter / 空格"),
            ("打开偏好设置", "Ctrl + ,"),
            ("搜索素材", "Ctrl + K"),
            ("快速切换文件夹或标签", "J"),
            ("按层级浏览标签", "Ctrl + Shift + J"),
            ("移动当前普通文件夹", "Ctrl + Shift + M"),
            ("隐藏或还原两侧面板", "Tab"),
            ("显示或隐藏检查器", "I"),
            ("后退或前进", "Alt + ← / →"),
            ("查看帮助", "F1 / ?"),
            ("在帮助中翻页", "Page Up / Page Down"),
            ("在帮助中跳到首尾", "Home / End"),
        ],
    ),
    (
        "整理素材",
        &[
            ("导入文件", "Ctrl + O"),
            ("导入文件夹", "Ctrl + Shift + O"),
            ("全选当前结果", "Ctrl + A"),
            ("连续或逐项多选", "Shift / Ctrl + 点击"),
            ("重命名", "F2"),
            ("展开备注", "Ctrl + M"),
            ("侧栏备注换行", "Shift + Enter"),
            ("保存展开的备注", "Ctrl + Enter"),
            ("收藏或取消收藏", "F"),
            ("设置或清除评分", "1 – 5 / 0"),
            ("移到回收站或还原", "Delete"),
            ("撤销上一步", "Ctrl + Z"),
        ],
    ),
    (
        "筛选与标签",
        &[
            ("标签状态筛选（有标签或无标签）", "Ctrl + Shift + F"),
            ("切换筛选项焦点", "Tab / Shift + Tab"),
            ("选择或取消筛选项", "空格 / Enter"),
            ("多选后批量移除标签", "Ctrl + Shift + T"),
            ("移除标签时切换勾选", "搜索框内按 Enter"),
            ("添加标签", "T"),
            ("补全首项标签建议", "输入末尾按 →"),
            ("保存或取消输入", "Enter / Esc"),
        ],
    ),
    (
        "浏览与预览",
        &[
            ("调整缩略图或预览大小", "+ / −"),
            ("调整缩略图大小", "Alt / Ctrl + 滚轮"),
            ("临时预览", "按住 Z"),
            ("打开或关闭预览", "空格 / Enter"),
            ("打开单张素材的参考窗", "Ctrl + R"),
            ("在指针处放大或还原", "双击大图"),
            ("切换图片底色", "预览或对比时按 B"),
            ("播放或暂停 GIF", "预览时按 P"),
            ("查看 GIF 下一帧", "预览时按 N"),
            ("添加区域标注", "预览时按 C"),
            ("查看下一条标注", "预览时按 Tab"),
            ("适应窗口或原始尺寸", "预览时按 0 / 1"),
            ("切换全屏", "预览时按 F5"),
        ],
    ),
    (
        "并排对比（选中两张）",
        &[
            ("对比选中素材", "C"),
            ("围绕指针同步缩放", "滚轮"),
            ("同步移动两张图", "放大后拖动"),
            ("只移动一张图", "Shift + 拖动"),
            ("两张图各自适应窗格", "0"),
            ("退出对比", "Esc"),
        ],
    ),
    (
        "偏好设置",
        &[
            ("搜索设置", "Ctrl + F"),
            ("切换设置分类", "Ctrl + Tab"),
            ("移到上一个或下一个选项", "Shift + Tab / Tab"),
            ("切换主题或图片布局", "← / →"),
            ("打开快捷键列表", "F1"),
            ("选择或切换", "空格 / Enter"),
            ("清除搜索或关闭窗口", "Esc"),
        ],
    ),
];

fn heading(label: &'static str) -> Div {
    div()
        .flex_none()
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

fn rule(t: Theme) -> Div {
    div().w_full().flex_none().h(px(1.)).bg(rgb(t.line))
}

fn label(title: &'static str, description: &'static str, t: Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(title)
        .when(!description.is_empty(), |d| {
            d.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(description),
            )
        })
}

fn section(t: Theme, rows: Vec<Div>) -> Div {
    let mut block = div().flex().flex_col().flex_none().w_full();
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            block = block.child(rule(t));
        }
        block = block.child(row);
    }
    block
}

fn row() -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .min_h(px(44.))
        .gap(px(8.))
        .flex_none()
}

// AccessKit derives the accessible name of a Label from its value, just as
// GPUI does for native text. Keep the caption and its reading in one node.
fn readout(container: Div, title: &'static str, value: &str) -> Stateful<Div> {
    container
        .id(title)
        .role(Role::Label)
        .aria_value(format!("{title}，{value}"))
}

fn button(t: Theme, id: &'static str, label: &'static str) -> Stateful<Div> {
    button_base(t, id, label)
        .hover(move |s| s.bg(rgb(t.hover)))
        .active(move |s| s.bg(rgb(t.active)))
}

fn button_base(t: Theme, id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .accessibility_id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .border_1()
        .border_color(rgba(0))
        .focus_visible(move |s| s.border_color(rgb(t.accent)))
}

impl Settings {
    fn about(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        use crate::app::menus::SOURCE_URL;
        const OFFLINE_FILES: &str = "发行包内的 LICENSE 和 Qitu-source.zip 可离线查看。";

        let brand = div()
            .id("about-name")
            .role(Role::Label)
            .aria_value(concat!(
                "栖图，本地图片管理器，版本 ",
                env!("CARGO_PKG_VERSION")
            ))
            .flex()
            .items_center()
            .gap(px(16.))
            .pb(px(12.))
            .child(icon("logo", 52., t.accent))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(heading("栖图").text_size(px(24.)))
                    .child(div().text_color(rgb(t.muted)).child("本地图片管理器")),
            )
            .child(
                div()
                    .text_color(rgb(t.muted))
                    .child(concat!("版本 ", env!("CARGO_PKG_VERSION"))),
            );
        let license = readout(row(), "开源许可", "AGPL-3.0-only")
            .justify_between()
            .child("开源许可")
            .child("AGPL-3.0-only");
        let copy = button(t, "about-copy-source", "复制源码链接")
            .aria_description(SOURCE_URL)
            .tooltip(shell::tip(t, SOURCE_URL))
            .h(px(32.))
            .px(px(12.))
            .gap(px(6.))
            .bg(rgb(t.active))
            .text_color(rgb(t.accent))
            .on_click(cx.listener(|s, _, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(SOURCE_URL.into()));
                s.copied_source = true;
                cx.notify();
            }))
            .child(icon(
                if self.copied_source { "check" } else { "copy" },
                16.,
                t.accent,
            ))
            .child("复制源码链接");
        div()
            .w_full()
            .child(brand)
            .child(rule(t).mt(px(8.)))
            .child(license)
            .child(rule(t))
            .child(
                row()
                    .py(px(8.))
                    .child(
                        label("当前版本源码", "GitHub · Qitu-source.zip", t)
                            .id("about-source")
                            .role(Role::Label)
                            .aria_value("当前版本源码，GitHub · Qitu-source.zip"),
                    )
                    .child(copy),
            )
            .child(
                div()
                    .id("about-offline")
                    .role(Role::Label)
                    .aria_value(OFFLINE_FILES)
                    .mt(px(12.))
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(OFFLINE_FILES),
            )
    }

    fn drag_scroll(&mut self, y: Pixels, cx: &mut Context<Self>) {
        if let (Some(grab), Some((_, _, scale))) = (self.drag, scroll_thumb(&self.scroll)) {
            let next = (f32::from(y - self.scroll.bounds().top()) - grab) / scale;
            let value = px(next).clamp(px(0.), self.scroll.max_offset().y);
            self.scroll.set_offset(point(px(0.), -value));
            cx.notify();
        }
    }

    fn scrollbar(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let scroll = self.scroll.clone();
        let t = Theme::new(self.prefs.dark);
        let color = if self.drag.is_some() { t.muted } else { t.edge };
        div()
            .id("settings-scrollbar")
            .absolute()
            .right_0()
            .h_full()
            .w(px(12.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    if let Some((top, length, _)) = scroll_thumb(&s.scroll) {
                        let offset = f32::from(e.position.y - s.scroll.bounds().top()) - top;
                        s.drag = Some(if (0. ..=length).contains(&offset) {
                            offset
                        } else {
                            length * 0.5
                        });
                        s.drag_scroll(e.position.y, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        if let Some((top, length, _)) = scroll_thumb(&scroll) {
                            let origin = point(bounds.left() + px(3.), bounds.top() + px(top));
                            let bar = Bounds {
                                origin,
                                size: size(px(6.), px(length)),
                            };
                            window.paint_quad(fill(bar, rgb(color)).corner_radii(px(3.)));
                        }
                    },
                )
                .size_full(),
            )
    }

    fn command(
        &self,
        id: &'static str,
        title: &'static str,
        change: Change,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        button(Theme::new(self.prefs.dark), id, title).on_click(cx.listener(
            move |s, event, _, cx| {
                cx.stop_propagation();
                s.apply(change, matches!(event, ClickEvent::Keyboard(_)), cx);
            },
        ))
    }

    fn switch(
        &self,
        id: &'static str,
        title: &'static str,
        description: &'static str,
        on: bool,
        change: Change,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = Theme::new(self.prefs.dark);
        let at = self.switches.position(id, on, Instant::now());
        let track = div()
            .flex_none()
            .w(px(32.))
            .h(px(18.))
            .rounded(px(9.))
            .bg(rgb(if on { t.primary } else { t.edge }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let origin = bounds.origin + point(px(2. + 14. * at), px(2.));
                        let knob = Bounds::new(origin, size(px(14.), px(14.)));
                        window.paint_quad(fill(knob, rgb(0xffffff)).corner_radii(px(7.)));
                    },
                )
                .size_full(),
            );
        div().w_full().child(
            button(t, id, title)
                .on_click(cx.listener(move |s, event: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let animate = !matches!(event, ClickEvent::Keyboard(_)) && s.motion;
                    s.switches.toggle(id, on, animate, Instant::now());
                    s.apply(change, matches!(event, ClickEvent::Keyboard(_)), cx);
                }))
                .role(Role::Switch)
                .aria_description(description)
                .aria_toggled(on.into())
                .w_full()
                .min_h(px(44.))
                .px(px(8.))
                .py(px(8.))
                .gap(px(12.))
                .child(label(title, description, t))
                .child(track),
        )
    }

    fn stepper(&self, zoom: bool, cx: &mut Context<Self>) -> Div {
        let t = Theme::new(self.prefs.dark);
        let (title, value, min, max, minus, plus) = if zoom {
            (
                "缩略图大小",
                self.prefs.zoom,
                128,
                328,
                ("zoom-out", "缩小缩略图", Change::Zoom(-10)),
                ("zoom-in", "放大缩略图", Change::Zoom(10)),
            )
        } else {
            (
                "图片间距",
                self.prefs.gap,
                4,
                24,
                ("gap-out", "减小图片间距", Change::Gap(-1)),
                ("gap-in", "增大图片间距", Change::Gap(1)),
            )
        };
        let mut line = row().px(px(8.)).child(label(title, "", t));
        if zoom && self.prefs.layout == "list" {
            let fixed = "列表使用固定尺寸";
            return line.child(
                readout(div(), title, fixed)
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(fixed),
            );
        }
        for ((id, name, change), symbol, disabled) in [
            (minus, "smaller", value <= min),
            (plus, "larger", value >= max),
        ] {
            if id == plus.0 {
                let pixels = format!("{value} 像素");
                line = line.child(
                    readout(div(), title, &pixels)
                        .flex()
                        .justify_center()
                        .w(px(64.))
                        .child(pixels),
                );
            }
            let control = if disabled {
                crate::platform::aria_disabled(button_base(t, id, name))
                    .aria_description("已达到调整范围边界")
                    .opacity(0.4)
                    .cursor_default()
                    .tab_stop(false)
            } else {
                self.command(id, name, change, cx)
            };
            let control = control
                .size(px(32.))
                .bg(rgb(t.soft))
                .child(icon(symbol, 14., t.ink));
            line = line.child(control);
        }
        line
    }

    fn themes(&self, width: f32, height: f32, cx: &mut Context<Self>) -> Div {
        let t = Theme::new(self.prefs.dark);
        let selected = ThemeMode::selected(&self.prefs);
        let current = if self.system_dark {
            "系统当前为深色"
        } else {
            "系统当前为浅色"
        };
        let max_height = (height - 298.).clamp(48., 92.);
        let inner = ((width - 16.) / 3. - 12.).floor();
        let choices = THEMES.map(|(mode, id, title)| {
            let checked = selected == mode;
            let color = if checked { t.accent } else { t.muted };
            let symbol = match mode {
                ThemeMode::Dark => "moon",
                ThemeMode::Light => "sun",
                ThemeMode::System => "settings",
            };
            let preview = self.theme_preview(mode, inner, max_height);
            self.command(id, title, Change::Theme(mode), cx)
                .track_focus(&self.theme_focus[mode as usize].clone().tab_stop(checked))
                .role(Role::RadioButton)
                .aria_toggled(checked.into())
                .when(mode == ThemeMode::System, |d| d.aria_description(current))
                .flex_1()
                .min_w_0()
                .flex_col()
                .rounded(px(8.))
                .border_2()
                .border_color(rgb(if checked { t.accent } else { t.line }))
                .bg(rgb(if checked { t.active } else { t.bar }))
                .focus_visible(move |d| d.border_color(rgb(t.ink)))
                .p(px(4.))
                .gap(px(4.))
                .child(preview)
                .child(
                    div()
                        .flex()
                        .w_full()
                        .h(px(24.))
                        .px(px(4.))
                        .items_center()
                        .gap(px(4.))
                        .whitespace_nowrap()
                        .when(inner >= 100., |d| d.child(icon(symbol, 16., color)))
                        .when(checked, |d| d.text_color(rgb(t.accent)))
                        .child(title)
                        .child(div().flex_1())
                        .when(checked && inner >= 80., |d| {
                            d.child(icon("done", 16., t.accent))
                        }),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading("界面主题"))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(t.muted))
                            .child(current),
                    ),
            )
            .child(
                div()
                    .id("settings-themes")
                    .role(Role::RadioGroup)
                    .aria_label("界面主题")
                    .flex()
                    .gap(px(8.))
                    .w_full()
                    .children(choices),
            )
    }

    fn animations(&self, t: Theme, width: f32, cx: &mut Context<Self>) -> Div {
        let selected = MotionMode::selected(&self.prefs);
        let choices = MOTIONS.map(|(mode, id, title)| {
            let checked = selected == mode;
            self.command(id, title, Change::Motion(mode), cx)
                .track_focus(&self.motion_focus[mode as usize].clone().tab_stop(checked))
                .role(Role::RadioButton)
                .aria_toggled(checked.into())
                .flex_1()
                .h(px(32.))
                .gap(px(4.))
                .when(checked, |d| {
                    d.bg(rgb(t.active))
                        .text_color(rgb(t.accent))
                        .child(icon("check", 14., t.accent))
                })
                .child(title)
        });
        row().justify_between().child(heading("动效")).child(
            div()
                .id("settings-motion")
                .role(Role::RadioGroup)
                .aria_label("动效")
                .flex()
                .gap(px(4.))
                .w(px((width - 48.).min(224.)))
                .p(px(4.))
                .rounded(px(8.))
                .bg(rgb(t.bar))
                .children(choices),
        )
    }

    fn backgrounds(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = Theme::new(self.prefs.dark);
        let selected = ImageBackground::selected(&self.prefs);
        let choices = ImageBackground::ALL.map(|mode| {
            let active = mode == selected;
            let sample = canvas(
                |_, _, _| (),
                move |area, (), w, _| {
                    // These overlapping outlines leave their centers transparent.
                    // The same dark and white strokes reveal the difference on each surface.
                    let surface = mode.backdrop().unwrap_or(crate::frame::Backdrop {
                        base: t.soft,
                        checker: None,
                    });
                    surface.paint(area, px(4.), w);
                    for (dx, color) in [(-6., 0x16181c), (6., 0xffffff)] {
                        let circle = Bounds::centered_at(
                            area.center() + point(px(dx), px(0.)),
                            size(px(22.), px(22.)),
                        );
                        w.paint_quad(
                            gpui::outline(circle, rgb(color), Default::default())
                                .border_widths(px(3.))
                                .corner_radii(px(11.)),
                        );
                    }
                },
            )
            .w_full()
            .h(px(38.))
            .flex_none();
            self.command(mode.key(), mode.label(), Change::Background(mode), cx)
                .track_focus(
                    &self.background_focus[mode as usize]
                        .clone()
                        .tab_stop(active),
                )
                .role(Role::RadioButton)
                .aria_toggled(active.into())
                .aria_description(match mode {
                    ImageBackground::Default => "沿用图库和预览各自的背景",
                    ImageBackground::Light => "为深色线稿显示浅色背景",
                    ImageBackground::Dark => "为白色线稿显示深色背景",
                    ImageBackground::Checkerboard => "用灰白方格区分透明区域",
                })
                .flex_1()
                .min_w_0()
                .flex_col()
                .h(px(74.))
                .p(px(if width < 280. { 2. } else { 3. }))
                .gap(px(4.))
                .rounded(px(8.))
                .border_2()
                .border_color(rgb(if active { t.accent } else { t.line }))
                .bg(rgb(if active { t.active } else { t.bar }))
                .focus_visible(move |d| d.border_color(rgb(t.ink)))
                .child(sample)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .whitespace_nowrap()
                        .text_size(px(12.))
                        .text_color(rgb(if active { t.accent } else { t.ink }))
                        .when(width >= 350. && active, |d| {
                            d.child(icon("done", 14., t.accent))
                        })
                        .child(mode.label()),
                )
        });
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(8.))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading("图片底色"))
                    .child(div().text_size(px(12.)).text_color(rgb(t.muted)).child(
                        if width >= 350. {
                            "透明区域的显示效果，预览时按 B 切换"
                        } else {
                            "预览时按 B 切换"
                        },
                    )),
            )
            .child(
                div()
                    .id("settings-background")
                    .role(Role::RadioGroup)
                    .aria_label("图片底色")
                    .w_full()
                    .flex()
                    .gap(px(8.))
                    .children(choices),
            )
    }

    fn layouts(&self, width: f32, preview: Div, cx: &mut Context<Self>) -> Div {
        const INSET: f32 = 4.;
        const GAP: f32 = 4.;
        let t = Theme::new(self.prefs.dark);
        let indicator = self.indicator.clone();
        let backdrop = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                if !window.content_mask().bounds.intersects(&bounds) {
                    return;
                }
                let (position, running) = indicator.paint(Instant::now());
                let step = (bounds.size.width - px(2. * INSET - GAP)) / VIEWS.len() as f32;
                let origin = bounds.origin + point(px(INSET) + position * step, px(INSET));
                let size = size(step - px(GAP), bounds.size.height - px(2. * INSET));
                window.paint_quad(
                    fill(Bounds::new(origin, size), rgb(t.active)).corner_radii(px(6.)),
                );
                if running {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .inset_0();
        let mut choices = div()
            .id("settings-layout")
            .role(Role::RadioGroup)
            .aria_label("图片布局")
            .relative()
            .w_full()
            .flex()
            .p(px(INSET))
            .gap(px(GAP))
            .rounded(px(9.))
            .bg(rgb(t.bar))
            .child(backdrop);
        for (i, (view, title)) in VIEWS.into_iter().enumerate() {
            let selected = self.prefs.layout == view.key();
            choices = choices.child(
                button_base(t, view.key(), title)
                    .track_focus(&self.layout_focus[i].clone().tab_stop(selected))
                    .role(Role::RadioButton)
                    .aria_toggled(selected.into())
                    .flex_1()
                    .h(px(32.))
                    .gap(px(6.))
                    .on_click(cx.listener(move |s, event: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        s.apply(
                            Change::Layout(view),
                            matches!(event, ClickEvent::Keyboard(_)),
                            cx,
                        );
                    }))
                    .active(|d| d.opacity(0.72))
                    .when(selected, |d| d.text_color(rgb(t.accent)))
                    .when(!selected, |d| {
                        d.hover(move |s| s.bg(rgba((t.hover << 8) | 0x88)))
                    })
                    .when(width >= 320., |d| {
                        d.child(icon(
                            view.key(),
                            15.,
                            if selected { t.accent } else { t.muted },
                        ))
                    })
                    .child(title),
            );
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(choices)
            .child(preview)
    }

    fn matches(&self, page: Page, keywords: &str) -> bool {
        if self.query.is_empty() {
            self.page == page
        } else {
            search_matches(page, keywords, &self.query)
        }
    }

    fn content(&self, width: f32, height: f32, cx: &mut Context<Self>) -> Vec<Div> {
        let p = &self.prefs;
        let t = Theme::new(p.dark);
        let mut blocks = Vec::new();
        let mut rows = Vec::new();
        if self.matches(Page::Appearance, THEME_KEYWORDS) {
            blocks.push(self.themes(width, height, cx));
        }
        if self.matches(Page::Appearance, MOTION_KEYWORDS) {
            blocks.push(self.animations(t, width, cx));
        }
        if self.matches(Page::Appearance, "图片底色 图片背景 透明网格 棋盘格 浅底 深底 白底 黑底 浅色底 深色底 缩略图 预览 对比 默认底色 png") {
            blocks.push(self.backgrounds(width, cx));
        }

        if self.matches(Page::Appearance, "恢复默认界面设置 重置 还原 素材库") {
            rows.push(
                row()
                    .py(px(8.))
                    .child(label("恢复默认界面", "保留素材库位置和所有素材", t))
                    .child(
                        self.command("reset-interface", "恢复默认", Change::Reset, cx)
                            .h(px(30.))
                            .px(px(12.))
                            .bg(rgb(t.soft))
                            .child("恢复默认"),
                    ),
            );
        }
        if !rows.is_empty() {
            blocks.push(section(t, std::mem::take(&mut rows)));
        }

        if self.matches(Page::Sidebar, "左侧栏 显示导航 文件夹 标签") {
            rows.push(self.switch(
                "show-sidebar",
                "显示左侧栏",
                "浏览文件夹、标签和智能文件夹",
                self.sidebar_visible(),
                Change::Sidebar,
                cx,
            ));
        }
        if self.matches(Page::Sidebar, "素材数量 计数 统计 标签 文件夹") {
            rows.push(self.switch(
                "show-counts",
                "显示素材数量",
                "在侧栏名称右侧显示计数",
                p.show_counts,
                Change::Counts,
                cx,
            ));
        }
        if self.matches(Page::Sidebar, "检查器 右侧栏 素材详情 标签 评分 备注 属性")
        {
            rows.push(self.switch(
                "show-inspector",
                "显示检查器",
                "在右侧查看和编辑素材信息",
                p.details && !p.panels_hidden,
                Change::Details,
                cx,
            ));
        }
        if !rows.is_empty() {
            if self.query.is_empty() {
                blocks.push(self.workspace_preview(
                    p.dark,
                    width,
                    (height - 348.).clamp(68., 148.),
                ));
            }
            blocks.push(section(t, std::mem::take(&mut rows)));
            if self.query.is_empty() {
                blocks.push(
                    div()
                        .text_color(rgb(t.muted))
                        .text_size(px(12.))
                        .child("图库中按 Tab 可临时隐藏或还原两侧面板。窗口较窄时一次显示一侧。"),
                );
            }
        }

        let show_layout = self.matches(
            Page::Gallery,
            "图片布局 显示模式 网格 自适应 瀑布流 缩略图 列表",
        );
        let preview_index = blocks.len();
        if self.matches(Page::Gallery, "缩略图大小 密度 缩放 尺寸 像素 宽度") {
            rows.push(self.stepper(true, cx));
        }
        if self.matches(Page::Gallery, "图片间距 缩略图间距 空隙 留白 像素") {
            rows.push(self.stepper(false, cx));
        }
        if !rows.is_empty() {
            blocks.push(section(t, std::mem::take(&mut rows)));
        }
        for (id, title, keywords, on, change) in [
            (
                "show-captions",
                "显示名称和尺寸",
                "显示名称和尺寸 文件名 标题 文字 说明",
                p.captions,
                Change::Captions,
            ),
            (
                "show-ratings",
                "显示评分角标",
                "显示评分角标 星级 星标",
                p.show_ratings,
                Change::Ratings,
            ),
            (
                "show-palette",
                "显示颜色条",
                "显示颜色条 主色调 调色板 色带",
                p.show_palette,
                Change::Palette,
            ),
        ] {
            if self.matches(Page::Gallery, keywords) {
                rows.push(self.switch(id, title, "", on, change, cx));
            }
        }
        if !rows.is_empty() {
            blocks.push(section(t, rows));
        }
        if show_layout || blocks.len() > preview_index {
            // Leave room for the header, footer, mode selector and both steppers.
            let max_height = (height - 284.).clamp(84., 152.);
            let preview = self.gallery_sample(width, (width * 0.25).clamp(84., max_height));
            let block = if show_layout {
                self.layouts(width, preview, cx)
            } else {
                // Searching for a single property should still show its effect.
                preview
            };
            blocks.insert(preview_index, block);
        }

        for &(group, keys) in SHORTCUTS {
            if self.page != Page::Keys && self.query.is_empty() {
                break;
            }
            let mut hits = Vec::new();
            for &(action, keys) in keys {
                if self.query.is_empty()
                    || self.matches(
                        Page::Keys,
                        &format!(
                            "{group} {action} {}",
                            keys.replace(' ', "").to_ascii_lowercase()
                        ),
                    )
                {
                    hits.push(
                        div().child(
                            readout(row(), action, keys)
                                .min_h(px(32.))
                                .justify_between()
                                .child(action)
                                .child(
                                    div()
                                        .flex_none()
                                        .rounded(px(4.))
                                        .bg(rgb(t.soft))
                                        .px(px(8.))
                                        .py(px(2.))
                                        .text_size(px(12.))
                                        .child(keys),
                                ),
                        ),
                    );
                }
            }
            if !hits.is_empty() {
                blocks.push(
                    div()
                        .w_full()
                        .child(heading(group).mb(px(8.)))
                        .child(rule(t).mb(px(4.)))
                        .children(hits),
                );
            }
        }

        if self.matches(Page::About, ABOUT_KEYWORDS) {
            blocks.push(self.about(t, cx));
        }

        if blocks.is_empty() {
            blocks.push(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .py(px(40.))
                    .child(icon("search", 24., t.muted))
                    .child("没有找到匹配的设置")
                    .child(
                        button(t, "clear-results", "清空搜索")
                            .bg(rgb(t.soft))
                            .h(px(30.))
                            .px(px(12.))
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.select(s.page, w, cx);
                                s.search.update(cx, |input, cx| input.focus(w, cx));
                            }))
                            .child("清空搜索"),
                    ),
            );
        }
        blocks
    }

    fn sidebar(&self, width: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = Theme::new(self.prefs.dark);
        let editing = self.search.read(cx).is_focused(window);
        let search = div()
            .flex()
            .items_center()
            .flex_none()
            .w_full()
            .h(px(34.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(7.))
            .bg(rgb(t.bg))
            .border_1()
            .border_color(rgb(if editing { t.accent } else { t.line }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    s.search.update(cx, |input, cx| input.focus(w, cx));
                    cx.notify();
                }),
            )
            .child(icon("search", 15., t.muted))
            .child(div().flex_1().min_w_0().child(self.search.clone()))
            .when(!self.query.is_empty(), |d| {
                d.child(
                    button(t, "clear-search", "清空搜索")
                        .size(px(20.))
                        .on_click(cx.listener(|s, _, w, cx| s.select(s.page, w, cx)))
                        .child(icon("close", 13., t.muted)),
                )
            });
        let mut tabs = div()
            .id("settings-navigation")
            .role(Role::TabList)
            .aria_label("偏好设置分类")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(4.))
            .w_full();
        for page in Page::ALL {
            let selected = self.query.is_empty() && self.page == page;
            if page == Page::About {
                tabs = tabs.child(div().flex_1()).child(rule(t).mb(px(4.)));
            }
            tabs = tabs.child(
                button(t, page.label(), page.label())
                    .track_focus(&self.nav[page as usize].clone().tab_stop(self.page == page))
                    .role(Role::Tab)
                    .aria_selected(selected)
                    .justify_start()
                    .w_full()
                    .h(px(36.))
                    .gap(px(8.))
                    .px(px(8.))
                    .when(selected, |d| d.bg(rgb(t.active)).text_color(rgb(t.accent)))
                    .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                        s.change_page(page, !matches!(e, ClickEvent::Keyboard(_)), w, cx);
                    }))
                    .child(icon(
                        page.icon(),
                        17.,
                        if selected { t.accent } else { t.muted },
                    ))
                    .child(page.label()),
            );
        }
        div()
            .flex_none()
            .w(px(width))
            .h_full()
            .flex()
            .flex_col()
            .px(px(12.))
            .bg(rgb(t.bar))
            .border_r_1()
            .border_color(rgb(t.line))
            .child(
                div()
                    .h(px(52.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(4.))
                    .child(heading("偏好设置").text_size(px(16.))),
            )
            .child(search)
            .child(tabs.mt(px(12.)).mb(px(12.)))
    }

    fn footer(&self, padding: f32, cx: &mut Context<Self>) -> Div {
        let t = Theme::new(self.prefs.dark);
        let issue = self.blocked.or(self.error.as_deref());
        let message = issue.unwrap_or(if self.pending {
            "正在保存…"
        } else if self.copied_source {
            "已复制当前版本的源码下载链接"
        } else if !self.query.is_empty() {
            "按 Esc 清除搜索"
        } else {
            match self.page {
                Page::Keys => "按 Ctrl + F 搜索快捷键",
                Page::About => "按 Esc 关闭",
                _ => "更改会自动保存",
            }
        });
        let status = div()
            .id("preference-status")
            .role(if issue.is_some() {
                Role::Alert
            } else {
                Role::Status
            })
            .aria_label(message.to_owned())
            .flex_1()
            .min_w_0()
            .text_size(px(12.))
            .text_color(rgb(if issue.is_some() { t.red } else { t.muted }))
            .child(message.to_owned());
        row()
            .min_h(px(52.))
            .py(px(8.))
            .px(px(padding))
            .border_t_1()
            .border_color(rgb(t.line))
            .child(status)
            .when(self.error.is_some() && self.blocked.is_none(), |d| {
                d.child(
                    self.command("retry-save", "重试保存", Change::Retry, cx)
                        .h(px(32.))
                        .px(px(12.))
                        .bg(rgb(t.soft))
                        .child("重试"),
                )
            })
            .child(
                button_base(t, "preferences-done", "完成")
                    .aria_keyshortcuts("Escape")
                    .h(px(32.))
                    .px(px(20.))
                    .bg(rgb(t.primary))
                    .text_color(rgb(0xffffff))
                    .hover(move |s| s.bg(rgb(t.primary)).opacity(0.9))
                    .active(move |s| s.bg(rgb(t.primary)).opacity(0.78))
                    .on_click(|_, w, _| w.remove_window())
                    .child("完成"),
            )
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::new(self.prefs.dark);
        let now = Instant::now();
        let (alpha, changing_page) = self.page_fade.paint(now);
        if self.switches.running(now) || changing_page {
            window.request_animation_frame();
        }
        let width = f32::from(window.viewport_size().width);
        let side = if width >= 680. { 184. } else { 148. };
        let padding = if width >= 680. { 20. } else { 12. };
        let page = if self.query.is_empty() {
            self.page.label()
        } else {
            "搜索结果"
        };
        // Direct visits to Help or About do not need any preview image resources.
        if self.samples.is_empty()
            && (!matches!(self.page, Page::Keys | Page::About) || !self.query.is_empty())
        {
            self.samples = preview::samples(cx);
        }
        let content = self.content(
            (width - side - 2. * padding).clamp(246., 726.),
            crate::platform::content_height(window),
            cx,
        );
        self.groups.resize_with(content.len(), || cx.focus_handle());
        let scroll = div()
            .id("settings-content")
            .role(Role::TabPanel)
            .aria_label(page)
            .opacity(alpha)
            .w_full()
            .flex_1()
            .min_h_0()
            .px(px(padding))
            .pb(px(16.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(px(16.))
            .items_center()
            .children(content.into_iter().enumerate().map(|(i, block)| {
                div()
                    .id(("settings-group", i))
                    .w_full()
                    .max_w(px(726.))
                    .flex_none()
                    .track_focus(&self.groups[i])
                    .child(block)
            }));
        let body = div()
            .id("preferences")
            .size_full()
            .flex()
            .tab_group()
            .overflow_hidden()
            .font_family(crate::platform::UI_FONT)
            .text_size(px(13.))
            .text_color(rgb(t.ink))
            .bg(rgb(t.bg))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    s.drag_scroll(e.position.y, cx);
                } else {
                    s.drag = None;
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if s.drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, _| s.drag = None))
            .child(self.sidebar(side, window, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .flex_1()
                    .h_full()
                    .child(
                        div()
                            .flex_none()
                            .w_full()
                            .h(px(52.))
                            .px(px(padding))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(heading(page).text_size(px(16.)).w_full().max_w(px(726.))),
                    )
                    .child(
                        div()
                            .relative()
                            .flex()
                            .w_full()
                            .flex_1()
                            .min_h_0()
                            .child(scroll)
                            .child(self.scrollbar(cx)),
                    )
                    .child(self.footer(padding.max((width - side - 726.) * 0.5), cx)),
            );
        #[cfg(target_os = "linux")]
        let body = crate::platform::decorate(
            body,
            "栖图 · 偏好设置",
            self.prefs.dark,
            window,
            cx,
            |_, w, _| w.remove_window(),
        );
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_keeps_animation_and_desktop_theme_separate_and_finds_the_source() {
        for query in ["动效", "开启动画", "外观 关闭动画", "减少动态效果"] {
            assert!(search_matches(Page::Appearance, MOTION_KEYWORDS, query));
            assert!(!search_matches(Page::Appearance, THEME_KEYWORDS, query));
        }
        assert!(!search_matches(
            Page::Appearance,
            MOTION_KEYWORDS,
            "跟随系统"
        ));
        assert!(search_matches(Page::Appearance, THEME_KEYWORDS, "跟随系统"));
        for query in [
            "关于栖图",
            "版本",
            "源码",
            "许可证",
            "github qitu-source.zip",
            env!("CARGO_PKG_VERSION"),
        ] {
            assert!(search_matches(Page::About, ABOUT_KEYWORDS, query));
        }
    }
}
