// SPDX-License-Identifier: AGPL-3.0-only
//! Areas are stored as image ratios. Preview zoom and pan only affect projection.
use super::*;
use gpui::{AnyElement, CursorStyle, Div, MouseUpEvent, Role, div, rgb, rgba};
use qitu_view::organizer::MediaSource;
use region::{Picture, Region};
use serde_json::json;
use uuid::Uuid;

#[path = "region.rs"]
mod region;

#[derive(Default)]
pub(super) struct Annotations {
    hidden: bool,
    mode: Mode,
}

#[derive(Default)]
enum Mode {
    #[default]
    Idle,
    Draw(Option<Drag>),
    Write {
        asset: usize,
        region: Region,
        input: Entity<Input>,
        warning: Option<&'static str>,
    },
    Read(String),
}

impl Annotations {
    // Edge markers and the draft editor need the whole image to be actionable.
    pub(super) fn needs_tool_space(&self, has_marks: bool) -> bool {
        !self.idle() || has_marks && !self.hidden
    }

    pub(super) fn screen_locked(&self) -> bool {
        matches!(self.mode, Mode::Write { .. } | Mode::Draw(Some(_)))
    }

    pub(super) fn idle(&self) -> bool {
        matches!(self.mode, Mode::Idle)
    }
}

struct Drag {
    start: [f64; 2],
    region: Region,
}

fn unfinished(text: &str, composing: bool) -> bool {
    composing || !text.trim().is_empty()
}

fn outline(r: Picture) -> Div {
    div()
        .absolute()
        .left(px(r.left))
        .top(px(r.top))
        .w(px(r.width))
        .h(px(r.height))
        .rounded(px(3.))
        .border_2()
        .border_color(rgb(0xffc361))
        .bg(rgba(0xffb53314))
}

impl Viewer {
    // Leaving an image is never an implicit save. The native picker can also
    // finish after this editor opened, without a Window available to refocus.
    pub(super) fn protect_annotation(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Mode::Write { input, warning, .. } = &mut self.annotations.mode else {
            return false;
        };
        let editor = input.read(cx);
        if !unfinished(editor.text(), editor.composing()) {
            return false;
        }
        *warning = Some("请先保存或取消标注");
        if let Some(window) = window {
            input.update(cx, |f, cx| f.focus(window, cx));
        }
        cx.notify();
        true
    }

    pub(super) fn reveal_annotation(&mut self, id: usize, mark_id: &str, cx: &mut Context<Self>) {
        if self.catalog.current() != Some(id) || self.catalog.library.is_none() {
            return;
        }
        let item = self.catalog.asset(id);
        if self.catalog.entry(id).thumbnail_only()
            || !item
                .marks
                .iter()
                .any(|m| m["id"] == mark_id && Region::read(m).is_some())
        {
            self.message("当前图片无法显示这条区域标注", cx);
            return;
        }
        self.show_preview(true, cx);
        self.annotations.mode = Mode::Read(mark_id.to_owned());
        cx.notify();
    }

    fn close_annotation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.annotations.mode = Mode::Idle;
        self.drag = None;
        cx.notify();
    }

    fn toggle_annotation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.annotations.mode, Mode::Draw(_) | Mode::Write { .. }) {
            self.close_annotation(window, cx);
            return;
        }
        let Some(id) = self.catalog.current() else {
            return;
        };
        let asset = self.catalog.asset(id);
        if self.catalog.entry(id).thumbnail_only() || asset.removed != 0 {
            self.message("请在图库中打开可预览的图片后再标注", cx);
            return;
        }
        self.drag = None;
        self.annotations.hidden = false;
        self.annotations.mode = Mode::Draw(None);
        cx.notify();
    }

    fn write_annotation(&mut self, region: Region, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asset) = self.catalog.current() else {
            return;
        };
        let input = cx.new(|cx| Input::new("", "输入区域说明", cx));
        cx.subscribe_in(&input, window, |s, source, event, window, cx| {
            if let Mode::Write { input, warning, .. } = &mut s.annotations.mode
                && input == source
            {
                match event {
                    InputEvent::Submit => s.save_annotation(window, cx),
                    InputEvent::Cancel => s.close_annotation(window, cx),
                    InputEvent::Change if warning.is_some() => {
                        *warning = None;
                        cx.notify();
                    }
                    _ => {}
                }
            }
        })
        .detach();
        input.update(cx, |f, cx| f.focus(window, cx));
        self.annotations.mode = Mode::Write {
            asset,
            region,
            input,
            warning: None,
        };
        cx.notify();
    }

    fn save_annotation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Write {
            asset,
            region,
            input,
            warning,
        } = &mut self.annotations.mode
        else {
            return;
        };
        if self.catalog.current() != Some(*asset) || self.catalog.library.is_none() || !self.preview
        {
            self.close_annotation(window, cx);
            return;
        }
        let text = input.read(cx).text().trim();
        if text.is_empty() {
            input.update(cx, |f, cx| f.focus(window, cx));
            *warning = Some("请填写区域说明");
            cx.notify();
            return;
        }
        let value =
            json!({"id":Uuid::new_v4().to_string(),"kind":"area","region":region,"text":text});
        let id = *asset;
        if self.edit_ids(vec![id], Edit::AddMark(value), cx) {
            self.close_annotation(window, cx);
        }
    }

    fn delete_annotation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Mode::Read(id) = &self.annotations.mode
            && let Some(item) = self.catalog.current()
            && self.edit_ids(vec![item], Edit::DeleteMark(id.clone()), cx)
        {
            self.close_annotation(window, cx);
            self.message("已删除标注，可按 Ctrl+Z 撤销", cx);
        }
    }

    pub(super) fn annotation_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // The dedicated editor owns even printable keys normally bound to global actions.
        // Do not stop native character input or intercept a pending IME composition.
        let Some(id) = self.catalog.current() else {
            return false;
        };
        if self.catalog.entry(id).thumbnail_only() {
            return false;
        }
        if let Mode::Write { input, .. } = &self.annotations.mode {
            if event.keystroke.key == "escape" && !input.read(cx).is_focused(window) {
                self.close_annotation(window, cx);
                cx.stop_propagation();
            }
            return true;
        }
        let mods = event.keystroke.modifiers;
        if mods.control || mods.alt || mods.platform {
            return false;
        }
        match event.keystroke.key.as_str() {
            "c" if !event.is_held => self.toggle_annotation(window, cx),
            "escape" if !matches!(self.annotations.mode, Mode::Idle) => {
                self.close_annotation(window, cx)
            }
            "delete" if !matches!(self.annotations.mode, Mode::Idle) => {
                if !event.is_held {
                    self.delete_annotation(window, cx)
                }
            }
            "tab" if !matches!(self.annotations.mode, Mode::Draw(_)) => {
                let marks = &self.catalog.asset(id).marks;
                let active = marks.iter().position(
                    |m| matches!(&self.annotations.mode, Mode::Read(key) if m["id"] == *key),
                );
                let mut next = active.unwrap_or(if mods.shift {
                    0
                } else {
                    marks.len().saturating_sub(1)
                });
                for _ in 0..marks.len() {
                    next = if mods.shift {
                        (next + marks.len() - 1) % marks.len()
                    } else {
                        (next + 1) % marks.len()
                    };
                    if Region::read(&marks[next]).is_some() {
                        self.annotations.hidden = false;
                        self.annotations.mode =
                            Mode::Read(marks[next]["id"].as_str().unwrap().to_owned());
                        cx.notify();
                        break;
                    }
                }
            }
            _ => return false,
        }
        cx.stop_propagation();
        true
    }

    fn annotation_tools(&self, asset: &Asset, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let drawing = matches!(self.annotations.mode, Mode::Draw(_) | Mode::Write { .. });
        let has_toggle = !asset.marks.is_empty() && !drawing;
        let t = preview::bars::INK;
        let mut row = div().flex().items_center().gap(px(5.)).flex_none();
        if has_toggle {
            let label = if self.annotations.hidden {
                "显示标注"
            } else {
                "隐藏标注"
            };
            let toggle = self
                .button_base("areas", label, cx, |s, _, w, cx| {
                    s.annotations.hidden = !s.annotations.hidden;
                    s.close_annotation(w, cx);
                })
                .h(px(32.))
                .w(px(64.))
                .text_color(rgb(t.muted))
                .hover(|d| d.bg(rgb(t.hover)).text_color(rgb(t.ink)))
                .active(|d| d.bg(rgb(t.active)))
                .child(label);
            row = row.child(self.preview_tip(toggle, label));
        }
        if asset.removed == 0 {
            let (label, key, hint) = if drawing {
                ("取消标注", "Escape", "取消标注    Esc")
            } else {
                ("区域标注", "C", "区域标注    C")
            };
            let icon_only = compact && has_toggle;
            let annotate = self
                .button_base("annotate", label, cx, |s, _, w, cx| {
                    s.toggle_annotation(w, cx)
                })
                .aria_keyshortcuts(key)
                .aria_toggled(drawing.into())
                .h(px(32.))
                .w(px(if icon_only { 32. } else { 92. }))
                .gap(px(6.))
                .bg(rgb(if drawing { t.primary } else { t.bar }))
                .hover(move |d| d.bg(rgb(if drawing { 0x666fd2 } else { t.hover })))
                .active(|d| d.bg(rgb(t.active)))
                .child(icon(if drawing { "close" } else { "edit" }, 17., t.ink))
                .when(!icon_only, |d| d.child(label));
            row = row.child(self.preview_tip(annotate, hint));
        }
        row.into_any_element()
    }

    fn drawing_layer(&self, photo: Picture, viewport: Bounds<f32>, cx: &mut Context<Self>) -> Div {
        let local = move |position: Point<Pixels>, start: bool| {
            let x = f32::from(position.x) - viewport.origin.x;
            let y = f32::from(position.y) - viewport.origin.y;
            photo.local(
                x.clamp(0., viewport.size.width),
                y.clamp(0., viewport.size.height),
                start,
            )
        };
        let finish =
            move |s: &mut Self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>| {
                let Mode::Draw(Some(drag)) = &s.annotations.mode else {
                    return;
                };
                cx.stop_propagation();
                let region = local(e.position, false).map(|p| Region::between(drag.start, p));
                if let Some(r) = region
                    && photo.project(r).large_enough()
                {
                    s.write_annotation(r, w, cx);
                } else {
                    // Restore the on-canvas hint. A global toast would outlive the
                    // next successful drag and obscure its text editor.
                    s.annotations.mode = Mode::Draw(None);
                    cx.notify();
                }
            };
        div()
            .absolute()
            .left_0()
            .top_0()
            .size_full()
            .occlude()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(start) = local(e.position, true) {
                        let region = Region::between(start, start);
                        s.annotations.mode = Mode::Draw(Some(Drag { start, region }));
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if let Mode::Draw(Some(drag)) = &mut s.annotations.mode {
                    if e.pressed_button == Some(MouseButton::Left)
                        && let Some(end) = local(e.position, false)
                    {
                        drag.region = Region::between(drag.start, end);
                    } else {
                        s.annotations.mode = Mode::Draw(None);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(finish))
            .on_mouse_up_out(MouseButton::Left, cx.listener(finish))
            .on_scroll(cx.listener(|_, _, _, cx| cx.stop_propagation()))
    }

    fn annotation_bar(&self, width: f32, bottom: bool) -> Div {
        let w = (width - 24.).clamp(240., 540.);
        div()
            .absolute()
            .left(px((width - w) / 2.))
            .w(px(w))
            .when(bottom, |d| d.bottom(px(14.)))
            .when(!bottom, |d| d.top(px(14.)))
            .flex()
            .items_center()
            .gap(px(8.))
            .p(px(9.))
            .occlude()
            .rounded(px(10.))
            .shadow_md()
            .bg(rgb(0x232633))
            .border_1()
            .border_color(rgb(0x464b63))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
    }

    pub(super) fn preview_annotations(
        &mut self,
        photo: Option<Bounds<f32>>,
        viewport: Bounds<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        let Some(id) = self.catalog.current() else {
            return (None, None);
        };
        if self.catalog.entry(id).thumbnail_only() {
            return (None, None);
        }
        let asset = self.catalog.asset(id);
        if let Mode::Read(key) = &self.annotations.mode
            && !asset.marks.iter().any(|m| m["id"] == *key)
        {
            self.annotations.mode = Mode::Idle;
        }
        let toolbar_width = f32::from(window.viewport_size().width) - 2. * preview::bars::PAD;
        let tools = Some(self.annotation_tools(asset, preview::bars::compact(toolbar_width), cx));
        let Some(bounds) = photo else {
            return (tools, None);
        };
        if self.annotations.hidden
            || asset.marks.is_empty() && matches!(self.annotations.mode, Mode::Idle)
        {
            return (tools, None);
        }
        let photo = Picture {
            left: bounds.origin.x,
            top: bounds.origin.y,
            width: bounds.size.width,
            height: bounds.size.height,
        };
        let width = viewport.size.width;
        let height = viewport.size.height;
        let bottom = |r: Picture| r.top + r.height * 0.5 < height * 0.5;
        let mut layer = div().absolute().left_0().top_0().size_full();
        match &self.annotations.mode {
            Mode::Draw(drag) => {
                if let Some(drag) = drag {
                    layer = layer.child(outline(photo.project(drag.region)));
                } else {
                    layer = layer.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(14.))
                            .w_full()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .bg(rgba(0x151827ed))
                                    .rounded(px(8.))
                                    .px(px(16.))
                                    .py(px(8.))
                                    .child("在图片上拖动框选区域，按 Esc 取消"),
                            ),
                    );
                }
                layer = layer.child(self.drawing_layer(photo, viewport, cx));
            }
            Mode::Write {
                region,
                input,
                warning,
                ..
            } => {
                let area = photo.project(*region);
                layer = layer.child(outline(area)).child(
                    self.annotation_bar(width, bottom(area))
                        .child(div().flex_1().min_w_0().child(input.clone()))
                        .when_some(*warning, |d, text| {
                            d.child(div().text_color(rgb(0xffb890)).child(text))
                        })
                        .child(
                            self.button("save-area", "保存标注 Enter", cx, |s, _, w, cx| {
                                s.save_annotation(w, cx)
                            })
                            .px(px(12.))
                            .h(px(32.))
                            .bg(rgb(0x585bd5))
                            .gap(px(5.))
                            .child(icon("check", 15., 0xffffff))
                            .child("保存"),
                        )
                        .child(
                            self.button("cancel-area", "取消标注", cx, |s, _, w, cx| {
                                s.close_annotation(w, cx)
                            })
                            .size(px(32.))
                            .child(icon("close", 15., 0xf3f4fc)),
                        ),
                );
            }
            Mode::Idle | Mode::Read(_) => {
                let mut bar = None;
                for (i, m) in asset.marks.iter().enumerate() {
                    let Some(region) = Region::read(m) else {
                        continue;
                    };
                    let Some(key) = m["id"].as_str() else {
                        continue;
                    };
                    let area = photo.project(region);
                    let active = matches!(&self.annotations.mode, Mode::Read(k) if k == key);
                    if active {
                        layer = layer.child(outline(area));
                        let content = m["text"].as_str().unwrap_or_default().to_owned();
                        bar = Some(
                            self.annotation_bar(width, bottom(area))
                                .child(
                                    div()
                                        .id("annotation-text")
                                        .max_h(px(84.))
                                        .overflow_y_scroll()
                                        .flex_1()
                                        .min_w_0()
                                        .px(px(5.))
                                        .child(content),
                                )
                                .when(asset.removed == 0, |d| {
                                    d.child(
                                        self.button(
                                            "delete-area",
                                            "删除标注",
                                            cx,
                                            |s, _, w, cx| s.delete_annotation(w, cx),
                                        )
                                        .size(px(32.))
                                        .child(icon("trash", 16., 0xff8897)),
                                    )
                                })
                                .child(
                                    self.button("exit-area", "关闭标注", cx, |s, _, w, cx| {
                                        s.close_annotation(w, cx)
                                    })
                                    .size(px(32.))
                                    .child(icon("close", 15., 0xf3f4fc)),
                                ),
                        );
                    }
                    if area.left >= width
                        || area.top >= height
                        || area.left + area.width < 0.
                        || area.top + area.height < 0.
                    {
                        continue;
                    }
                    let key = key.to_owned();
                    let label = format!("查看标注 {}", i + 1);
                    layer = layer.child(
                        div()
                            .id(("area", i))
                            .role(Role::Button)
                            .aria_label(label)
                            .absolute()
                            .left(px(area.left.clamp(0., (width - 25.).max(0.))))
                            .top(px(area.top.clamp(0., (height - 25.).max(0.))))
                            .size(px(25.))
                            .rounded_full()
                            .occlude()
                            .cursor_pointer()
                            .border_1()
                            .border_color(rgb(0xffde9a))
                            .shadow_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgb(if active { 0xeeb867 } else { 0x292b38 }))
                            .text_color(rgb(if active { 0x232633 } else { 0xffde9a }))
                            .hover(|s| s.bg(rgb(0xffd385)).text_color(rgb(0x212433)))
                            .child((i + 1).to_string())
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.annotations.mode = if active {
                                    Mode::Idle
                                } else {
                                    Mode::Read(key.clone())
                                };
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    );
                }
                layer = layer.children(bar);
            }
        }
        (tools, Some(layer.into_any_element()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_avoids_markers_and_the_drawing_surface() {
        let mut annotations = Annotations::default();
        assert!(!annotations.needs_tool_space(false));
        assert!(annotations.needs_tool_space(true));
        annotations.hidden = true;
        assert!(!annotations.needs_tool_space(true));
        annotations.mode = Mode::Draw(None);
        assert!(annotations.needs_tool_space(false));
        annotations.mode = Mode::Read("area".into());
        assert!(annotations.needs_tool_space(false));
    }

    #[test]
    fn leaving_an_image_protects_unsubmitted_text_and_ime_composition() {
        assert!(!unfinished("", false));
        assert!(!unfinished(" 　", false));
        assert!(unfinished("   留给这张图片  ", false));
        assert!(unfinished("", true));
        assert!(unfinished("bei", true));
    }
}
