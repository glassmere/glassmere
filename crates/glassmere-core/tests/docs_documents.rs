//! Pins the behaviour that the doc comments of `TextDocument`, `Motion`,
//! `Indentation`, the collection models and `GridColumns` describe.

use glassmere_core::{
    Context, DiagnosticKind, GridColumn, GridColumns, GridModel, GridMsg, GridState, Indentation,
    ItemId, ItemOrder, ListModel, ListState, ModelError, MonospaceMeasurer, Motion, SortDirection,
    TextDocument, TreeItem, TreeModel, VirtualListOptions,
};
use glassmere_scene::Size;
use std::panic::{AssertUnwindSafe, catch_unwind};

fn carets(document: &TextDocument) -> Vec<(usize, usize)> {
    document
        .selections()
        .iter()
        .map(|selection| (selection.anchor, selection.cursor))
        .collect()
}

/// A line break is `\n`, which is what `\r\n` and `\r` become; the other
/// Unicode line breaks are ordinary characters inside a line.
#[test]
fn lines_break_at_line_feeds() {
    for text in ["", "a", "a\n", "a\r\nb", "a\rb"] {
        let document = TextDocument::from_text(text);
        let breaks =
            text.matches("\r\n").count() + text.replace("\r\n", "").matches(['\n', '\r']).count();
        assert_eq!(document.len_lines(), breaks + 1, "{text:?}");
    }
    assert_eq!(TextDocument::from_text("a\r\nb").len_chars(), 3);
    for other in ['\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'] {
        let document = TextDocument::from_text(&format!("a{other}b"));
        assert_eq!(document.len_lines(), 1, "{other:?}");
        assert_eq!(document.line(0), format!("a{other}b"));
        assert_eq!(document.len_chars(), 3);
    }
}

/// `text` writes `\r\n` for every break when the text had one, and `\n`
/// otherwise.
#[test]
fn the_text_keeps_the_line_ending_it_was_made_with() {
    assert_eq!(TextDocument::from_text("a\r\nb\nc").text(), "a\r\nb\r\nc");
    assert_eq!(TextDocument::from_text("a\rb\nc").text(), "a\nb\nc");
    let mut document = TextDocument::from_text("a\r\nb");
    document.set_text("x\ny");
    assert_eq!(document.text(), "x\ny");
}

/// Undoing back to the saved text clears the flag and redoing sets it again;
/// `set_text` counts as a change.
#[test]
fn modified_means_the_text_differs_from_the_last_save() {
    let mut document = TextDocument::from_text("x");
    assert!(!document.is_modified());
    document.set_selection(1, 1);
    document.insert("y");
    assert!(document.is_modified());
    assert!(document.undo());
    assert!(!document.is_modified());
    assert!(document.redo());
    assert!(document.is_modified());
    document.mark_saved();
    assert!(!document.is_modified());
    assert!(document.undo());
    assert!(document.is_modified());
    assert!(document.redo());
    assert!(!document.is_modified());
    document.set_text("z");
    assert!(document.is_modified());
}

/// Single characters typed one after another are one step; a line break
/// starts a new step, as does moving the cursors or inserting more than one
/// character at once.
#[test]
fn typed_characters_merge_into_one_undo_step() {
    let mut document = TextDocument::new();
    for typed in ["a", "b", "c"] {
        document.insert(typed);
    }
    assert!(document.undo());
    assert_eq!(document.text(), "");
    assert!(!document.can_undo());

    let mut document = TextDocument::new();
    document.insert("a");
    document.insert("\n");
    document.insert("b");
    assert!(document.undo());
    assert_eq!(document.text(), "a");

    let mut document = TextDocument::new();
    document.insert("a");
    document.move_cursors(Motion::Right, false);
    document.insert("b");
    assert!(document.undo());
    assert_eq!(document.text(), "a");

    let mut document = TextDocument::new();
    document.insert("ab");
    document.insert("cd");
    assert!(document.undo());
    assert_eq!(document.text(), "ab");

    // Pairing is not typing: the opener and its closer are a step of their own.
    let mut document = TextDocument::new();
    document.insert_paired("a");
    document.insert_paired("b");
    document.insert_paired("(");
    assert!(document.undo());
    assert_eq!(document.text(), "ab");
    assert!(document.can_redo());
}

/// The history keeps the latest 1000 steps.
#[test]
fn the_history_holds_a_thousand_steps() {
    let mut document = TextDocument::new();
    for step in 0..1100 {
        assert!(document.replace_range(0..0, &step.to_string()));
    }
    let mut undone = 0;
    while document.undo() {
        undone += 1;
    }
    assert_eq!(undone, 1000);
}

/// Deleting by word goes as far as `Motion::WordLeft` and `WordRight` move:
/// over the whitespace next to the word, and a run of punctuation is a word.
#[test]
fn deleting_by_word_follows_the_word_motions() {
    let mut document = TextDocument::from_text("foo bar  ");
    document.set_selection(9, 9);
    assert!(document.backspace(true));
    assert_eq!(document.text(), "foo ");

    let mut document = TextDocument::from_text("foo, bar");
    document.set_selection(5, 5);
    assert!(document.backspace(true));
    assert_eq!(document.text(), "foobar");

    let mut document = TextDocument::from_text("foo bar baz");
    document.set_selection(0, 0);
    assert!(document.delete(true));
    assert_eq!(document.text(), "bar baz");

    // A caret at the start of a line deletes the line break.
    let mut document = TextDocument::from_text("a\nb");
    document.set_selection(2, 2);
    assert!(document.backspace(false));
    assert_eq!(document.text(), "ab");
    // Nothing before the start of the text to delete.
    document.set_selection(0, 0);
    assert!(!document.backspace(false));
    assert!(!document.backspace(true));
}

/// Tab: with a caret, spaces up to the next multiple of the unit's width, or a
/// tab for a tab unit; a single-line selection is replaced; with a selection
/// over several lines every touched line gets one unit.
#[test]
fn tab_inserts_to_the_next_multiple_or_indents_the_lines() {
    let mut document = TextDocument::from_text("ab");
    document.set_selection(1, 1);
    assert!(document.indent());
    assert_eq!(document.text(), "a   b");

    let mut document = TextDocument::from_text("abcd");
    document.set_selection(1, 3);
    assert!(document.indent());
    assert_eq!(document.text(), "a   d");

    let mut document = TextDocument::from_text("a\n\nc");
    document.set_selection(0, 4);
    assert!(document.indent());
    assert_eq!(document.text(), "    a\n\n    c");
    assert_eq!(carets(&document), [(0, 12)]);

    let mut document = TextDocument::from_text("x");
    document.indentation = Indentation {
        unit: "\t".into(),
        tab_width: 8,
    };
    document.set_selection(1, 1);
    assert!(document.indent());
    assert_eq!(document.text(), "x\t");
}

/// Shift+Tab removes a leading tab, or up to the unit's width of leading spaces.
#[test]
fn shift_tab_removes_a_tab_or_up_to_a_unit_of_spaces() {
    let mut document = TextDocument::from_text("\tx\n  y\n      z");
    document.set_selection(0, 14);
    assert!(document.outdent());
    assert_eq!(document.text(), "x\ny\n  z");
}

/// A newline keeps the indentation and adds a unit after an opening bracket.
#[test]
fn a_new_line_after_a_bracket_gets_one_more_unit() {
    let mut document = TextDocument::from_text("  {}");
    document.set_selection(3, 3);
    assert!(document.newline());
    assert_eq!(document.text(), "  {\n      \n  }");
    assert_eq!(carets(&document), [(10, 10)]);
}

/// The caret is added in the line next to the cursor of the edge selection,
/// at the same display column or at the end of a shorter line.
#[test]
fn a_cursor_added_vertically_follows_the_cursor_of_the_edge_selection() {
    let mut document = TextDocument::from_text("abcdef\nab\nabcdef");
    document.set_selection(5, 5);
    assert!(document.add_cursor_vertically(true));
    assert_eq!(carets(&document), [(5, 5), (9, 9)]);
    assert!(!TextDocument::from_text("one").add_cursor_vertically(true));
    assert!(!TextDocument::from_text("one").add_cursor_vertically(false));

    // The cursor of this selection is on its first line, so the new caret
    // lands inside the selection and merges with it.
    let mut document = TextDocument::from_text("aa\nbb\ncc\ndd");
    document.set_selection(7, 1);
    assert!(document.add_cursor_vertically(true));
    assert_eq!(carets(&document), [(1, 7)]);
}

/// A tab character moves to the next multiple of the tab width, and a width of
/// 0 counts as 1; vertical moves keep that column.
#[test]
fn the_tab_width_is_the_distance_between_tab_stops() {
    let moves_up_to = |tab_width: usize| {
        let mut document = TextDocument::from_text("abcdefgh\nab\tx");
        document.indentation = Indentation {
            unit: "    ".into(),
            tab_width,
        };
        let end = document.len_chars();
        document.set_selection(end - 1, end - 1);
        document.move_cursors(Motion::Up, false);
        document.primary().cursor
    };
    // The caret is right after the tab, which began at column 2.
    assert_eq!(moves_up_to(4), 4);
    assert_eq!(moves_up_to(8), 8);
    // A tab counts as one column, so the caret is at column 3.
    assert_eq!(moves_up_to(0), 3);
}

/// The word motions skip whitespace, line breaks included, and treat a run of
/// punctuation as a word; the vertical ones go to the ends of the document.
#[test]
fn the_motions_go_where_their_docs_say() {
    let mut document = TextDocument::from_text("foo ,, bar\n  baz");
    document.set_selection(0, 0);
    document.move_cursors(Motion::WordRight, false);
    assert_eq!(document.primary().cursor, 4);
    document.move_cursors(Motion::WordRight, false);
    assert_eq!(document.primary().cursor, 7);
    document.move_cursors(Motion::WordRight, false);
    document.move_cursors(Motion::WordRight, false);
    assert_eq!(document.primary().cursor, 16);
    document.move_cursors(Motion::WordLeft, false);
    assert_eq!(document.primary().cursor, 13);
    document.move_cursors(Motion::WordLeft, false);
    assert_eq!(document.primary().cursor, 7);

    let mut document = TextDocument::from_text("a\nb\nc");
    document.set_selection(2, 2);
    document.move_cursors(Motion::Lines(-9), false);
    assert_eq!(document.primary().cursor, 0);
    document.move_cursors(Motion::Down, false);
    document.move_cursors(Motion::Lines(9), false);
    assert_eq!(document.primary().cursor, 5);
    document.move_cursors(Motion::Up, false);
    document.move_cursors(Motion::Up, false);
    document.move_cursors(Motion::Up, false);
    assert_eq!(document.primary().cursor, 0);

    let mut document = TextDocument::from_text("ab\ncd");
    document.set_selection(3, 3);
    document.move_cursors(Motion::Left, false);
    assert_eq!(document.primary().cursor, 2);
    document.move_cursors(Motion::Right, false);
    assert_eq!(document.primary().cursor, 3);
    document.set_selection(0, 0);
    document.move_cursors(Motion::LineEnd, false);
    assert_eq!(document.primary().cursor, 2);
}

/// `add_selection` makes the added selection primary; overlapping ones merge;
/// positions and offsets convert between chars and `(line, byte)`.
#[test]
fn selections_and_positions_follow_their_docs() {
    let mut document = TextDocument::from_text("aaaa bbbb");
    document.add_selection(5, 6);
    assert_eq!(carets(&document), [(0, 0), (5, 6)]);
    assert_eq!(document.primary().range(), 5..6);
    document.add_selection(0, 1);
    assert_eq!(carets(&document), [(0, 1), (5, 6)]);
    assert_eq!(document.primary().range(), 0..1);
    document.set_selection(100, 200);
    assert_eq!(carets(&document), [(9, 9)]);

    let document = TextDocument::from_text("\u{e9}\nxyz");
    assert_eq!(document.position(1), (0, 2));
    assert_eq!(document.position(100), (1, 3));
    // A byte column inside a char is moved back to its start.
    assert_eq!(document.offset(0, 1), 0);
    assert_eq!(document.offset(0, 2), 1);
    assert_eq!(document.offset(9, 9), 5);
}

/// Cut returns what copy gives, which is the primary caret's line when nothing
/// is selected, and removes the line of every caret.
#[test]
fn cut_removes_the_line_of_every_caret() {
    let mut document = TextDocument::from_text("aa\nbb\ncc");
    document.set_selection(0, 0);
    document.add_selection(3, 3);
    assert_eq!(document.copy_text(), "bb\n");
    assert_eq!(document.cut(), "bb\n");
    assert_eq!(document.text(), "cc");

    let mut document = TextDocument::from_text("aa\nbb\ncc");
    document.set_selection(0, 1);
    document.add_selection(4, 4);
    assert_eq!(document.cut(), "a");
    assert_eq!(document.text(), "a\nbb\ncc");
}

/// The line a copy or cut takes ends in a line break even when the text does
/// not, so that pasting it makes a whole line.
#[test]
fn copy_and_cut_of_a_last_line_with_no_line_break_end_with_one() {
    let mut document = TextDocument::from_text("aa\nbb");
    document.set_selection(5, 5);
    assert_eq!(document.copy_text(), "bb\n");
    assert_eq!(document.cut(), "bb\n");
    assert_eq!(document.text(), "aa\n");
    document.set_selection(0, 0);
    document.insert("bb\n");
    assert_eq!(document.text(), "bb\naa\n");
}

#[test]
fn tree_models_reject_what_the_error_docs_say() {
    let item = |id, parent: Option<u64>| TreeItem {
        id: ItemId(id),
        parent: parent.map(ItemId),
        label: format!("item {id}"),
        ..TreeItem::default()
    };
    assert_eq!(
        TreeModel::new(vec![item(1, None), item(1, None)]).err(),
        Some(ModelError::Duplicate(ItemId(1)))
    );
    assert_eq!(
        TreeModel::new(vec![item(1, None), item(2, Some(9))]).err(),
        Some(ModelError::MissingParent(ItemId(9)))
    );
    let looped = TreeModel::new(vec![item(1, None), item(2, Some(3)), item(3, Some(2))]);
    assert!(matches!(
        looped.err(),
        Some(ModelError::Cycle(ItemId(2) | ItemId(3)))
    ));
    assert_eq!(
        ItemOrder::new([ItemId(4), ItemId(5), ItemId(4)]).err(),
        Some(ModelError::Duplicate(ItemId(4)))
    );

    // In any order; siblings keep their order; every row starts closed.
    let mut tree = TreeModel::new(vec![
        item(3, Some(1)),
        item(1, None),
        item(2, Some(1)),
        item(4, None),
    ])
    .unwrap();
    assert_eq!(
        (tree.len(), tree.item_id(0), tree.item_id(1)),
        (2, ItemId(1), ItemId(4))
    );
    assert_eq!((tree.expanded(0), tree.expanded(1)), (Some(false), None));
    assert!(tree.set_expanded(ItemId(1), true));
    assert!(!tree.set_expanded(ItemId(1), true));
    assert!(!tree.set_expanded(ItemId(4), true));
    let order: Vec<_> = (0..tree.len()).map(|index| tree.item_id(index)).collect();
    assert_eq!(order, [ItemId(1), ItemId(3), ItemId(2), ItemId(4)]);
    assert_eq!(tree.depth(1), 1);
    assert_eq!(tree.parent(ItemId(3)), Some(ItemId(1)));
    // Visible or not.
    assert!(tree.set_expanded(ItemId(1), false));
    assert!(tree.item(ItemId(3)).is_some());
    assert_eq!(tree.index_of(ItemId(3)), None);
}

#[test]
fn column_widths_are_limited() {
    let mut columns = GridColumns::default();
    assert_eq!(columns.width(0, 10.0), GridColumns::MIN_WIDTH);
    assert_eq!(columns.width(0, 5000.0), GridColumns::MAX_WIDTH);
    assert_eq!(columns.width(0, 100.0), 100.0);
    columns.set_width(0, 3000.0);
    assert_eq!(columns.width(0, 100.0), GridColumns::MAX_WIDTH);
    columns.set_width(0, f32::NAN);
    assert_eq!(columns.width(0, 100.0), GridColumns::MAX_WIDTH);
    columns.set_width(1, 1.0);
    assert_eq!(columns.width(1, 100.0), GridColumns::MIN_WIDTH);
    assert_eq!(
        (GridColumns::MIN_WIDTH, GridColumns::MAX_WIDTH),
        (40.0, 2000.0)
    );
}

/// `select` and `reveal` do not change `scroll_offset`; only `scroll_to` does.
#[test]
fn selecting_and_revealing_leave_the_scroll_offset_alone() {
    let mut state = ListState::default();
    state.select(Some(ItemId(3)));
    state.reveal(ItemId(4));
    assert_eq!(state.selected(), Some(ItemId(3)));
    assert_eq!(state.scroll_offset(), 0.0);
}

struct Rows(Vec<GridColumn>);

impl ListModel for Rows {
    fn len(&self) -> usize {
        3
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize).filter(|index| *index < 3)
    }
    fn label(&self, index: usize) -> String {
        format!("row {index}")
    }
}

impl GridModel for Rows {
    fn columns(&self) -> &[GridColumn] {
        &self.0
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{row}:{column}")
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

#[derive(Clone, Copy)]
enum Collection {
    List,
    Tree,
    Grid,
}

/// Whether declaring a collection with these options reported a misuse:
/// a build with debug assertions panics, a release build records it.
fn is_misuse(height: f32, row_height: f32, overscan: usize, collection: Collection) -> bool {
    let model = Rows(vec![GridColumn::new("a", 100.0)]);
    let state = GridState::default();
    let options = VirtualListOptions {
        height,
        row_height,
        overscan,
        ..VirtualListOptions::default()
    };
    let mut context = Context::new();
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        context.run(
            Size::new(400.0, 300.0),
            &mut MonospaceMeasurer,
            |ui| match collection {
                Collection::List => ui.virtual_list(&model, &state.rows, options, |_: GridMsg| ()),
                Collection::Tree => ui.tree_view(&model, &state.rows, options, |_: GridMsg| ()),
                Collection::Grid => ui.data_grid(&model, &state, options, |_: GridMsg| ()),
            },
        );
    }))
    .is_err();
    panicked
        || context
            .diagnostics()
            .iter()
            .any(|entry| entry.kind == DiagnosticKind::Misuse)
}

/// A list, a tree and a grid reject a `height` that is not finite and
/// positive, a `row_height` under 1 and an `overscan` over 128.
#[test]
fn the_options_limits_of_the_docs() {
    for collection in [Collection::List, Collection::Tree, Collection::Grid] {
        assert!(!is_misuse(30.0, 32.0, 2, collection));
        assert!(!is_misuse(30.0, 1.0, 128, collection));
        assert!(is_misuse(320.0, 0.5, 2, collection));
        assert!(is_misuse(320.0, f32::NAN, 2, collection));
        assert!(is_misuse(320.0, 32.0, 129, collection));
        assert!(is_misuse(f32::INFINITY, 32.0, 2, collection));
        for height in [0.0, -5.0, f32::NAN] {
            assert!(is_misuse(height, 32.0, 2, collection));
        }
    }
}
