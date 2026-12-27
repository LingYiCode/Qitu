// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use gpui::{DragMoveEvent, Empty, Stateful, canvas, fill, linear_color_stop, linear_gradient};
use std::cell::Cell;

const EDGE_FADE: f32 = 12.;

// scroll_to_item reveals the direct child's border box, including padding.
// Let that box clear the fades without moving its contents or its neighbours.
pub(super) fn focus_clearance(item: Div) -> Div {
    let room = px(EDGE_FADE + 4.);
    item.py(room).my(-room)
}

#[derive(Default)]
struct Grip(Cell<f32>);

fn scroll_to(scroll: &ScrollHandle, y: Pixels, grab: f32) {
    if let Some((_, _, scale)) = scroll_thumb(scroll) {
        let offset = (f32::from(y - scroll.bounds().top()) - grab) / scale;
        scroll.set_offset(point(
            px(0.),
            -px(offset).clamp(px(0.), scroll.max_offset().y),
        ));
    }
}

impl Viewer {
    pub(super) fn scrollable_info(&self, body: Stateful<Div>, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let scroll = self.info_scroll.clone();
        let track = scroll.clone();
        let handle = scroll.clone();
        let bar = div()
            .id("inspector-scrollbar")
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(2. - INSET))
            .w(px(12.))
            .hover(|s| s.bg(rgba(0)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    let scroll = &s.info_scroll;
                    if let Some((top, length, _)) = scroll_thumb(scroll) {
                        let grab = f32::from(e.position.y - scroll.bounds().top()) - top;
                        if !(0. ..=length).contains(&grab) {
                            scroll_to(scroll, e.position.y, length / 2.);
                            cx.notify();
                        }
                        cx.stop_propagation();
                    }
                }),
            )
            .on_drag(Grip::default(), move |grip, delta, _, cx| {
                if let Some((top, length, _)) = scroll_thumb(&handle) {
                    grip.0.set((f32::from(delta.y) - top).clamp(0., length));
                }
                cx.new(|_| Empty)
            })
            .on_drag_move(cx.listener(|s, e: &DragMoveEvent<Grip>, _, cx| {
                scroll_to(&s.info_scroll, e.event.position.y, e.drag(cx).0.get());
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |area, _, w, _| {
                        if let Some((top, length, _)) = scroll_thumb(&track) {
                            let color = if area.contains(&w.mouse_position()) {
                                t.muted
                            } else {
                                t.edge
                            };
                            let rect = Bounds {
                                origin: point(area.left() + px(3.), area.top() + px(top)),
                                size: size(px(6.), px(length)),
                            };
                            w.paint_quad(fill(rect, rgb(color)).corner_radii(px(3.)));
                        }
                    },
                )
                .size_full(),
            );

        // Read the current frame's measured overflow during paint. This keeps the
        // cue accurate on the very first frame after selecting an item or resizing.
        let edges = canvas(
            |_, _, _| (),
            move |area, _, w, _| {
                let y = -scroll.offset().y;
                let fade = |top: Pixels, angle| {
                    let rect = Bounds {
                        origin: point(area.left(), top),
                        size: size(area.size.width, px(EDGE_FADE)),
                    };
                    fill(
                        rect,
                        linear_gradient(
                            angle,
                            linear_color_stop(rgba(t.bar << 8), 0.),
                            linear_color_stop(rgb(t.bar), 1.),
                        ),
                    )
                };
                if y > px(1.) {
                    w.paint_quad(fade(area.top(), 0.));
                }
                if scroll.max_offset().y - y > px(1.) {
                    w.paint_quad(fade(area.bottom() - px(EDGE_FADE), 180.));
                }
            },
        )
        .absolute()
        .inset_0();
        div()
            .relative()
            .min_h_0()
            .flex_1()
            .flex()
            .flex_col()
            .child(body)
            .child(edges)
            .child(bar)
    }
}
