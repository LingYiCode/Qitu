// SPDX-License-Identifier: AGPL-3.0-only
//! Selection is anchored in UTF-8 bytes. Only native text services speak UTF-16.
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Default)]
pub struct Line {
    pub value: String,
    pub anchor: usize,
    pub caret: usize,
}

fn single_line(value: &str) -> String {
    value
        .replace("\r\n", " ")
        .replace(['\r', '\n', '\t', '\u{2028}', '\u{2029}'], " ")
}

fn byte_offset(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        if units >= offset {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}

impl Line {
    pub fn selected(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub fn to_utf16(&self, range: Range<usize>) -> Range<usize> {
        let start = self.value[..range.start].encode_utf16().count();
        start..start + self.value[range].encode_utf16().count()
    }

    pub fn bytes(&self, units: Range<usize>) -> Range<usize> {
        byte_offset(&self.value, units.start)..byte_offset(&self.value, units.end.max(units.start))
    }

    pub fn select(&mut self, anchor: usize, caret: usize) {
        self.anchor = anchor;
        self.caret = caret;
    }

    pub fn move_to(&mut self, to: usize, extend: bool) {
        self.select(if extend { self.anchor } else { to }, to);
    }

    pub fn adjacent(&self, right: bool, word: bool) -> usize {
        let before = &self.value[..self.caret];
        let after = &self.value[self.caret..];
        match (right, word) {
            (true, false) => self.caret + after.graphemes(true).next().map_or(0, str::len),
            (false, false) => self.caret - before.graphemes(true).next_back().map_or(0, str::len),
            (true, true) => after
                .unicode_word_indices()
                .next()
                .map_or(self.value.len(), |(i, w)| self.caret + i + w.len()),
            (false, true) => before
                .unicode_word_indices()
                .next_back()
                .map_or(0, |(i, _)| i),
        }
    }

    pub fn select_word(&mut self, index: usize) {
        let index = if index == self.value.len() {
            index.saturating_sub(1)
        } else {
            index
        };
        if let Some((start, word)) = self
            .value
            .split_word_bound_indices()
            .find(|(i, w)| i + w.len() > index)
        {
            self.select(start, start + word.len());
        }
    }
}

#[derive(Default)]
pub struct Editor {
    pub line: Line,
    pub marked: Option<Range<usize>>,
    undo: Vec<Line>,
    redo: Vec<Line>,
}

impl Editor {
    pub fn new(value: &str) -> Self {
        let value = single_line(value);
        let end = value.len();
        Self {
            line: Line {
                value,
                anchor: end,
                caret: end,
            },
            ..Default::default()
        }
    }

    pub fn at_end(&self) -> bool {
        self.marked.is_none()
            && self.line.caret == self.line.value.len()
            && self.line.selected().is_empty()
    }

    pub fn replace_suffix(&mut self, start: usize, value: &str) -> bool {
        if !self.at_end() || !self.line.value.is_char_boundary(start) {
            return false;
        }
        let range = self.line.to_utf16(start..self.line.value.len());
        self.replace(Some(range), value, false, None)
    }

    pub fn history(&mut self, redo: bool) -> bool {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some(previous) = from.pop() else {
            return false;
        };
        to.push(std::mem::replace(&mut self.line, previous));
        self.marked = None;
        true
    }

    pub fn replace(
        &mut self,
        range: Option<Range<usize>>,
        value: &str,
        mark: bool,
        selection: Option<Range<usize>>,
    ) -> bool {
        let value = single_line(value);
        let target = range
            .map(|r| self.line.bytes(r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.line.selected());
        if target.is_empty() && value.is_empty() {
            return false;
        }
        // A whole IME composition is one undo step, independent of candidate count.
        if self.marked.is_none() {
            self.redo.clear();
            let limit = (512 * 1024 / self.line.value.len().max(1)).min(64);
            if self.undo.len() >= limit {
                self.undo.drain(..self.undo.len() - limit.saturating_sub(1));
            }
            if limit > 0 {
                self.undo.push(self.line.clone());
            }
        }
        let start = target.start;
        self.line.value.replace_range(target, &value);
        let end = start + value.len();
        self.marked = (mark && start < end).then_some(start..end);
        if let Some(range) = selection {
            self.line.select(
                start + byte_offset(&value, range.start),
                start + byte_offset(&value, range.end),
            );
        } else {
            self.line.select(end, end);
        }
        true
    }

    pub fn delete(&mut self, right: bool, word: bool) -> bool {
        let range = if self.line.selected().is_empty() {
            let other = self.line.adjacent(right, word);
            Some(
                self.line
                    .to_utf16(other.min(self.line.caret)..other.max(self.line.caret)),
            )
        } else {
            None
        };
        self.replace(range, "", false, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_is_one_undo_step_after_multibyte_text_and_preserves_the_prefix() {
        let mut editor = Editor::new("🌄, 旅途；风");
        assert!(editor.at_end());
        assert!(editor.replace_suffix("🌄, 旅途；".len(), "风景摄影，"));
        assert_eq!(editor.line.value, "🌄, 旅途；风景摄影，");
        assert!(editor.at_end());
        assert!(editor.history(false));
        assert_eq!(editor.line.value, "🌄, 旅途；风");
        assert!(editor.history(true));
        assert_eq!(editor.line.value, "🌄, 旅途；风景摄影，");
    }

    #[test]
    fn completion_cannot_overwrite_the_last_tag_while_editing_elsewhere() {
        let draft = "旅行，风";
        let start = "旅行，".len();
        let mut editor = Editor::new(draft);
        for (anchor, caret) in [(0, 0), (0, "旅行".len()), (start, draft.len())] {
            editor.line.select(anchor, caret);
            assert!(!editor.replace_suffix(start, "风景摄影，"));
            assert_eq!(editor.line.value, draft);
            assert_eq!((editor.line.anchor, editor.line.caret), (anchor, caret));
            assert!(!editor.history(false));
        }
        editor.line.move_to(draft.len(), false);
        assert!(editor.replace_suffix(start, "风景摄影，"));
        assert_eq!(editor.line.value, "旅行，风景摄影，");
        assert!(editor.history(false));
        assert_eq!(editor.line.value, draft);
    }

    #[test]
    fn right_arrow_must_leave_selections_cursor_movement_and_composition_alone() {
        let mut editor = Editor::new("风景");
        editor.line.select(0, "风景".len());
        assert!(!editor.at_end());
        editor.line.select(0, 0);
        assert!(!editor.at_end());
        editor.line.move_to(editor.line.value.len(), false);
        assert!(editor.replace(None, "shan", true, None));
        assert!(!editor.at_end());
        assert!(!editor.replace_suffix(0, "山野，"));
        assert_eq!(editor.line.value, "风景shan");
    }
}
