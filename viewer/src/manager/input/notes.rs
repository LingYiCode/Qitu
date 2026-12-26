// SPDX-License-Identifier: AGPL-3.0-only
//! The note keeps the original bytes. Hard breaks occupy the gaps between
//! row ranges; soft breaks share one caret offset between adjacent rows.
use super::*;
use gpui::{Hsla, IndentAdjustment, LineFragment, ScrollEvent, font};

const HEIGHT: f32 = 20.;
const TAB: &str = "    ";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum NoteKey {
    Save,
    Insert(&'static str),
}

pub(super) fn note_key(key: &str, ctrl: bool, shift: bool, expanded: bool) -> Option<NoteKey> {
    match key {
        "enter" if ctrl || !expanded && !shift => Some(NoteKey::Save),
        "enter" => Some(NoteKey::Insert("\n")),
        "tab" if expanded && ctrl && !shift => Some(NoteKey::Insert("\t")),
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct Note {
    owner: Option<(u64, usize)>,
    pub(super) expanded: bool,
    pub(super) bounds: Bounds<Pixels>,
    rows: Vec<Range<usize>>,
    compact: usize,
    partial: bool,
    offset: f32,
    goal_x: Option<Pixels>,
    affinity: Option<usize>,
    pub(super) follow: bool,
    active: bool,
}

// GPUI prepares the entire paragraph before returning its first boundary.
// Limit that work even for a pasted log with no newlines. This slice is only
// used for layout; the editor, accessibility and clipboard retain every byte.
fn preview_prefix(text: &str) -> &str {
    let mut end = text.len().min(4096);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn paragraphs(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    text.match_indices(['\r', '\n', '\u{2028}', '\u{2029}'])
        .chain(std::iter::once((text.len(), "")))
        .filter_map(move |(end, separator)| {
            if end < start {
                return None;
            }
            let range = start..end;
            start = end + separator.len();
            if separator == "\r" && text.as_bytes().get(start) == Some(&b'\n') {
                start += 1;
            }
            Some(range)
        })
}

fn displayed(raw: &str, index: usize) -> usize {
    index + raw[..index].matches('\t').count() * (TAB.len() - 1)
}

fn original(raw: &str, index: usize) -> usize {
    let mut extra = 0;
    for (tab, _) in raw.match_indices('\t') {
        let start = tab + extra;
        if index <= start {
            break;
        }
        if index < start + TAB.len() {
            return tab + usize::from(index - start >= TAB.len() / 2);
        }
        extra += TAB.len() - 1;
    }
    (index - extra).min(raw.len())
}

fn shape(raw: &str, color: Hsla, window: &Window) -> ShapedLine {
    let text: SharedString = raw.replace('\t', TAB).into();
    let run = TextRun {
        len: text.len(),
        font: font(crate::platform::UI_FONT),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(text, px(13.), &[run], None)
}

impl Note {
    pub(super) fn invalidate(&mut self) {
        self.rows.clear();
        self.follow = true;
        self.reset_column();
    }

    pub(super) fn edited(&mut self, text: &str, window: &Window, cx: &App) {
        self.invalidate();
        // Measure the compact field before the inspector reveals it. Waiting
        // until paint would put the new line below the fixed action bar.
        if !self.expanded && self.bounds.size.width > px(0.) {
            self.reflow(text, self.bounds, true, window, cx);
            self.compact = self.rows.len().clamp(1, 3);
        }
    }

    pub(super) fn reset_column(&mut self) {
        self.goal_x = None;
        self.affinity = None;
    }

    pub(super) fn inline_rows(&self) -> usize {
        self.compact.max(1)
    }

    pub(super) fn reflow(
        &mut self,
        text: &str,
        bounds: Bounds<Pixels>,
        full: bool,
        window: &Window,
        cx: &App,
    ) {
        let width = bounds.size.width;
        let changed = width != self.bounds.size.width;
        self.bounds = bounds;
        if !changed && !self.rows.is_empty() && (!full || !self.partial) {
            return;
        }
        if changed {
            self.invalidate();
        } else {
            // Expanding a partial index on mouse-down must keep the affinity
            // of the clicked row, including its rightmost soft break.
            self.rows.clear();
        }
        let source = if full { text } else { preview_prefix(text) };
        self.partial = source.len() < text.len();
        if source.is_empty() {
            self.rows.push(0..0);
            return;
        }
        let mut wrapper = cx
            .text_system()
            .line_wrapper(font(crate::platform::UI_FONT), px(13.));
        let mut tab_width = None;
        let mut fragments = Vec::new();
        for range in paragraphs(source) {
            if !full && self.rows.len() >= 4 {
                self.partial = true;
                return;
            }
            if range.is_empty() {
                self.rows.push(range);
                continue;
            }
            fragments.clear();
            for (index, part) in source[range.clone()].split('\t').enumerate() {
                if index > 0 {
                    fragments.push(LineFragment::Element {
                        width: *tab_width
                            .get_or_insert_with(|| shape(TAB, rgb(0).into(), window).width),
                        len_utf8: 1,
                    });
                }
                fragments.push(LineFragment::Text { text: part });
            }
            let mut start = range.start;
            for boundary in wrapper.wrap_line(
                &fragments,
                (width - px(8.)).max(px(1.)),
                IndentAdjustment::NoIndent,
            ) {
                let end = range.start + boundary.ix;
                self.rows.push(start..end);
                if !full && self.rows.len() >= 4 {
                    self.partial = true;
                    return;
                }
                start = end;
            }
            self.rows.push(start..range.end);
        }
    }

    fn row_at(&self, index: usize) -> usize {
        if let Some(row) = self.affinity
            && self.rows.get(row).is_some_and(|r| r.end == index)
        {
            return row;
        }
        self.rows
            .partition_point(|r| r.start <= index)
            .saturating_sub(1)
    }

    fn point_at(&self, text: &str, index: usize, window: &Window) -> Point<Pixels> {
        let row = self.row_at(index);
        let range = &self.rows[row];
        let raw = &text[range.clone()];
        let x = shape(raw, rgb(0).into(), window)
            .x_for_index(displayed(raw, index.min(range.end) - range.start));
        self.bounds.origin + point(x, px(row as f32 * HEIGHT - self.offset))
    }

    fn byte_at(&self, text: &str, row: usize, x: Pixels, window: &Window) -> usize {
        let range = &self.rows[row];
        let raw = &text[range.clone()];
        let index = shape(raw, rgb(0).into(), window).closest_index_for_x(x);
        range.start + original(raw, index)
    }

    pub(super) fn hit(&mut self, text: &str, pos: Point<Pixels>, window: &Window) -> usize {
        if self.rows.is_empty() {
            return text.len();
        }
        let local = pos - self.bounds.origin;
        let row = (((f32::from(local.y) + self.offset) / HEIGHT) as usize).min(self.rows.len() - 1);
        self.affinity = Some(row);
        self.goal_x = None;
        self.byte_at(text, row, local.x, window)
    }

    pub(super) fn ime_bounds(
        &self,
        text: &str,
        range: Range<usize>,
        window: &Window,
    ) -> Option<Bounds<Pixels>> {
        if self.rows.is_empty() {
            return None;
        }
        let start = self.point_at(text, range.start, window);
        let end = self.point_at(text, range.end, window);
        let x = if start.y == end.y {
            end.x
        } else {
            self.bounds.right()
        };
        let top = start.y.clamp(
            self.bounds.top(),
            (self.bounds.bottom() - px(HEIGHT)).max(self.bounds.top()),
        );
        Some(Bounds::new(
            point(start.x, top),
            size((x - start.x).max(px(1.)), px(HEIGHT)),
        ))
    }

    pub(super) fn navigation(
        &mut self,
        key: &str,
        line: &editor::Line,
        window: &Window,
    ) -> Option<usize> {
        if self.rows.is_empty() {
            return None;
        }
        let row = self.row_at(line.caret);
        let pages = ((f32::from(self.bounds.size.height) / HEIGHT) as usize)
            .saturating_sub(1)
            .max(1);
        let next = match key {
            "home" | "end" => {
                self.goal_x = None;
                self.affinity = Some(row);
                return Some(if key == "home" {
                    self.rows[row].start
                } else {
                    self.rows[row].end
                });
            }
            "up" => row.saturating_sub(1),
            "down" => row + 1,
            "pageup" => row.saturating_sub(pages),
            "pagedown" => row + pages,
            _ => return None,
        }
        .min(self.rows.len() - 1);
        let x = self.goal_x.unwrap_or_else(|| {
            self.point_at(&line.value, line.caret, window).x - self.bounds.left()
        });
        self.goal_x = Some(x);
        self.affinity = Some(next);
        Some(self.byte_at(&line.value, next, x, window))
    }

    fn limit(&self) -> f32 {
        (self.rows.len() as f32 * HEIGHT - f32::from(self.bounds.size.height)).max(0.)
    }
}

impl Input {
    pub(in crate::app) fn set_note(
        &mut self,
        owner: Option<(u64, usize)>,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        if self.note.as_ref().is_some_and(|n| n.owner == owner) && self.text() == text {
            return;
        }
        self.editor = Editor::with_lines(text, true);
        self.note = Some(Box::new(Note {
            owner,
            ..Default::default()
        }));
        cx.notify();
    }

    pub(in crate::app) fn compact_height(&self) -> f32 {
        14. + HEIGHT * self.note.as_ref().map_or(1, |note| note.inline_rows()) as f32
    }

    pub(in crate::app) fn note_owner(&self) -> Option<(u64, usize)> {
        self.note.as_ref()?.owner
    }

    pub(in crate::app) fn expand_note(
        &mut self,
        expanded: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let focused = self.is_focused(window);
        if let Some(note) = &mut self.note
            && note.expanded != expanded
        {
            if expanded && !focused {
                self.editor.line.select(0, 0);
            }
            note.expanded = expanded;
            note.invalidate();
            cx.notify();
        }
    }

    pub(super) fn note_scroll(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.is_focused(window);
        let Some(note) = self.note.as_mut() else {
            return;
        };
        if !active && !note.expanded {
            return;
        }
        let offset = (note.offset - f32::from(event.delta.pixel_delta(px(HEIGHT * 2.)).y))
            .clamp(0., note.limit());
        if offset != note.offset {
            note.offset = offset;
            note.follow = false;
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn paint_note(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.is_focused(window) && window.is_window_active();
        let note = self.note.as_mut().unwrap();
        let line = &self.editor.line;
        let style = window.text_style();
        let dark = style.color.l > 0.5;
        let before = note.inline_rows();
        note.reflow(&line.value, bounds, active || note.expanded, window, cx);
        if !note.expanded {
            note.compact = note.rows.len().clamp(1, 3);
        }
        if !note.expanded && note.inline_rows() != before {
            cx.notify();
        }
        let caret_row = note.row_at(line.caret);
        let height = f32::from(bounds.size.height);
        if !active && !note.expanded {
            note.offset = 0.;
        } else if active && (note.follow || !note.active) {
            let y = caret_row as f32 * HEIGHT;
            note.offset = note.offset.min(y).max(y + HEIGHT - height);
        }
        note.active = active;
        note.follow = false;
        note.offset = note.offset.clamp(0., note.limit());
        let first = (note.offset / HEIGHT) as usize;
        let last = (((note.offset + height) / HEIGHT).ceil() as usize).min(note.rows.len());
        let selected = line.selected();
        for row in first..last {
            let range = &note.rows[row];
            let raw = &line.value[range.clone()];
            let shaped = if line.value.is_empty() {
                shape(
                    &self.placeholder,
                    rgb(if dark { 0x9aa7bf } else { 0x68738a }).into(),
                    window,
                )
            } else {
                shape(raw, style.color, window)
            };
            let origin = bounds.origin + point(px(0.), px(row as f32 * HEIGHT - note.offset));
            let x = |byte: usize| {
                origin.x
                    + shaped.x_for_index(displayed(
                        raw,
                        byte.clamp(range.start, range.end) - range.start,
                    ))
            };
            let highlight = |r: &Range<usize>, top: f32, h: f32| {
                let width = if r.end > range.end { px(4.) } else { px(0.) };
                let (a, b) = (x(r.start), x(r.end));
                Bounds::new(
                    point(a.min(b), origin.y + px(top)),
                    size(a.max(b) - a.min(b) + width, px(h)),
                )
            };
            if active
                && selected.start <= range.end
                && selected.end > range.start
                && !selected.is_empty()
            {
                window.paint_quad(fill(
                    highlight(&selected, 1., 18.),
                    rgba(if dark { 0x6567ee99 } else { 0x5356da3b }),
                ));
            }
            if let Some(mark) = &self.editor.marked
                && mark.start <= range.end
                && mark.end > range.start
            {
                window.paint_quad(fill(
                    highlight(mark, 19., 1.),
                    rgb(if dark { 0xb2b6ff } else { 0x5356da }),
                ));
            }
            let _ = shaped.paint(origin, px(HEIGHT), TextAlign::Left, None, window, cx);
            if active && row == caret_row && selected.is_empty() {
                window.paint_quad(fill(
                    Bounds::new(
                        point(x(line.caret), origin.y + px(2.)),
                        size(px(1.5), px(16.)),
                    ),
                    rgb(if dark { 0xd7d9ff } else { 0x4246c5 }),
                ));
            }
        }
        if note.limit() > 0. {
            let h = (height * height / (note.limit() + height))
                .max(9.)
                .min(height);
            let y = (height - h) * note.offset / note.limit();
            let rect = Bounds::new(
                point(bounds.right() - px(3.), bounds.top() + px(y)),
                size(px(3.), px(h)),
            );
            window.paint_quad(
                fill(rect, rgba(if dark { 0xd5daff70 } else { 0x42466369 })).corner_radii(px(1.5)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unfocused_note_never_wraps_an_entire_giant_paragraph_or_splits_utf8() {
        let original = "一周记录".repeat(100_000);
        let prefix = preview_prefix(&original);
        assert_eq!(prefix.len(), 4095);
        assert!(original.starts_with(prefix));
        assert_eq!(preview_prefix("小记\r\n结束"), "小记\r\n结束");
    }

    #[test]
    fn tab_cycles_focus_in_both_directions_and_only_ctrl_tab_indents() {
        for expanded in [true, false] {
            for shift in [true, false] {
                assert_eq!(note_key("tab", false, shift, expanded), None);
                assert_eq!(
                    note_key("enter", true, shift, expanded),
                    Some(NoteKey::Save)
                );
            }
        }
        assert_eq!(note_key("enter", false, false, false), Some(NoteKey::Save));
        assert_eq!(
            note_key("enter", false, true, false),
            Some(NoteKey::Insert("\n"))
        );
        assert_eq!(
            note_key("enter", false, false, true),
            Some(NoteKey::Insert("\n"))
        );
        assert_eq!(
            note_key("tab", true, false, true),
            Some(NoteKey::Insert("\t"))
        );
        assert_eq!(note_key("tab", true, false, false), None);
    }

    #[test]
    fn blank_lines_and_trailing_separators_get_their_own_rows_without_splitting_crlf() {
        let note = "一\r\n\n二\r末\u{2028}三\u{2029}";
        let rows: Vec<_> = paragraphs(note).collect();
        let content: Vec<_> = rows.iter().map(|r| &note[r.clone()]).collect();
        assert_eq!(content, ["一", "", "二", "末", "三", ""]);
        assert_eq!(rows[1].start, "一\r\n".len());
        assert_eq!(rows.last(), Some(&(note.len()..note.len())));
        assert_eq!(paragraphs("").next(), Some(0..0));
    }

    #[test]
    fn tab_hit_testing_returns_a_real_boundary_in_the_original_utf8() {
        let line = "中\tA\t\t𠮷";
        for i in line.char_indices().map(|(i, _)| i).chain([line.len()]) {
            assert_eq!(original(line, displayed(line, i)), i);
        }
        let first = "中".len();
        assert_eq!(original(line, first + 1), first);
        assert_eq!(original(line, first + 3), first + 1);
    }

    #[test]
    fn end_of_wrapped_row_and_home_of_the_next_row_share_the_same_offset() {
        let mut note = Note {
            rows: vec![0..8, 8..11, 13..13, 14..19],
            ..Default::default()
        };
        assert_eq!(note.row_at(8), 1);
        note.affinity = Some(0);
        assert_eq!(note.row_at(8), 0);
        assert_eq!(note.row_at(11), 1);
        assert_eq!(note.row_at(13), 2);
        assert_eq!(note.row_at(14), 3);
        note.bounds.size.height = px(60.);
        assert_eq!(note.limit(), 20.);
        note.bounds.size.height = px(280.);
        assert_eq!(note.limit(), 0.);
    }
}
