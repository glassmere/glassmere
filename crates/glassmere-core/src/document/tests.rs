//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use crate::testing_rng::next_random;

fn carets(document: &TextDocument) -> Vec<usize> {
    document.selections().iter().map(|s| s.cursor).collect()
}

/// Every window of a few lengths over a document, and all of it, against
/// reading the lines one at a time.
fn assert_lines_in_match_line(document: &TextDocument) {
    let total = document.len_lines();
    let each = |range: Range<usize>| range.map(|line| document.line(line)).collect::<Vec<_>>();
    for start in 0..=total + 2 {
        for length in [0, 1, 2, 33] {
            let range = start..start + length;
            assert_eq!(
                document.lines_in(range.clone()).collect::<Vec<_>>(),
                each(range.clone()),
                "{range:?} of {total} lines"
            );
        }
    }
    assert_eq!(
        document.lines_in(0..total + 2).collect::<Vec<_>>(),
        each(0..total + 2)
    );
}

/// Enough lines for a rope several levels deep, of every length from 0 to
/// 130 bytes so that line breaks fall at every offset of a leaf, with
/// lines that hold multi-byte characters and the less usual line breaks.
fn varied_text(final_newline: bool) -> String {
    let odd = [
        "\u{e9}",
        "\u{4e2d}\u{6587}",
        "\u{1f600}",
        "\u{2028}",
        "\u{85}",
        "\u{b}",
        "\u{c}",
    ];
    let mut text = String::new();
    for n in 0..3_100_usize {
        if n % 97 == 5 {
            text.push_str(odd[(n / 97) % odd.len()]);
        }
        for k in 0..n % 131 {
            text.push(char::from(b'a' + ((n + k) % 26) as u8));
        }
        if n == 1_500 {
            text.push_str(&"long ".repeat(1_000));
        }
        text.push('\n');
    }
    if !final_newline {
        text.pop();
    }
    text
}

#[test]
fn lines_in_gives_the_lines_that_line_gives() {
    for final_newline in [true, false] {
        assert_lines_in_match_line(&TextDocument::from_text(&varied_text(final_newline)));
    }
    for text in ["", "a", "a\n", "\n", "\n\n", "a\n\nb", "\u{2028}"] {
        assert_lines_in_match_line(&TextDocument::from_text(text));
    }
}

#[test]
fn lines_in_follows_a_document_through_edits() {
    let mut document = TextDocument::from_text(&varied_text(true));
    let end = document.len_chars();
    let middle = document.len_chars() / 2;
    // A window of the sizes an editor asks for, at places that edits move.
    let check = |document: &TextDocument| {
        let total = document.len_lines();
        for start in [0, 1, total / 2, total.saturating_sub(34), total - 1, total] {
            let range = start..start + 33;
            assert_eq!(
                document.lines_in(range.clone()).collect::<Vec<_>>(),
                range.map(|line| document.line(line)).collect::<Vec<_>>()
            );
        }
    };
    let edits: [(usize, &str); 6] = [
        (0, "\n"),
        (middle, "a\r\nb\rc"),
        (end, "\n"),
        (middle, "x"),
        (end, "tail"),
        (0, "head"),
    ];
    for (at, text) in edits {
        let at = at.min(document.len_chars());
        document.set_selection(at, at);
        assert!(document.insert(text));
        check(&document);
    }
    document.set_selection(1, 1);
    assert!(document.backspace(false));
    check(&document);
    let from = document.len_chars() / 3;
    document.set_selection(from, from + 4_000);
    assert!(document.delete(false));
    check(&document);
    while document.undo() {
        check(&document);
    }
    while document.redo() {
        check(&document);
    }
    document.set_text("one\ntwo\n");
    check(&document);
}

#[test]
fn lines_in_does_not_panic_for_any_range() {
    let document = TextDocument::from_text("a\nb\n");
    assert_eq!(document.len_lines(), 3);
    let (low, high) = (2, 5);
    assert_eq!(document.lines_in(high..low).count(), 0);
    assert_eq!(document.lines_in(3..6).collect::<Vec<_>>(), ["", "", ""]);
    assert_eq!(
        document
            .lines_in(usize::MAX - 1..usize::MAX)
            .collect::<Vec<_>>(),
        [""]
    );
    assert_eq!(document.lines_in(2..9).collect::<Vec<_>>()[..2], ["", ""]);
    let empty = TextDocument::new();
    assert_eq!(empty.lines_in(0..1).collect::<Vec<_>>(), [""]);
    assert_eq!(empty.lines_in(1..2).collect::<Vec<_>>(), [""]);
    assert_eq!(empty.lines_in(0..3).collect::<Vec<_>>(), ["", "", ""]);
}

#[test]
fn the_widest_line_stays_right_through_edits() {
    // What a document that has just been opened would answer.
    let fresh = |document: &TextDocument| {
        let mut copy = TextDocument::from_text(&document.text());
        copy.indentation.tab_width = document.indentation.tab_width;
        copy.widest_line()
    };
    let mut document = TextDocument::from_text("short\na longer line here\n\tx\nmid line\n");
    assert_eq!(document.widest_line(), 1);
    // A small generator, so that the same edits run every time.
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = |limit: usize| (next_random(&mut seed) % limit.max(1) as u64) as usize;
    let pieces = [
        "x",
        "wide wide wide wide",
        "\n",
        "\t",
        "a\nbb\nccc",
        "\n\n",
        "the longest piece of them all, by some way\n",
    ];
    for step in 0..3000 {
        let len = document.len_chars();
        match next(10) {
            0..=4 => {
                let at = next(len + 1);
                document.replace_range(at..at, pieces[next(pieces.len())]);
            }
            5..=7 => {
                let start = next(len + 1);
                let end = (start + next(40)).min(len);
                document.replace_range(start..end, "");
            }
            8 => {
                let start = next(len + 1);
                let end = (start + next(25)).min(len);
                document.replace_range(start..end, pieces[next(pieces.len())]);
            }
            _ => {
                if next(2) == 0 {
                    document.undo();
                } else {
                    document.redo();
                }
            }
        }
        assert_eq!(
            document.widest_line(),
            fresh(&document),
            "after step {step}: {:?}",
            document.text()
        );
    }
    // A tab width that changes is counted again.
    document.replace_range(0..0, "\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\n");
    document.indentation.tab_width = 16;
    assert_eq!(document.widest_line(), fresh(&document));
    document.replace_range(0..0, "y");
    assert_eq!(document.widest_line(), fresh(&document));
}

#[test]
fn the_widest_line_is_read_again_only_when_it_got_narrower() {
    let mut document = TextDocument::from_text("short\na longer line here\nmid line");
    assert_eq!(document.widest_line(), 1);
    assert!(document.widest.get().is_some());
    // An edit beside the widest line, and one that widens it, keep what is known.
    document.replace_range(0..0, "x");
    assert!(document.widest.get().is_some());
    assert_eq!(document.widest_line(), 1);
    document.replace_range(7..7, "very ");
    assert!(document.widest.get().is_some());
    assert_eq!(document.widest_line(), 1);
    // Narrowing it leaves only a pass over the text to say which line is widest.
    document.replace_range(7..30, "ab");
    assert!(document.widest.get().is_none());
    assert_eq!(document.text(), "xshort\nab\nmid line");
    assert_eq!(document.widest_line(), 2);
}

#[test]
fn typing_merges_into_one_undo_step_and_moves_break_it() {
    let mut document = TextDocument::from_text("");
    for ch in ["h", "i", "!"] {
        document.insert(ch);
    }
    document.move_cursors(Motion::Left, false);
    document.insert("?");
    assert_eq!(document.text(), "hi?!");
    document.undo();
    assert_eq!(document.text(), "hi!");
    document.undo();
    assert_eq!(document.text(), "");
    assert!(!document.undo());
    document.redo();
    document.redo();
    assert_eq!(document.text(), "hi?!");
    assert_eq!(carets(&document), [3]);
    // A new edit drops the redo branch.
    document.undo();
    document.insert("x");
    assert!(!document.can_redo());
}

/// A document whose history is full: `HISTORY + extra` edits that cannot
/// merge, each adding a distinct token. Returns the text after each edit.
fn document_with_full_history(extra: usize) -> (TextDocument, Vec<String>) {
    let mut document = TextDocument::from_text("");
    let mut texts = vec![document.text()];
    for n in 0..HISTORY + extra {
        let end = document.len_chars();
        assert!(document.replace_range(end..end, &format!("<{n}>")));
        texts.push(document.text());
    }
    (document, texts)
}

#[test]
fn the_history_is_capped_and_drops_the_oldest_step() {
    let extra = 50;
    let (mut document, texts) = document_with_full_history(extra);
    let last = texts.len() - 1;
    for steps in 1..=HISTORY {
        assert!(document.undo(), "undo {steps}");
        assert_eq!(document.text(), texts[last - steps], "undo {steps}");
    }
    assert!(!document.can_undo());
    assert!(!document.undo());
    assert_eq!(document.text(), texts[extra]);
    for steps in 1..=HISTORY {
        assert!(document.redo(), "redo {steps}");
        assert_eq!(document.text(), texts[extra + steps], "redo {steps}");
    }
    assert!(!document.redo());
    assert_eq!(document.text(), texts[last]);
    assert!(document.can_undo());
}

#[test]
fn the_history_is_capped_in_bytes_and_still_undoes_and_redoes() {
    // Each step swaps 4 MiB of text for 4 MiB of other text, 8 MiB in a step.
    let text = |n: u8| String::from(char::from(b'a' + n)).repeat(4 << 20);
    let steps = 24;
    let mut document = TextDocument::from_text(&text(0));
    for n in 1..steps {
        assert!(document.replace_range(0..document.len_chars(), &text(n)));
    }
    let kept = document.undo.len();
    assert!(kept >= 2, "kept {kept}");
    assert!(document.undo.iter().map(Transaction::bytes).sum::<usize>() <= HISTORY_BYTES);
    for _ in 0..kept {
        assert!(document.undo());
    }
    assert!(!document.can_undo());
    assert!(document.text() == text(steps - 1 - kept as u8));
    for _ in 0..kept {
        assert!(document.redo());
    }
    assert!(document.text() == text(steps - 1));
}

#[test]
fn typing_still_merges_after_the_history_wrapped() {
    let (mut document, texts) = document_with_full_history(300);
    let before = document.text();
    assert!(document.insert("a"));
    assert!(document.insert("b"));
    assert_eq!(document.text(), format!("{before}ab"));
    assert!(document.undo());
    assert_eq!(document.text(), before);
    assert!(document.can_undo());
    let mut undone = 1;
    while document.undo() {
        undone += 1;
    }
    assert_eq!(undone, HISTORY);
    assert_eq!(document.text(), texts[texts.len() - HISTORY]);
}

#[test]
fn moving_the_caret_still_ends_a_typing_step_after_the_history_wrapped() {
    let (mut document, _) = document_with_full_history(300);
    let before = document.text();
    assert!(document.insert("a"));
    document.move_cursors(Motion::Left, false);
    document.move_cursors(Motion::Right, false);
    assert!(document.insert("b"));
    assert_eq!(document.text(), format!("{before}ab"));
    assert!(document.undo());
    assert_eq!(document.text(), format!("{before}a"));
    assert!(document.undo());
    assert_eq!(document.text(), before);
}

#[test]
fn pairs_newlines_and_indents_adjust_the_newest_step_after_the_history_wrapped() {
    let (mut document, _) = document_with_full_history(120);
    let steps: [fn(&mut TextDocument) -> bool; 3] = [
        |document| document.insert_paired("{"),
        |document| document.newline(),
        |document| document.indent(),
    ];
    for (n, step) in steps.into_iter().enumerate() {
        if n == 2 {
            // Several lines selected: the lines are shifted as one step.
            let end = document.len_chars();
            document.set_selection(0, end);
        }
        let text = document.text();
        let selections = document.selections().to_vec();
        assert!(step(&mut document));
        let changed = document.text();
        let after = document.selections().to_vec();
        assert_ne!(changed, text);
        assert!(document.undo());
        assert_eq!(document.text(), text);
        assert_eq!(document.selections(), selections);
        assert!(document.redo());
        assert_eq!(document.text(), changed);
        assert_eq!(document.selections(), after);
    }
}

#[test]
fn a_clone_of_a_wrapped_history_undoes_the_same_steps() {
    let (mut document, _) = document_with_full_history(250);
    let mut copy = document.clone();
    assert_eq!(format!("{document:?}"), format!("{copy:?}"));
    loop {
        let undone = document.undo();
        assert_eq!(copy.undo(), undone);
        assert_eq!(document.text(), copy.text());
        assert_eq!(document.selections(), copy.selections());
        if !undone {
            break;
        }
    }
    assert_eq!(format!("{document:?}"), format!("{copy:?}"));
}

#[test]
fn undo_and_redo_across_the_history_cap_follow_a_plain_model() {
    let mut document = TextDocument::from_text("");
    // The texts to go back to, oldest first, and the texts to go forward to.
    let mut past: Vec<String> = Vec::new();
    let mut future: Vec<String> = Vec::new();
    let mut current = String::new();
    // The text last saved while the history could still lead back to it.
    let mut saved = Some(String::new());
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |limit: usize| (next_random(&mut seed) % limit as u64) as usize;
    for step in 0..5_000 {
        // Mostly edits, so that the history fills and stays full.
        match next(8) {
            0 => {
                let undone = document.undo();
                assert_eq!(undone, !past.is_empty(), "undo at step {step}");
                if let Some(text) = past.pop() {
                    future.push(std::mem::replace(&mut current, text));
                }
            }
            1 => {
                let redone = document.redo();
                assert_eq!(redone, !future.is_empty(), "redo at step {step}");
                if let Some(text) = future.pop() {
                    past.push(std::mem::replace(&mut current, text));
                }
            }
            _ => {
                let at = next(current.chars().count() + 1);
                // Text with more than one byte to a character, a combining mark,
                // a joined emoji and a line break among the digits.
                let token = format!(
                    "{}{step}",
                    ["[", "é", "🦀", "e\u{301}", "\n", "👩\u{200d}💻"][step % 6]
                );
                assert!(document.replace_range(at..at, &token));
                past.push(current.clone());
                if past.len() > HISTORY {
                    past.remove(0);
                }
                future.clear();
                let byte = current
                    .char_indices()
                    .nth(at)
                    .map_or(current.len(), |c| c.0);
                current.insert_str(byte, &token);
            }
        }
        if step % 97 == 0 {
            document.mark_saved();
            saved = Some(current.clone());
        }
        // Every edit adds a token of its own, so a text is one point in the history.
        if saved
            .as_ref()
            .is_some_and(|text| *text != current && !past.contains(text) && !future.contains(text))
        {
            saved = None;
        }
        assert_eq!(
            document.is_modified(),
            saved.as_ref() != Some(&current),
            "modified at step {step}"
        );
        assert_eq!(document.text(), current, "step {step}");
        assert_eq!(document.can_undo(), !past.is_empty(), "step {step}");
        assert_eq!(document.can_redo(), !future.is_empty(), "step {step}");
        let selection = document.primary();
        assert!(selection.cursor.max(selection.anchor) <= document.len_chars());
    }
}

#[test]
fn graphemes_words_lines_and_sticky_columns_move_as_editors_do() {
    let mut document = TextDocument::from_text("let e\u{301}👩‍💻 = foo_bar(1);\n\tx\n\nlonger line");
    document.set_selection(4, 4);
    document.move_cursors(Motion::Right, false);
    assert_eq!(carets(&document), [6]); // e + combining accent
    document.move_cursors(Motion::Right, false);
    assert_eq!(carets(&document), [9]); // the ZWJ emoji is three chars
    document.move_cursors(Motion::WordRight, false);
    document.move_cursors(Motion::WordRight, false);
    let (line, byte) = document.position(document.primary().cursor);
    assert_eq!(&document.line(line)[byte..], "foo_bar(1);");
    document.move_cursors(Motion::WordRight, true);
    assert_eq!(document.selected_text(), "foo_bar");
    document.move_cursors(Motion::LineEnd, false);
    let column = document.position(document.primary().cursor).1;
    assert_eq!(column, document.line(0).len());
    // Down through a short and an empty line and back to the long column.
    document.move_cursors(Motion::Down, false);
    assert_eq!(document.position(document.primary().cursor), (1, 2));
    document.move_cursors(Motion::Down, false);
    assert_eq!(document.position(document.primary().cursor), (2, 0));
    document.move_cursors(Motion::Down, false);
    assert_eq!(document.position(document.primary().cursor), (3, 11));
    // Smart home toggles between the first non-blank and column zero.
    document.set_selection(document.offset(1, 2), document.offset(1, 2));
    document.move_cursors(Motion::LineStart, false);
    assert_eq!(document.position(document.primary().cursor), (1, 1));
    document.move_cursors(Motion::LineStart, false);
    assert_eq!(document.position(document.primary().cursor), (1, 0));
    document.move_cursors(Motion::Left, false);
    assert_eq!(document.position(document.primary().cursor).0, 0);
    document.move_cursors(Motion::Lines(100), false);
    assert_eq!(document.primary().cursor, document.len_chars());
}

#[test]
fn a_move_of_a_huge_number_of_lines_stops_at_the_ends() {
    let mut document = TextDocument::from_text("a\nb\nc");
    document.set_selection(2, 2);
    document.move_cursors(Motion::Lines(isize::MAX), false);
    assert_eq!(document.primary().cursor, document.len_chars());
    document.move_cursors(Motion::Lines(isize::MIN), false);
    assert_eq!(document.primary().cursor, 0);
}

#[test]
fn several_cursors_edit_together_and_undo_as_one() {
    let mut document = TextDocument::from_text("a1\na2\na3");
    document.set_selection(0, 1);
    document.add_selection(3, 4);
    document.add_selection(6, 7);
    document.insert("bb");
    assert_eq!(document.text(), "bb1\nbb2\nbb3");
    assert_eq!(carets(&document), [2, 6, 10]);
    document.backspace(false);
    assert_eq!(document.text(), "b1\nb2\nb3");
    document.undo();
    document.undo();
    assert_eq!(document.text(), "a1\na2\na3");
    assert_eq!(document.selections().len(), 3);
    // Overlapping selections merge into one.
    document.set_selection(0, 4);
    document.add_selection(2, 6);
    assert_eq!(
        document.selections(),
        [Selection {
            anchor: 0,
            cursor: 6
        }]
    );
}

#[test]
fn newline_indent_outdent_cut_and_crlf_round_trip() {
    let mut document = TextDocument::from_text("fn main() {\r\n}");
    document.set_selection(11, 11);
    document.newline();
    document.insert("x");
    assert_eq!(document.text(), "fn main() {\r\n    x\r\n}");
    // Indent and outdent whole lines keep the selection.
    document.set_selection(0, document.len_chars());
    document.indent();
    assert_eq!(document.text(), "    fn main() {\r\n        x\r\n    }");
    assert_eq!(document.primary().range(), 0..document.len_chars());
    document.outdent();
    document.outdent();
    assert_eq!(document.text(), "fn main() {\r\nx\r\n}");
    // Tab at a caret pads to the next stop.
    document.set_selection(2, 2);
    document.indent();
    assert_eq!(document.line(0), "fn   main() {");
    document.undo();
    // Copy and cut without a selection take the whole line.
    document.set_selection(13, 13);
    assert_eq!(document.copy_text(), "x\n");
    assert_eq!(document.cut(), "x\n");
    assert_eq!(document.text(), "fn main() {\r\n}");
}

#[test]
fn pairs_close_wrap_step_over_and_delete_together_and_enter_opens_blocks() {
    let mut document = TextDocument::from_text("");
    document.insert_paired("f");
    document.insert_paired("(");
    assert_eq!(
        (document.text().as_str(), carets(&document)),
        ("f()", vec![2])
    );
    document.insert_paired("\"");
    document.insert_paired("x");
    document.insert_paired("\"");
    document.insert_paired(")");
    assert_eq!(
        (document.text().as_str(), carets(&document)),
        ("f(\"x\")", vec![6])
    );
    // A quote typed right after a word does not pair.
    document.set_selection(1, 1);
    document.insert_paired("\"");
    assert_eq!(document.text(), "f\"(\"x\")");
    document.undo();
    document.set_selection(6, 6);
    document.insert_paired(" ");
    document.insert_paired("{");
    document.newline();
    document.insert("body");
    assert_eq!(document.text(), "f(\"x\") {\n    body\n}");
    document.undo();
    document.undo();
    document.backspace_paired();
    assert_eq!(document.text(), "f(\"x\") ");
    // A selection is wrapped.
    document.set_selection(2, 5);
    document.insert_paired("[");
    assert_eq!(document.text(), "f([\"x\"]) ");
}

/// Double-quoted strings and `//` comments, enough for these tests; a
/// line that is all `#` is one comment running over the lines around it.
fn quiet(document: &TextDocument) -> impl FnMut(usize) -> Vec<Range<usize>> + '_ {
    |line| {
        let text = document.line(line);
        if text.starts_with('#') {
            return core::iter::once(0..text.len()).collect();
        }
        let mut ranges = Vec::new();
        let mut open = None;
        for (at, ch) in text.char_indices() {
            match (ch, open) {
                ('"', None) => open = Some(at),
                ('"', Some(start)) => {
                    ranges.push(start..at + 1);
                    open = None;
                }
                ('/', None) if text[at..].starts_with("//") => {
                    ranges.push(at..text.len());
                    break;
                }
                _ => {}
            }
        }
        ranges
    }
}

#[test]
fn brackets_in_strings_and_comments_pair_only_among_themselves() {
    let document = TextDocument::from_text("call(\")\", x) // )\n");
    // Unaware of strings, the first `)` closes the call.
    assert_eq!(document.matching_bracket(4), Some((4, 6)));
    let mut strings = quiet(&document);
    assert_eq!(document.matching_bracket_in(4, &mut strings), Some((4, 11)));
    assert_eq!(
        document.matching_bracket_in(12, &mut strings),
        Some((11, 4))
    );
    // A bracket in a string or a comment has no partner in code.
    assert_eq!(document.matching_bracket_in(6, &mut strings), None);
    assert_eq!(document.matching_bracket_in(16, &mut strings), None);

    // Inside one string brackets pair; the search ends where it does.
    let document = TextDocument::from_text("a = \"(b) (\" + \")\"");
    let mut strings = quiet(&document);
    assert_eq!(document.matching_bracket_in(5, &mut strings), Some((5, 7)));
    assert_eq!(document.matching_bracket_in(8, &mut strings), Some((7, 5)));
    assert_eq!(document.matching_bracket_in(9, &mut strings), None);

    // A comment over several lines is one place, and code around it another.
    let document = TextDocument::from_text("f(\n# (\n# )\n)");
    let mut comments = quiet(&document);
    assert_eq!(
        document.matching_bracket_in(1, &mut comments),
        Some((1, 11))
    );
    assert_eq!(
        document.matching_bracket_in(12, &mut comments),
        Some((11, 1))
    );
    assert_eq!(document.matching_bracket_in(5, &mut comments), Some((5, 9)));
    assert_eq!(
        document.matching_bracket_in(10, &mut comments),
        Some((9, 5))
    );
}

#[test]
fn search_occurrences_vertical_cursors_and_brackets() {
    let mut document = TextDocument::from_text("foo Foo foobar\nfoo(bar[1], {x})\n  foo");
    assert_eq!(document.find_all("foo", true, false).len(), 4);
    assert_eq!(document.find_all("foo", false, false).len(), 5);
    assert_eq!(
        document.find_all("foo", false, true),
        [0..3, 4..7, 15..18, 34..37]
    );
    assert!(document.find_all("", true, false).is_empty());
    // Ctrl+D: word first, then following occurrences, wrapping around.
    document.set_selection(16, 16);
    assert!(document.select_next_occurrence());
    assert_eq!(document.selected_text(), "foo");
    assert!(document.select_next_occurrence());
    assert!(document.select_next_occurrence());
    assert_eq!(
        document
            .selections()
            .iter()
            .map(|s| s.range())
            .collect::<Vec<_>>(),
        [0..3, 15..18, 34..37]
    );
    document.insert("x");
    assert_eq!(document.text(), "x Foo foobar\nx(bar[1], {x})\n  x");
    document.undo();
    // Carets stack vertically in the same column.
    document.set_selection(2, 2);
    assert!(document.add_cursor_vertically(true));
    assert!(document.add_cursor_vertically(true));
    assert!(!document.add_cursor_vertically(true));
    assert_eq!(carets(&document), [2, 17, 34]);
    // Brackets match at or just before the offset, across nesting.
    assert_eq!(document.matching_bracket(18), Some((18, 30)));
    assert_eq!(document.matching_bracket(31), Some((30, 18)));
    assert_eq!(document.matching_bracket(23), Some((22, 24)));
    assert_eq!(document.matching_bracket(5), None);
}

#[test]
#[allow(
    clippy::single_range_in_vec_init,
    reason = "the expected value is a list of one range"
)]
fn plain_search_matches_across_line_breaks() {
    let document = TextDocument::from_text("xa\nb\nA\nB\na\nb\nbb");
    assert_eq!(document.find_all("a\nb", true, false), [1..4, 9..12]);
    assert_eq!(document.find_all("a\nb", false, false), [1..4, 5..8, 9..12]);
    // The characters around a match still decide whole words.
    assert_eq!(document.find_all("a\nb", true, true), [9..12]);
    assert_eq!(document.find_all("b\n", true, false).len(), 2);
    // Matches do not overlap.
    let document = TextDocument::from_text("a\na\na");
    assert_eq!(document.find_all("a\na", true, false), [0..3]);
}

#[cfg(feature = "regex")]
#[test]
#[allow(
    clippy::single_range_in_vec_init,
    reason = "the expected value is a list of one range"
)]
fn regex_matches_are_char_ranges_and_may_cross_line_breaks() {
    // Ranges count chars, not bytes, on the first line and after it.
    let document = TextDocument::from_text("é a\nçç a");
    assert_eq!(document.find_all_regex("a", true).unwrap(), [2..3, 7..8]);
    assert_eq!(document.find_all_regex("ç+", true).unwrap(), [4..6]);

    let document = TextDocument::from_text("foo\nbar\nfoo\n\nbaz");
    assert_eq!(document.find_all_regex("o\nb", true).unwrap(), [2..5]);
    assert_eq!(
        document.find_all_regex(r"foo\s+b", true).unwrap(),
        [0..5, 8..14]
    );
    // `^` and `$` stay at the edges of lines.
    assert_eq!(document.find_all_regex("^bar$", true).unwrap(), [4..7]);
    assert_eq!(
        document.find_all_regex("foo$", true).unwrap(),
        [0..3, 8..11]
    );
    assert_eq!(document.find_all_regex("^b", true).unwrap(), [4..5, 13..14]);
    // An empty match highlights nothing.
    assert!(document.find_all_regex("^$", true).unwrap().is_empty());
}

#[cfg(feature = "regex")]
#[test]
fn a_regex_search_can_ignore_case() {
    let document = TextDocument::from_text("foo Foo FOO bar");
    assert_eq!(
        document.find_all_regex("foo", false).unwrap(),
        [0..3, 4..7, 8..11]
    );
    assert_eq!(document.find_all_regex("foo", true).unwrap(), vec![0..3]);
}

#[test]
fn a_bracket_pair_too_far_apart_is_not_matched() {
    // The scan looks at 20 000 chars in each direction.
    let text = |gap: usize| format!("({})", "x".repeat(gap));
    let near = TextDocument::from_text(&text(19_000));
    assert_eq!(near.matching_bracket(0), Some((0, 19_001)));
    assert_eq!(near.matching_bracket(19_002), Some((19_001, 0)));
    let far = TextDocument::from_text(&text(25_000));
    assert_eq!(far.matching_bracket(0), None);
    assert_eq!(far.matching_bracket(25_002), None);
}

#[test]
fn backspace_and_delete_take_a_whole_grapheme_in_every_direction() {
    let mut document = TextDocument::from_text("e\u{301}\u{1f469}\u{200d}\u{1f4bb}");
    let end = document.len_chars();
    document.set_selection(end, end);
    assert!(document.backspace(false));
    assert_eq!(document.text(), "e\u{301}");
    assert!(document.backspace(false));
    assert_eq!(document.text(), "");
    document.undo();
    document.undo();
    document.set_selection(0, 0);
    assert!(document.delete(false));
    assert_eq!(document.text(), "\u{1f469}\u{200d}\u{1f4bb}");
    assert!(document.delete(false));
    assert_eq!(document.text(), "");
}

#[test]
fn revisions_report_the_first_changed_line_and_the_saved_state() {
    let mut document = TextDocument::from_text("one\ntwo\nthree");
    assert!(!document.is_modified());
    let start = document.revision();
    document.set_selection(8, 8);
    document.insert("X");
    document.set_selection(4, 4);
    document.insert("Y");
    assert_eq!(document.changed_since(start), Some(1));
    assert_eq!(document.changed_since(start + 1), Some(1));
    assert_eq!(document.changed_since(document.revision()), None);
    assert!(document.is_modified());
    document.mark_saved();
    assert!(!document.is_modified());
    document.undo();
    assert!(document.is_modified());
}

#[test]
fn changed_since_reaches_back_as_far_as_the_change_log_does() {
    let mut document = TextDocument::from_text("a\nb\nc\nd");
    let start = document.revision();
    document.set_selection(4, 4);
    // The log holds the last `CHANGE_LOG` changes, all of them on line 2.
    for _ in 0..CHANGE_LOG {
        assert!(document.insert("x"));
    }
    assert_eq!(document.changed_since(start), Some(2));
    // One more and it no longer reaches back to `start`: every line may have changed.
    assert!(document.insert("x"));
    assert_eq!(document.changed_since(start), Some(0));
    assert_eq!(document.changed_since(start + 1), Some(2));
    assert_eq!(document.changed_since(document.revision()), None);
    // What an undo changes is reported after the log has wrapped too.
    let now = document.revision();
    assert!(document.undo());
    assert_eq!(document.changed_since(now), Some(2));
    assert_eq!(document.changed_since(start), Some(0));
    // A new text is a change of every line.
    document.set_text("new");
    assert_eq!(document.changed_since(now + 1), Some(0));
}

#[test]
fn changed_since_reports_the_line_an_undo_or_redo_changed() {
    let mut document = TextDocument::from_text("one\ntwo\nthree");
    document.set_selection(0, 0);
    document.insert("Y");
    document.set_selection(document.len_chars(), document.len_chars());
    document.insert("X");
    let both = document.revision();
    assert!(document.undo());
    assert_eq!(document.changed_since(both), Some(2));
    let undone = document.revision();
    assert!(document.undo());
    assert_eq!(document.changed_since(undone), Some(0));
    assert_eq!(document.changed_since(both), Some(0));
    let back = document.revision();
    assert!(document.redo());
    assert_eq!(document.changed_since(back), Some(0));
    assert!(document.redo());
    assert_eq!(document.changed_since(back), Some(0));
    assert_eq!(document.changed_since(both + 2), Some(0));
    let end = document.revision();
    assert!(!document.redo());
    assert_eq!(document.changed_since(end), None);
}

#[test]
#[expect(
    clippy::reversed_empty_ranges,
    reason = "reversed ranges are the input under test"
)]
fn replace_ranges_skips_the_ranges_that_cannot_apply() {
    let mut document = TextDocument::from_text("0123456789");
    // Reversed, past the end and entirely past it: nothing is left to apply.
    let revision = document.revision();
    assert!(!document.replace_ranges(vec![
        (5..2, "x".into()),
        (0..9999, "y".into()),
        (11..12, "z".into()),
    ]));
    assert!(!document.replace_ranges(Vec::new()));
    assert_eq!(document.text(), "0123456789");
    assert_eq!(document.revision(), revision);
    assert!(!document.can_undo());

    // Among valid ranges they are skipped, an overlapping one too, whatever the
    // order they come in; ranges that only touch both apply.
    assert!(document.replace_ranges(vec![
        (6..7, "B".into()),
        (8..4, "reversed".into()),
        (0..2, "A".into()),
        (1..3, "overlaps".into()),
        (2..4, "C".into()),
        (9..11, "past the end".into()),
    ]));
    assert_eq!(document.text(), "AC45B789");
    // As one undo step.
    assert!(document.undo());
    assert_eq!(document.text(), "0123456789");
    assert!(!document.can_undo());
}

#[test]
fn replace_ranges_that_insert_at_one_place_keep_their_order() {
    let mut document = TextDocument::from_text("ab");
    assert!(document.replace_ranges(vec![(1..1, "1".into()), (1..1, "2".into())]));
    assert_eq!(document.text(), "a12b");
    assert_eq!(document.primary().range(), 3..3);
}

/// Types `text` at the end, as a user does: one step, merging with the typing
/// right before it.
fn type_at_end(document: &mut TextDocument, text: &str) {
    let end = document.len_chars();
    document.set_selection(end, end);
    assert!(document.insert(text));
}

#[test]
fn undoing_and_redoing_across_the_saved_text_follows_it() {
    let mut document = TextDocument::from_text("x");
    type_at_end(&mut document, "a");
    assert!(document.replace_range(0..1, "yy"));
    document.mark_saved();
    assert!(!document.is_modified());
    assert!(document.undo());
    assert!(document.is_modified());
    assert!(document.undo());
    assert!(document.is_modified());
    assert!(document.redo());
    assert!(document.redo());
    assert!(!document.is_modified());
    // One step past the save, and back.
    assert!(document.replace_range(0..1, "z"));
    assert!(document.is_modified());
    assert!(document.undo());
    assert!(!document.is_modified());
}

#[test]
fn a_new_edit_after_undoing_past_the_save_never_reads_as_saved() {
    let mut document = TextDocument::from_text("x");
    assert!(document.replace_range(0..1, "saved"));
    document.mark_saved();
    assert!(document.undo());
    // As many steps as at the save, with other text.
    assert!(document.replace_range(0..1, "other"));
    assert!(document.is_modified());
    assert!(document.undo());
    assert!(document.is_modified());
    assert!(document.redo());
    assert!(document.is_modified());
}

#[test]
fn typing_after_a_save_is_a_step_of_its_own_so_undo_returns_to_the_save() {
    let mut document = TextDocument::from_text("");
    type_at_end(&mut document, "a");
    type_at_end(&mut document, "b");
    document.mark_saved();
    type_at_end(&mut document, "c");
    type_at_end(&mut document, "d");
    assert_eq!(document.text(), "abcd");
    assert!(document.is_modified());
    // The typing after the save is one step, and undoing it is the save.
    assert!(document.undo());
    assert_eq!(document.text(), "ab");
    assert!(!document.is_modified());
    // Typing once more does not merge into the step the save was taken at.
    type_at_end(&mut document, "e");
    assert!(document.is_modified());
    assert!(document.undo());
    assert!(!document.is_modified());
    assert!(document.undo());
    assert_eq!(document.text(), "");
    assert!(document.is_modified());
}

#[test]
fn the_made_text_is_not_reached_again_once_the_history_dropped_its_steps() {
    let extra = 5;
    let (mut document, texts) = document_with_full_history(extra);
    while document.undo() {}
    // The oldest step kept is as far back as undo goes, and that is not the text made.
    assert_eq!(document.text(), texts[extra]);
    assert!(document.is_modified());
    // A save is followed across the dropped steps all the same.
    while document.redo() {}
    document.mark_saved();
    for _ in 0..3 {
        assert!(document.replace_range(0..0, "<x>"));
    }
    for _ in 0..3 {
        assert!(document.is_modified());
        assert!(document.undo());
    }
    assert!(!document.is_modified());
}

#[test]
fn set_text_is_a_change_until_it_is_saved() {
    let mut document = TextDocument::from_text("x");
    document.set_text("x");
    assert!(document.is_modified());
    document.mark_saved();
    assert!(!document.is_modified());
    type_at_end(&mut document, "a");
    assert!(document.undo());
    assert!(!document.is_modified());
}

#[test]
fn a_caret_touching_a_selection_stays_primary() {
    let mut document = TextDocument::from_text("abcd");
    document.set_selection(0, 2);
    document.add_selection(2, 2);
    assert_eq!(document.primary(), Selection::caret(2));
}

#[test]
fn undo_ends_the_typing_step_it_returns_to() {
    let mut document = TextDocument::from_text("..");
    document.set_selection(0, 0);
    document.insert("a");
    document.set_selection(3, 3);
    document.insert("b");
    assert!(document.undo());
    document.set_selection(1, 1);
    document.insert("c");
    assert!(document.undo());
    assert_eq!(document.text(), "a..");
}

#[test]
fn outdent_and_undo_keep_the_primary_selection() {
    let mut document = TextDocument::from_text("    abc\nxyz");
    document.set_selection(4, 4);
    document.add_selection(5, 5);
    document.add_selection(6, 6);
    assert!(document.outdent());
    assert_eq!(document.primary(), Selection::caret(2));

    let mut document = TextDocument::from_text("ab\ncd");
    document.add_selection(3, 3);
    document.insert("x");
    document.collapse_selections();
    assert!(document.undo());
    assert_eq!(document.primary(), Selection::caret(3));
}

#[test]
#[expect(
    clippy::single_range_in_vec_init,
    reason = "the expected value is a list of one range"
)]
fn a_plain_search_folds_the_final_sigma() {
    let document = TextDocument::from_text("ΟΔΟΣ οδός");
    assert_eq!(document.find_all("οδος", false, false), [0..4]);
    assert_eq!(document.find_all("Σ", false, false), [3..4, 8..9]);
}

#[test]
fn the_next_occurrence_never_overlaps_a_selected_one() {
    let mut document = TextDocument::from_text("aaa");
    document.set_selection(1, 3);
    assert!(!document.select_next_occurrence());
    assert_eq!(document.selected_text(), "aa");
}

#[test]
fn combining_marks_belong_to_the_word_of_their_letter() {
    let mut document = TextDocument::from_text("a cafe\u{301} b");
    assert_eq!(document.word_at(3), 2..7);
    assert!(document.find_all("cafe", false, true).is_empty());
    document.set_selection(7, 7);
    document.move_cursors(Motion::WordLeft, false);
    assert_eq!(carets(&document), [2]);
    document.move_cursors(Motion::WordRight, false);
    assert_eq!(carets(&document), [8]);
}

#[test]
#[expect(
    clippy::single_range_in_vec_init,
    reason = "the expected value is a list of one range"
)]
fn find_state_searches_again_for_another_document() {
    let mut find = crate::FindState::default();
    find.query = "a".into();
    find.refresh(&TextDocument::from_text("a.."));
    let other = TextDocument::from_text("..a");
    find.refresh(&other);
    assert_eq!(find.matches(), [2..3]);
}

#[test]
fn tab_with_two_carets_on_one_line_brings_both_to_a_tab_stop() {
    let mut document = TextDocument::from_text("abcd\nabcd");
    document.set_selection(1, 1);
    for at in [2, 6] {
        document.add_selection(at, at);
    }
    document.indent();
    assert_eq!(document.text(), "a   b   cd\na   bcd");
}

#[test]
fn a_paste_of_one_char_is_an_undo_step_of_its_own() {
    let mut document = TextDocument::new();
    document.insert("a");
    document.apply(crate::TextOp::Paste("b".into()));
    document.insert("c");
    assert!(document.undo());
    assert_eq!(document.text(), "ab");
    assert!(document.undo());
    assert_eq!(document.text(), "a");
}

#[test]
fn redo_brings_back_the_primary_selection_the_edit_left() {
    let mut document = TextDocument::from_text("\n\nabc");
    document.set_selection(1, 1);
    document.add_selection(5, 5);
    document.add_selection(2, 2);
    // The first two carets meet, so the primary one moves down in the list.
    document.backspace(false);
    let after = (document.selections().to_vec(), document.primary());
    document.undo();
    document.redo();
    assert_eq!((document.selections().to_vec(), document.primary()), after);
}

#[test]
fn the_caret_stays_behind_what_an_edit_joins_to_the_text_after_it() {
    // A letter typed before a combining mark takes the mark.
    let mut document = TextDocument::from_text("\u{301}");
    document.insert("a");
    assert_eq!(document.primary(), Selection::caret(2));
    // Typing goes on behind it, and each undo step gives its own text back.
    document.insert("b");
    assert_eq!(document.text(), "a\u{301}b");
    document.undo();
    assert_eq!(document.text(), "a\u{301}");
    document.undo();
    assert_eq!(document.text(), "\u{301}");
    // Deleting what keeps two halves of a flag apart joins them.
    let mut document = TextDocument::from_text("\u{1f1f8}a\u{1f1ff}");
    document.set_selection(2, 2);
    document.backspace(false);
    assert_eq!(document.primary(), Selection::caret(2));
}

#[test]
fn a_cut_of_several_carets_returns_every_line_it_removes() {
    let mut document = TextDocument::from_text("one\ntwo\nthree\nfour");
    document.set_selection(1, 1);
    document.add_selection(2, 2);
    document.add_selection(15, 15);
    assert_eq!(document.copy_text(), "one\nfour\n");
    assert_eq!(document.cut(), "one\nfour\n");
    assert_eq!(document.text(), "two\nthree\n");
}

#[test]
fn home_stops_on_a_grapheme_boundary_after_the_indentation() {
    // The second space carries a combining mark, so it is not indentation.
    let mut document = TextDocument::from_text("  \u{301}x");
    document.set_selection(4, 4);
    document.move_cursors(Motion::LineStart, false);
    assert_eq!(document.primary(), Selection::caret(1));
}
