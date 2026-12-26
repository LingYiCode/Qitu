// SPDX-License-Identifier: AGPL-3.0-only
//! A single-line GPUI control. Printable keys always pass through the platform's
//! text services so that composition, dead keys and keyboard layouts work.
#[path = "editor.rs"]
mod editor;

use editor::Editor;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, ShapedLine, SharedString, Subscription, TextAlign, TextRun,
    UTF16Selection, Window, canvas, div, fill, point, prelude::*, px, rgb, rgba, size,
};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEvent {
    Change,
    Submit,
    Cancel,
    Blur,
}

pub struct Input {
    editor: Editor,
    placeholder: SharedString,
    short_placeholder: Option<SharedString>,
    focus: FocusHandle,
    layout: Option<(Bounds<Pixels>, ShapedLine)>,
    scroll: Pixels,
    selecting: bool,
    transparent: bool,
    blur: Option<Subscription>,
}

impl EventEmitter<InputEvent> for Input {}
impl Focusable for Input {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Input {
    pub fn new(text: &str, placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self {
            editor: Editor::new(text),
            placeholder: placeholder.to_owned().into(),
            short_placeholder: None,
            focus: cx.focus_handle(),
            layout: None,
            scroll: px(0.),
            selecting: false,
            transparent: false,
            blur: None,
        }
    }

    pub fn transparent(mut self) -> Self {
        self.transparent = true;
        self
    }

    pub fn short_placeholder(mut self, label: Option<&'static str>) -> Self {
        self.short_placeholder = label.map(SharedString::from);
        self
    }

    pub fn text(&self) -> &str {
        &self.editor.line.value
    }

    pub(super) fn composing(&self) -> bool {
        self.editor.marked.is_some()
    }

    pub(super) fn at_end(&self) -> bool {
        self.editor.at_end()
    }

    /// Replace only the final token as one local undo step, without blurring.
    pub(super) fn complete_suffix(
        &mut self,
        start: usize,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.replace_suffix(start, value) {
            self.edited(window, cx);
        }
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.editor.line.select(0, self.text().len());
        cx.notify();
    }

    // Programmatic synchronization must not feed another change back to the form.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.text() != text {
            self.editor = Editor::new(text);
            self.layout = None;
            self.scroll = px(0.);
            cx.notify();
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    fn edited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        if self.editor.marked.is_none() {
            cx.emit(InputEvent::Change);
        }
        cx.notify();
    }

    fn moved(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if self.editor.marked.is_some() || modifiers.alt || modifiers.platform {
            return;
        }
        let key = event.keystroke.key.as_str();
        let ctrl = modifiers.control;
        let shift = modifiers.shift;
        let line = &mut self.editor.line;
        let selected = line.selected();
        let changed = match (key, ctrl) {
            ("a", true) => {
                line.select(0, line.value.len());
                false
            }
            ("c" | "x", true) => {
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        line.value[selected].to_owned(),
                    ));
                    key == "x" && self.editor.replace(None, "", false, None)
                } else {
                    false
                }
            }
            ("v", true) => cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .is_some_and(|text| {
                    !text.is_empty() && self.editor.replace(None, &text, false, None)
                }),
            ("z" | "y", true) => self.editor.history(key == "y" || shift),
            ("backspace" | "delete", _) => self.editor.delete(key == "delete", ctrl),
            ("home" | "end" | "left" | "right", _) => {
                let pos = match key {
                    "home" => 0,
                    "end" => line.value.len(),
                    "left" if !shift && !selected.is_empty() => selected.start,
                    "right" if !shift && !selected.is_empty() => selected.end,
                    _ => line.adjacent(key == "right", ctrl),
                };
                line.move_to(pos, shift);
                false
            }
            ("enter" | "escape", false) => {
                if !event.is_held {
                    cx.emit(if key == "enter" {
                        InputEvent::Submit
                    } else {
                        InputEvent::Cancel
                    });
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        if changed {
            self.edited(window, cx)
        } else {
            self.moved(window, cx)
        }
    }

    fn hit(&self, x: Pixels) -> usize {
        if let Some((bounds, line)) = &self.layout
            && !self.text().is_empty()
            && line.text.as_ref() == self.text()
        {
            return line.closest_index_for_x(x - bounds.left() + self.scroll);
        }
        self.text().len()
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus(window, cx);
        self.selecting = true;
        let index = self.hit(event.position.x);
        let line = &mut self.editor.line;
        match event.click_count {
            2 => line.select_word(index),
            3.. => line.select(0, line.value.len()),
            _ => line.move_to(index, event.modifiers.shift),
        }
        cx.stop_propagation();
        self.moved(window, cx);
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            let pos = self.hit(event.position.x);
            if pos != self.editor.line.caret {
                self.editor.line.move_to(pos, true);
                self.moved(window, cx);
            }
        }
    }
}

impl EntityInputHandler for Input {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let bytes = self.editor.line.bytes(range);
        *actual = Some(self.editor.line.to_utf16(bytes.clone()));
        Some(self.text()[bytes].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let line = &self.editor.line;
        Some(UTF16Selection {
            range: line.to_utf16(line.selected()),
            reversed: line.caret < line.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bytes = self.editor.line.bytes(range);
        self.editor.line.select(bytes.start, bytes.end);
        self.moved(window, cx);
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.editor
            .marked
            .clone()
            .map(|r| self.editor.line.to_utf16(r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.marked.take().is_some() {
            self.edited(window, cx);
        }
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text().encode_utf16().count())
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.replace(range, text, false, None) {
            self.edited(window, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.replace(range, text, true, selection) {
            self.edited(window, cx);
        }
    }

    fn bounds_for_range(
        &mut self,
        units: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (_, line) = self.layout.as_ref()?;
        let bytes = self.editor.line.bytes(units);
        let x = |i| {
            (bounds.left() + line.x_for_index(i) - self.scroll).clamp(bounds.left(), bounds.right())
        };
        Some(Bounds::from_corners(
            point(x(bytes.start), bounds.top()),
            point(x(bytes.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        pos: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.layout.as_ref()?.0.localize(&pos)?;
        Some(self.text()[..self.hit(pos.x)].encode_utf16().count())
    }
}

impl Input {
    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        window.handle_input(
            &self.focus,
            ElementInputHandler::new(bounds, cx.entity()),
            cx,
        );
        let empty = self.text().is_empty();
        let text: SharedString = if empty
            && bounds.size.width < px(144.)
            && let Some(short) = &self.short_placeholder
        {
            short.clone()
        } else if empty {
            self.placeholder.clone()
        } else {
            self.text().to_owned().into()
        };
        let style = window.text_style();
        let dark = style.color.l > 0.5;
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color: if empty {
                rgb(if dark { 0x9aa7bf } else { 0x68738a }).into()
            } else {
                style.color
            },
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(text, px(13.), &[run], None);
        let caret = line.x_for_index(self.editor.line.caret);
        let active = self.is_focused(window) && window.is_window_active();
        let width = (bounds.size.width - px(2.)).max(px(0.));
        self.scroll = if empty || !active {
            px(0.)
        } else {
            self.scroll
                .max(caret - width)
                .min(caret)
                .min((line.width - width).max(px(0.)))
        };
        let origin = point(bounds.left() - self.scroll, bounds.top());
        let rect = |bytes: Range<usize>, top: f32, h: f32| {
            let a = line.x_for_index(bytes.start);
            let b = line.x_for_index(bytes.end);
            Bounds::new(
                point(origin.x + a.min(b), origin.y + px(top)),
                size(a.max(b) - a.min(b), px(h)),
            )
        };
        let selection = self.editor.line.selected();
        if active && !selection.is_empty() {
            window.paint_quad(fill(
                rect(selection.clone(), 1., 18.),
                rgba(if dark { 0x6567ee99 } else { 0x5356da3b }),
            ));
        }
        if let Some(mark) = &self.editor.marked {
            window.paint_quad(fill(
                rect(mark.clone(), 19., 1.),
                rgb(if dark { 0xb2b6ff } else { 0x5356da }),
            ));
        }
        let _ = line.paint(origin, px(20.), TextAlign::Left, None, window, cx);
        if active && selection.is_empty() {
            window.paint_quad(fill(
                Bounds::new(
                    point(origin.x + caret, origin.y + px(2.)),
                    size(px(1.5), px(16.)),
                ),
                rgb(if dark { 0xd7d9ff } else { 0x4246c5 }),
            ));
        }
        self.layout = Some((bounds, line));
    }
}

impl Render for Input {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.blur.is_none() {
            self.blur = Some(cx.on_blur(&self.focus, window, |this, window, cx| {
                this.selecting = false;
                this.unmark_text(window, cx);
                cx.emit(InputEvent::Blur);
                cx.notify();
            }));
        }
        let entity = cx.entity();
        let active = self.is_focused(window);
        let dark = window.text_style().color.l > 0.5;
        div()
            .id("text-input")
            // The platform cannot infer an accessible text field from the canvas.
            .when(window.is_a11y_active(), |d| {
                d.role(gpui::Role::TextInput)
                    .aria_label(format!("{}输入框", self.placeholder.trim_end_matches('…')))
                    .aria_placeholder(self.placeholder.clone())
                    .aria_value(self.text().to_owned())
            })
            .w_full()
            .h(px(32.))
            .flex()
            .items_center()
            .min_w(px(0.))
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .rounded(px(6.))
            .when(!self.transparent, |d| {
                d.bg(rgb(if dark { 0x202020 } else { 0xffffff }))
                    .border_1()
                    .border_color(rgb(if active {
                        0x787be8
                    } else if dark {
                        0x414148
                    } else {
                        0xd5dae7
                    }))
                    .px(px(8.))
            })
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .child(
                div().overflow_hidden().w_full().h(px(20.)).child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, cx| {
                            entity.update(cx, |this, cx| this.paint(bounds, window, cx));
                        },
                    )
                    .size_full(),
                ),
            )
    }
}
