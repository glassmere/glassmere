//! The rich document: cursor and selection, undo and revisions, motions and marks, and its Markdown forms, as documented.
use glassmere_core::{
    Block, BlockKind, InlineRun, Mark, Marks, RichDocument, RichMotion, RichOp, RichPosition,
};

fn at(block: usize, offset: usize) -> RichPosition {
    RichPosition { block, offset }
}

fn plain(text: &str) -> RichDocument {
    RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, text)])
}

fn selected(document: &RichDocument) -> String {
    document.selected_text()
}

/// Pins the `RichDocument` docs: a new document is one empty paragraph with
/// revision zero, `from_blocks` drops empty runs, merges equal neighbours and
/// starts without history, and the blocks stay normalised through edits.
#[test]
fn a_document_starts_with_one_block_and_keeps_its_runs_merged() {
    let document = RichDocument::new();
    assert_eq!(document.blocks().len(), 1);
    assert_eq!(document.blocks()[0].kind, BlockKind::Paragraph);
    assert!(document.blocks()[0].runs.is_empty());
    assert_eq!((document.revision(), document.can_undo()), (0, false));

    let mut empty_run = Block::new(BlockKind::Paragraph, "");
    empty_run
        .runs
        .extend(Block::new(BlockKind::Paragraph, "ab").runs);
    empty_run
        .runs
        .extend(Block::new(BlockKind::Paragraph, "cd").runs);
    let document = RichDocument::from_blocks(vec![empty_run]);
    assert_eq!(document.blocks()[0].runs.len(), 1);
    assert_eq!(document.blocks()[0].text(), "abcd");
    assert_eq!(document.cursor(), at(0, 0));
    assert!(!document.can_undo());
    assert_eq!(RichDocument::from_blocks(Vec::new()).blocks().len(), 1);

    let mut document = plain("hello world");
    document.set_cursor(at(0, 2), false);
    document.set_cursor(at(0, 8), true);
    document.toggle_mark(Mark::Bold);
    document.toggle_mark(Mark::Bold);
    document.set_cursor(at(0, 4), false);
    document.insert_text("\nx\ny");
    document.select_all();
    document.backspace(false);
    document.insert_text("abc");
    for block in document.blocks() {
        assert!(block.runs.iter().all(|run| !run.text.is_empty()));
        assert!(
            block
                .runs
                .windows(2)
                .all(|pair| pair[0].marks != pair[1].marks)
        );
    }
    // Deleting everything still leaves a block.
    document.select_all();
    document.backspace(false);
    assert_eq!(document.blocks().len(), 1);
}

/// Pins `RichDocument::revision`: it starts at zero, grows with each edit,
/// undo and redo, and not with cursor moves, selections or a mark toggled at a
/// caret.
#[test]
fn the_revision_counts_edits_and_not_cursor_moves() {
    let mut document = plain("abc");
    assert_eq!(document.revision(), 0);
    document.set_cursor(at(0, 1), false);
    document.move_cursor(RichMotion::Right, true);
    document.select_all();
    document.select_word(at(0, 1));
    document.select_block(0);
    document.set_cursor(at(0, 1), false);
    document.toggle_mark(Mark::Bold);
    document.set_link(Some("x"));
    assert_eq!(document.revision(), 0);
    document.insert_text("x");
    assert_eq!(document.revision(), 1);
    document.insert_text("y");
    assert_eq!(document.revision(), 2);
    assert!(document.undo());
    assert_eq!(document.revision(), 3);
    assert!(document.redo());
    assert_eq!(document.revision(), 4);
    assert!(!document.redo());
    assert_eq!(document.revision(), 4);
    // An edit that leaves the blocks as they were still counts.
    document.set_block_kind(BlockKind::Paragraph);
    assert_eq!(document.revision(), 5);
}

/// Pins `RichDocument::undo`, `redo` and the history: typed characters are one
/// step, the selection is restored, a new change drops the redo steps and the
/// history keeps 300 steps.
#[test]
fn undo_restores_the_selection_coalesces_typing_and_keeps_300_steps() {
    let mut document = plain("");
    for ch in ["a", "b", "c"] {
        document.insert_text(ch);
    }
    assert!(document.undo());
    assert_eq!(document.blocks()[0].text(), "");
    assert!(!document.undo());
    assert!(document.redo());
    assert_eq!(document.blocks()[0].text(), "abc");
    document.undo();
    document.insert_text("z");
    assert!(!document.can_redo());
    assert!(!document.redo());

    let mut document = plain("hello");
    document.set_cursor(at(0, 1), false);
    document.set_cursor(at(0, 4), true);
    document.insert_text("X");
    document.undo();
    assert_eq!((document.anchor(), document.cursor()), (at(0, 1), at(0, 4)));

    let mut document = plain("");
    for _ in 0..301 {
        document.set_block_kind(BlockKind::Quote);
    }
    let mut steps = 0;
    while document.undo() {
        steps += 1;
    }
    assert_eq!(steps, 300);
}

/// Pins the positions: one past the end of a block or of the document, or
/// inside a character, is brought back by `set_cursor` and `select_word`.
#[test]
fn positions_are_brought_inside_the_document_and_onto_a_character() {
    let mut document = plain("a\u{e9}b");
    document.set_cursor(at(0, 2), false);
    assert_eq!(document.cursor(), at(0, 1));
    document.set_cursor(at(0, 99), false);
    assert_eq!(document.cursor(), at(0, 4));
    document.set_cursor(at(7, 0), false);
    assert_eq!(document.cursor(), at(0, 0));
    document.select_word(at(0, 2));
    assert_eq!(selected(&document), "a\u{e9}b");
    document.select_block(9);
    assert_eq!(selected(&document), "a\u{e9}b");
}

/// Pins `select_word`: it selects the segment between Unicode word
/// boundaries that holds the position, the earlier one at a boundary, which
/// can be a run of spaces or a punctuation mark; an empty block just gets the
/// cursor.
#[test]
fn select_word_takes_the_segment_at_the_position() {
    let mut document = plain("foo  bar, baz");
    document.select_word(at(0, 1));
    assert_eq!(selected(&document), "foo");
    document.select_word(at(0, 3));
    assert_eq!(selected(&document), "foo");
    document.select_word(at(0, 4));
    assert_eq!(selected(&document), "  ");
    document.select_word(at(0, 5));
    assert_eq!(selected(&document), "  ");
    document.select_word(at(0, 6));
    assert_eq!(selected(&document), "bar");
    document.select_word(at(0, 9));
    assert_eq!(selected(&document), ",");
    let mut empty = RichDocument::new();
    empty.select_word(at(0, 0));
    assert!(!empty.has_selection());
}

/// Pins the word motions: whitespace is skipped, a word is a run of letters,
/// digits and `_` or a run of other non-space characters.
#[test]
fn word_motions_treat_punctuation_runs_as_words() {
    let mut document = plain("foo, bar_1 ..x");
    let mut stops = Vec::new();
    document.set_cursor(at(0, 0), false);
    for _ in 0..6 {
        document.move_cursor(RichMotion::WordRight, false);
        stops.push(document.cursor().offset);
    }
    assert_eq!(stops, [3, 5, 11, 13, 14, 14]);
    stops.clear();
    for _ in 0..6 {
        document.move_cursor(RichMotion::WordLeft, false);
        stops.push(document.cursor().offset);
    }
    assert_eq!(stops, [13, 11, 5, 3, 0, 0]);
}

/// Pins `move_cursor` with a selection: Left and Right collapse it to its
/// start or end, other motions move from the cursor.
#[test]
fn a_selection_collapses_to_its_edge_on_left_and_right() {
    let mut document = plain("abcdef");
    document.set_cursor(at(0, 4), false);
    document.set_cursor(at(0, 1), true);
    document.move_cursor(RichMotion::Right, false);
    assert_eq!(document.cursor(), at(0, 4));
    assert!(!document.has_selection());
    document.set_cursor(at(0, 1), true);
    document.move_cursor(RichMotion::Left, false);
    assert_eq!(document.cursor(), at(0, 1));
    assert!(!document.has_selection());
    document.set_cursor(at(0, 4), true);
    document.move_cursor(RichMotion::BlockEnd, false);
    assert_eq!(document.cursor(), at(0, 6));
    assert!(!document.has_selection());
}

/// Pins `marks`, `RichDocument::set_link` and the `Toggle` op: the marks of
/// the character before the caret, the first selected character for a
/// selection, the pending toggle first; a link needs a selection.
#[test]
fn marks_follow_the_caret_or_the_first_selected_character() {
    let mut document = plain("ab cd");
    document.set_cursor(at(0, 0), false);
    document.set_link(Some("t"));
    assert!(document.marks().link.is_none());
    document.set_cursor(at(0, 1), false);
    document.set_cursor(at(0, 2), true);
    document.apply(RichOp::Toggle(Mark::Bold));
    document.set_link(Some("t"));
    // Caret at the end of the linked bold run: its marks.
    document.set_cursor(at(0, 2), false);
    assert!(document.marks().bold && document.marks().link.as_deref() == Some("t"));
    // Caret at its start: the marks of the character before.
    document.set_cursor(at(0, 1), false);
    assert!(!document.marks().bold && document.marks().link.is_none());
    // A selection: its first character.
    document.set_cursor(at(0, 1), false);
    document.set_cursor(at(0, 4), true);
    assert!(document.marks().bold);
    document.set_cursor(at(0, 0), false);
    document.set_cursor(at(0, 4), true);
    assert!(!document.marks().bold);
    // A selection that starts at the end of a block: that block's last character.
    let mut across = RichDocument::from_blocks(vec![
        Block::new(BlockKind::Paragraph, "ab"),
        Block::new(BlockKind::Paragraph, "cd"),
    ]);
    across.set_cursor(at(0, 1), false);
    across.set_cursor(at(0, 2), true);
    across.toggle_mark(Mark::Bold);
    across.set_cursor(at(0, 2), false);
    across.set_cursor(at(1, 1), true);
    assert!(across.marks().bold);
    // A toggle at a caret waits for the next typing.
    document.set_cursor(at(0, 5), false);
    document.apply(RichOp::Toggle(Mark::Italic));
    assert!(document.marks().italic);
    assert_eq!(
        document.blocks()[0]
            .runs
            .iter()
            .filter(|r| r.marks.italic)
            .count(),
        0
    );
    document.apply(RichOp::Insert("!".into()));
    assert!(document.blocks()[0].runs.last().unwrap().marks.italic);
    // Moving the caret forgets it.
    document.apply(RichOp::Toggle(Mark::Bold));
    document.set_cursor(at(0, 1), false);
    assert!(!document.marks().bold);
}

/// Pins the `Newline`, `Insert`, `Backspace`, `Delete` and `Clipboard` ops
/// against the document methods they call.
#[test]
fn ops_edit_split_join_and_cut_as_documented() {
    // A heading at its end is followed by a paragraph; inside it, by a heading.
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Heading(2), "Title")]);
    document.set_cursor(at(0, 2), false);
    document.apply(RichOp::Newline);
    assert_eq!(document.blocks()[1].kind, BlockKind::Heading(2));
    document.set_cursor(at(1, 3), false);
    document.apply(RichOp::Newline);
    assert_eq!(document.blocks()[2].kind, BlockKind::Paragraph);

    // Insert breaks into blocks except in code.
    let mut document = plain("");
    document.apply(RichOp::Insert("a\r\nb\rc".into()));
    assert_eq!(document.blocks().len(), 3);
    let mut code = RichDocument::from_blocks(vec![Block::new(BlockKind::Code, "")]);
    code.apply(RichOp::Insert("a\nb".into()));
    assert_eq!(code.blocks().len(), 1);
    assert_eq!(code.blocks()[0].text(), "a\nb");

    // Delete at the end of a block joins; Backspace at a styled block start
    // makes a paragraph first.
    let mut document = RichDocument::from_blocks(vec![
        Block::new(BlockKind::Paragraph, "ab"),
        Block::new(BlockKind::Quote, "cd"),
    ]);
    document.set_cursor(at(0, 2), false);
    document.apply(RichOp::Delete { word: false });
    assert_eq!(document.blocks().len(), 1);
    assert_eq!(document.blocks()[0].text(), "abcd");
    assert_eq!(document.blocks()[0].kind, BlockKind::Paragraph);
    document.apply(RichOp::SetBlock(BlockKind::Quote));
    document.set_cursor(at(0, 0), false);
    document.apply(RichOp::Backspace { word: false });
    assert_eq!(document.blocks()[0].kind, BlockKind::Paragraph);

    // Copy changes nothing, cut removes the selection.
    let mut document = plain("abcdef");
    document.set_cursor(at(0, 1), false);
    document.set_cursor(at(0, 3), true);
    let revision = document.revision();
    document.apply(RichOp::Clipboard { cut: false });
    assert_eq!(
        (document.revision(), document.blocks()[0].text()),
        (revision, "abcdef".into())
    );
    document.apply(RichOp::Clipboard { cut: true });
    assert_eq!(document.blocks()[0].text(), "adef");

    // SetBlock covers every selected block and toggles back.
    let mut document = RichDocument::from_blocks(vec![
        Block::new(BlockKind::Paragraph, "a"),
        Block::new(BlockKind::Paragraph, "b"),
        Block::new(BlockKind::Paragraph, "c"),
    ]);
    document.select_all();
    document.apply(RichOp::SetBlock(BlockKind::Bullet));
    assert!(
        document
            .blocks()
            .iter()
            .all(|block| block.kind == BlockKind::Bullet)
    );
    document.apply(RichOp::SetBlock(BlockKind::Bullet));
    assert!(
        document
            .blocks()
            .iter()
            .all(|block| block.kind == BlockKind::Paragraph)
    );
}

/// Pins `RichDocument::from_markdown` as documented: a block per line, `*`
/// bullets and numbers of several digits, other heading depths and unknown
/// syntax literal, blank lines skipped, a fence that opens with any text after
/// the backticks and runs to the end when it is not closed.
#[test]
fn markdown_reads_a_block_per_line_and_keeps_the_rest_literal() {
    let document = RichDocument::from_markdown(
        "first\nsecond\n\n* star\n12. twelve\n#### deep\n1) paren\n```rust\nlet a;\n  let b;",
    );
    let shape: Vec<_> = document
        .blocks()
        .iter()
        .map(|block| (block.kind, block.text()))
        .collect();
    assert_eq!(
        shape,
        [
            (BlockKind::Paragraph, "first".to_string()),
            (BlockKind::Paragraph, "second".to_string()),
            (BlockKind::Bullet, "star".to_string()),
            (BlockKind::Numbered, "twelve".to_string()),
            (BlockKind::Paragraph, "#### deep".to_string()),
            (BlockKind::Paragraph, "1) paren".to_string()),
            (BlockKind::Code, "let a;\n  let b;".to_string()),
        ]
    );
    let closed = RichDocument::from_markdown("```\na\n```\nafter\n");
    assert_eq!(closed.blocks().len(), 2);
    assert_eq!(RichDocument::from_markdown("").blocks().len(), 1);
}

/// Pins `RichDocument::to_markdown` as `BlockKind` documents it: consecutive
/// list blocks are written without blank lines, numbers count within a run of
/// numbered blocks, and a heading level is clamped into 1 to 3.
#[test]
fn markdown_writes_lists_tight_and_clamps_heading_levels() {
    let document = RichDocument::from_blocks(vec![
        Block::new(BlockKind::Heading(0), "zero"),
        Block::new(BlockKind::Heading(9), "nine"),
        Block::new(BlockKind::Bullet, "a"),
        Block::new(BlockKind::Bullet, "b"),
        Block::new(BlockKind::Numbered, "one"),
        Block::new(BlockKind::Numbered, "two"),
        Block::new(BlockKind::Paragraph, "p"),
        Block::new(BlockKind::Numbered, "again"),
    ]);
    assert_eq!(
        document.to_markdown(),
        "# zero\n\n### nine\n\n- a\n- b\n\n1. one\n2. two\n\np\n\n1. again\n"
    );
}

/// What is written is read back as it was, also where the text is made of the
/// characters Markdown is.
#[test]
fn markdown_reads_back_what_it_writes() {
    let run = |text: &str, change: fn(&mut Marks)| {
        let mut marks = Marks::default();
        change(&mut marks);
        InlineRun {
            text: text.into(),
            marks,
        }
    };
    let link = |marks: &mut Marks| marks.link = Some("https://e.test/a_(b)?c=)".into());
    let code = |marks: &mut Marks| marks.code = true;
    let block = |kind, runs| Block { kind, runs };
    let documents = [
        block(BlockKind::Paragraph, vec![run("a link", link)]),
        block(BlockKind::Paragraph, vec![run("`", code)]),
        block(BlockKind::Paragraph, vec![run("a `` b", code)]),
        block(BlockKind::Paragraph, vec![run("``", code), run("x", link)]),
        block(BlockKind::Code, vec![run("```\nfenced\n````", |_| {})]),
        block(
            BlockKind::Bullet,
            vec![run("](", |m| m.link = Some("u".into()))],
        ),
        block(BlockKind::Quote, vec![run("</u>", |m| m.underline = true)]),
        // Bold with italic inside, closed before the bold is, then italic.
        block(
            BlockKind::Paragraph,
            vec![
                run("*", |m| (m.bold, m.italic) = (true, true)),
                run("y*", |m| m.bold = true),
                run("z", |m| m.italic = true),
            ],
        ),
    ];
    for document in documents {
        let first = RichDocument::from_blocks(vec![document]);
        let markdown = first.to_markdown();
        let second = RichDocument::from_markdown(&markdown);
        assert_eq!(second.blocks(), first.blocks(), "{markdown:?}");
    }
}

/// Underscores that other readers of Markdown would take for emphasis are
/// escaped; those inside a word are not.
#[test]
fn markdown_escapes_underscores_at_the_edge_of_a_word() {
    let document = RichDocument::from_blocks(vec![Block::new(
        BlockKind::Paragraph,
        "__init__ in snake_case",
    )]);
    let markdown = document.to_markdown();
    assert_eq!(markdown, "\\_\\_init\\_\\_ in snake_case\n");
    assert_eq!(
        RichDocument::from_markdown(&markdown).blocks(),
        document.blocks()
    );
}
