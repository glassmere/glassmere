//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use glassmere_core::{
    Block, BlockKind, Button, CodeEditorOptions, Date, EditorPoint, Event, ItemId, Key, Label,
    Length, Link, ListModel, ListState, Mark, MenuItem, Modifiers, MonospaceMeasurer, RichDocument,
    RichEditorOptions, RichOp, RichPosition, Style, Tab, TextDocument, TextEdit, TextInput,
    TreeItem, TreeModel, VirtualListOptions, WidgetBuilder, WidgetInput,
};
use glassmere_scene::Size;
use glassmere_widgets::UiWidgets;
use std::{cell::RefCell, rc::Rc};

fn node_in(update: &TreeUpdate, id: NodeId) -> &Node {
    &update.nodes.iter().find(|(key, _)| *key == id).unwrap().1
}

/// The text runs of an editor, in order.
fn runs_in<'a>(update: &'a TreeUpdate, editor: &Node) -> Vec<(NodeId, &'a Node)> {
    editor
        .children()
        .iter()
        .map(|id| (*id, node_in(update, *id)))
        .filter(|(_, node)| node.role() == Role::TextRun)
        .collect()
}

fn field_view(ui: &mut glassmere_core::Ui<'_>, text: &str) {
    ui.keyed("field", |ui| ui.text_input("Field", text, |_| ()));
    ui.keyed("secret", |ui| {
        ui.text_input(TextInput::new("Secret").password(), "hunter2", |_| ())
    });
}

fn run_fields(context: &mut Context, text: &str) {
    context.run(Size::new(600.0, 200.0), &mut MonospaceMeasurer, |ui| {
        field_view(ui, text);
    });
}

#[test]
fn a_text_input_carries_text_runs_with_caret_and_selection() {
    let mut context = Context::new();
    run_fields(&mut context, "héllo wörld");
    let field = context.find(&["field"]).unwrap();
    context.action(field, CoreAction::Focus);
    context.event(glassmere_core::Event::Text(TextEdit::Select {
        anchor: 1,
        cursor: 8,
    }));
    run_fields(&mut context, "héllo wörld");
    let update = tree(&context, "Fields", 2.0);
    let editor = node_in(&update, NodeId(field.0));
    assert_eq!(editor.role(), Role::TextInput);
    assert!(editor.supports_action(Action::SetTextSelection));
    let runs = runs_in(&update, editor);
    assert_eq!(runs.len(), 1);
    let (id, run) = runs[0];
    assert_eq!(run.value(), Some("héllo wörld"));
    // The bytes of each character: é and ö take two.
    assert_eq!(run.character_lengths(), [1, 2, 1, 1, 1, 1, 1, 2, 1, 1, 1]);
    assert_eq!(run.word_starts(), [0, 6]);
    assert_eq!(run.text_direction(), Some(TextDirection::LeftToRight));
    let positions = run.character_positions().unwrap();
    let widths = run.character_widths().unwrap();
    assert_eq!(positions[0], 0.0);
    for index in 1..positions.len() {
        assert!((positions[index] - positions[index - 1] - widths[index - 1]).abs() < 0.01);
    }
    // Bounds are in physical pixels, like the positions.
    let bounds = run.bounds().unwrap();
    let end = f64::from(positions[10] + widths[10]);
    assert!((bounds.x1 - bounds.x0 - end).abs() < 0.01);
    // A line that reads left to right starts at the line's left edge.
    let line = context.editor_text(field).unwrap().lines[0].bounds;
    assert!(
        (bounds.x0 - f64::from(line.x) * 2.0).abs() < 0.01,
        "{bounds:?}"
    );
    let selection = editor.text_selection().unwrap();
    assert_eq!(
        selection.anchor,
        TextPosition {
            node: id,
            character_index: 1
        }
    );
    assert_eq!(
        selection.focus,
        TextPosition {
            node: id,
            character_index: 7
        }
    );
}

#[test]
fn the_platform_can_move_the_caret_of_a_text_input() {
    let mut context = Context::new();
    run_fields(&mut context, "héllo wörld");
    let field = context.find(&["field"]).unwrap();
    let update = tree(&context, "Fields", 1.0);
    let run = runs_in(&update, node_in(&update, NodeId(field.0)))[0].0;
    let at = |character_index| TextPosition {
        node: run,
        character_index,
    };
    let request = |anchor, focus| ActionRequest {
        action: Action::SetTextSelection,
        target_tree: TreeId::ROOT,
        target_node: NodeId(field.0),
        data: Some(ActionData::SetTextSelection(TextSelection {
            anchor,
            focus,
        })),
    };
    assert!(action(&mut context, request(at(3), at(8)), 1.0));
    run_fields(&mut context, "héllo wörld");
    // Character 3 starts at byte 4, character 8 at byte 10.
    let selection = context.node(field).unwrap().text_selection.unwrap();
    assert_eq!((selection.anchor, selection.cursor), (4, 10));
    assert_eq!(tree(&context, "Fields", 1.0).focus, NodeId(field.0));
    // A position in some other node's text is not ours to move to.
    let stranger = TextPosition {
        node: NodeId(run.0 + (1 << 24)),
        character_index: 0,
    };
    assert!(!action(&mut context, request(stranger, stranger), 1.0));
}

#[test]
fn a_long_line_is_cut_into_linked_runs_the_platform_can_index() {
    let mut context = Context::new();
    let text = "a".repeat(300);
    run_fields(&mut context, &text);
    let field = context.find(&["field"]).unwrap();
    let update = tree(&context, "Fields", 1.0);
    let editor = node_in(&update, NodeId(field.0));
    let runs = runs_in(&update, editor);
    let lengths: Vec<_> = runs
        .iter()
        .map(|(_, run)| run.character_lengths().len())
        .collect();
    assert_eq!(lengths, [255, 45]);
    assert_eq!(runs[0].1.next_on_line(), Some(runs[1].0));
    assert_eq!(runs[1].1.previous_on_line(), Some(runs[0].0));
    assert_eq!(runs[0].1.previous_on_line(), None);
    assert_eq!(runs[1].1.value().map(str::len), Some(45));
    // One word, which starts in the first run only.
    assert_eq!(runs[0].1.word_starts(), [0]);
    assert!(runs[1].1.word_starts().is_empty());
    // The caret is at the end, in the second run.
    let selection = editor.text_selection().unwrap();
    assert_eq!(selection.focus.node, runs[1].0);
    assert_eq!(selection.focus.character_index, 45);
    // The second run starts where the first ends.
    let (first, second) = (runs[0].1.bounds().unwrap(), runs[1].1.bounds().unwrap());
    assert!((first.x1 - second.x0).abs() < 0.01);
    // Character 10 of the second run is character 265 of the line.
    let at = TextPosition {
        node: runs[1].0,
        character_index: 10,
    };
    let request = ActionRequest {
        action: Action::SetTextSelection,
        target_tree: TreeId::ROOT,
        target_node: NodeId(field.0),
        data: Some(ActionData::SetTextSelection(TextSelection {
            anchor: at,
            focus: at,
        })),
    };
    assert!(action(&mut context, request, 1.0));
    run_fields(&mut context, &text);
    let selection = context.node(field).unwrap().text_selection.unwrap();
    assert_eq!((selection.anchor, selection.cursor), (265, 265));
}

#[test]
fn right_to_left_text_is_positioned_from_the_right_edge() {
    let mut context = Context::new();
    // Alef, bet, gimel, a space and Latin letters, which read left to right.
    run_fields(&mut context, "\u{5d0}\u{5d1}\u{5d2} abc");
    let field = context.find(&["field"]).unwrap();
    let update = tree(&context, "Fields", 1.0);
    let runs = runs_in(&update, node_in(&update, NodeId(field.0)));
    assert_eq!(runs.len(), 1);
    let run = runs[0].1;
    assert_eq!(run.text_direction(), Some(TextDirection::RightToLeft));
    assert_eq!(run.character_lengths(), [2, 2, 2, 1, 1, 1, 1]);
    let positions = run.character_positions().unwrap();
    let widths = run.character_widths().unwrap();
    let advance = widths[0];
    for (index, position) in positions[..4].iter().enumerate() {
        assert!(
            (position - advance * index as f32).abs() < 0.01,
            "{positions:?}"
        );
    }
    // The Latin run is reversed as a whole, so its first letter is the
    // furthest from the right edge.
    assert!(positions[4] > positions[5] && positions[5] > positions[6]);
    assert!((positions[4] - advance * 6.0).abs() < 0.01, "{positions:?}");
}

#[test]
fn the_runs_of_a_long_right_to_left_line_are_placed_back_from_its_right_edge() {
    let mut context = Context::new();
    // Alef, 300 times: a run is 255 characters, so the line has two.
    run_fields(&mut context, &"\u{5d0}".repeat(300));
    let field = context.find(&["field"]).unwrap();
    let update = tree(&context, "Fields", 1.0);
    let runs = runs_in(&update, node_in(&update, NodeId(field.0)));
    assert_eq!(runs.len(), 2);
    let line = context.editor_text(field).unwrap().lines[0].bounds;
    let (right, left) = (f64::from(line.x + line.width), f64::from(line.x));
    let advance = f64::from(runs[0].1.character_widths().unwrap()[0]);
    // The first characters are the rightmost: the first run ends at the edge
    // the line starts from and the second ends where the first begins.
    let (first, second) = (runs[0].1.bounds().unwrap(), runs[1].1.bounds().unwrap());
    assert!((first.x1 - right).abs() < 0.1, "{first:?} in {line:?}");
    assert!(
        (first.x0 - (right - 255.0 * advance)).abs() < 0.1,
        "{first:?}"
    );
    assert!((second.x1 - first.x0).abs() < 0.1, "{second:?}");
    assert!(
        (second.x0 - (first.x0 - 45.0 * advance)).abs() < 0.1,
        "{second:?}"
    );
    assert!((second.x0 - left).abs() < 0.1, "{second:?} in {line:?}");
}

#[test]
fn a_password_exposes_no_text_runs_or_selection() {
    let mut context = Context::new();
    run_fields(&mut context, "name");
    let secret = context.find(&["secret"]).unwrap();
    let update = tree(&context, "Fields", 1.0);
    let editor = node_in(&update, NodeId(secret.0));
    assert_eq!(editor.role(), Role::PasswordInput);
    assert!(runs_in(&update, editor).is_empty());
    assert!(editor.text_selection().is_none());
    assert!(!editor.supports_action(Action::SetTextSelection));
    assert!(!editor.value().unwrap_or_default().contains('h'));
    // Only the other field has text runs.
    let field = context.find(&["field"]).unwrap();
    let runs = update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == Role::TextRun)
        .count();
    assert_eq!(
        runs,
        runs_in(&update, node_in(&update, NodeId(field.0))).len()
    );
}

#[test]
fn a_text_area_is_multiline_with_a_run_per_line_and_the_primary_selection() {
    let mut document = TextDocument::from_text("h\u{e9}llo\nw\u{f6}rld\n\u{5d0}\u{5d1} end");
    // From the é on the first line to the r of the second.
    document.set_selection(1, 8);
    let mut context = Context::new();
    let view = |ui: &mut glassmere_core::Ui<'_>| {
        ui.keyed("notes", |ui| {
            ui.text_area(
                &document,
                CodeEditorOptions {
                    label: "Notes".into(),
                    style: Style::default()
                        .width(Length::Px(400.0))
                        .height(Length::Px(200.0)),
                    ..CodeEditorOptions::default()
                },
                |_| (),
            );
        });
    };
    context.run(Size::new(600.0, 400.0), &mut MonospaceMeasurer, view);
    let notes = context.find(&["notes"]).unwrap();
    let update = tree(&context, "Notes", 1.0);
    let editor = node_in(&update, NodeId(notes.0));
    assert_eq!(editor.role(), Role::MultilineTextInput);
    assert!(editor.supports_action(Action::SetTextSelection));
    let runs = runs_in(&update, editor);
    let values: Vec<_> = runs.iter().map(|(_, run)| run.value().unwrap()).collect();
    assert_eq!(
        values,
        ["h\u{e9}llo\n", "w\u{f6}rld\n", "\u{5d0}\u{5d1} end"]
    );
    // A line break is a character, and so is counted.
    assert_eq!(runs[0].1.character_lengths(), [1, 2, 1, 1, 1, 1]);
    assert_eq!(runs[2].1.character_lengths(), [2, 2, 1, 1, 1, 1]);
    assert_eq!(runs[2].1.text_direction(), Some(TextDirection::RightToLeft));
    // Lines are stacked.
    let tops: Vec<_> = runs
        .iter()
        .map(|(_, run)| run.bounds().unwrap().y0)
        .collect();
    assert!(tops[0] < tops[1] && tops[1] < tops[2], "{tops:?}");
    let selection = editor.text_selection().unwrap();
    assert_eq!(
        selection.anchor,
        TextPosition {
            node: runs[0].0,
            character_index: 1
        }
    );
    assert_eq!(
        selection.focus,
        TextPosition {
            node: runs[1].0,
            character_index: 2
        }
    );
}

/// A text area of about ten lines, whose operations go to `document`.
fn run_long_area(context: &mut Context, document: &Rc<RefCell<TextDocument>>) {
    // The second run knows how much of the text the area shows.
    for _ in 0..2 {
        let target = Rc::clone(document);
        let document = document.borrow();
        context.run(
            Size::new(600.0, 400.0),
            &mut MonospaceMeasurer,
            |ui: &mut glassmere_core::Ui<'_>| {
                ui.keyed("notes", |ui| {
                    ui.text_area(
                        &document,
                        CodeEditorOptions {
                            label: "Notes".into(),
                            style: Style::default()
                                .width(Length::Px(400.0))
                                .height(Length::Px(200.0)),
                            ..CodeEditorOptions::default()
                        },
                        move |op| target.borrow_mut().apply(op),
                    );
                });
            },
        );
    }
}

#[test]
fn a_run_keeps_its_id_while_the_window_of_a_long_text_area_scrolls() {
    let text: Vec<_> = (0..1000).map(|n| format!("line {n}")).collect();
    let document = Rc::new(RefCell::new(TextDocument::from_text(&text.join("\n"))));
    let mut context = Context::new();
    run_long_area(&mut context, &document);
    let notes = context.find(&["notes"]).unwrap();
    let id_of = |context: &Context, value: &str| {
        let update = tree(context, "Notes", 1.0);
        let editor = node_in(&update, NodeId(notes.0));
        runs_in(&update, editor)
            .into_iter()
            .find(|(_, run)| run.value() == Some(value))
            .map(|(id, _)| id)
    };
    let before = id_of(&context, "line 20\n").unwrap();
    assert!(id_of(&context, "line 0\n").is_some());

    context.event(glassmere_core::Event::pointer_moved(
        glassmere_scene::Point { x: 100.0, y: 100.0 },
    ));
    context.event(glassmere_core::Event::scroll(0.0, 14.0 * 1.4 * 10.0));
    run_long_area(&mut context, &document);
    // Lines went out of the window, so the list of runs starts later, but
    // the line has the id it had.
    assert!(id_of(&context, "line 0\n").is_none());
    assert_eq!(id_of(&context, "line 20\n"), Some(before));
    // Lines with other numbers have other ids.
    assert_ne!(id_of(&context, "line 21\n"), Some(before));
}

/// A rich editor as wide as the window, whose operations go to
/// `document`, declared twice so that what the first declaration made is
/// shaped.
fn run_notes(context: &mut Context, document: &Rc<RefCell<RichDocument>>, size: Size) {
    for _ in 0..2 {
        let target = Rc::clone(document);
        let document = document.borrow();
        context.run(
            size,
            &mut MonospaceMeasurer,
            |ui: &mut glassmere_core::Ui<'_>| {
                ui.keyed("notes", |ui| {
                    ui.rich_editor(
                        &document,
                        RichEditorOptions {
                            label: "Doc".into(),
                            style: Style::default()
                                .width(Length::Percent(1.0))
                                .height(Length::Px(300.0))
                                .padding(12.0),
                            toolbar: false,
                            ..RichEditorOptions::default()
                        },
                        move |op| target.borrow_mut().apply(op),
                    );
                });
            },
        );
    }
}

/// The change of the notes numbered `step`, which is the same in every
/// window. The window is narrow from step 3 on.
fn change_notes(context: &mut Context, document: &Rc<RefCell<RichDocument>>, step: usize) {
    let at = |block, offset| RichPosition { block, offset };
    match step {
        0 => {
            let mut document = document.borrow_mut();
            document.set_cursor(at(100, 3), false);
            document.apply(RichOp::Insert("x".into()));
        }
        1 => {
            let mut document = document.borrow_mut();
            document.set_cursor(at(50, 2), false);
            document.apply(RichOp::Newline);
        }
        2 => {
            context.event(glassmere_core::Event::pointer_moved(
                glassmere_scene::Point { x: 100.0, y: 100.0 },
            ));
            context.event(glassmere_core::Event::scroll(0.0, 140.0));
        }
        3 => {}
        4 => {
            let mut document = document.borrow_mut();
            document.set_cursor(at(200, 0), false);
            document.set_cursor(at(200, 5), true);
            document.apply(RichOp::Toggle(Mark::Bold));
        }
        _ => unreachable!(),
    }
    let size = if step >= 3 { 100.0 } else { 600.0 };
    run_notes(context, document, Size::new(size, 400.0));
}

fn notes_document() -> Rc<RefCell<RichDocument>> {
    let blocks = (0..300)
        .map(|n| Block::new(BlockKind::Paragraph, &format!("block {n}")))
        .collect();
    Rc::new(RefCell::new(RichDocument::from_blocks(blocks)))
}

#[test]
fn a_rich_editor_publishes_a_run_per_line_of_every_block_and_the_same_tree_after_changes() {
    let document = notes_document();
    let mut context = Context::new();
    run_notes(&mut context, &document, Size::new(600.0, 400.0));
    let editor = context
        .snapshots()
        .iter()
        .find(|node| {
            node.semantics.role == CoreRole::MultilineTextInput && node.semantics.label == "Doc"
        })
        .map(|node| node.id)
        .unwrap();
    let update = tree(&context, "Doc", 1.0);
    let node = node_in(&update, NodeId(editor.0));
    assert_eq!(node.role(), Role::MultilineTextInput);
    // A run for every block, in order, whatever is in view.
    let runs = runs_in(&update, node);
    assert_eq!(runs.len(), 300);
    for (block, (id, run)) in runs.iter().enumerate() {
        assert_eq!(*id, run_id(editor, block, 0, 0));
        let end = if block == 299 { "" } else { "\n" };
        assert_eq!(run.value(), Some(format!("block {block}{end}").as_str()));
    }

    // What is published after a change is what a window that was not
    // read in between publishes.
    let mut before = tree(&context, "Doc", 2.0);
    for step in 0..5 {
        change_notes(&mut context, &document, step);
        let published = tree(&context, "Doc", 2.0);
        assert!(published != before, "change {step} changed nothing");
        let replayed_document = notes_document();
        let mut replayed = Context::new();
        run_notes(&mut replayed, &replayed_document, Size::new(600.0, 400.0));
        for earlier in 0..=step {
            change_notes(&mut replayed, &replayed_document, earlier);
        }
        assert!(
            published == tree(&replayed, "Doc", 2.0),
            "the tree differs after change {step}"
        );
        before = published;
    }

    // The scale is applied when the tree is made, not kept with the text.
    let doubled = tree(&context, "Doc", 2.0);
    let single = tree(&context, "Doc", 1.0);
    assert!(doubled != single);
    assert!(doubled == tree(&context, "Doc", 2.0));
}

#[test]
fn the_place_after_a_paragraph_break_is_the_start_of_the_next_paragraph() {
    let document = Rc::new(RefCell::new(TextDocument::from_text("ab\ncd")));
    let mut context = Context::new();
    run_long_area(&mut context, &document);
    let notes = context.find(&["notes"]).unwrap();
    let text = context.editor_text(notes).unwrap();
    let runs = runs(notes, &text);
    let at = |run: usize, character_index| TextPosition {
        node: runs[run].id,
        character_index,
    };
    let point = |paragraph, byte| EditorPoint { paragraph, byte };
    // "ab" and its break are three characters.
    assert_eq!(editor_point(&text, &runs, at(0, 2)), Some(point(0, 2)));
    assert_eq!(editor_point(&text, &runs, at(0, 3)), Some(point(1, 0)));
    // The last line has no break after it.
    assert_eq!(editor_point(&text, &runs, at(1, 2)), Some(point(1, 2)));
    // A run of another editor is not one of this.
    let other = TextPosition {
        node: NodeId(RUN_ID | 1),
        character_index: 0,
    };
    assert_eq!(editor_point(&text, &runs, other), None);
}

#[test]
fn a_caret_beside_a_line_break_in_a_block_is_on_the_line_it_is_drawn_on() {
    let document = Rc::new(RefCell::new(RichDocument::from_blocks(vec![
        Block::new(BlockKind::Code, "ab\ncd"),
        Block::new(BlockKind::Paragraph, "ef"),
    ])));
    let mut context = Context::new();
    run_notes(&mut context, &document, Size::new(600.0, 400.0));
    let editor = context
        .snapshots()
        .iter()
        .find(|node| node.semantics.role == CoreRole::MultilineTextInput)
        .map(|node| node.id)
        .unwrap();
    let text = context.editor_text(editor).unwrap();
    let runs = runs(editor, &text);
    for (point, run, character_index) in [
        ((0, 2), 0, 2),
        ((0, 3), 1, 0),
        ((0, 5), 1, 2),
        ((1, 0), 2, 0),
    ] {
        let (paragraph, byte) = point;
        let point = EditorPoint { paragraph, byte };
        let position = TextPosition {
            node: runs[run].id,
            character_index,
        };
        assert_eq!(text_position(&text, &runs, point), Some(position));
        assert_eq!(editor_point(&text, &runs, position), Some(point));
    }
    // The place after a break is the start of the line below.
    let after = |run: usize, character_index| {
        let node = runs[run].id;
        let position = TextPosition {
            node,
            character_index,
        };
        editor_point(&text, &runs, position).map(|point| (point.paragraph, point.byte))
    };
    assert_eq!(after(0, 3), Some((0, 3)));
    assert_eq!(after(1, 3), Some((1, 0)));
}

#[test]
fn expanded_state_reaches_combo_boxes_and_tree_rows_with_children() {
    let item = |id, parent: Option<u64>| TreeItem {
        id: ItemId(id),
        parent: parent.map(ItemId),
        label: format!("Node {id}"),
        ..TreeItem::default()
    };
    let mut model = TreeModel::new(vec![item(1, None), item(2, Some(1)), item(3, None)]).unwrap();
    let state = ListState::default();
    let mut context = Context::new();
    let declare = |context: &mut Context, model: &TreeModel| {
        context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("combo", |ui| {
                ui.combo_box("Theme", 0, &["Dark", "Light"], |_| ())
            });
            ui.keyed("tree", |ui| {
                ui.tree_view(
                    model,
                    &state,
                    VirtualListOptions {
                        height: 200.0,
                        row_height: 30.0,
                        ..Default::default()
                    },
                    |_| (),
                );
            });
        });
    };
    declare(&mut context, &model);
    let combo = context.find(&["combo"]).unwrap();
    let parent = context.find(&["tree", "item-1"]).unwrap();
    let leaf = context.find(&["tree", "item-3"]).unwrap();
    let update = tree(&context, "Tree", 1.0);
    let expanded = |id: CoreNodeId| node_in(&update, NodeId(id.0)).is_expanded();
    assert_eq!(expanded(combo), Some(false));
    assert_eq!(expanded(parent), Some(false));
    assert!(node_in(&update, NodeId(parent.0)).supports_action(Action::Expand));
    assert_eq!(expanded(leaf), None);

    context.action(combo, CoreAction::Expand);
    model.set_expanded(ItemId(1), true);
    declare(&mut context, &model);
    declare(&mut context, &model);
    let update = tree(&context, "Tree", 1.0);
    let expanded = |id: CoreNodeId| node_in(&update, NodeId(id.0)).is_expanded();
    assert_eq!(expanded(combo), Some(true));
    assert!(node_in(&update, NodeId(combo.0)).supports_action(Action::Collapse));
    assert_eq!(expanded(parent), Some(true));
    assert_eq!(expanded(leaf), None);
    // The platform counts levels from zero.
    let child = context.find(&["tree", "item-2"]).unwrap();
    let level = |id: CoreNodeId| node_in(&update, NodeId(id.0)).level();
    assert_eq!((level(parent), level(child)), (Some(0), Some(1)));
}

#[test]
fn a_menu_button_is_named_without_its_arrow() {
    let mut context = Context::new();
    context.run(Size::new(600.0, 800.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("menu", |ui| {
            ui.menu("Actions", &[glassmere_core::MenuItem::new("Copy")], |_| ())
        });
    });
    let update = tree(&context, "Menu", 1.0);
    let id = NodeId(context.find(&["menu"]).unwrap().0);
    let node = &update.nodes.iter().find(|(key, _)| *key == id).unwrap().1;
    assert_eq!(node.label(), Some("Actions"));
}

/// A language with a text for every key: the key in brackets.
struct Keys;

impl glassmere_core::Messages for Keys {
    fn locale(&self) -> &str {
        "xx"
    }

    fn text(&self, key: &str, _: &[(&str, glassmere_core::MessageArg)]) -> Option<String> {
        Some(format!("[{key}]"))
    }
}

#[test]
fn the_pick_up_action_is_described_in_the_installed_language() {
    let mut context = Context::new();
    let view = |context: &mut Context| {
        context.run(Size::new(600.0, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("card", |ui| {
                ui.drag_source(
                    Style::default(),
                    glassmere_core::DragSourceBuilder::new(
                        "Card",
                        glassmere_core::DragPayload::Item {
                            domain: "card".into(),
                            id: ItemId(1),
                        },
                    ),
                    |ui| ui.label("Card"),
                );
            });
        });
    };
    let description = |context: &Context| {
        let update = tree(context, "Cards", 1.0);
        let id = NodeId(context.find(&["card"]).unwrap().0);
        let actions = node_in(&update, id).custom_actions().to_vec();
        assert_eq!(actions.len(), 1);
        actions[0].description.to_string()
    };
    view(&mut context);
    assert_eq!(description(&context), "Pick up");
    context.set_messages(Some(Box::new(Keys)));
    view(&mut context);
    assert_eq!(description(&context), "[glassmere-drag-pick-up]");
}

#[test]
fn a_custom_widget_exposes_its_toggled_selected_and_expanded_state() {
    use glassmere_core::{CustomWidget, Role as CoreRole, Semantics, Style};
    let mut context = Context::new();
    let widget = |role, checked, selected, expanded| CustomWidget {
        size: Size::new(40.0, 20.0),
        semantics: Semantics {
            role,
            label: "pill".into(),
            focusable: true,
            checked,
            selected,
            expanded,
            ..Semantics::default()
        },
        ..CustomWidget::default()
    };
    let view = |ui: &mut glassmere_core::Ui<'_>| {
        ui.keyed("box", |ui| {
            ui.custom(
                Style::default(),
                widget(CoreRole::Checkbox, Some(true), None, None),
                (),
            )
        });
        ui.keyed("tab", |ui| {
            ui.custom(
                Style::default(),
                widget(CoreRole::Tab, None, Some(true), None),
                (),
            )
        });
        ui.keyed("menu", |ui| {
            ui.custom(
                Style::default(),
                widget(CoreRole::MenuButton, None, None, Some(true)),
                (),
            )
        });
    };
    context.run(Size::new(300.0, 200.0), &mut MonospaceMeasurer, view);
    let update = tree(&context, "Custom", 1.0);
    let node = |key: &str| {
        let id = context.find(&[key]).unwrap();
        &update
            .nodes
            .iter()
            .find(|(node, _)| node.0 == id.0)
            .unwrap()
            .1
    };
    assert_eq!(node("box").toggled(), Some(accesskit::Toggled::True));
    assert_eq!(node("tab").is_selected(), Some(true));
    assert_eq!(node("menu").is_expanded(), Some(true));
}

#[test]
fn controls_expose_values_actions_and_unclipped_popup_focus() {
    let mut context = Context::new();
    // The values are what the view shows; nothing in this test sends a message.
    let view = |ui: &mut glassmere_core::Ui<'_>| {
        ui.keyed("input", |ui| ui.text_input("Name", "Name", |_| ()));
        ui.keyed("check", |ui| ui.checkbox("Check", false, |_| ()));
        ui.keyed("radio", |ui| ui.radio("Radio", 0, 0, |_| ()));
        ui.keyed("slider", |ui| {
            ui.slider("Volume", 50.0, 0.0..=100.0, 5.0, |_| ())
        });
        ui.keyed("combo", |ui| {
            ui.combo_box("Theme", 0, &["Dark", "Light"], |_| ())
        });
        ui.enabled(false, |ui| {
            ui.keyed("disabled", |ui| ui.text_input("Disabled", "", |_| ()));
        });
    };
    context.run(Size::new(600.0, 800.0), &mut MonospaceMeasurer, view);
    let get = |context: &Context, key: &str| context.find(&[key]).unwrap();
    let update = tree(&context, "Controls", 1.0);
    let node = |key| {
        &update
            .nodes
            .iter()
            .find(|(id, _)| id.0 == get(&context, key).0)
            .unwrap()
            .1
    };
    assert_eq!(node("input").role(), Role::TextInput);
    assert_eq!(node("input").value(), Some("Name"));
    assert!(node("input").supports_action(Action::SetValue));
    assert!(!node("disabled").supports_action(Action::SetValue));
    assert_eq!(node("check").role(), Role::CheckBox);
    assert_eq!(node("check").toggled(), Some(accesskit::Toggled::False));
    assert_eq!(node("radio").toggled(), Some(accesskit::Toggled::True));
    assert_eq!(node("slider").numeric_value(), Some(50.0));
    assert_eq!(node("slider").numeric_value_step(), Some(5.0));
    let owner = get(&context, "combo");
    assert!(action(
        &mut context,
        ActionRequest {
            action: Action::Expand,
            target_tree: TreeId::ROOT,
            target_node: NodeId(owner.0),
            data: None
        },
        1.0
    ));
    context.run(Size::new(600.0, 800.0), &mut MonospaceMeasurer, view);
    let panel = context.find(&["combo", "$popup"]).unwrap();
    let choice = context.find(&["combo", "$popup", "0"]).unwrap();
    let update = tree(&context, "Controls", 1.0);
    let node = |id| &update.nodes.iter().find(|(key, _)| key.0 == id).unwrap().1;
    assert!(node(context.root().0).children().contains(&NodeId(panel.0)));
    assert!(!node(owner.0).children().contains(&NodeId(panel.0)));
    assert_eq!(node(owner.0).active_descendant(), Some(NodeId(choice.0)));
    assert_eq!(update.focus, NodeId(choice.0));
    assert_eq!(node(choice.0).role(), Role::ListBoxOption);
    assert_eq!(node(choice.0).is_selected(), Some(true));
}

#[test]
fn the_focus_is_on_the_lit_row_of_an_open_context_menu() {
    let mut context = Context::new();
    let run = |context: &mut Context| {
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("area", |ui| {
                let items = [MenuItem::new("Copy"), MenuItem::new("Paste")];
                ui.context_menu(
                    &items,
                    Style::default(),
                    |_| (),
                    |ui| {
                        ui.keyed("inner", |ui| ui.button("Inner"));
                    },
                );
            });
        });
        tree(context, "Menu", 1.0).focus
    };
    let press = |context: &mut Context, key| {
        context.event(Event::KeyDown {
            key,
            modifiers: Modifiers::default(),
            repeat: false,
        });
    };
    run(&mut context);
    let inner = context.find(&["area", "inner"]).unwrap();
    context.action(inner, CoreAction::Focus);
    press(&mut context, Key::ContextMenu);
    for row in ["0", "1"] {
        let focus = run(&mut context);
        let row = context.find(&["area", "$popup", row]).unwrap();
        assert_eq!(focus, NodeId(row.0));
        press(&mut context, Key::ArrowDown);
    }
    press(&mut context, Key::Escape);
    assert_eq!(run(&mut context), NodeId(inner.0));
}

/// The place of a node as the platform adapters read it: its position, counted
/// from zero, and the number of items of the nearest node around it that has one.
fn place(update: &TreeUpdate, id: CoreNodeId) -> (Option<usize>, Option<usize>) {
    let mut inner = NodeId(id.0);
    let position = node_in(update, inner).position_in_set();
    while let Some((id, node)) = (update.nodes.iter()).find(|(_, n)| n.children().contains(&inner))
    {
        if node.size_of_set().is_some() {
            return (position, node.size_of_set());
        }
        inner = *id;
    }
    (position, None)
}

#[test]
fn an_item_has_its_place_and_what_holds_it_the_number_of_items() {
    let labels: Vec<String> = (0..300).map(|index| format!("Item {index}")).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let mut items: Vec<MenuItem> = labels.iter().map(|label| MenuItem::new(*label)).collect();
    items[2].checked = Some(true);
    let row = |id| TreeItem::new(ItemId(id), format!("Row {id}"));
    let model = TreeModel::new((0..50).map(row).collect()).unwrap();
    let mut context = Context::new();
    let run = |context: &mut Context| {
        context.run(Size::new(400.0, 600.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("menu", |ui| ui.menu("Menu", &items, |_| ()));
            ui.keyed("list", |ui| ui.combo_box("List", 0, &labels, |_| ()));
            ui.keyed("short menu", |ui| ui.menu("Menu", &items[..5], |_| ()));
            ui.keyed("short list", |ui| {
                ui.combo_box("List", 0, &labels[..5], |_| ())
            });
            ui.keyed("tabs", |ui| {
                let tabs = ["One", "Two", "Three"].map(Tab::closable);
                ui.tabs(0, &tabs, |_| (), |_, _| {});
            });
            ui.keyed("rows", |ui| {
                let options = VirtualListOptions::default();
                ui.virtual_list(&model, &ListState::default(), options, |_| ());
            });
        });
        tree(context, "Items", 1.0)
    };
    run(&mut context);
    for (path, role, total) in [
        (["tabs", "$strip", "1"].as_slice(), Role::Tab, 3),
        (&["rows", "item-1"], Role::ListBoxOption, 50),
        (&["menu", "$popup", "1"], Role::MenuItem, 300),
        (&["menu", "$popup", "2"], Role::MenuItemCheckBox, 300),
        (&["list", "$popup", "1"], Role::ListBoxOption, 300),
        (&["short menu", "$popup", "1"], Role::MenuItem, 5),
        (&["short list", "$popup", "1"], Role::ListBoxOption, 5),
    ] {
        if path[1] == "$popup" {
            context.action(context.find(&path[..1]).unwrap(), CoreAction::Expand);
        }
        let update = run(&mut context);
        let id = context.find(path).unwrap();
        assert_eq!(node_in(&update, NodeId(id.0)).role(), role, "{path:?}");
        let index = path[path.len() - 1].trim_start_matches("item-");
        let index: usize = index.parse().unwrap();
        assert_eq!(place(&update, id), (Some(index), Some(total)), "{path:?}");
    }
}

#[test]
fn progress_bars_and_spinners_are_progress_indicators_with_a_value_only_when_it_is_known() {
    let mut context = Context::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("known", |ui| ui.progress("Upload", Some(0.4)));
        ui.keyed("unknown", |ui| ui.progress("Sync", None));
        ui.keyed("spinner", |ui| ui.spinner("Loading"));
    });
    let update = tree(&context, "Progress", 1.0);
    let node = |key: &str| node_in(&update, NodeId(context.find(&[key]).unwrap().0));
    assert_eq!(node("known").role(), Role::ProgressIndicator);
    assert!(!node("known").is_busy());
    assert_eq!(node("known").label(), Some("Upload"));
    assert_eq!(node("known").numeric_value(), Some(40.0));
    assert_eq!(node("known").max_numeric_value(), Some(100.0));
    assert_eq!(node("known").value(), Some("40%"));
    assert!(!node("known").supports_action(Action::SetValue));
    assert_eq!(node("unknown").role(), Role::ProgressIndicator);
    assert!(node("unknown").is_busy());
    assert_eq!(node("unknown").numeric_value(), None);
    assert_eq!(node("spinner").role(), Role::ProgressIndicator);
    assert!(node("spinner").is_busy());
    assert_eq!(node("spinner").label(), Some("Loading"));
    assert_eq!(node("spinner").numeric_value(), None);
    assert_eq!(node("spinner").value(), None);
}

#[test]
fn a_switch_is_announced_as_a_switch_that_reports_whether_it_is_on_and_can_be_clicked() {
    let mut context = Context::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("off", |ui| ui.switch("Wi-Fi", false, |_| ()));
        ui.keyed("on", |ui| ui.switch("Bluetooth", true, |_| ()));
        ui.enabled(false, |ui| {
            ui.keyed("locked", |ui| ui.switch("Locked", true, |_| ()));
        });
    });
    let update = tree(&context, "Switch", 1.0);
    let node = |key: &str| node_in(&update, NodeId(context.find(&[key]).unwrap().0));
    assert_eq!(node("off").role(), Role::Switch);
    assert_eq!(node("on").role(), Role::Switch);
    assert_eq!(node("off").label(), Some("Wi-Fi"));
    assert_eq!(node("off").toggled(), Some(accesskit::Toggled::False));
    assert_eq!(node("on").toggled(), Some(accesskit::Toggled::True));
    assert!(node("off").supports_action(Action::Click));
    assert!(node("off").supports_action(Action::Focus));
    assert!(node("locked").is_disabled());
    assert!(!node("locked").supports_action(Action::Click));
}

#[test]
fn a_disabled_text_field_is_not_editable() {
    let document = TextDocument::from_text("text");
    let mut context = Context::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("open", |ui| ui.text_input("Name", "", |_| ()));
        ui.enabled(false, |ui| {
            ui.keyed("off", |ui| ui.text_input("Unavailable", "", |_| ()));
            ui.keyed("area", |ui| {
                ui.text_area(&document, CodeEditorOptions::default(), |_| ());
            });
        });
    });
    let update = tree(&context, "Fields", 1.0);
    let node = |key: &str| node_in(&update, NodeId(context.find(&[key]).unwrap().0));
    assert!(!node("open").is_read_only());
    assert!(node("off").is_disabled());
    assert!(node("off").is_read_only());
    assert!(node("area").is_read_only());
}

#[test]
fn a_command_buttons_shortcut_is_its_keyboard_shortcut_and_not_its_name() {
    let mut context = Context::new();
    let save = glassmere_core::Command::new("Save", Some(glassmere_core::Shortcut::primary('s')));
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("save", |ui| ui.command_button(&save, ()));
    });
    let update = tree(&context, "Commands", 1.0);
    let node = node_in(&update, NodeId(context.find(&["save"]).unwrap().0));
    let shortcut = glassmere_core::Shortcut::primary('s').describe();
    assert_eq!(node.label(), Some("Save"));
    assert_eq!(node.keyboard_shortcut(), Some(shortcut.as_str()));
    assert_eq!(node.description(), Some(shortcut.as_str()));
}

#[test]
fn a_button_with_content_is_one_node_with_the_shortcut_and_no_children() {
    let mut context = Context::new();
    let save = glassmere_core::Command::new("Save", Some(glassmere_core::Shortcut::primary('s')));
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("save", |ui| {
            ui.button_with(glassmere_core::Button::new("").command(&save), |ui| {
                ui.label("Save");
                ui.label("Ctrl+S");
            });
        });
    });
    let update = tree(&context, "Commands", 1.0);
    let node = node_in(&update, NodeId(context.find(&["save"]).unwrap().0));
    let shortcut = glassmere_core::Shortcut::primary('s').describe();
    assert_eq!(node.role(), Role::Button);
    assert_eq!(node.label(), Some("Save"));
    assert_eq!(node.keyboard_shortcut(), Some(shortcut.as_str()));
    assert!(node.children().is_empty(), "the content is presentational");
    let named = |label| {
        update
            .nodes
            .iter()
            .filter(move |(_, node)| node.label() == Some(label))
    };
    assert_eq!((named("Save").count(), named("Ctrl+S").count()), (1, 0));
}

/// No platform knows a selected button: Windows leaves the state out, and
/// screen readers say "pressed" of a button that is toggled.
#[test]
fn a_selected_button_is_told_as_pressed() {
    for on in [false, true] {
        let mut context = Context::new();
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("grid", |ui| ui.button(Button::new("Grid").selected(on)));
            ui.keyed("own", |ui| {
                let semantics = glassmere_core::Semantics {
                    role: glassmere_core::Role::Button,
                    label: "Own".into(),
                    selected: Some(on),
                    ..glassmere_core::Semantics::default()
                };
                ui.widget(
                    Style::default(),
                    WidgetBuilder::new(move |_: &WidgetInput| glassmere_core::CustomWidget {
                        size: Size::new(20.0, 20.0),
                        semantics: semantics.clone(),
                        ..glassmere_core::CustomWidget::default()
                    }),
                );
            });
            ui.keyed("other", |ui| ui.button("Other"));
        });
        let update = tree(&context, "Buttons", 1.0);
        let node = |key: &str| node_in(&update, NodeId(context.find(&[key]).unwrap().0));
        let toggled = if on {
            accesskit::Toggled::True
        } else {
            accesskit::Toggled::False
        };
        for key in ["grid", "own"] {
            assert_eq!(node(key).role(), Role::Button, "{key}");
            assert_eq!(node(key).toggled(), Some(toggled), "{key}");
            assert_eq!(node(key).is_selected(), None, "{key}");
        }
        assert_eq!(node("other").toggled(), None);
    }
}

/// The platform library panics at a focus it has no node for.
#[test]
fn a_focus_that_is_not_reported_is_given_to_the_window() {
    let mut context = Context::new();
    context.set_misuse_panics(false);
    context.run(Size::new(600.0, 200.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("outer", |ui| {
            ui.button_with(Button::new("Outer"), |ui| {
                ui.keyed("inner", |ui| ui.button("Inner"));
            });
        });
    });
    let inner = context.find(&["outer", "inner"]).unwrap();
    context.action(inner, glassmere_core::Action::Focus);
    assert_eq!(context.focused(), Some(inner));
    let update = tree(&context, "Window", 1.0);
    assert_eq!(update.focus, NodeId(context.root().0));
}

#[test]
fn a_collapsible_header_reports_and_takes_expand_and_collapse() {
    use std::cell::Cell;
    let open = Cell::new(false);
    let mut context = Context::new();
    let declare = |context: &mut Context| {
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("section", |ui| {
                ui.collapsible("Advanced", open.get(), |_| (), |ui| ui.label("Inside"));
            });
        });
    };
    declare(&mut context);
    let header = context.find(&["section", "$header"]).unwrap();
    let request = |action| ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: NodeId(header.0),
        data: None,
    };
    let update = tree(&context, "Section", 1.0);
    let node = node_in(&update, NodeId(header.0));
    assert_eq!(node.role(), Role::Button);
    assert_eq!(node.label(), Some("Advanced"));
    assert_eq!(node.is_expanded(), Some(false));
    assert!(node.supports_action(Action::Expand));
    assert!(!node.supports_action(Action::Collapse));
    assert!(node.supports_action(Action::Click));

    // The application is what opens it; the request only asks.
    assert!(action(&mut context, request(Action::Expand), 1.0));
    open.set(true);
    declare(&mut context);
    let update = tree(&context, "Section", 1.0);
    let node = node_in(&update, NodeId(header.0));
    assert_eq!(node.is_expanded(), Some(true));
    assert!(node.supports_action(Action::Collapse));
    assert!(action(&mut context, request(Action::Collapse), 1.0));
    assert!(!action(&mut context, request(Action::Expand), 1.0));
}

#[test]
fn a_read_only_text_area_is_read_only_and_a_custom_progress_bar_can_be_busy() {
    use glassmere_core::{CustomWidget, Role as CoreRole, Semantics};
    let document = TextDocument::from_text("text");
    let mut context = Context::new();
    context.run(Size::new(600.0, 400.0), &mut MonospaceMeasurer, |ui| {
        for (key, read_only) in [("locked", true), ("open", false)] {
            ui.keyed(key, |ui| {
                ui.text_area(
                    &document,
                    CodeEditorOptions {
                        read_only,
                        ..CodeEditorOptions::default()
                    },
                    |_| (),
                );
            });
        }
        ui.keyed("custom", |ui| {
            ui.custom(
                Style::default(),
                CustomWidget {
                    size: Size::new(40.0, 20.0),
                    semantics: Semantics {
                        role: CoreRole::ProgressBar,
                        label: "Sync".into(),
                        busy: true,
                        ..Semantics::default()
                    },
                    ..CustomWidget::default()
                },
                (),
            )
        });
    });
    let update = tree(&context, "Read only", 1.0);
    let node = |key: &str| node_in(&update, NodeId(context.find(&[key]).unwrap().0));
    assert!(node("locked").is_read_only());
    assert!(!node("open").is_read_only());
    assert_eq!(node("custom").role(), Role::ProgressIndicator);
    assert!(node("custom").is_busy());
}

#[test]
fn a_text_fields_placeholder_is_a_hint_beside_its_name() {
    let mut context = Context::new();
    context.run(Size::new(400.0, 200.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("hinted", |ui| {
            ui.text_input(
                TextInput::new("Search").placeholder("Type to filter"),
                "",
                |_| (),
            )
        });
        ui.keyed("plain", |ui| ui.text_input("Name", "", |_| ()));
    });
    let update = tree(&context, "Placeholder", 1.0);
    let node = |key: &str| node_in(&update, NodeId(context.find(&[key]).unwrap().0));
    assert_eq!(node("hinted").label(), Some("Search"));
    assert_eq!(node("hinted").placeholder(), Some("Type to filter"));
    assert_eq!(node("plain").placeholder(), None);
}

#[test]
fn a_link_is_a_link_that_can_be_clicked_until_it_is_disabled() {
    let mut context = Context::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("docs", |ui| ui.link("Documentation"));
        ui.keyed("locked", |ui| ui.link(Link::new("Locked").enabled(false)));
    });
    let update = tree(&context, "Links", 1.0);
    let docs = context.find(&["docs"]).unwrap();
    let node = node_in(&update, NodeId(docs.0));
    assert_eq!(node.role(), Role::Link);
    assert_eq!(node.label(), Some("Documentation"));
    assert!(node.supports_action(Action::Click));
    assert!(node.supports_action(Action::Focus));
    let locked = context.find(&["locked"]).unwrap();
    let node = node_in(&update, NodeId(locked.0));
    assert_eq!(node.role(), Role::Link);
    assert!(node.is_disabled());
    assert!(!node.supports_action(Action::Click));
}

#[test]
fn a_range_slider_reports_two_sliders_that_each_report_their_own_value() {
    let mut context = Context::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("price", |ui| {
            ui.range_slider("Price", 20.0..=80.0, 0.0..=100.0, 10.0, |_| ());
        });
    });
    let update = tree(&context, "Prices", 1.0);
    for (path, label, value, min, max) in [
        ("$minimum", "Price minimum", 20.0, 0.0, 80.0),
        ("$maximum", "Price maximum", 80.0, 20.0, 100.0),
    ] {
        let thumb = context.find(&["price", path]).unwrap();
        let node = node_in(&update, NodeId(thumb.0));
        assert_eq!(node.role(), Role::Slider);
        assert_eq!(node.label(), Some(label));
        assert_eq!(node.numeric_value(), Some(value));
        assert_eq!(node.min_numeric_value(), Some(min));
        assert_eq!(node.max_numeric_value(), Some(max));
        assert_eq!(node.numeric_value_step(), Some(10.0));
        assert!(node.supports_action(Action::Increment));
        assert!(node.supports_action(Action::Focus));
    }
}

#[test]
fn a_selectable_label_is_read_as_text_and_can_take_focus() {
    let mut context = Context::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("id", |ui| ui.label(Label::new("Order 4711").selectable()));
        ui.keyed("plain", |ui| ui.label("Order 4712"));
    });
    let update = tree(&context, "Labels", 1.0);
    let id = context.find(&["id"]).unwrap();
    let node = node_in(&update, NodeId(id.0));
    assert_eq!(node.role(), Role::Label);
    assert_eq!(node.value(), Some("Order 4711"));
    assert!(node.supports_action(Action::Focus));
    let plain = context.find(&["plain"]).unwrap();
    let node = node_in(&update, NodeId(plain.0));
    assert!(!node.supports_action(Action::Focus));
}

#[test]
fn a_view_that_overflows_sideways_reports_and_takes_horizontal_scrolling() {
    let mut context = Context::new();
    context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, |ui| {
        let sized = |width: f32, height: f32| Style {
            width: Length::Px(width),
            height: Length::Px(height),
            ..Style::default()
        };
        ui.keyed("strip", |ui| {
            ui.scroll(sized(100.0, 60.0), |ui| {
                ui.keyed("wide", |ui| {
                    ui.button(Button::new("Wide").enabled(true).style(sized(400.0, 30.0)))
                });
            });
        });
        ui.keyed("plain", |ui| {
            ui.scroll(sized(100.0, 60.0), |ui| {
                ui.keyed("fits", |ui| ui.button("Fits"));
            });
        });
    });
    let strip = context.find(&["strip"]).unwrap();
    let plain = context.find(&["plain"]).unwrap();
    let update = tree(&context, "Test window", 2.0);
    let node = |id: CoreNodeId| {
        &update
            .nodes
            .iter()
            .find(|(key, _)| key.0 == id.0)
            .unwrap()
            .1
    };
    assert_eq!(node(strip).scroll_x_max(), Some(600.0));
    assert!(node(strip).supports_action(Action::ScrollRight));
    assert_eq!(node(plain).scroll_x_max(), None);
    assert!(!node(plain).supports_action(Action::ScrollRight));
    let request = |action, data| ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: NodeId(strip.0),
        data,
    };
    let item = Some(ActionData::ScrollUnit(ScrollUnit::Item));
    assert!(action(
        &mut context,
        request(Action::ScrollRight, item.clone()),
        2.0
    ));
    assert_eq!(context.node(strip).unwrap().scroll.unwrap().offset_x, 40.0);
    assert!(action(&mut context, request(Action::ScrollLeft, item), 2.0));
    let point = ActionData::SetScrollOffset(accesskit::Point::new(100.0, 0.0));
    // A move that is only sideways counts as one.
    assert!(action(
        &mut context,
        request(Action::SetScrollOffset, Some(point)),
        2.0
    ));
    assert_eq!(context.node(strip).unwrap().scroll.unwrap().offset_x, 50.0);
}

#[test]
fn a_tab_strip_clips_the_tabs_it_has_scrolled_out_of_view() {
    let mut context = Context::new();
    context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, |ui| {
        let tabs: Vec<_> = (0..20)
            .map(|n| glassmere_core::Tab::new(format!("Tab {n}")))
            .collect();
        ui.keyed("tabs", |ui| {
            ui.tabs(0, &tabs, |_| (), |ui, _| ui.label("panel"));
        });
    });
    let strip = context.find(&["tabs", "$strip"]).unwrap();
    let last = context.find(&["tabs", "$strip", "19"]).unwrap();
    assert!(context.node(last).unwrap().bounds.x > 200.0);
    let update = tree(&context, "Test window", 1.0);
    let node = |id: CoreNodeId| {
        &update
            .nodes
            .iter()
            .find(|(key, _)| key.0 == id.0)
            .unwrap()
            .1
    };
    assert_eq!(node(strip).role(), Role::TabList);
    assert!(node(strip).clips_children());
}

#[test]
fn maps_disabled_state_scaled_bounds_scroll_extents_and_scroll_actions() {
    // Two buttons in a scroll view too short for them, one disabled.
    let view = |ui: &mut glassmere_core::Ui<'_>| {
        ui.keyed("list", |ui| {
            ui.scroll(
                Style {
                    height: Length::Px(60.0),
                    ..Style::default()
                },
                |ui| {
                    ui.keyed("disabled", |ui| {
                        ui.button(
                            Button::new("Disabled")
                                .enabled(false)
                                .style(Style::button()),
                        )
                    });
                    ui.keyed("active", |ui| ui.button("Active"));
                },
            );
        });
    };
    let mut context = Context::new();
    context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, view);
    let disabled = context.find(&["list", "disabled"]).unwrap();
    let active = context.find(&["list", "active"]).unwrap();
    let list = context.find(&["list"]).unwrap();
    let update = tree(&context, "Test window", 2.0);
    let node = |id: CoreNodeId| {
        &update
            .nodes
            .iter()
            .find(|(key, _)| key.0 == id.0)
            .unwrap()
            .1
    };
    assert_eq!(node(context.root()).role(), Role::Window);
    assert!(node(disabled).is_disabled());
    assert!(!node(disabled).supports_action(Action::Click));
    assert!(node(active).supports_action(Action::Click));
    assert_eq!(
        node(active).bounds().unwrap().y0,
        f64::from(context.node(active).unwrap().bounds.y) * 2.0
    );
    // The offset and the extent are in physical pixels, like the bounds.
    let scroll = context.node(list).unwrap().scroll.unwrap();
    assert!(scroll.maximum > 0.0);
    assert_eq!(node(list).scroll_y(), Some(f64::from(scroll.offset) * 2.0));
    assert_eq!(node(list).scroll_y_min(), Some(0.0));
    assert_eq!(
        node(list).scroll_y_max(),
        Some(f64::from(scroll.maximum) * 2.0)
    );
    assert!(action(
        &mut context,
        ActionRequest {
            action: Action::SetScrollOffset,
            target_tree: TreeId::ROOT,
            target_node: NodeId(list.0),
            data: Some(ActionData::SetScrollOffset(accesskit::Point::new(
                0.0, 20.0
            ))),
        },
        2.0
    ));
    assert_eq!(context.node(list).unwrap().scroll.unwrap().offset, 10.0);
    context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, view);
    assert_eq!(
        tree(&context, "Test window", 2.0)
            .nodes
            .iter()
            .find(|(key, _)| key.0 == list.0)
            .unwrap()
            .1
            .scroll_y(),
        Some(20.0)
    );
    assert!(action(
        &mut context,
        ActionRequest {
            action: Action::Focus,
            target_tree: TreeId::ROOT,
            target_node: NodeId(active.0),
            data: None,
        },
        2.0
    ));
    assert_eq!(tree(&context, "Test window", 2.0).focus, NodeId(active.0));
}

#[test]
fn a_calendar_is_a_grid_of_named_cells_that_can_be_clicked() {
    let mut context = Context::new();
    let view = |ui: &mut glassmere_core::Ui<'_>| {
        ui.keyed("calendar", |ui| {
            ui.calendar("Departure", Date::new(2026, 9, 21), |_| ())
        });
    };
    context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, view);
    let grid = context.find(&["calendar", "$grid"]).unwrap();
    let day = context.find(&["calendar", "$grid", "w1", "d2"]).unwrap();
    let weekday = context
        .find(&["calendar", "$grid", "$weekdays", "c2"])
        .unwrap();
    context.action(grid, CoreAction::Focus);
    context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, view);
    let update = tree(&context, "Calendar", 1.0);
    let node = |id: CoreNodeId| node_in(&update, NodeId(id.0));
    assert_eq!(node(grid).role(), Role::Grid);
    assert_eq!(node(grid).label(), Some("Departure"));
    assert_eq!(
        (node(grid).row_count(), node(grid).column_count()),
        (Some(7), Some(7))
    );
    assert_eq!(node(weekday).role(), Role::ColumnHeader);
    assert_eq!(node(weekday).label(), Some("Wednesday"));
    // Windows tells of a selected cell only for this role.
    assert_eq!(node(day).role(), Role::GridCell);
    assert_eq!(node(day).label(), Some("2026-09-09"));
    assert_eq!(
        (node(day).row_index(), node(day).column_index()),
        (Some(2), Some(2))
    );
    assert_eq!(node(day).is_selected(), Some(false));
    assert!(node(day).supports_action(Action::Click));
    // The selected day, 21 September, is in the third week after the first.
    let selected = context.find(&["calendar", "$grid", "w3", "d0"]).unwrap();
    assert_eq!(node(selected).label(), Some("2026-09-21"));
    assert_eq!(node(selected).is_selected(), Some(true));
    // The keys act on the day the grid names as its active descendant,
    // which is where assistive technology puts the focus.
    assert_eq!(update.focus, NodeId(selected.0));
    assert_eq!(node(grid).active_descendant(), Some(NodeId(selected.0)));
    // Clicking a day is the platform choosing it.
    assert!(action(
        &mut context,
        ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: NodeId(day.0),
            data: None
        },
        1.0
    ));
}

#[test]
fn an_open_date_picker_puts_the_focus_on_the_day_under_its_cursor() {
    let mut context = Context::new();
    let view = |ui: &mut glassmere_core::Ui<'_>| {
        ui.keyed("picker", |ui| {
            ui.date_picker("Departure", Date::new(2026, 9, 21), |_| ())
        });
    };
    context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, view);
    let picker = context.find(&["picker"]).unwrap();
    context.action(picker, CoreAction::Focus);
    let update = tree(&context, "Picker", 1.0);
    let node = node_in(&update, NodeId(picker.0));
    assert_eq!(node.role(), Role::ComboBox);
    assert_eq!(node.value(), Some("2026-09-21"));
    assert_eq!(node.is_expanded(), Some(false));
    assert_eq!(update.focus, NodeId(picker.0));
    assert!(action(
        &mut context,
        ActionRequest {
            action: Action::Expand,
            target_tree: TreeId::ROOT,
            target_node: NodeId(picker.0),
            data: None
        },
        1.0
    ));
    context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, view);
    let panel = context.find(&["picker", "$popup"]).unwrap();
    let selected = context
        .find(&["picker", "$popup", "$grid", "w3", "d0"])
        .unwrap();
    let update = tree(&context, "Picker", 1.0);
    let node = |id: CoreNodeId| node_in(&update, NodeId(id.0));
    assert_eq!(node(picker).is_expanded(), Some(true));
    assert_eq!(node(picker).active_descendant(), Some(NodeId(selected.0)));
    assert_eq!(update.focus, NodeId(selected.0));
    assert_eq!(node(selected).label(), Some("2026-09-21"));
    assert_eq!(node(selected).is_selected(), Some(true));
    // The popup is a dialog of the window, not of the field's box.
    assert_eq!(node(panel).role(), Role::Dialog);
    assert!(node(context.root()).children().contains(&NodeId(panel.0)));
}

#[test]
fn text_runs_of_editors_and_lines_far_along_still_have_ids_of_their_own() {
    let id = |owner: u64, paragraph: usize, wrap: usize, piece: usize| {
        run_id(CoreNodeId(owner), paragraph, wrap, piece).0
    };
    let ids = [
        id(1, 0, 0, 0),
        id((1 << 24) - 1, 0, 0, 0),
        id(1 << 24, 0, 0, 0),
        id((1 << 24) + 1, 0, 0, 0),
        id(1 << 40, 0, 0, 0),
        id(1, (1 << 22) - 1, 0, 0),
        id(1, 1 << 22, 0, 0),
        id(1, (1 << 22) + 1, 0, 0),
        id(1, 0, 512, 0),
        id(1, 0, 513, 0),
        id(1, 0, 0, 256),
        id(1, 0, 0, 257),
        // The same number as a paragraph, as a wrapped line and as a piece.
        id(1, 1, 0, 0),
        id(1, 0, 1, 0),
        id(1, 0, 0, 1),
        id(1, 2, 1, 0),
        id(1, 1, 2, 0),
        id(1, 0, 1, 2),
    ];
    let distinct: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(distinct.len(), ids.len());
    assert!(ids.iter().all(|id| id & RUN_ID != 0), "no node has one");
}

/// Some node of a window, for a test to give the role and states it needs.
fn a_snapshot(context: &Context) -> NodeSnapshot {
    let root = context.root();
    context
        .snapshots()
        .into_iter()
        .find(|snapshot| snapshot.id != root)
        .unwrap()
}

#[test]
fn every_role_is_announced_as_the_platform_role_that_means_it() {
    let mut context = Context::new();
    run_fields(&mut context, "x");
    let root = context.root();
    let mut snapshot = a_snapshot(&context);
    // `Role` can grow, so a new one has to be added here and in `platform_role`.
    let roles = [
        (CoreRole::Group, Role::GenericContainer),
        (CoreRole::Label, Role::Label),
        (CoreRole::Button, Role::Button),
        (CoreRole::MenuButton, Role::Button),
        (CoreRole::Link, Role::Link),
        (CoreRole::ScrollView, Role::ScrollView),
        (CoreRole::TextInput, Role::TextInput),
        (CoreRole::MultilineTextInput, Role::MultilineTextInput),
        (CoreRole::PasswordInput, Role::PasswordInput),
        (CoreRole::Checkbox, Role::CheckBox),
        (CoreRole::Radio, Role::RadioButton),
        (CoreRole::Slider, Role::Slider),
        (CoreRole::ComboBox, Role::ComboBox),
        (CoreRole::Menu, Role::Menu),
        (CoreRole::ListBox, Role::ListBox),
        (CoreRole::Option, Role::ListBoxOption),
        (CoreRole::MenuItem, Role::MenuItem),
        (CoreRole::Tree, Role::Tree),
        (CoreRole::TreeItem, Role::TreeItem),
        (CoreRole::Grid, Role::Grid),
        (CoreRole::Row, Role::Row),
        (CoreRole::RowGroup, Role::RowGroup),
        (CoreRole::Cell, Role::Cell),
        (CoreRole::ColumnHeader, Role::ColumnHeader),
        (CoreRole::Dialog, Role::Dialog),
        (CoreRole::TabList, Role::TabList),
        (CoreRole::Tab, Role::Tab),
        (CoreRole::TabPanel, Role::TabPanel),
        (CoreRole::Splitter, Role::Splitter),
        (CoreRole::Image, Role::Image),
        (CoreRole::SpinButton, Role::SpinButton),
        (CoreRole::Status, Role::Status),
        (CoreRole::Alert, Role::Alert),
        (CoreRole::Toolbar, Role::Toolbar),
        (CoreRole::StatusBar, Role::Status),
        (CoreRole::ProgressBar, Role::ProgressIndicator),
    ];
    for (core, platform) in roles {
        snapshot.semantics.role = core;
        assert_eq!(platform_role(&snapshot, root), platform, "{core:?}");
    }
    // A check box is a switch when it says so, and a menu item that is on or
    // off is a check item.
    snapshot.semantics.role = CoreRole::Checkbox;
    snapshot.semantics.switch = true;
    assert_eq!(platform_role(&snapshot, root), Role::Switch);
    snapshot.semantics.role = CoreRole::MenuItem;
    snapshot.checked = Some(false);
    assert_eq!(platform_role(&snapshot, root), Role::MenuItemCheckBox);
    // A cell that can be selected is one of a grid that is worked in.
    snapshot.semantics.role = CoreRole::Cell;
    snapshot.selected = Some(false);
    assert_eq!(platform_role(&snapshot, root), Role::GridCell);
    // Text that says nothing is no text.
    snapshot.semantics.role = CoreRole::Label;
    snapshot.semantics.label = String::new();
    assert_eq!(platform_role(&snapshot, root), Role::GenericContainer);
    // Whatever the root says it is, it is the window.
    snapshot.id = root;
    assert_eq!(platform_role(&snapshot, root), Role::Window);
}

#[test]
fn what_a_node_announces_reaches_the_platform_node() {
    let mut context = Context::new();
    run_fields(&mut context, "x");
    let mut snapshot = a_snapshot(&context);
    let flags = |snapshot: &NodeSnapshot| {
        let mut node = Node::new(Role::Button);
        set_flags(&mut node, snapshot);
        node
    };
    let plain = flags(&snapshot);
    assert_eq!(plain.live(), None);
    assert!(!plain.is_modal() && !plain.is_required() && !plain.is_busy());
    assert_eq!(plain.invalid(), None);
    assert_eq!(plain.orientation(), None);
    snapshot.live = Some(glassmere_core::Live::Polite);
    assert_eq!(flags(&snapshot).live(), Some(accesskit::Live::Polite));
    snapshot.live = Some(glassmere_core::Live::Assertive);
    assert_eq!(flags(&snapshot).live(), Some(accesskit::Live::Assertive));
    snapshot.modal = true;
    snapshot.invalid = true;
    snapshot.required = true;
    snapshot.semantics.busy = true;
    snapshot.description = Some("Enter a date".into());
    snapshot.shortcut = Some("Ctrl+S".into());
    let node = flags(&snapshot);
    assert!(node.is_modal() && node.is_required() && node.is_busy());
    assert_eq!(node.invalid(), Some(accesskit::Invalid::True));
    assert_eq!(node.description(), Some("Enter a date"));
    assert_eq!(node.keyboard_shortcut(), Some("Ctrl+S"));
    // A button that is named by its tooltip is not described by it as well.
    let mut node = Node::new(Role::Button);
    node.set_label("Enter a date");
    set_flags(&mut node, &snapshot);
    assert_eq!(node.description(), None);
    // The divider between panes laid out side by side is a vertical bar.
    snapshot.orientation = Some(glassmere_core::Axis::Horizontal);
    assert_eq!(
        flags(&snapshot).orientation(),
        Some(accesskit::Orientation::Vertical)
    );
    snapshot.orientation = Some(glassmere_core::Axis::Vertical);
    assert_eq!(
        flags(&snapshot).orientation(),
        Some(accesskit::Orientation::Horizontal)
    );
}

/// A scroll view 60 pixels high and 100 wide, with content that is taller and
/// wider than that.
fn run_scroller(context: &mut Context) -> CoreNodeId {
    context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("scroller", |ui| {
            ui.scroll(
                Style {
                    width: Length::Px(100.0),
                    height: Length::Px(60.0),
                    ..Style::default()
                },
                |ui| {
                    ui.keyed("wide", |ui| {
                        ui.button(Button::new("Wide").style(Style {
                            width: Length::Px(400.0),
                            height: Length::Px(300.0),
                            ..Style::default()
                        }))
                    });
                },
            );
        });
    });
    context.find(&["scroller"]).unwrap()
}

fn request_for(target: CoreNodeId, action: Action, data: Option<ActionData>) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: NodeId(target.0),
        data,
    }
}

#[test]
fn scroll_requests_move_a_scroll_view_by_a_page_or_an_item() {
    let mut context = Context::new();
    let scroller = run_scroller(&mut context);
    let offsets = |context: &Context| {
        let scroll = context.node(scroller).unwrap().scroll.unwrap();
        (scroll.offset, scroll.offset_x)
    };
    let item = || Some(ActionData::ScrollUnit(ScrollUnit::Item));
    let page = || Some(ActionData::ScrollUnit(ScrollUnit::Page));
    let height = context.node(scroller).unwrap().bounds.height;
    let width = context.node(scroller).unwrap().bounds.width;
    // Down is toward the end of the content, a page is nine tenths of the
    // view, and an item is 40 pixels.
    assert!(action(
        &mut context,
        request_for(scroller, Action::ScrollDown, page()),
        1.0
    ));
    assert_eq!(offsets(&context).0, height * 0.9);
    assert!(action(
        &mut context,
        request_for(scroller, Action::ScrollDown, item()),
        1.0
    ));
    assert_eq!(offsets(&context).0, height * 0.9 + 40.0);
    assert!(action(
        &mut context,
        request_for(scroller, Action::ScrollUp, item()),
        1.0
    ));
    assert_eq!(offsets(&context).0, height * 0.9);
    assert!(action(
        &mut context,
        request_for(scroller, Action::ScrollUp, None),
        1.0
    ));
    assert_eq!(offsets(&context).0, 0.0);
    // The same across.
    assert!(action(
        &mut context,
        request_for(scroller, Action::ScrollRight, None),
        1.0
    ));
    assert_eq!(offsets(&context).1, width * 0.9);
    assert!(action(
        &mut context,
        request_for(scroller, Action::ScrollRight, item()),
        1.0
    ));
    assert_eq!(offsets(&context).1, width * 0.9 + 40.0);
    assert!(action(
        &mut context,
        request_for(scroller, Action::ScrollLeft, item()),
        1.0
    ));
    assert!(action(
        &mut context,
        request_for(scroller, Action::ScrollLeft, None),
        1.0
    ));
    assert_eq!(offsets(&context).1, 0.0);
}

#[test]
fn a_request_the_window_does_not_understand_is_refused() {
    let mut context = Context::new();
    run_fields(&mut context, "x");
    let field = context.find(&["field"]).unwrap();
    // Another tree is not ours.
    let mut elsewhere = request_for(field, Action::Focus, None);
    elsewhere.target_tree = TreeId(accesskit::Uuid::from_u128(7));
    assert!(!action(&mut context, elsewhere, 1.0));
    // A value is set with data, and the data are of the right kind.
    for data in [None, Some(ActionData::ScrollUnit(ScrollUnit::Item))] {
        assert!(!action(
            &mut context,
            request_for(field, Action::SetValue, data),
            1.0
        ));
    }
    assert!(!action(
        &mut context,
        request_for(field, Action::SetScrollOffset, None),
        1.0
    ));
    // Only the two actions a drag has are custom.
    assert!(!action(
        &mut context,
        request_for(
            field,
            Action::CustomAction,
            Some(ActionData::CustomAction(3))
        ),
        1.0
    ));
    assert!(!action(
        &mut context,
        request_for(field, Action::CustomAction, None),
        1.0
    ));
    // A node that is gone cannot be scrolled.
    let gone = CoreNodeId(u64::MAX - 1);
    assert!(!action(
        &mut context,
        request_for(gone, Action::ScrollDown, None),
        1.0
    ));
    // What the window has no use for.
    assert!(!action(
        &mut context,
        request_for(field, Action::Blur, None),
        1.0
    ));
}

#[test]
fn the_platform_can_pick_a_card_up_and_drop_it_where_it_is_accepted() {
    let mut context = Context::new();
    context.run(Size::new(600.0, 200.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("card", |ui| {
            ui.drag_source(
                Style::default(),
                glassmere_core::DragSourceBuilder::new(
                    "Card",
                    glassmere_core::DragPayload::Item {
                        domain: "card".into(),
                        id: ItemId(1),
                    },
                ),
                |ui| ui.label("Card"),
            );
        });
        ui.keyed("bin", |ui| {
            ui.drop_target(
                Style::default(),
                glassmere_core::DropTargetBuilder::new("Bin", glassmere_core::DropKind::Item)
                    .on_drop(|_| ()),
                |ui| ui.label("Bin"),
            );
        });
    });
    let card = context.find(&["card"]).unwrap();
    let bin = context.find(&["bin"]).unwrap();
    let custom = |target, id| {
        request_for(
            target,
            Action::CustomAction,
            Some(ActionData::CustomAction(id)),
        )
    };
    // Nothing is held yet, so nothing can be dropped.
    assert!(!action(&mut context, custom(bin, 2), 1.0));
    // Action 1 picks the card up, action 2 drops what is held where it is
    // accepted, and then nothing is held again.
    assert!(action(&mut context, custom(card, 1), 1.0));
    assert!(action(&mut context, custom(bin, 2), 1.0));
    assert!(!action(&mut context, custom(bin, 2), 1.0));
}

fn request(action: Action, target: CoreNodeId, data: Option<ActionData>) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: NodeId(target.0),
        data,
    }
}

#[test]
fn a_character_index_past_any_text_selects_to_its_end() {
    let mut context = Context::new();
    // Long enough to be cut into two runs, so the second starts past zero.
    let text = "a".repeat(300);
    run_fields(&mut context, &text);
    let field = context.find(&["field"]).unwrap();
    let update = tree(&context, "Fields", 1.0);
    let run = runs_in(&update, node_in(&update, NodeId(field.0)))[1].0;
    let at = |character_index| TextPosition {
        node: run,
        character_index,
    };
    let selection = TextSelection {
        anchor: at(5),
        focus: at(usize::MAX),
    };
    let data = Some(ActionData::SetTextSelection(selection));
    assert!(action(
        &mut context,
        request(Action::SetTextSelection, field, data),
        1.0
    ));
    assert_eq!(context.selected_text(), Some("a".repeat(40).as_str()));
}

#[test]
fn a_data_grid_with_columns_out_of_view_scrolls_sideways_in_both_directions() {
    use glassmere_core::{Direction, GridColumn, GridModel, GridMsg, GridState, SortDirection};

    struct Wide(Vec<GridColumn>);
    impl ListModel for Wide {
        fn len(&self) -> usize {
            5
        }
        fn item_id(&self, index: usize) -> ItemId {
            ItemId(index as u64)
        }
        fn index_of(&self, id: ItemId) -> Option<usize> {
            Some(id.0 as usize).filter(|index| *index < 5)
        }
        fn label(&self, index: usize) -> String {
            format!("row {index}")
        }
    }
    impl GridModel for Wide {
        fn columns(&self) -> &[GridColumn] {
            &self.0
        }
        fn cell(&self, row: usize, column: usize) -> String {
            format!("r{row}c{column}")
        }
        fn sort(&mut self, _: usize, _: SortDirection) -> bool {
            false
        }
    }

    for direction in [Direction::Ltr, Direction::Rtl] {
        let model = Wide(
            (0..10)
                .map(|column| GridColumn::new(format!("C{column}"), 100.0))
                .collect(),
        );
        let state = Rc::new(RefCell::new(GridState::default()));
        let mut context = Context::new();
        context.set_direction(direction);
        let declare = |context: &mut Context| {
            // Twice: the first learns the width, the second uses it.
            for _ in 0..2 {
                context.run(Size::new(900.0, 400.0), &mut MonospaceMeasurer, |ui| {
                    let sink = Rc::clone(&state);
                    let options = VirtualListOptions {
                        style: Style::default().width(Length::Px(450.0)),
                        ..VirtualListOptions::default()
                    };
                    ui.keyed("grid", |ui| {
                        ui.data_grid(&model, &state.borrow(), options, move |message: GridMsg| {
                            sink.borrow_mut().apply(&message);
                        });
                    });
                });
            }
        };
        declare(&mut context);
        let rows = NodeId(context.find(&["grid", "$rows"]).unwrap().0);
        let across = |context: &Context| {
            let update = tree(context, "Grid", 1.0);
            let node = node_in(&update, rows);
            let actions = [Action::ScrollLeft, Action::ScrollRight];
            assert!(
                actions.iter().all(|a| node.supports_action(*a)),
                "{direction:?}"
            );
            (node.scroll_x().unwrap(), node.scroll_x_max().unwrap())
        };
        let near = |a: f64, b: f64| (a - b).abs() < 0.5;
        // Ten columns of 100 in a view of 450.
        let (at, maximum) = across(&context);
        assert!(near(at, 0.0) && near(maximum, 550.0), "{at} of {maximum}");

        let to = ActionRequest {
            action: Action::SetScrollOffset,
            target_tree: TreeId::ROOT,
            target_node: rows,
            data: Some(ActionData::SetScrollOffset(accesskit::Point::new(
                200.0, 0.0,
            ))),
        };
        assert!(action(&mut context, to.clone(), 1.0), "{direction:?}");
        declare(&mut context);
        let (at, _) = across(&context);
        assert!(near(at, 200.0), "{direction:?}: {at}");
        // Where it already is: nothing to do.
        assert!(!action(&mut context, to, 1.0), "{direction:?}");
    }
}
