// SPDX-License-Identifier: AGPL-3.0-only
#[path = "../src/manager/editor.rs"]
mod editor;
use editor::Editor;

#[test]
fn utf16_composition_is_relative_and_commits_as_one_edit() {
    let mut editor = Editor::new("目录𠀀/尾");
    assert_eq!(editor.line.bytes(2..4), 6..10);
    assert_eq!(editor.line.bytes(3..3), 10..10);
    assert_eq!(editor.line.bytes(100..100), 14..14);
    editor.replace(Some(4..5), "sh", true, Some(2..2));
    editor.replace(None, "shan", true, Some(1..3));
    assert_eq!(editor.line.to_utf16(editor.line.selected()), 5..7);
    editor.replace(None, "山", false, None);
    assert_eq!(editor.line.value, "目录𠀀山尾");
    assert!(editor.marked.is_none());
    assert!(editor.history(false));
    assert_eq!(editor.line.value, "目录𠀀/尾");
    assert!(!editor.history(false));
    assert!(editor.history(true));
    assert_eq!(editor.line.value, "目录𠀀山尾");
}

#[test]
fn graphemes_selection_deletion_and_single_line_paste() {
    let mut editor = Editor::new("海报 cafe\u{301}");
    assert!(editor.delete(false, false));
    assert_eq!(editor.line.value, "海报 caf");
    editor.line.move_to(editor.line.adjacent(false, true), true);
    assert_eq!(&editor.line.value[editor.line.selected()], "caf");
    assert!(editor.replace(None, "A\r\nB\tC", false, None));
    assert_eq!(editor.line.value, "海报 A B C");
    editor.line.select_word(7);
    assert_eq!(&editor.line.value[editor.line.selected()], "A");
    editor.line.move_to(0, false);
    assert!(!editor.delete(false, false));
    assert!(editor.delete(true, false));
    assert_eq!(editor.line.value, "报 A B C");
}
