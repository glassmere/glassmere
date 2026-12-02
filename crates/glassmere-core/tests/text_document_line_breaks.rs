//! Pins that a `TextDocument` has one definition of a line break, `\n`, in
//! every method that deals with lines: `len_lines`, `line`, `line_range`,
//! `position`, `offset`, `word_at`, `Motion::LineStart` and `Motion::LineEnd`.
//! The other characters that Unicode treats as line breaks (U+000B, U+000C,
//! U+0085, U+2028, U+2029) are ordinary characters inside a line.

use glassmere_core::{Motion, TextDocument};

const OTHER_BREAKS: [char; 5] = ['\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'];

fn cursor(document: &TextDocument) -> usize {
    document.primary().cursor
}

/// The other break characters do not start a line.
#[test]
fn other_break_characters_do_not_split_lines() {
    for other in OTHER_BREAKS {
        let text = format!("a{other}b");
        let document = TextDocument::from_text(&text);
        assert_eq!(document.len_lines(), 1, "{other:?}");
        assert_eq!(document.line(0), text, "{other:?}");
        assert_eq!(document.line(1), "", "{other:?}");
        assert_eq!(document.line_range(0), 0..3, "{other:?}");
        assert_eq!(document.position(2), (0, 1 + other.len_utf8()), "{other:?}");
        assert_eq!(document.offset(0, 1 + other.len_utf8()), 2, "{other:?}");
        assert_eq!(document.offset(0, 100), 3, "{other:?}");
        assert_eq!(document.offset(1, 0), 0, "{other:?}");
    }
}

/// A `\n` after such a character still ends the line, and the line before
/// keeps the character.
#[test]
fn a_line_feed_after_another_break_character_ends_the_line() {
    for other in OTHER_BREAKS {
        let document = TextDocument::from_text(&format!("a{other}b\nc"));
        assert_eq!(document.len_lines(), 2, "{other:?}");
        assert_eq!(document.line(0), format!("a{other}b"), "{other:?}");
        assert_eq!(document.line(1), "c", "{other:?}");
        assert_eq!(document.line_range(0), 0..4, "{other:?}");
        assert_eq!(document.line_range(1), 4..5, "{other:?}");
        assert_eq!(document.position(4), (1, 0), "{other:?}");
        assert_eq!(document.offset(1, 0), 4, "{other:?}");
    }
}

/// The caret goes to the end and the start of the whole line.
#[test]
fn line_start_and_end_ignore_other_break_characters() {
    for other in OTHER_BREAKS {
        let mut document = TextDocument::from_text(&format!("a{other}b"));
        document.set_selection(0, 0);
        document.move_cursors(Motion::LineEnd, false);
        assert_eq!(cursor(&document), 3, "{other:?}");
        document.move_cursors(Motion::LineStart, false);
        assert_eq!(cursor(&document), 0, "{other:?}");
        document.set_selection(3, 3);
        document.move_cursors(Motion::LineStart, false);
        assert_eq!(cursor(&document), 0, "{other:?}");
        // One line, so Down goes to the end of the text, not to a next line.
        document.move_cursors(Motion::Down, false);
        assert_eq!(cursor(&document), 3, "{other:?}");
        document.move_cursors(Motion::Up, false);
        assert_eq!(cursor(&document), 0, "{other:?}");
    }
}

/// A word is cut by the end of the line only, so one next to such a
/// character is cut by that character's class, not by a line end.
#[test]
fn word_at_reads_across_other_break_characters() {
    for other in OTHER_BREAKS {
        let document = TextDocument::from_text(&format!("ab{other}cd"));
        // Word classes: letters, then the break character on its own (it is
        // blank or punctuation), then letters.
        assert_eq!(document.word_at(0), 0..2, "{other:?}");
        assert_eq!(document.word_at(2), 2..3, "{other:?}");
        assert_eq!(document.word_at(4), 3..5, "{other:?}");
        // The end of the text sits on the last line.
        assert_eq!(document.word_at(5), 3..5, "{other:?}");
    }
    // Inserting one does not split the line either.
    let mut document = TextDocument::from_text("ab");
    document.set_selection(1, 1);
    document.insert("\u{2028}");
    assert_eq!(document.len_lines(), 1);
    assert_eq!(document.line(0), "a\u{2028}b");
    document.insert("\n");
    assert_eq!(document.len_lines(), 2);
}

/// Carriage returns are still turned into `\n` when text is loaded or
/// inserted, so they count as breaks.
#[test]
fn carriage_returns_still_become_line_feeds() {
    for text in ["a\r\nb", "a\rb", "a\nb"] {
        let document = TextDocument::from_text(text);
        assert_eq!(document.len_lines(), 2, "{text:?}");
        assert_eq!(document.line(0), "a");
        assert_eq!(document.len_chars(), 3);
    }
    let mut document = TextDocument::from_text("ab");
    document.set_selection(1, 1);
    document.insert("\r\n");
    document.insert("\r");
    assert_eq!(document.len_lines(), 3);
    assert_eq!(document.line(1), "");
}
