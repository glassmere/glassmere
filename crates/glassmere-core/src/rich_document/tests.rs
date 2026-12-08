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
