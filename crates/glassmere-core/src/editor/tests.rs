//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use glassmere_scene::MonospaceMeasurer;

#[test]
fn grapheme_delete_undo_redo_and_selection_preserve_utf8() {
    let mut editor = Editor::new("a👩‍💻e\u{301}");
    editor.apply(TextEdit::Backspace { word: false });
    assert_eq!(editor.text, "a👩‍💻");
    editor.apply(TextEdit::Backspace { word: false });
    assert_eq!(editor.text, "a");
    editor.apply(TextEdit::Undo);
    assert_eq!(editor.text, "a👩‍💻");
    editor.apply(TextEdit::Redo);
    assert_eq!(editor.text, "a");
    editor.apply(TextEdit::SelectAll);
    editor.apply(TextEdit::Insert("日本語".into()));
    assert_eq!(editor.text, "日本語");
}

/// Undoes until nothing changes any more; how many steps that took.
fn undo_steps(editor: &mut Editor) -> usize {
    let mut steps = 0;
    while editor.apply(TextEdit::Undo) {
        steps += 1;
    }
    steps
}

#[test]
fn the_history_keeps_the_last_128_steps() {
    let mut editor = Editor::new("");
    for _ in 0..200 {
        editor.apply(TextEdit::Insert("ab".into()));
    }
    assert_eq!(undo_steps(&mut editor), 128);
    assert_eq!(editor.text, "ab".repeat(72));
    // Redo is bounded the same way: it was filled by the 128 undos.
    let mut redone = 0;
    while editor.apply(TextEdit::Redo) {
        redone += 1;
    }
    assert_eq!(redone, 128);
    assert_eq!(editor.text, "ab".repeat(200));
}

#[test]
fn the_history_keeps_at_most_a_mebibyte_of_text() {
    // Each step holds the whole text, 300 KiB: three fit, a fourth would not.
    let mut editor = Editor::new(&"x".repeat(300 * 1024));
    for _ in 0..10 {
        editor.apply(TextEdit::Insert("ab".into()));
    }
    assert_eq!(undo_steps(&mut editor), 3);
}

#[test]
fn preedit_is_transient_and_commit_is_one_undo_unit() {
    let mut editor = Editor::new("hello");
    editor.apply(TextEdit::SelectAll);
    editor.apply(TextEdit::Preedit {
        text: "にほん".into(),
        selection: Some((9, 9)),
    });
    assert_eq!(editor.text, "hello");
    assert_eq!(editor.display(), "にほん");
    editor.apply(TextEdit::Preedit {
        text: String::new(),
        selection: None,
    });
    editor.apply(TextEdit::Commit("日本".into()));
    assert_eq!(editor.text, "日本");
    editor.apply(TextEdit::Undo);
    assert_eq!(editor.text, "hello");
    assert_eq!(editor.selected_text(), Some("hello"));
}

fn style(font_size: f32) -> TextStyle {
    TextStyle {
        font_size,
        ..TextStyle::default()
    }
}

/// `prepare` as if nothing were known about the last call.
fn prepare_cold(editor: &mut Editor, size: f32, width: f32, rtl: bool) -> bool {
    editor.settled = None;
    editor.prepare(&mut MonospaceMeasurer, style(size), width, rtl)
}

fn prepare_warm(editor: &mut Editor, size: f32, width: f32, rtl: bool) -> bool {
    editor.prepare(&mut MonospaceMeasurer, style(size), width, rtl)
}

const LONG: &str = "the quick brown fox jumps over the lazy dog again and again";

/// A long text with the caret at its end, scrolled there and settled.
fn settled_editor() -> Editor {
    let mut editor = Editor::new(LONG);
    assert!(prepare_warm(&mut editor, 16.0, 100.0, false));
    assert!(!prepare_warm(&mut editor, 16.0, 100.0, false));
    assert!(editor.settled.is_some());
    assert!(editor.scroll_x > 0.0);
    editor
}

fn assert_idle(editor: &mut Editor, width: f32, rtl: bool) {
    let (scroll, align) = (editor.scroll_x.to_bits(), editor.align_x.to_bits());
    for _ in 0..2 {
        assert!(!prepare_warm(editor, 16.0, width, rtl));
        assert_eq!(editor.scroll_x.to_bits(), scroll);
        assert_eq!(editor.align_x.to_bits(), align);
    }
}

#[test]
fn a_selection_change_is_noticed_after_settling() {
    let mut editor = settled_editor();
    editor.apply(TextEdit::Move {
        direction: TextMove::Start,
        select: false,
        word: false,
    });
    assert!(prepare_warm(&mut editor, 16.0, 100.0, false));
    assert_eq!(editor.scroll_x, 0.0);
    assert_idle(&mut editor, 100.0, false);
}

#[test]
fn a_scroll_written_from_outside_is_noticed_after_settling() {
    let mut editor = settled_editor();
    let at = editor.scroll_x;
    editor.scroll_x = 0.0;
    assert!(prepare_warm(&mut editor, 16.0, 100.0, false));
    assert_eq!(editor.scroll_x, at);
    assert_idle(&mut editor, 100.0, false);
}

#[test]
fn a_narrower_field_is_noticed_after_settling() {
    let mut editor = settled_editor();
    let at = editor.scroll_x;
    assert!(prepare_warm(&mut editor, 16.0, 60.0, false));
    assert!(editor.scroll_x > at);
    assert_idle(&mut editor, 60.0, false);
}

#[test]
fn an_affinity_change_is_noticed_after_settling() {
    let mut editor = Editor::new("abc \u{5d0}\u{5d1}\u{5d2} def");
    editor.apply(TextEdit::Move {
        direction: TextMove::Start,
        select: false,
        word: false,
    });
    editor.apply(TextEdit::Select {
        anchor: 4,
        cursor: 4,
    });
    prepare_warm(&mut editor, 16.0, 40.0, false);
    prepare_warm(&mut editor, 16.0, 40.0, false);
    assert!(editor.settled.is_some());
    let mut cold = Editor::new(&editor.text);
    cold.selection = editor.selection;
    cold.scroll_x = editor.scroll_x;
    cold.affinity = Affinity::Upstream;
    editor.affinity = Affinity::Upstream;
    let moved = prepare_warm(&mut editor, 16.0, 40.0, false);
    assert_eq!(moved, prepare_cold(&mut cold, 16.0, 40.0, false));
    assert_eq!(editor.scroll_x.to_bits(), cold.scroll_x.to_bits());
    assert_idle(&mut editor, 40.0, false);
}

#[test]
fn the_direction_is_noticed_after_settling() {
    let mut editor = Editor::new("short");
    assert!(prepare_warm(&mut editor, 16.0, 300.0, false));
    assert!(!prepare_warm(&mut editor, 16.0, 300.0, false));
    assert!(editor.settled.is_some());
    assert_eq!(editor.align_x, 0.0);
    assert!(prepare_warm(&mut editor, 16.0, 300.0, true));
    assert!(editor.align_x > 0.0);
    assert_idle(&mut editor, 300.0, true);
    assert!(prepare_warm(&mut editor, 16.0, 300.0, false));
    assert_eq!(editor.align_x, 0.0);
}

#[test]
fn a_preedit_equal_to_the_selection_still_moves_the_caret() {
    let tail = LONG.len() - 30..LONG.len();
    let mut warm = settled_editor();
    let mut cold = settled_editor();
    for editor in [&mut warm, &mut cold] {
        editor.apply(TextEdit::Select {
            anchor: tail.start,
            cursor: tail.end,
        });
        prepare_cold(editor, 16.0, 100.0, false);
    }
    prepare_warm(&mut warm, 16.0, 100.0, false);
    assert!(warm.settled.is_some());
    let at = warm.scroll_x;
    for editor in [&mut warm, &mut cold] {
        editor.apply(TextEdit::Preedit {
            text: LONG[tail.clone()].into(),
            selection: Some((0, 0)),
        });
    }
    let moved = prepare_warm(&mut warm, 16.0, 100.0, false);
    assert_eq!(moved, prepare_cold(&mut cold, 16.0, 100.0, false));
    assert!(warm.scroll_x < at);
    assert_eq!(warm.scroll_x.to_bits(), cold.scroll_x.to_bits());
    assert!(warm.settled.is_none());
}

#[test]
fn a_masked_editor_never_settles() {
    let mut editor = Editor::new("");
    editor.masked = true;
    for _ in 0..3 {
        prepare_warm(&mut editor, 16.0, 100.0, false);
        assert!(editor.settled.is_none());
    }
    editor.masked = false;
    prepare_warm(&mut editor, 16.0, 100.0, false);
    prepare_warm(&mut editor, 16.0, 100.0, false);
    assert!(editor.settled.is_some());
    editor.masked = true;
    editor.apply(TextEdit::Insert("secret words".into()));
    prepare_warm(&mut editor, 16.0, 40.0, false);
    assert!(editor.settled.is_none());
}

#[test]
fn a_wrapped_editor_does_not_settle() {
    let mut editor = Editor::block("some words to wrap");
    let wrapped = TextStyle {
        wrap: TextWrap::Word,
        ..TextStyle::default()
    };
    for _ in 0..3 {
        editor.prepare(&mut MonospaceMeasurer, wrapped.clone(), 60.0, false);
        assert!(editor.settled.is_none());
    }
}

/// The text of a label shaped at twelve columns a line, as the label
/// tests of the kernel are.
fn shaped_block(text: &str) -> Editor {
    let mut editor = Editor::block(text);
    let wrapped = TextStyle {
        wrap: TextWrap::Word,
        ..style(16.0)
    };
    editor.prepare(&mut MonospaceMeasurer, wrapped, 120.0, false);
    editor
}

fn put(editor: &mut Editor, anchor: usize, cursor: usize) {
    editor.apply(TextEdit::Select { anchor, cursor });
}

fn selection(editor: &Editor) -> (usize, usize) {
    (editor.selection.anchor, editor.selection.cursor)
}

#[test]
fn a_word_is_what_the_pointer_is_on() {
    let order = "Order 4711 shipped";
    let table: &[(&str, usize, bool, Range<usize>)] = &[
        (order, 8, false, 6..10),
        (order, 2, false, 0..5),
        // A space is a segment of its own, from either side of it.
        (order, 5, false, 5..6),
        (order, 5, true, 0..5),
        (order, 6, false, 6..10),
        (order, 6, true, 5..6),
        (order, 10, true, 6..10),
        (order, 18, false, 11..18),
        (order, 18, true, 11..18),
        (order, 0, true, 0..5),
        (order, 0, false, 0..5),
        ("can't stop", 3, false, 0..5),
        ("can't stop", 5, true, 0..5),
        ("can't stop", 5, false, 5..6),
        ("3.14 x", 1, false, 0..4),
        ("foo_bar baz", 4, false, 0..7),
        ("a, b", 1, false, 1..2),
        ("na\u{ef}ve caf\u{e9}", 2, false, 0..6),
        ("na\u{ef}ve caf\u{e9}", 3, false, 0..6),
        ("na\u{ef}ve caf\u{e9}", 8, false, 7..12),
        ("a \u{1F469}\u{200D}\u{1F4BB} b", 2, false, 2..13),
        ("\u{65E5}\u{672C}", 0, false, 0..3),
        // A line break is no word.
        ("a\r\nb", 1, false, 1..1),
        ("a\r\nb", 3, false, 3..4),
        ("a\n\nb", 2, false, 2..2),
        ("", 0, false, 0..0),
        ("", 0, true, 0..0),
        // A byte from stale geometry or inside a character must not panic.
        ("abc", 99, true, 0..3),
        ("abc", 99, false, 0..3),
        ("h\u{e9}llo", 2, false, 0..6),
    ];
    for (text, byte, upstream, word) in table {
        assert_eq!(
            word_around(text, *byte, *upstream),
            *word,
            "{text:?} at {byte}, upstream {upstream}"
        );
    }
}

#[test]
fn a_paragraph_is_the_text_between_line_breaks() {
    let table: &[(&str, usize, Range<usize>)] = &[
        ("abc", 0, 0..3),
        ("abc", 1, 0..3),
        ("abc", 3, 0..3),
        ("abc", 99, 0..3),
        ("a\nbb\n\nccc", 0, 0..1),
        ("a\nbb\n\nccc", 1, 0..1),
        ("a\nbb\n\nccc", 2, 2..4),
        ("a\nbb\n\nccc", 3, 2..4),
        ("a\nbb\n\nccc", 4, 2..4),
        ("a\nbb\n\nccc", 5, 5..5),
        ("a\nbb\n\nccc", 6, 6..9),
        ("a\nbb\n\nccc", 8, 6..9),
        ("a\nbb\n\nccc", 9, 6..9),
        ("a\r\nb", 0, 0..1),
        ("a\r\nb", 1, 0..1),
        ("a\r\nb", 3, 3..4),
        ("ab\n", 2, 0..2),
        ("ab\n", 3, 3..3),
        // A carriage return breaks alone, and a pair of the two breaks
        // whichever comes first, as in shaped text.
        ("one\rtwo", 0, 0..3),
        ("one\rtwo", 3, 0..3),
        ("one\rtwo", 4, 4..7),
        ("one\rtwo", 7, 4..7),
        ("abc\r", 1, 0..3),
        ("abc\r", 4, 4..4),
        ("a\n\rb", 0, 0..1),
        ("a\n\rb", 3, 3..4),
        ("a\n\rb", 4, 3..4),
        // U+2028 is no break.
        ("a\u{2028}b", 1, 0..5),
        // A byte inside a character or between the CR and the LF of a
        // pair is taken to be where that character or pair starts.
        ("h\u{e9}llo", 2, 0..6),
        ("a\r\nb", 2, 0..1),
        ("\u{1F469}x\ny", 2, 0..5),
    ];
    for (text, byte, paragraph) in table {
        assert_eq!(
            paragraph_around(text, *byte),
            *paragraph,
            "{text:?} at {byte}"
        );
    }
}

const PHRASE: &str = "alpha beta gamma delta epsilon";

#[test]
fn moving_by_line_keeps_the_column_and_the_anchor() {
    let mut editor = shaped_block(PHRASE);
    put(&mut editor, 8, 8);
    assert!(editor.move_vertically(true, true));
    assert_eq!(selection(&editor), (8, 20));
    // The last line has six columns: the end of the text.
    assert!(editor.move_vertically(true, true));
    assert_eq!(selection(&editor), (8, 30));
    // Back on a longer line the column comes back.
    assert!(editor.move_vertically(false, true));
    assert_eq!(selection(&editor), (8, 20));
    assert!(editor.move_vertically(false, true));
    assert_eq!(selection(&editor), (8, 8));
    // Nothing above the first line.
    assert!(!editor.move_vertically(false, true));
    assert_eq!(selection(&editor), (8, 8));
    // Without Shift the selection collapses where it lands.
    assert!(editor.move_vertically(true, false));
    assert_eq!(selection(&editor), (20, 20));
}

#[test]
fn moving_down_from_the_last_line_changes_nothing() {
    let mut editor = shaped_block(PHRASE);
    put(&mut editor, 25, 25);
    assert!(!editor.move_vertically(true, true));
    assert!(!editor.move_vertically(true, false));
    assert_eq!(selection(&editor), (25, 25));
    assert_eq!(editor.goal_x, None);
}

#[test]
fn the_column_is_forgotten_by_any_other_edit_and_by_new_text() {
    let mut editor = shaped_block(PHRASE);
    put(&mut editor, 8, 8);
    assert!(editor.move_vertically(true, true));
    assert!(editor.goal_x.is_some());
    editor.synchronize(PHRASE);
    assert!(editor.goal_x.is_some());
    editor.apply(TextEdit::Move {
        direction: TextMove::Left,
        select: false,
        word: false,
    });
    assert_eq!(editor.goal_x, None);
    assert!(editor.move_vertically(true, true));
    put(&mut editor, 8, 8);
    assert_eq!(editor.goal_x, None);
    assert!(editor.move_vertically(true, true));
    editor.apply(TextEdit::SelectAll);
    assert_eq!(editor.goal_x, None);
    put(&mut editor, 8, 8);
    assert!(editor.move_vertically(true, true));
    editor.synchronize("something else");
    assert_eq!(editor.goal_x, None);
}

#[test]
fn geometry_of_other_text_moves_nothing() {
    // One text shorter than the shaped one, whose landing would be past
    // its end, and one of the same length, which only the text can tell
    // from the shaped one.
    for other in ["something else", "ALPHA BETA GAMMA DELTA EPSILON"] {
        let mut editor = shaped_block(PHRASE);
        put(&mut editor, 8, 8);
        editor.synchronize(other);
        assert!(!editor.move_vertically(true, true), "{other}");
        assert_eq!(selection(&editor), (8, 8));
        assert_eq!(editor.goal_x, None);
    }
}

#[test]
fn nothing_moves_by_line_during_a_composition() {
    let mut editor = shaped_block(PHRASE);
    put(&mut editor, 8, 8);
    editor.apply(TextEdit::Preedit {
        text: "x".into(),
        selection: None,
    });
    assert!(!editor.move_vertically(true, true));
    assert_eq!(selection(&editor), (8, 8));
}

#[test]
fn a_blank_line_is_visited() {
    let mut editor = shaped_block("one\n\nthree");
    put(&mut editor, 2, 2);
    assert!(editor.move_vertically(true, true));
    assert_eq!(selection(&editor), (2, 4));
    assert!(editor.move_vertically(true, true));
    assert_eq!(selection(&editor), (2, 7));
    assert!(editor.move_vertically(false, true));
    assert_eq!(selection(&editor), (2, 4));
    assert!(editor.move_vertically(false, true));
    assert_eq!(selection(&editor), (2, 2));
}

#[test]
fn a_blank_line_that_starts_inside_a_crlf_is_not_moved_to() {
    // A measurer may start the blank line of "a\n\r\nb" between the CR
    // and the LF.
    let mut editor = shaped_block("a\n\r\nb");
    assert_eq!(editor.geometry.lines.len(), 3);
    editor.geometry.lines[1].bytes = 3..3;
    for stop in &mut editor.geometry.carets {
        if stop.byte == 2 {
            stop.byte = 3;
        }
    }
    put(&mut editor, 0, 0);
    assert!(!editor.move_vertically(true, true));
    assert_eq!(selection(&editor), (0, 0));
    assert_eq!(editor.goal_x, None);
    put(&mut editor, 4, 4);
    assert!(!editor.move_vertically(false, true));
    assert_eq!(selection(&editor), (4, 4));
    assert_eq!(editor.goal_x, None);

    // A blank line between two CR LF starts on a boundary.
    let mut editor = shaped_block("a\r\n\r\nb");
    put(&mut editor, 0, 0);
    assert!(editor.move_vertically(true, true));
    assert_eq!(selection(&editor), (0, 3));
    assert!(editor.move_vertically(true, true));
    assert_eq!(selection(&editor), (0, 5));
}

#[test]
fn a_line_without_clusters_that_is_not_blank_is_not_moved_to() {
    // A measurer may report a line with no bytes and no clusters for an
    // overlong word in right-to-left text; the hit would land on another
    // line and the selection would jump to the start.
    let mut editor = shaped_block(PHRASE);
    let (y, height) = (editor.geometry.lines[1].y, editor.geometry.lines[1].height);
    let off_line = |rect: &Rect| rect.y + height <= y || rect.y >= y + height;
    editor
        .geometry
        .clusters
        .retain(|cluster| off_line(&cluster.rect));
    editor.geometry.carets.retain(|stop| off_line(&stop.rect));
    editor.geometry.lines[1].bytes = 0..0;
    put(&mut editor, 8, 8);
    assert!(!editor.move_vertically(true, true));
    assert_eq!(selection(&editor), (8, 8));
    assert_eq!(editor.goal_x, None);
    put(&mut editor, 25, 25);
    assert!(!editor.move_vertically(false, true));
    assert_eq!(selection(&editor), (25, 25));
    assert_eq!(editor.goal_x, None);
}

#[test]
fn a_selection_end_that_has_no_place_in_the_geometry_moves_nothing() {
    // A measurer may leave out the spaces that end a line too narrow to show
    // them, so a byte among them has no caret stop and no cluster edge.
    // The place `caret_at` gives such a byte is the last caret stop: the
    // stops are in both orders, to put it on the last line and on the
    // first.
    for reversed in [false, true] {
        let mut editor = shaped_block(PHRASE);
        if reversed {
            editor.geometry.carets.reverse();
        }
        editor.geometry.carets.retain(|stop| stop.byte != 8);
        editor
            .geometry
            .clusters
            .retain(|cluster| cluster.bytes.start != 8 && cluster.bytes.end != 8);
        put(&mut editor, 8, 8);
        for (down, select) in [(false, false), (false, true), (true, false), (true, true)] {
            assert!(!editor.move_vertically(down, select), "{reversed} {down}");
            assert_eq!(selection(&editor), (8, 8));
            assert_eq!(editor.goal_x, None);
        }
    }

    // A caret stop alone is a place, and so is a cluster edge alone.
    let mut editor = shaped_block(PHRASE);
    editor.geometry.carets.retain(|stop| stop.byte != 8);
    put(&mut editor, 8, 8);
    assert!(editor.move_vertically(true, true));
    let mut editor = shaped_block(PHRASE);
    editor
        .geometry
        .clusters
        .retain(|cluster| cluster.bytes.start != 8 && cluster.bytes.end != 8);
    put(&mut editor, 8, 8);
    assert!(editor.move_vertically(true, true));
}

#[test]
fn a_line_of_one_has_nowhere_to_move() {
    let mut editor = shaped_block("short");
    put(&mut editor, 2, 2);
    assert!(!editor.move_vertically(true, true));
    assert!(!editor.move_vertically(false, true));
    assert_eq!(selection(&editor), (2, 2));
}

#[test]
fn moving_by_line_keeps_the_place_on_screen_in_right_to_left_text() {
    // Two full lines; the first letter is at the right end of the first.
    let mut editor = shaped_block(&"\u{5d0}".repeat(24));
    put(&mut editor, 0, 0);
    let x = editor.geometry.caret_at(0, editor.affinity).x;
    assert!(editor.move_vertically(true, false));
    assert_eq!(editor.selection.cursor, 24);
    let below = editor.geometry.caret_at(24, editor.affinity);
    assert_eq!(below.x, x);
    assert!(editor.move_vertically(false, false));
    assert_eq!(editor.selection.cursor, 0);
}

/// Whatever is done to an editor, preparing it with a memory of the
/// last call gives what preparing it afresh each time gives.
#[test]
fn remembering_the_last_call_never_changes_what_prepare_does() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |bound: u64| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) % bound
    };
    let words = [
        "a",
        "abc",
        "\u{5d0}\u{5d1}",
        "long words here",
        "e\u{301}",
        "",
    ];
    for _ in 0..40 {
        let mut warm = Editor::new("start of the text");
        let mut cold = Editor::new("start of the text");
        let (mut size, mut width, mut rtl) = (16.0_f32, 90.0_f32, false);
        for _ in 0..120 {
            let word = words[next(words.len() as u64) as usize];
            let edit = match next(14) {
                0 => Some(TextEdit::Insert(word.into())),
                1 => Some(TextEdit::Backspace { word: false }),
                2..=5 => Some(TextEdit::Move {
                    direction: [
                        TextMove::Left,
                        TextMove::Right,
                        TextMove::Start,
                        TextMove::End,
                    ][next(4) as usize],
                    select: next(2) == 0,
                    word: false,
                }),
                6 => Some(TextEdit::SelectAll),
                7 => Some(TextEdit::Undo),
                8 => Some(TextEdit::Redo),
                9 => {
                    let text = if next(2) == 0 {
                        warm.text[warm.selection.range()].to_owned()
                    } else {
                        word.to_owned()
                    };
                    let selection =
                        [None, Some((0, 0)), Some((text.len(), text.len()))][next(3) as usize];
                    Some(TextEdit::Preedit { text, selection })
                }
                10 => Some(TextEdit::CancelComposition),
                _ => None,
            };
            if let Some(edit) = edit {
                warm.apply(edit.clone());
                cold.apply(edit);
            }
            match next(10) {
                0 => {
                    let to = next(60) as f32 * 2.0;
                    warm.scroll_x = to;
                    cold.scroll_x = to;
                }
                1 => {
                    warm.affinity = Affinity::Upstream;
                    cold.affinity = Affinity::Upstream;
                }
                2 => width = [30.0, 90.0, 400.0][next(3) as usize],
                3 => rtl = !rtl,
                4 => {
                    warm.masked = !warm.masked;
                    cold.masked = !cold.masked;
                }
                5 => size = [12.0, 16.0][next(2) as usize],
                _ => {}
            }
            for _ in 0..1 + next(3) {
                let remembered = prepare_warm(&mut warm, size, width, rtl);
                let fresh = prepare_cold(&mut cold, size, width, rtl);
                assert_eq!(remembered, fresh);
                assert_eq!(warm.scroll_x.to_bits(), cold.scroll_x.to_bits());
                assert_eq!(warm.align_x.to_bits(), cold.align_x.to_bits());
            }
        }
    }
}

/// Within one declaration the style is not built again; in the next one
/// a changed style is found and the text is shaped afresh.
#[test]
fn a_style_is_built_once_per_declaration() {
    let built = core::cell::Cell::new(0);
    let mut editor = Editor::new("hello");
    let prepare = |editor: &mut Editor, epoch: u64, size: f32| {
        editor.prepare_in(
            &mut MonospaceMeasurer,
            || {
                built.set(built.get() + 1);
                style(size)
            },
            Some(epoch),
            200.0,
            false,
        )
    };
    assert!(prepare(&mut editor, 1, 12.0));
    let width = editor.geometry.size.width;
    assert!(!prepare(&mut editor, 1, 12.0));
    assert!(!prepare(&mut editor, 1, 12.0));
    assert_eq!(built.get(), 1);
    assert!(!prepare(&mut editor, 2, 12.0));
    assert_eq!(built.get(), 2);
    assert!(prepare(&mut editor, 3, 16.0));
    assert!(editor.geometry.size.width > width);
}

/// A declaration that keeps the style lets the next preparation skip it, but
/// only when the editor was prepared in the epoch before.
#[test]
fn a_kept_style_is_not_built_again() {
    let built = core::cell::Cell::new(0);
    let mut editor = Editor::new("hello");
    let prepare = |editor: &mut Editor, epoch: u64| {
        editor.prepare_in(
            &mut MonospaceMeasurer,
            || {
                built.set(built.get() + 1);
                style(12.0)
            },
            Some(epoch),
            200.0,
            false,
        )
    };
    assert!(prepare(&mut editor, 1));
    editor.keep_style(2);
    assert!(!prepare(&mut editor, 2));
    assert_eq!(built.get(), 1);
    // Epoch 3 did not keep it, so epoch 4 has nothing to carry over.
    editor.keep_style(4);
    assert!(!prepare(&mut editor, 4));
    assert_eq!(built.get(), 2);
    // Nothing is known of an editor before its first preparation.
    let mut fresh = Editor::new("hello");
    fresh.keep_style(0);
    assert_eq!(fresh.style_epoch, None);
}

/// What `single_line` does, as a plain loop.
fn stripped(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if matches!(ch, '\n' | '\r' | '\t') {
            out.push(' ');
        } else if !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

/// What `cancel_composition` must do, found the way `apply` tells that
/// anything changed: by comparing copies of what an edit can touch.
fn cancelled_by_comparing(editor: &mut Editor) -> bool {
    let before = (
        editor.text.clone(),
        editor.selection,
        editor.composition.clone(),
        editor.affinity,
    );
    editor.composition = None;
    editor.affinity = Affinity::Downstream;
    before
        != (
            editor.text.clone(),
            editor.selection,
            editor.composition.clone(),
            editor.affinity,
        )
}

/// Everything an editor holds that a cancelled composition leaves alone,
/// and what it changes.
#[allow(
    clippy::type_complexity,
    reason = "a tuple of what the test compares, which a type alias would only hide"
)]
fn held(
    editor: &Editor,
) -> (
    String,
    TextSelection,
    Option<Composition>,
    Affinity,
    Vec<(String, TextSelection)>,
    Vec<(String, TextSelection)>,
    [u32; 2],
    (bool, bool),
) {
    let history = |history: &VecDeque<Snapshot>| {
        history
            .iter()
            .map(|entry| (entry.text.clone(), entry.selection))
            .collect()
    };
    (
        editor.text.clone(),
        editor.selection,
        editor.composition.clone(),
        editor.affinity,
        history(&editor.undo),
        history(&editor.redo),
        [editor.scroll_x.to_bits(), editor.align_x.to_bits()],
        (editor.masked, editor.revealed),
    )
}

/// A settled editor over "hello world" with `undo` and `redo` steps of
/// history, the selection in `bytes`, and the composition and affinity
/// given.
fn editor_in_state(
    composition: Option<Option<(usize, usize)>>,
    affinity: Affinity,
    bytes: (usize, usize),
    (undo, redo): (usize, usize),
    masked: bool,
) -> Editor {
    let mut editor = Editor::new("hello world");
    for index in 0..undo + redo {
        editor.apply(TextEdit::Insert(index.to_string()));
    }
    for _ in 0..redo {
        editor.apply(TextEdit::Undo);
    }
    editor.selection = TextSelection {
        anchor: bytes.0,
        cursor: bytes.1,
    };
    editor.masked = masked;
    assert!(prepare_warm(&mut editor, 16.0, 60.0, false));
    assert!(!prepare_warm(&mut editor, 16.0, 60.0, false));
    if let Some(selection) = composition {
        editor.apply(TextEdit::Preedit {
            text: "\u{306b}\u{307b}\u{3093}".into(),
            selection,
        });
    }
    editor.affinity = affinity;
    editor
}

#[test]
fn cancelling_a_composition_changes_what_apply_would_and_reports_it_the_same() {
    let compositions = [None, Some(None), Some(Some((3, 3))), Some(Some((0, 9)))];
    let affinities = [Affinity::Downstream, Affinity::Upstream];
    let selections = [(0, 0), (2, 4), (11, 11)];
    let histories = [(0, 0), (2, 0), (0, 1), (2, 1)];
    for composition in compositions {
        for affinity in affinities {
            for bytes in selections {
                for history in histories {
                    for masked in [false, true] {
                        let build =
                            || editor_in_state(composition, affinity, bytes, history, masked);
                        let (mut cancelled, mut applied, mut compared) =
                            (build(), build(), build());
                        let settled = cancelled.settled;
                        assert_eq!(settled.is_some(), !masked);
                        let expected = cancelled_by_comparing(&mut compared);
                        assert_eq!(
                            expected,
                            composition.is_some() || affinity == Affinity::Upstream
                        );
                        let case = (composition, affinity, bytes, history, masked);
                        assert_eq!(cancelled.cancel_composition(), expected, "{case:?}");
                        assert_eq!(applied.apply(TextEdit::CancelComposition), expected);
                        assert_eq!(held(&cancelled), held(&compared), "{case:?}");
                        assert_eq!(held(&applied), held(&compared), "{case:?}");
                        assert!(cancelled.settled == settled && applied.settled == settled);
                        assert!(!cancelled.composing());
                        assert_eq!(cancelled.affinity, Affinity::Downstream);
                        assert!(!cancelled.cancel_composition(), "{case:?}");
                        assert!(!applied.apply(TextEdit::CancelComposition), "{case:?}");
                    }
                }
            }
        }
    }
}

/// An editor over `text` with a selection, a composition and one step of
/// undo and of redo to lose.
fn lived_in(text: &str) -> Editor {
    let mut editor = Editor::new("x");
    editor.apply(TextEdit::SelectAll);
    editor.apply(TextEdit::Insert(text.into()));
    editor.apply(TextEdit::Insert("a".into()));
    editor.apply(TextEdit::Undo);
    editor.apply(TextEdit::Select {
        anchor: 1,
        cursor: 2,
    });
    editor.apply(TextEdit::Preedit {
        text: "\u{306b}".into(),
        selection: None,
    });
    assert_eq!(editor.text, text);
    editor
}

fn assert_lived_in(editor: &Editor, text: &str) {
    assert_eq!(editor.text, text);
    assert!(editor.composing());
    assert_eq!(
        editor.selection,
        TextSelection {
            anchor: 1,
            cursor: 2
        }
    );
    assert_eq!((editor.undo.len(), editor.redo.len()), (1, 1));
}

#[test]
fn synchronizing_with_the_text_it_holds_changes_nothing() {
    let mut editor = lived_in("hello there");
    editor.synchronize("hello there");
    assert_lived_in(&editor, "hello there");

    // Text that strips to the held text is the held text.
    for input in [
        "hello\nthere",
        "hello\rthere",
        "hello\tthere",
        "hel\u{7}lo there",
        "hello\u{7f} there",
        "hello \u{85}there",
        "\0hello there\0",
        "hello there\u{9f}",
    ] {
        assert_eq!(stripped(input), "hello there");
        editor.synchronize(input);
        assert_lived_in(&editor, "hello there");
    }
    let mut editor = lived_in("a  b");
    editor.synchronize("a\r\nb");
    assert_lived_in(&editor, "a  b");
}

#[test]
fn synchronizing_with_other_text_resets_the_editor_to_the_stripped_text() {
    for (input, expected) in [
        ("hello", "hello"),
        ("hello there!", "hello there!"),
        ("wor\u{7}ld\n", "world "),
        ("\u{85}", ""),
        ("", ""),
        ("e\u{301}\t\u{301}x", "e\u{301} \u{301}x"),
    ] {
        assert_eq!(stripped(input), expected);
        let mut editor = lived_in("hello there");
        editor.selection = TextSelection {
            anchor: 1,
            cursor: 8,
        };
        editor.synchronize(input);
        assert_eq!(editor.text, expected);
        assert_eq!(
            editor.selection,
            TextSelection {
                anchor: boundary(expected, 1),
                cursor: boundary(expected, 8),
            }
        );
        assert!(!editor.composing());
        assert!(editor.undo.is_empty() && editor.redo.is_empty());
    }
}

#[test]
fn a_wrapped_editor_keeps_its_line_breaks_and_compares_them() {
    let mut editor = Editor::block("a\nb");
    editor.apply(TextEdit::Preedit {
        text: "\u{306b}".into(),
        selection: None,
    });
    editor.synchronize("a\nb");
    assert_eq!(editor.text, "a\nb");
    assert!(editor.composing());
    editor.synchronize("a\r\nb");
    assert_eq!(editor.text, "a\r\nb");
    assert!(!editor.composing());
    let mut editor = Editor::block("ab");
    editor.synchronize("a\nb");
    assert_eq!(editor.text, "a\nb");
}

#[test]
fn a_draft_the_application_does_not_accept_is_reverted() {
    let mut editor = Editor::new("abc");
    editor.apply(TextEdit::Insert("d".into()));
    assert_eq!(editor.text, "abcd");
    assert_eq!(editor.undo.len(), 1);
    editor.synchronize("abc");
    assert_eq!(editor.text, "abc");
    assert!(editor.undo.is_empty() && editor.redo.is_empty());
    editor.apply(TextEdit::Undo);
    assert_eq!(editor.text, "abc");
}

#[test]
fn a_text_without_control_characters_is_single_line_and_copied_whole() {
    let lone = |ch: char| ch.to_string();
    let mut chars: Vec<char> = (0..=0x1ff).filter_map(char::from_u32).collect();
    chars.extend(
        [
            0x2028, 0x2029, 0x200b, 0x200c, 0x200d, 0xad, 0xfeff, 0x301, 0x1f469, 0xe000,
        ]
        .into_iter()
        .filter_map(char::from_u32),
    );
    let mut texts = vec![
        String::new(),
        "plain".into(),
        "\u{1f469}\u{200d}\u{1f4bb} e\u{301}".into(),
        "\u{1f1fa}\u{1f1f8}".into(),
    ];
    for ch in chars {
        for text in [
            lone(ch),
            format!("ab{ch}cd"),
            format!("{ch}{ch}"),
            format!("\u{e9}\u{a3}\u{a9}\u{a1}{ch}"),
        ] {
            texts.push(text);
        }
    }
    for text in texts {
        assert_eq!(single_line(&text), stripped(&text), "{text:?}");
        assert_eq!(is_single_line(&text), stripped(&text) == text, "{text:?}");
        let mut line = String::from("left from before");
        single_line_into(&text, &mut line);
        assert_eq!(line, stripped(&text), "{text:?}");
    }
    let mut line = String::new();
    single_line_into("", &mut line);
    assert_eq!(line.capacity(), 0);
}

#[test]
fn the_caret_stays_behind_typed_text_that_joins_what_follows() {
    // A regional indicator typed before another makes one flag of the two.
    let mut editor = Editor::new("\u{1f1f8}");
    editor.apply(TextEdit::Select {
        anchor: 0,
        cursor: 0,
    });
    editor.apply(TextEdit::Insert("\u{1f1ff}".into()));
    assert_eq!(editor.selection.cursor, editor.text.len());
}

#[test]
fn a_paste_of_one_character_is_an_undo_step_of_its_own() {
    let mut editor = Editor::new("");
    editor.apply(TextEdit::Insert("a".into()));
    editor.apply(TextEdit::Paste("b".into()));
    editor.apply(TextEdit::Insert("c".into()));
    editor.apply(TextEdit::Undo);
    assert_eq!(editor.text, "ab");
    editor.apply(TextEdit::Undo);
    assert_eq!(editor.text, "a");
}

#[test]
fn text_declared_frames_late_keeps_the_caret_behind_what_was_typed() {
    for (at, accepted) in [(1, "aXb"), (2, "abX")] {
        for frames in [1, 3] {
            let mut editor = Editor::new("ab");
            editor.apply(TextEdit::Select {
                anchor: at,
                cursor: at,
            });
            editor.apply(TextEdit::Insert("X".into()));
            for _ in 0..frames {
                editor.synchronize("ab");
                assert_eq!(editor.selection.cursor, at);
            }
            editor.synchronize(accepted);
            assert_eq!(editor.selection.cursor, at + 1, "{accepted} {frames}");
        }
    }
}

#[test]
fn a_caret_moved_after_a_refusal_is_not_taken_back_by_late_text() {
    let mut editor = Editor::new("ab");
    editor.apply(TextEdit::Insert("X".into()));
    editor.synchronize("ab");
    editor.apply(TextEdit::Select {
        anchor: 0,
        cursor: 0,
    });
    editor.synchronize("abX");
    assert_eq!(editor.selection.cursor, 0);
}

#[test]
fn words_keep_a_grapheme_whole_where_word_rules_split_it() {
    // Thai sara am is one grapheme with its consonant and a word of its own.
    let text = "\u{e01}\u{e33}";
    let mut editor = Editor::new(text);
    let mut moved = |direction| {
        editor.apply(TextEdit::Move {
            direction,
            select: false,
            word: true,
        });
        editor.selection.cursor
    };
    assert_eq!(moved(TextMove::Left), 0);
    assert_eq!(moved(TextMove::Right), text.len());
    for byte in [0, text.len()] {
        assert_eq!(word_around(text, byte, false), 0..text.len());
    }
}
