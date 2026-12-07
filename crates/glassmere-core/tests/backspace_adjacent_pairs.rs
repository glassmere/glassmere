//! Backspace with auto-close takes an empty pair whole. With several carets
//! the pairs of two neighbours may share a character, as in a run of three
//! quotes; the shared character goes once and nothing else is touched.

#![cfg(feature = "std")]

use glassmere_core::TextDocument;

/// A document with a caret at each offset of `carets`.
fn document(text: &str, carets: &[usize]) -> TextDocument {
    let mut document = TextDocument::from_text(text);
    document.set_selection(carets[0], carets[0]);
    for &caret in &carets[1..] {
        document.add_selection(caret, caret);
    }
    assert_eq!(document.selections().len(), carets.len());
    document
}

/// The text after one paired backspace, which one undo must take back.
fn backspaced(text: &str, carets: &[usize]) -> TextDocument {
    let mut document = document(text, carets);
    assert!(document.backspace_paired());
    let after = document.clone();
    assert!(document.undo());
    assert_eq!(document.text(), text);
    after
}

#[test]
fn neighbouring_carets_in_a_run_of_three_take_the_run() {
    for run in ["\"\"\"", "```"] {
        let after = backspaced(run, &[1, 2]);
        assert_eq!(after.text(), "", "{run}");
        assert_eq!(after.selections().len(), 1);
        assert_eq!(after.primary().cursor, 0);
    }
}

#[test]
fn neighbouring_carets_leave_the_text_around_their_pairs() {
    let after = backspaced("x\"\"\"y", &[2, 3]);
    assert_eq!(after.text(), "xy");
    assert_eq!(after.primary().cursor, 1);
}

#[test]
fn three_neighbouring_carets_in_a_run_of_four_take_the_run() {
    assert_eq!(backspaced("\"\"\"\"", &[1, 2, 3]).text(), "");
}

#[test]
fn carets_in_pairs_that_do_not_touch_take_a_pair_each() {
    let after = backspaced("a\"\"b\"\"c", &[2, 5]);
    assert_eq!(after.text(), "abc");
    let carets: Vec<usize> = after.selections().iter().map(|s| s.cursor).collect();
    assert_eq!(carets, [1, 2]);
}
