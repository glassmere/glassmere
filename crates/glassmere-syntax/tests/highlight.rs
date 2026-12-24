use glassmere_core::{HighlightSpan, Highlighter, TextDocument};
use glassmere_syntax::SyntectHighlighter;

fn frame(
    highlighter: &mut SyntectHighlighter,
    document: &TextDocument,
    line: usize,
) -> Vec<HighlightSpan> {
    highlighter.begin(document);
    highlighter.highlight(document, line)
}

/// The colour covering byte `at`.
fn color_at(spans: &[HighlightSpan], at: usize) -> Option<glassmere_scene::Color> {
    spans
        .iter()
        .find(|span| span.range.contains(&at))
        .map(|span| span.color)
}

#[test]
fn keywords_strings_and_comments_get_different_colours_and_state_crosses_lines() {
    let document = TextDocument::from_text(
        "fn main() {\n    let text = \"hi\"; /* open\n    still a comment */ let x = 1;\n}\n",
    );
    let mut highlighter = SyntectHighlighter::new("rs", true);
    assert_eq!(highlighter.language(), "Rust");
    let first = frame(&mut highlighter, &document, 0);
    let keyword = color_at(&first, 0).unwrap();
    let name = color_at(&first, 3).unwrap();
    assert_ne!(keyword, name);
    let second = frame(&mut highlighter, &document, 1);
    let string = color_at(&second, 16).unwrap();
    let comment = color_at(&second, 22).unwrap();
    assert_ne!(string, comment);
    assert_eq!(color_at(&second, 4), Some(keyword));
    // The block comment opened on line 1 still colours the start of line 2.
    let third = frame(&mut highlighter, &document, 2);
    assert_eq!(color_at(&third, 6), Some(comment));
    assert_eq!(color_at(&third, 23), Some(keyword));
    // Spans ascend, never overlap and stay inside the line.
    for spans in [&first, &second, &third] {
        assert!(
            spans
                .windows(2)
                .all(|pair| pair[0].range.end <= pair[1].range.start)
        );
    }
    assert!(third.last().unwrap().range.end <= document.line(2).len());
}

#[test]
fn edits_rehighlight_later_lines_and_undo_restores_them() {
    let mut document = TextDocument::from_text("let a = 1;\nlet b = 2;\nlet c = 3;\n");
    let mut highlighter = SyntectHighlighter::new("Rust", true);
    let before = frame(&mut highlighter, &document, 2);
    document.set_selection(0, 0);
    document.insert("/*");
    let inside = frame(&mut highlighter, &document, 2);
    assert_ne!(before, inside);
    assert_eq!(inside.len(), 1, "one comment span: {inside:?}");
    document.undo();
    assert_eq!(frame(&mut highlighter, &document, 2), before);
}

#[test]
fn far_jumps_catch_up_over_several_declarations_instead_of_stalling_one() {
    let text: String = (0..6000)
        .map(|n| format!("let value_{n} = {n};\n"))
        .collect();
    let document = TextDocument::from_text(&text);
    let mut highlighter = SyntectHighlighter::new("rs", false);
    assert!(frame(&mut highlighter, &document, 5900).is_empty());
    assert!(highlighter.pending());
    let mut declarations = 1;
    let spans = loop {
        declarations += 1;
        let spans = frame(&mut highlighter, &document, 5900);
        if !highlighter.pending() {
            break spans;
        }
        assert!(declarations < 20);
    };
    assert!(declarations >= 3, "{declarations}");
    assert!(!spans.is_empty());
    // Nearby lines come from checkpoints without pending work.
    assert!(!frame(&mut highlighter, &document, 5800).is_empty());
    assert!(!highlighter.pending());
}

#[test]
fn unknown_languages_are_plain_text() {
    let document = TextDocument::from_text("just words\n");
    let mut highlighter = SyntectHighlighter::new("no-such-language", true);
    assert_eq!(highlighter.language(), "Plain Text");
    let spans = frame(&mut highlighter, &document, 0);
    assert!(spans.len() <= 1);
}

#[test]
fn strings_and_comments_are_reported_so_brackets_in_them_do_not_pair_with_code() {
    let document = TextDocument::from_text(
        "fn f() { g(\")\"); } // )\n/* ( */ fn h() {\n    1 /* open\n ) */ }\n",
    );
    let mut highlighter = SyntectHighlighter::new("rs", true);
    highlighter.begin(&document);
    // The string with its quotes, and the comment to the end of the line.
    assert_eq!(
        highlighter.strings_and_comments(&document, 0),
        [11..14, 19..23]
    );
    assert_eq!(
        highlighter.strings_and_comments(&document, 1),
        std::slice::from_ref(&(0..7))
    );
    // A block comment left open covers the start of the next line.
    assert_eq!(
        highlighter.strings_and_comments(&document, 2),
        std::slice::from_ref(&(6..13))
    );
    assert_eq!(
        highlighter.strings_and_comments(&document, 3),
        std::slice::from_ref(&(0..5))
    );
    assert!(highlighter.strings_and_comments(&document, 99).is_empty());

    let mut pair = |offset| {
        document.matching_bracket_in(offset, &mut |line| {
            highlighter.strings_and_comments(&document, line)
        })
    };
    // `g(` closes after the string, not at the bracket in it.
    assert_eq!(pair(10), Some((10, 14)));
    // The `{` of `h` closes on the last line, past the `)` in the comment.
    let open = document.text().rfind('{').unwrap();
    let close = document.text().rfind('}').unwrap();
    assert_eq!(pair(open), Some((open, close)));
    assert_eq!(pair(close + 1), Some((close, open)));
}

#[test]
fn a_plain_text_document_has_no_strings_or_comments() {
    let document = TextDocument::from_text("say \"(hi)\" // there\n");
    let mut highlighter = SyntectHighlighter::new("txt", true);
    highlighter.begin(&document);
    assert!(highlighter.strings_and_comments(&document, 0).is_empty());
}

/// An application that opens another file in the same editor hands the
/// highlighter a document that has been through fewer changes.
#[test]
fn a_document_with_an_earlier_revision_is_highlighted_from_its_start() {
    let mut old = TextDocument::from_text("x\n");
    old.insert("/*");
    let new = TextDocument::from_text("let a = 1;\n");
    let mut highlighter = SyntectHighlighter::new("rs", true);
    frame(&mut highlighter, &old, 0);
    let fresh = frame(&mut SyntectHighlighter::new("rs", true), &new, 0);
    assert_eq!(frame(&mut highlighter, &new, 0), fresh);
}
