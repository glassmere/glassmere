//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;

fn at(block: usize, offset: usize) -> RichPosition {
    RichPosition { block, offset }
}

fn shape(document: &RichDocument) -> Vec<(BlockKind, String)> {
    document
        .blocks()
        .iter()
        .map(|block| (block.kind, block.text()))
        .collect()
}

#[test]
fn typing_marks_selection_marks_and_links_split_and_merge_runs() {
    let mut document = RichDocument::new();
    document.insert_text("plain ");
    document.toggle_mark(Mark::Bold);
    document.insert_text("bold");
    document.toggle_mark(Mark::Bold);
    document.insert_text(" tail");
    let runs: Vec<_> = document.blocks()[0]
        .runs
        .iter()
        .map(|run| (run.text.as_str(), run.marks.bold))
        .collect();
    assert_eq!(runs, [("plain ", false), ("bold", true), (" tail", false)]);

    // Adding a mark over a mixed range covers all of it; again removes it.
    document.set_cursor(at(0, 3), false);
    document.set_cursor(at(0, 12), true);
    document.toggle_mark(Mark::Bold);
    assert!(document.blocks()[0].all(3..12, |marks| marks.bold));
    assert!(document.marks().bold);
    document.toggle_mark(Mark::Bold);
    assert_eq!(document.blocks()[0].runs.len(), 1);
    document.toggle_mark(Mark::Italic);
    document.set_link(Some("https://example.test"));
    let linked = &document.blocks()[0].runs[1];
    assert_eq!(linked.text, "in bold t");
    assert!(linked.marks.italic && linked.marks.link.is_some());
    document.undo();
    document.undo();
    assert_eq!(document.blocks()[0].runs.len(), 1);
}

#[test]
fn enter_backspace_and_cross_block_deletes_keep_structure_sane() {
    let mut document = RichDocument::new();
    document.set_block_kind(BlockKind::Heading(1));
    document.insert_text("Title");
    document.newline();
    document.insert_text("Body one\nBody two");
    document.set_block_kind(BlockKind::Bullet);
    document.newline();
    document.insert_text("second");
    document.newline();
    // Enter on the empty item leaves the list.
    document.newline();
    assert_eq!(
        shape(&document),
        [
            (BlockKind::Heading(1), "Title".into()),
            (BlockKind::Paragraph, "Body one".into()),
            (BlockKind::Bullet, "Body two".into()),
            (BlockKind::Bullet, "second".into()),
            (BlockKind::Paragraph, String::new()),
        ]
    );
    // Backspace at a paragraph start joins; at a list item start it unlists first.
    document.backspace(false);
    assert_eq!(document.blocks().len(), 4);
    assert_eq!(document.cursor(), at(3, 6));
    document.set_cursor(at(2, 0), false);
    document.backspace(false);
    assert_eq!(document.blocks()[2].kind, BlockKind::Paragraph);
    document.backspace(false);
    assert_eq!(document.blocks()[1].text(), "Body oneBody two");
    // A selection across blocks collapses them into one.
    document.set_cursor(at(0, 2), false);
    document.set_cursor(at(2, 3), true);
    assert_eq!(document.selected_text(), "tle\nBody oneBody two\nsec");
    document.insert_text("X");
    assert_eq!(shape(&document), [(BlockKind::Heading(1), "TiXond".into())]);
    document.undo();
    assert_eq!(document.blocks().len(), 3);
}

#[test]
fn deletes_take_a_word_or_a_whole_grapheme_and_record_nothing_when_there_is_none() {
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "one two")]);
    document.set_cursor(at(0, 7), false);
    document.backspace(true);
    assert_eq!(document.plain_text(), "one ");
    // Forward, a word takes the spaces after it, up to the next word.
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "one two")]);
    document.delete(true);
    assert_eq!(document.plain_text(), "two");
    // A combining accent and a ZWJ emoji go with the character they belong to.
    let mut document = RichDocument::from_blocks(vec![Block::new(
        BlockKind::Paragraph,
        "e\u{301}\u{1f469}\u{200d}\u{1f4bb}x",
    )]);
    document.set_cursor(at(0, document.blocks()[0].len()), false);
    document.backspace(false);
    assert_eq!(document.plain_text(), "e\u{301}\u{1f469}\u{200d}\u{1f4bb}");
    document.backspace(false);
    assert_eq!(document.plain_text(), "e\u{301}");
    document.backspace(false);
    assert_eq!(document.plain_text(), "");
    document.set_cursor(at(0, 0), false);
    document.undo();
    document.undo();
    document.undo();
    assert_eq!(document.plain_text(), "e\u{301}\u{1f469}\u{200d}\u{1f4bb}x");
    document.set_cursor(at(0, 0), false);
    document.delete(false);
    assert_eq!(document.plain_text(), "\u{1f469}\u{200d}\u{1f4bb}x");
    document.delete(false);
    assert_eq!(document.plain_text(), "x");

    // At the very start and the very end there is nothing to delete.
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "ab")]);
    let revision = document.revision();
    document.backspace(false);
    document.backspace(true);
    document.set_cursor(at(0, 2), false);
    document.delete(false);
    document.delete(true);
    assert_eq!(document.revision(), revision);
    assert!(!document.can_undo());
}

#[test]
fn a_cursor_move_ends_a_typing_run_so_undo_takes_one_run_at_a_time() {
    let mut document = RichDocument::new();
    document.insert_text("a");
    document.insert_text("b");
    document.set_cursor(at(0, 0), false);
    document.insert_text("c");
    assert_eq!(document.plain_text(), "cab");
    assert!(document.undo());
    assert_eq!(document.plain_text(), "ab");
    assert!(document.undo());
    assert_eq!(document.plain_text(), "");
}

#[test]
fn unlinking_a_selection_clears_the_link_and_merges_the_runs() {
    let mut document =
        RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "one two three")]);
    document.set_cursor(at(0, 4), false);
    document.set_cursor(at(0, 7), true);
    document.set_link(Some("https://example.test"));
    assert_eq!(document.blocks()[0].runs.len(), 3);
    assert_eq!(
        document.blocks()[0].runs[1].marks.link.as_deref(),
        Some("https://example.test")
    );
    document.set_link(None);
    assert_eq!(document.blocks()[0].runs.len(), 1);
    assert_eq!(document.blocks()[0].runs[0].marks.link, None);
    // With nothing selected it does nothing, not even a history step.
    document.set_cursor(at(0, 2), false);
    let revision = document.revision();
    document.set_link(Some("https://example.test"));
    assert_eq!(document.revision(), revision);
    assert_eq!(document.blocks()[0].runs.len(), 1);
}

#[test]
fn code_blocks_keep_line_breaks_and_a_second_enter_leaves_them() {
    let mut document = RichDocument::new();
    document.set_block_kind(BlockKind::Code);
    document.insert_text("let a = 1;");
    document.newline();
    document.insert_text("let b = 2;");
    assert_eq!(document.blocks()[0].text(), "let a = 1;\nlet b = 2;");
    document.newline();
    document.newline();
    assert_eq!(
        shape(&document),
        [
            (BlockKind::Code, "let a = 1;\nlet b = 2;".into()),
            (BlockKind::Paragraph, String::new()),
        ]
    );
}

#[test]
fn movement_covers_graphemes_words_and_block_boundaries() {
    let mut document = RichDocument::from_blocks(vec![
        Block::new(BlockKind::Paragraph, "one e\u{301}👩‍💻"),
        Block::new(BlockKind::Paragraph, "two words"),
    ]);
    document.set_cursor(at(0, 4), false);
    document.move_cursor(RichMotion::Right, false);
    assert_eq!(document.cursor(), at(0, 7));
    document.move_cursor(RichMotion::Right, false);
    document.move_cursor(RichMotion::Right, false);
    assert_eq!(document.cursor(), at(1, 0));
    document.move_cursor(RichMotion::WordRight, true);
    assert_eq!(document.selected_text(), "two ");
    document.move_cursor(RichMotion::Left, false);
    assert_eq!(document.cursor(), at(1, 0));
    document.move_cursor(RichMotion::WordLeft, false);
    assert_eq!(document.cursor().block, 0);
    document.select_word(at(1, 5));
    assert_eq!(document.selected_text(), "words");
    document.move_cursor(RichMotion::DocumentEnd, false);
    assert_eq!(document.cursor(), at(1, 9));
}

#[test]
fn an_indented_closing_fence_ends_a_code_block_like_an_indented_opening_one() {
    let document = RichDocument::from_markdown("  ```\ncode\n  ```\nafter");
    assert_eq!(
        shape(&document),
        [
            (BlockKind::Code, "code".to_owned()),
            (BlockKind::Paragraph, "after".to_owned()),
        ]
    );
}

#[test]
fn markdown_breaks_lines_at_a_lone_carriage_return_as_at_a_line_feed() {
    let text = "one\rtwo\r\n- three\r```\rx\ry\r```\rfour";
    let document = RichDocument::from_markdown(text);
    assert_eq!(
        shape(&document),
        [
            (BlockKind::Paragraph, "one".to_owned()),
            (BlockKind::Paragraph, "two".to_owned()),
            (BlockKind::Bullet, "three".to_owned()),
            (BlockKind::Code, "x\ny".to_owned()),
            (BlockKind::Paragraph, "four".to_owned()),
        ]
    );
    assert_eq!(
        document.blocks(),
        RichDocument::from_markdown(&text.replace('\r', "\n")).blocks()
    );
}

#[test]
fn a_code_block_with_indented_backtick_lines_round_trips() {
    let code = "a\n  ```\n\t```\nb";
    let document = RichDocument::from_blocks(vec![Block::new(BlockKind::Code, code)]);
    let back = RichDocument::from_markdown(&document.to_markdown());
    assert_eq!(shape(&back), [(BlockKind::Code, code.to_owned())]);
}

#[test]
fn markdown_round_trips_blocks_marks_links_and_escapes() {
    let source = "# Title\n\nSome **bold *both*** and `code` with ~~gone~~, <u>under</u> and [a link](https://example.test/x).\n\n- first\n- second \\*literal\\*\n\n1. one\n2. two\n\n> quoted\n\n```\nfn main() {}\n\nlet x = *p;\n```\n";
    let document = RichDocument::from_markdown(source);
    let kinds: Vec<_> = document.blocks().iter().map(|block| block.kind).collect();
    assert_eq!(
        kinds,
        [
            BlockKind::Heading(1),
            BlockKind::Paragraph,
            BlockKind::Bullet,
            BlockKind::Bullet,
            BlockKind::Numbered,
            BlockKind::Numbered,
            BlockKind::Quote,
            BlockKind::Code,
        ]
    );
    let paragraph = &document.blocks()[1];
    assert_eq!(
        paragraph.text(),
        "Some bold both and code with gone, under and a link."
    );
    let both = paragraph
        .runs
        .iter()
        .find(|run| run.text == "both")
        .unwrap();
    assert!(both.marks.bold && both.marks.italic);
    let marked = |text: &str| {
        let run = paragraph.runs.iter().find(|run| run.text == text).unwrap();
        (run.marks.strikethrough, run.marks.underline, run.marks.code)
    };
    assert_eq!(marked("gone"), (true, false, false));
    assert_eq!(marked("under"), (false, true, false));
    assert_eq!(marked("code"), (false, false, true));
    let link = paragraph
        .runs
        .iter()
        .find(|run| run.text == "a link")
        .unwrap();
    assert_eq!(link.marks.link.as_deref(), Some("https://example.test/x"));
    assert_eq!(document.blocks()[3].text(), "second *literal*");
    assert_eq!(document.blocks()[7].text(), "fn main() {}\n\nlet x = *p;");
    // Writing and reading again is stable.
    let written = document.to_markdown();
    assert_eq!(
        RichDocument::from_markdown(&written).blocks(),
        document.blocks()
    );
    assert_eq!(RichDocument::from_markdown(&written).to_markdown(), written);
}

#[test]
fn markdown_keeps_spaces_outside_emphasis() {
    let plain = Marks::default();
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };
    let both = Marks {
        italic: true,
        ..bold.clone()
    };
    let written = |runs: &[(&str, &Marks)]| {
        let runs = runs
            .iter()
            .map(|&(text, marks)| InlineRun {
                text: text.into(),
                marks: marks.clone(),
            })
            .collect();
        let kind = BlockKind::Paragraph;
        RichDocument::from_blocks(vec![Block { kind, runs }]).to_markdown()
    };
    assert_eq!(written(&[("bold ", &bold), ("x", &plain)]), "**bold** x\n");
    assert_eq!(written(&[("a", &plain), (" bold", &bold)]), "a **bold**\n");
    assert_eq!(written(&[("bold ", &bold)]), "**bold** \n");
    assert_eq!(
        written(&[("a", &plain), (" ", &bold), ("b", &plain)]),
        "a b\n"
    );
    assert_eq!(
        written(&[("a", &bold), (" ", &plain), ("b", &bold)]),
        "**a** **b**\n"
    );
    assert_eq!(
        written(&[("one ", &bold), ("two ", &both), ("three", &bold)]),
        "**one *two* three**\n"
    );
    assert_eq!(
        written(&[
            ("one", &both),
            (" two ", &bold),
            (" ", &bold),
            ("x", &plain)
        ]),
        "***one* two**  x\n"
    );
}

#[test]
fn markdown_escapes_text_that_would_start_a_block() {
    use BlockKind::{Bullet, Heading, Paragraph, Quote};
    for (kind, text, written) in [
        (Paragraph, "# no heading", r"\# no heading"),
        (Paragraph, "#### nor this", r"\#### nor this"),
        (Paragraph, "#hashtag", "#hashtag"),
        (Paragraph, "- no item", r"\- no item"),
        (Paragraph, "+ nor this", r"\+ nor this"),
        (Paragraph, "-5 degrees", "-5 degrees"),
        (Paragraph, "---", r"\---"),
        (Paragraph, "_ _ _", r"\_ _ _"),
        (Paragraph, "> no quote", r"\> no quote"),
        (Paragraph, "1. no list", r"1\. no list"),
        (Paragraph, "12) nor this", r"12\) nor this"),
        (Paragraph, "1.5 litres", "1.5 litres"),
        (Paragraph, "  # indented", r"  \# indented"),
        (Bullet, "# in an item", r"- \# in an item"),
        (Quote, "- in a quote", r"> \- in a quote"),
        (Heading(1), "# in a heading", "# # in a heading"),
    ] {
        let document = RichDocument::from_blocks(vec![Block::new(kind, text)]);
        let markdown = document.to_markdown();
        assert_eq!(markdown, format!("{written}\n"));
        let read = RichDocument::from_markdown(&markdown);
        assert_eq!(shape(&read), [(kind, text.into())], "{markdown}");
    }
}

#[test]
fn inserting_nothing_with_nothing_selected_is_not_an_edit() {
    let mut document = RichDocument::new();
    document.insert_text("");
    assert!(!document.can_undo());
    assert_eq!(document.revision(), 0);

    document.insert_text("hello");
    assert!(document.undo());
    let revision = document.revision();
    document.insert_text("");
    assert!(document.can_redo());
    assert_eq!(document.revision(), revision);
    assert!(document.redo());
    assert_eq!(document.plain_text(), "hello");
}

#[test]
fn inserting_nothing_over_a_selection_deletes_it_as_one_step() {
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "abcdef")]);
    document.set_cursor(at(0, 1), false);
    document.set_cursor(at(0, 4), true);
    document.insert_text("");
    assert_eq!(document.plain_text(), "aef");
    assert!(document.undo());
    assert_eq!(document.plain_text(), "abcdef");
}

#[test]
fn the_history_is_capped_in_bytes_and_still_undoes_and_redoes() {
    let text = |n: u8| String::from(char::from(b'a' + n)).repeat(4 << 20);
    let steps = 26;
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, &text(0))]);
    for n in 1..steps {
        document.select_all();
        document.insert_text(&text(n));
    }
    let kept = document.undo.len();
    assert!(kept >= 2, "kept {kept}");
    assert!(
        document
            .undo
            .iter()
            .map(|snapshot| snapshot.bytes)
            .sum::<usize>()
            <= HISTORY_BYTES
    );
    for _ in 0..kept {
        assert!(document.undo());
    }
    assert!(!document.can_undo());
    assert!(document.plain_text() == text(steps - 1 - kept as u8));
    for _ in 0..kept {
        assert!(document.redo());
    }
    assert!(document.plain_text() == text(steps - 1));
}

#[test]
fn a_snapshot_counts_the_link_targets_of_its_runs() {
    let target = "x".repeat(1 << 20);
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "a")]);
    document.select_all();
    document.set_link(Some(&target));
    assert!(document.snapshot().bytes >= target.len());
}

#[test]
fn markdown_keeps_underline_and_links_on_leading_spaces() {
    let marks = Marks {
        bold: true,
        underline: true,
        ..Marks::default()
    };
    let runs = vec![InlineRun {
        text: " x".into(),
        marks,
    }];
    let kind = BlockKind::Bullet;
    let document = RichDocument::from_blocks(vec![Block { kind, runs }]);
    let back = RichDocument::from_markdown(&document.to_markdown());
    let underlined: String = back.blocks()[0]
        .runs
        .iter()
        .filter(|run| run.marks.underline)
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(underlined, " x", "{}", document.to_markdown());
}

#[test]
fn markdown_round_trips_a_backtick_in_a_link_target() {
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "a b")]);
    document.set_cursor(at(0, 0), false);
    document.set_cursor(at(0, 1), true);
    document.set_link(Some("x`y"));
    document.set_cursor(at(0, 2), false);
    document.set_cursor(at(0, 3), true);
    document.toggle_mark(Mark::Code);
    let back = RichDocument::from_markdown(&document.to_markdown());
    assert_eq!(
        back.blocks(),
        document.blocks(),
        "{}",
        document.to_markdown()
    );
}

#[test]
fn a_code_block_that_stops_being_code_becomes_one_block_per_line() {
    let code = || RichDocument::from_blocks(vec![Block::new(BlockKind::Code, "a\n# b")]);
    let lines = |kind| vec![(kind, "a".to_owned()), (kind, "# b".to_owned())];

    let mut document = code();
    document.set_cursor(at(0, 4), false);
    document.set_block_kind(BlockKind::Quote);
    assert_eq!(shape(&document), lines(BlockKind::Quote));
    assert_eq!(document.cursor(), at(1, 2));
    assert!(document.undo());
    assert_eq!(shape(&document), [(BlockKind::Code, "a\n# b".to_owned())]);

    let mut document = code();
    document.backspace(false);
    assert_eq!(shape(&document), lines(BlockKind::Paragraph));

    // Joined onto a paragraph by deleting the boundary.
    let mut document = RichDocument::from_blocks(vec![
        Block::new(BlockKind::Paragraph, "x"),
        Block::new(BlockKind::Code, "a\nb"),
    ]);
    document.set_cursor(at(0, 1), false);
    document.delete(false);
    assert_eq!(
        shape(&document),
        [
            (BlockKind::Paragraph, "xa".to_owned()),
            (BlockKind::Paragraph, "b".to_owned())
        ]
    );
    assert_eq!(document.cursor(), at(0, 1));
}

#[test]
fn selecting_a_word_or_a_block_drops_toggled_marks_and_ends_the_typing_step() {
    let two = || {
        RichDocument::from_blocks(vec![
            Block::new(BlockKind::Paragraph, "one"),
            Block::new(BlockKind::Paragraph, ""),
        ])
    };
    let mut document = two();
    document.toggle_mark(Mark::Bold);
    document.select_word(at(0, 1));
    assert!(!document.marks().bold);
    document.set_cursor(at(0, 0), false);
    document.toggle_mark(Mark::Bold);
    document.select_block(0);
    assert!(!document.marks().bold);

    let mut document = two();
    document.set_cursor(at(0, 3), false);
    document.insert_text("a");
    document.select_block(1);
    document.insert_text("b");
    assert!(document.undo());
    assert_eq!(document.plain_text(), "onea\n");

    let mut document = RichDocument::new();
    document.insert_text("a");
    document.select_all();
    document.move_cursor(RichMotion::Right, false);
    document.insert_text("b");
    assert!(document.undo());
    assert_eq!(document.plain_text(), "a");
}

#[test]
fn pasted_lines_all_take_the_marks_at_the_caret() {
    let mut document = RichDocument::from_markdown("x**bold**");
    document.set_cursor(at(0, 1), false);
    document.insert_text("1\n2\n3\n4");
    assert_eq!(document.to_markdown(), "x1\n\n2\n\n3\n\n4**bold**\n");
    assert_eq!(document.cursor(), at(3, 1));
}

#[test]
fn word_motion_keeps_combining_marks_with_their_letter() {
    let mut document =
        RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "a cafe\u{301} b")]);
    document.set_cursor(at(0, 8), false);
    document.move_cursor(RichMotion::WordLeft, false);
    assert_eq!(document.cursor(), at(0, 2));
    document.move_cursor(RichMotion::WordRight, false);
    assert_eq!(document.cursor(), at(0, 9));
}

#[test]
fn the_caret_stays_behind_what_an_edit_joins_to_the_text_after_it() {
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "\u{301}")]);
    document.insert_text("a");
    assert_eq!(document.cursor(), at(0, 3));
    let flags = "\u{1f1f8}a\u{1f1ff}";
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, flags)]);
    document.set_cursor(at(0, 5), false);
    document.backspace(false);
    assert_eq!(document.cursor(), at(0, 8));
}

#[test]
fn undoing_a_delete_brings_back_the_caret_and_not_a_selection() {
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "ab")]);
    for (from, word) in [(2, false), (2, true)] {
        document.set_cursor(at(0, from), false);
        document.backspace(word);
        document.undo();
        assert_eq!((document.anchor(), document.cursor()), (at(0, 2), at(0, 2)));
    }
    document.set_cursor(at(0, 0), false);
    document.delete(false);
    document.undo();
    assert_eq!((document.anchor(), document.cursor()), (at(0, 0), at(0, 0)));
}

#[test]
fn text_typed_over_a_selection_goes_where_the_selection_was() {
    // Without the "a", the joiner that follows it belongs to the emoji.
    let text = "\u{1f468}a\u{200d}";
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, text)]);
    document.set_cursor(at(0, 4), false);
    document.set_cursor(at(0, 5), true);
    document.insert_text("x");
    assert_eq!(document.plain_text(), "\u{1f468}x\u{200d}");
}

#[cfg(feature = "std")]
#[test]
fn turning_many_code_blocks_into_another_kind_takes_linear_time() {
    let fastest = |count: usize| {
        let blocks = vec![Block::new(BlockKind::Code, "a\nb"); count];
        let mut time = std::time::Duration::MAX;
        for _ in 0..3 {
            let mut document = RichDocument::from_blocks(blocks.clone());
            document.select_all();
            let started = std::time::Instant::now();
            document.set_block_kind(BlockKind::Quote);
            time = time.min(started.elapsed());
            assert_eq!(document.blocks().len(), 2 * count);
            assert_eq!(document.cursor(), at(2 * count - 1, 1));
        }
        time
    };
    // Sixteen times the blocks: about 16 times as long if linear, 256 if not.
    let (small, large) = (fastest(2_000), fastest(32_000));
    assert!(large < 64 * small, "{small:?} then {large:?}");
}

#[test]
fn a_selected_word_keeps_a_grapheme_whole_where_word_rules_split_it() {
    let text = "\u{e01}\u{e33}";
    let mut document = RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, text)]);
    for offset in [0, text.len()] {
        document.select_word(at(0, offset));
        assert_eq!(document.selection(), (at(0, 0), at(0, text.len())));
    }
}
