// SPDX-License-Identifier: AGPL-3.0-only
//! Minimal native frame for compositors without server decorations.
use super::UI_FONT;
use gpui::{
    AnyElement, App, ClickEvent, CursorStyle, Decorations, Div, MouseButton, PathBuilder,
    ResizeEdge, Role, Window, WindowButton, WindowButtonLayout, canvas, div, point, prelude::*, px,
    rgb, rgba,
};

fn button(
    action: WindowButton,
    maximized: bool,
    dark: bool,
    close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label = match action {
        WindowButton::Close => "关闭窗口",
        WindowButton::Maximize if maximized => "还原窗口",
        WindowButton::Maximize => "最大化",
        WindowButton::Minimize => "最小化",
    };
    div()
        .id(action.id())
        .role(Role::Button)
        .aria_label(label)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(px(40.))
        .h_full()
        .hover(move |d| {
            d.bg(rgba(match action {
                WindowButton::Close => 0xdc485c55,
                _ if dark => 0xffffff14,
                _ => 0x15182310,
            }))
        })
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let pos = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
                    let mut path = PathBuilder::stroke(px(1.3));
                    match action {
                        WindowButton::Minimize => {
                            path.move_to(pos(1., 8.));
                            path.line_to(pos(11., 8.));
                        }
                        WindowButton::Close => {
                            path.move_to(pos(1., 1.));
                            path.line_to(pos(11., 11.));
                            path.move_to(pos(11., 1.));
                            path.line_to(pos(1., 11.));
                        }
                        WindowButton::Maximize => {
                            let d = if maximized { 2. } else { 0. };
                            path.move_to(pos(1., 1. + d));
                            path.line_to(pos(11. - d, 1. + d));
                            path.line_to(pos(11. - d, 11.));
                            path.line_to(pos(1., 11.));
                            path.close();
                            if maximized {
                                path.move_to(pos(3., 3.));
                                path.line_to(pos(3., 1.));
                                path.line_to(pos(11., 1.));
                                path.line_to(pos(11., 9.));
                                path.line_to(pos(9., 9.));
                            }
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(if dark { 0xd6d9e2 } else { 0x474b54 }));
                    }
                },
            )
            .size(px(12.)),
        )
        .on_click(move |event, window, cx| match action {
            WindowButton::Close => close(event, window, cx),
            WindowButton::Minimize => window.minimize_window(),
            WindowButton::Maximize => window.zoom_window(),
        })
}

fn resize_handle(edge: ResizeEdge) -> Div {
    use ResizeEdge::*;
    let base = div().absolute().occlude();
    let strip = px(4.);
    let corner = px(9.);
    let (handle, cursor) = match edge {
        Top => (base.top_0().w_full().h(strip), CursorStyle::ResizeUpDown),
        Bottom => (base.bottom_0().w_full().h(strip), CursorStyle::ResizeUpDown),
        Left => (
            base.left_0().h_full().w(strip),
            CursorStyle::ResizeLeftRight,
        ),
        Right => (
            base.right_0().h_full().w(strip),
            CursorStyle::ResizeLeftRight,
        ),
        TopLeft => (
            base.top_0().left_0().size(corner),
            CursorStyle::ResizeUpLeftDownRight,
        ),
        TopRight => (
            base.top_0().right_0().size(corner),
            CursorStyle::ResizeUpRightDownLeft,
        ),
        BottomLeft => (
            base.bottom_0().left_0().size(corner),
            CursorStyle::ResizeUpRightDownLeft,
        ),
        BottomRight => (
            base.bottom_0().right_0().size(corner),
            CursorStyle::ResizeUpLeftDownRight,
        ),
    };
    handle
        .cursor(cursor)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            window.start_window_resize(edge);
        })
}

fn button_layout(layout: Option<WindowButtonLayout>) -> WindowButtonLayout {
    layout
        .filter(|layout| {
            layout
                .left
                .iter()
                .chain(layout.right.iter())
                .any(|&button| button == Some(WindowButton::Close))
        })
        .unwrap_or_else(WindowButtonLayout::linux_default)
}

pub fn decorate(
    body: impl IntoElement,
    title: &'static str,
    dark: bool,
    window: &Window,
    cx: &App,
    close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let Decorations::Client { tiling } = window.window_decorations() else {
        return body.into_any_element();
    };
    if window.is_fullscreen() {
        return body.into_any_element();
    }
    let mut controls = window.window_controls();
    controls.minimize &= window.is_minimizable();
    let maximized = window.is_maximized();
    let layout = button_layout(cx.button_layout());
    let close = std::rc::Rc::new(close);
    let buttons = |actions: [Option<WindowButton>; 3]| {
        actions
            .into_iter()
            .flatten()
            .filter(move |button| match button {
                WindowButton::Maximize => controls.maximize,
                WindowButton::Minimize => controls.minimize,
                WindowButton::Close => true,
            })
            .map(|action| {
                let close = close.clone();
                button(action, maximized, dark, move |event, window, cx| {
                    close(event, window, cx)
                })
            })
    };
    let drag = div()
        .flex_1()
        .h_full()
        .flex()
        .items_center()
        .px(px(14.))
        .child(title)
        .on_mouse_down(MouseButton::Left, move |e, w, _| {
            if e.click_count == 2 && controls.maximize {
                w.zoom_window();
            } else {
                w.start_window_move();
            }
        })
        .on_mouse_down(MouseButton::Right, move |e, w, _| {
            if controls.window_menu {
                w.show_window_menu(e.position);
            }
        });
    let header = div()
        .id("window-controls")
        .flex_none()
        .w_full()
        .h(px(super::title_height(window)))
        .flex()
        .items_center()
        .font_family(UI_FONT)
        .text_size(px(12.))
        .border_b_1()
        .border_color(rgb(if dark { 0x30333b } else { 0xdee0e6 }))
        .bg(rgb(if dark { 0x1e2025 } else { 0xf5f6fa }))
        .text_color(rgb(if dark { 0xd6d9e2 } else { 0x474b54 }))
        .children(buttons(layout.left))
        .child(drag)
        .children(buttons(layout.right));
    let mut frame = div()
        .size_full()
        .relative()
        .flex()
        .flex_col()
        .child(header)
        .child(div().relative().w_full().min_h_0().flex_1().child(body));
    if !maximized && window.is_resizable() {
        use ResizeEdge::*;
        for (edge, tiled) in [
            (Top, tiling.top),
            (Bottom, tiling.bottom),
            (Left, tiling.left),
            (Right, tiling.right),
            (TopLeft, tiling.top || tiling.left),
            (TopRight, tiling.top || tiling.right),
            (BottomLeft, tiling.bottom || tiling.left),
            (BottomRight, tiling.bottom || tiling.right),
        ] {
            if !tiled {
                frame = frame.child(resize_handle(edge));
            }
        }
    }
    frame.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_titlebar_keeps_close_available_and_respects_button_order() {
        let empty = WindowButtonLayout::parse(":").unwrap();
        assert_eq!(
            button_layout(Some(empty)),
            WindowButtonLayout::linux_default()
        );
        let left = WindowButtonLayout::parse("close:minimize,maximize").unwrap();
        assert_eq!(button_layout(Some(left)), left);
    }
}
