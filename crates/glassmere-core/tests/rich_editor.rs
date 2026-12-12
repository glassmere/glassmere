mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    App, AppDriver, Block, BlockKind, Context, EditorCommand, Effects, Event, Key, Length,
    Modifiers, MonospaceMeasurer, RichDocument, RichEditorOptions, RichOp, RichPosition, Role,
    Style, TextEdit, TextMove, Ui,
};
use glassmere_scene::{Point, Primitive, Size, TextGeometry, TextMeasurer, TextSpan, TextStyle};
use std::time::Duration;
use support::{Driven, click, labelled, on};

const ROOT: Size = Size::new(640.0, 480.0);
const ADVANCE: f32 = 16.0 * 0.6;
const LINE: f32 = 16.0 * 1.4;
const PADDING: f32 = 12.0;
/// 376 px of content hold 39 monospace characters per visual line.
const COLUMNS: usize = 39;

struct State {
    document: RichDocument,
    toolbar: bool,
    read_only: bool,
}

fn editor(state: &State, ui: &mut Ui<'_, Action<State>>) {
    ui.keyed("editor", |ui| {
        ui.rich_editor(
            &state.document,
            RichEditorOptions {
                label: "Notes".into(),
                style: Style::default()
                    .width(Length::Px(400.0))
                    .height(Length::Px(300.0))
                    .padding(PADDING),
                toolbar: state.toolbar,
                read_only: state.read_only,
                ..RichEditorOptions::default()
            },
            on(|s: &mut State, op: RichOp| s.document.apply(op)),
        );
    });
}

fn started(document: RichDocument) -> Driven<State> {
    let mut app = Driven::new(
        ROOT,
        State {
            document,
            toolbar: false,
            read_only: false,
        },
        editor,
    );
    app.frame();
    app
}

fn at(block: usize, offset: usize) -> RichPosition {
    RichPosition { block, offset }
}

fn key(context: &mut Context, key: Key, shift: bool) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
        repeat: false,
    });
    context.event(Event::KeyUp(key));
}

fn insert(context: &mut Context, text: &str) {
    context.event(Event::Text(TextEdit::Insert(text.into())));
}

/// A point in the cell at visual `(row, column)` of an editor without a
/// toolbar whose blocks are all single-line paragraphs of body text.
fn cell(row: usize, column: usize) -> Point {
    Point {
        x: PADDING + column as f32 * ADVANCE + 1.0,
        y: PADDING + row as f32 * (LINE + 10.0) + 4.0,
    }
}

#[test]
fn typing_marks_enter_and_undo_flow_through_queued_operations() {
    let mut app = started(RichDocument::new());
    assert!(!app.context.accepts_text());
    click(&mut app.context, cell(0, 0));
    assert!(app.context.accepts_text() && app.context.editor_focused());
    insert(&mut app.context, "Hello ");
    app.context.event(Event::Editor(EditorCommand::ToggleBold));
    insert(&mut app.context, "world");
    key(&mut app.context, Key::Enter, false);
    insert(&mut app.context, "next");
    assert_eq!(app.state().document.plain_text(), "");
    let stats = app.frame();
    assert!(stats.messages > 0);
    assert_eq!(app.state().document.plain_text(), "Hello world\nnext");
    let first = &app.state().document.blocks()[0];
    assert_eq!(first.runs.len(), 2);
    assert!(first.runs[1].marks.bold && first.runs[1].text == "world");
    // Bold carries over the line break until it is toggled off.
    assert!(app.state().document.blocks()[1].runs[0].marks.bold);

    // The scene has one rich block per paragraph, with a bold span.
    app.frame();
    let blocks: Vec<_> = app
        .context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::RichText { spans, .. } => Some(spans.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0][1].weight, Some(700));

    // Selecting with the keyboard and toggling italic, then undoing it.
    key(&mut app.context, Key::ArrowLeft, true);
    key(&mut app.context, Key::ArrowLeft, true);
    app.context
        .event(Event::Editor(EditorCommand::ToggleItalic));
    app.frame();
    assert!(app.state().document.blocks()[1].runs[1].marks.italic);
    app.context.event(Event::Text(TextEdit::Undo));
    app.frame();
    assert_eq!(app.state().document.blocks()[1].runs.len(), 1);

    let node = app.context.node(app.context.focused().unwrap()).unwrap();
    assert_eq!(node.semantics.role, Role::MultilineTextInput);
    assert_eq!(node.semantics.label, "Notes");
    assert_eq!(node.value.as_deref(), Some("next"));
}

#[test]
fn backspace_deletes_before_the_caret_and_delete_after_it() {
    let mut app = started(RichDocument::from_blocks(vec![Block::new(
        BlockKind::Paragraph,
        "abc",
    )]));
    click(&mut app.context, cell(0, 0));
    app.frame();
    app.state_mut().document.set_cursor(at(0, 2), false);
    app.frame();
    key(&mut app.context, Key::Backspace, false);
    app.frame();
    assert_eq!(app.state().document.plain_text(), "ac");
    assert_eq!(app.state().document.cursor(), at(0, 1));
    key(&mut app.context, Key::Delete, false);
    app.frame();
    assert_eq!(app.state().document.plain_text(), "a");
    assert_eq!(app.state().document.cursor(), at(0, 1));
}

#[test]
fn text_edits_reach_a_rich_editor_as_the_operation_they_name() {
    let mut app = started(RichDocument::from_blocks(vec![Block::new(
        BlockKind::Paragraph,
        "one two three",
    )]));
    click(&mut app.context, cell(0, 0));
    app.frame();
    let edit = |app: &mut Driven<State>, edit: TextEdit| {
        app.context.event(Event::Text(edit));
        app.frame();
    };
    let go = |app: &mut Driven<State>, direction: TextMove, select: bool, word: bool| {
        edit(
            app,
            TextEdit::Move {
                direction,
                select,
                word,
            },
        );
    };
    go(&mut app, TextMove::End, false, false);
    assert_eq!(app.state().document.cursor(), at(0, 13));
    go(&mut app, TextMove::Start, false, false);
    assert_eq!(app.state().document.cursor(), at(0, 0));
    go(&mut app, TextMove::Right, false, true);
    assert_eq!(app.state().document.cursor(), at(0, 4));
    go(&mut app, TextMove::DocumentEnd, false, false);
    assert_eq!(app.state().document.cursor(), at(0, 13));
    go(&mut app, TextMove::Left, false, true);
    assert_eq!(app.state().document.cursor(), at(0, 8));
    go(&mut app, TextMove::DocumentStart, true, false);
    assert_eq!(app.state().document.selected_text(), "one two ");

    edit(&mut app, TextEdit::SelectAll);
    assert_eq!(app.state().document.selected_text(), "one two three");
    edit(&mut app, TextEdit::Delete { word: false });
    assert_eq!(app.state().document.plain_text(), "");
    edit(&mut app, TextEdit::Undo);
    assert_eq!(app.state().document.plain_text(), "one two three");
    edit(&mut app, TextEdit::Redo);
    assert_eq!(app.state().document.plain_text(), "");
    edit(&mut app, TextEdit::Undo);
    go(&mut app, TextMove::End, false, false);
    edit(&mut app, TextEdit::Backspace { word: true });
    assert_eq!(app.state().document.plain_text(), "one two ");
    go(&mut app, TextMove::Start, false, false);
    edit(&mut app, TextEdit::Delete { word: true });
    assert_eq!(app.state().document.plain_text(), "two ");
}

#[test]
fn pasted_text_goes_into_a_rich_editor_as_typed_text_does() {
    let mut app = started(RichDocument::new());
    click(&mut app.context, cell(0, 0));
    app.context
        .event(Event::Text(TextEdit::Paste("pasted".into())));
    app.frame();
    assert_eq!(app.state().document.plain_text(), "pasted");
}

#[test]
fn a_read_only_rich_editor_says_so_to_assistive_technology() {
    let mut app = started(RichDocument::new());
    let read_only = |app: &Driven<State>| {
        let id = app.context.find(&["editor", "$area"]).unwrap();
        app.context.node(id).unwrap().semantics.read_only
    };
    assert!(!read_only(&app));
    app.state_mut().read_only = true;
    app.frame();
    assert!(read_only(&app));
}

#[test]
fn vertical_and_line_keys_follow_the_wrapped_lines_with_a_sticky_column() {
    let long = "x".repeat(COLUMNS * 2 + 10);
    let mut app = started(RichDocument::from_blocks(vec![
        Block::new(BlockKind::Paragraph, &long),
        Block::new(BlockKind::Paragraph, "short"),
        Block::new(BlockKind::Paragraph, &long),
    ]));
    click(&mut app.context, cell(0, 0));
    app.frame();
    app.state_mut().document.set_cursor(at(0, 20), false);
    app.frame();
    // Down within the paragraph: same column, next visual line.
    key(&mut app.context, Key::ArrowDown, false);
    app.frame();
    assert_eq!(app.state().document.cursor(), at(0, COLUMNS + 20));
    // End goes to the true end of the wrapped line. The same offset starts the
    // next line; the caret's affinity keeps it on this one, so Home returns here.
    key(&mut app.context, Key::End, false);
    app.frame();
    assert_eq!(app.state().document.cursor(), at(0, COLUMNS * 2));
    let caret = app.context.ime_cursor_rect().unwrap();
    assert!((caret.y - (PADDING + LINE)).abs() < 0.5, "{caret:?}");
    key(&mut app.context, Key::Home, false);
    app.frame();
    assert_eq!(app.state().document.cursor(), at(0, COLUMNS));
    // Through the short paragraph and back out to column 20.
    app.state_mut()
        .document
        .set_cursor(at(0, COLUMNS * 2 + 5), false);
    app.frame();
    app.context.event(Event::Text(TextEdit::Move {
        direction: TextMove::Right,
        select: false,
        word: false,
    }));
    app.frame();
    for _ in 0..3 {
        key(&mut app.context, Key::ArrowLeft, false);
    }
    app.frame();
    assert_eq!(app.state().document.cursor(), at(0, COLUMNS * 2 + 3));
    app.state_mut()
        .document
        .set_cursor(at(0, COLUMNS + 20), false);
    app.frame();
    key(&mut app.context, Key::ArrowDown, false);
    app.frame();
    // The last visual line has ten characters: the column clamps there.
    assert_eq!(app.state().document.cursor(), at(0, COLUMNS * 2 + 10));
    key(&mut app.context, Key::ArrowDown, false);
    app.frame();
    assert_eq!(app.state().document.cursor(), at(1, 5));
    key(&mut app.context, Key::ArrowDown, true);
    app.frame();
    // The sticky column returns once the line is long enough again.
    assert_eq!(app.state().document.cursor(), at(2, 20));
    assert_eq!(app.state().document.anchor(), at(1, 5));
    // With a frame between them, each press starts from the cursor it shaped.
    key(&mut app.context, Key::ArrowUp, false);
    app.frame();
    key(&mut app.context, Key::ArrowUp, false);
    app.frame();
    assert_eq!(app.state().document.cursor().block, 0);
}

#[test]
fn pointer_places_drags_and_multi_clicks_across_blocks() {
    let mut app = started(RichDocument::from_blocks(vec![
        Block::new(BlockKind::Paragraph, "first paragraph"),
        Block::new(BlockKind::Paragraph, "second one"),
    ]));
    click(&mut app.context, cell(1, 3));
    app.frame();
    assert_eq!(app.state().document.cursor(), at(1, 3));
    app.context.event(Event::pointer_moved(cell(0, 6)));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_moved(cell(1, 6)));
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.state().document.selected_text(), "paragraph\nsecond");
    // Selection quads are painted in both blocks.
    app.frame();
    let highlight = app.context.theme().highlight;
    let selected = app
        .context
        .scene()
        .primitives
        .iter()
        .filter(
            |primitive| matches!(primitive, Primitive::Quad { color, .. } if *color == highlight),
        )
        .count();
    assert_eq!(selected, 2);

    app.context.set_now(Duration::from_secs(3));
    click(&mut app.context, cell(0, 8));
    app.context.set_now(Duration::from_millis(3100));
    click(&mut app.context, cell(0, 8));
    app.frame();
    assert_eq!(app.state().document.selected_text(), "paragraph");
    app.context.set_now(Duration::from_millis(3200));
    click(&mut app.context, cell(0, 8));
    app.frame();
    assert_eq!(app.state().document.selected_text(), "first paragraph");
}

#[test]
fn the_toolbar_formats_shows_state_and_returns_focus_to_the_text() {
    let mut app = started(RichDocument::from_blocks(vec![Block::new(
        BlockKind::Paragraph,
        "make me bold",
    )]));
    app.state_mut().toolbar = true;
    app.frame();
    let area = labelled(&app.context, Role::MultilineTextInput, "Notes");
    click(
        &mut app.context,
        Point {
            x: area.x + PADDING + 1.0,
            y: area.y + PADDING + 4.0,
        },
    );
    app.frame();
    let editor = app.context.focused();
    app.state_mut().document.select_all();
    app.frame();

    let press = |app: &mut Driven<State>, label: &str| {
        let bounds = labelled(&app.context, Role::Button, label);
        click(
            &mut app.context,
            Point {
                x: bounds.x + bounds.width / 2.0,
                y: bounds.y + bounds.height / 2.0,
            },
        );
        app.frame();
        app.frame();
    };
    press(&mut app, "B");
    assert!(app.state().document.blocks()[0].runs[0].marks.bold);
    // Focus came back, so typing continues without another click.
    assert_eq!(app.context.focused(), editor);
    press(&mut app, "H2");
    assert_eq!(app.state().document.block_kind(), BlockKind::Heading(2));
    assert_eq!(app.context.focused(), editor);
    // Active buttons take the accent colour.
    let accent = app.context.theme().accent;
    let active = app
        .context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, Primitive::Quad { color, .. } if *color == accent))
        .count();
    assert!(active >= 2, "{active}");
    press(&mut app, "H2");
    assert_eq!(app.state().document.block_kind(), BlockKind::Paragraph);
}

#[test]
fn a_toolbar_press_never_takes_the_focus_from_the_text() {
    let mut app = started(RichDocument::from_blocks(vec![Block::new(
        BlockKind::Paragraph,
        "plain",
    )]));
    app.state_mut().toolbar = true;
    app.frame();
    let area = labelled(&app.context, Role::MultilineTextInput, "Notes");
    let text = Point {
        x: area.x + PADDING + 1.0,
        y: area.y + PADDING + 4.0,
    };
    click(&mut app.context, text);
    app.frame();
    let editor = app.context.focused();
    assert!(editor.is_some());
    let bold = labelled(&app.context, Role::Button, "B");
    let on_bold = Point {
        x: bold.x + bold.width / 2.0,
        y: bold.y + bold.height / 2.0,
    };

    // Held down, the button does not take the keyboard from the text.
    app.context.event(Event::pointer_moved(on_bold));
    app.context.event(Event::pointer_down());
    assert_eq!(app.context.focused(), editor);
    // Dragged off and released: nothing fires and the text keeps the focus.
    app.context.event(Event::pointer_moved(text));
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.context.focused(), editor);
    assert!(app.context.accepts_text());
    assert!(!app.state().document.blocks()[0].runs[0].marks.bold);

    // Escape while the button is held cancels the press the same way.
    app.context.event(Event::pointer_moved(on_bold));
    app.context.event(Event::pointer_down());
    key(&mut app.context, Key::Escape, false);
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.context.focused(), editor);
    assert!(!app.state().document.blocks()[0].runs[0].marks.bold);

    // Tab reaches the buttons, and the one it reaches holds the focus.
    app.context.event(Event::FocusLost);
    app.frame();
    key(&mut app.context, Key::Tab, false);
    app.frame();
    let focused = app.context.focused().unwrap();
    assert_eq!(app.context.node(focused).unwrap().semantics.label, "B");
    // Space on it formats and hands the focus back, as a click does.
    key(&mut app.context, Key::Space, false);
    app.frame();
    app.frame();
    assert_eq!(app.context.focused(), editor);
    assert!(app.state().document.marks().bold);
}

/// A real `App`: `update` applies each op with `RichDocument::apply_with`,
/// which needs the `Effects` of the batch for the clipboard.
struct Notes {
    document: RichDocument,
    read_only: bool,
}

impl App for Notes {
    type Message = RichOp;

    fn update(&mut self, op: RichOp, effects: &mut Effects<'_, RichOp>) {
        self.document.apply_with(op, effects);
    }

    fn view(&self, ui: &mut Ui<'_, RichOp>) {
        ui.keyed("editor", |ui| {
            ui.rich_editor(
                &self.document,
                RichEditorOptions {
                    label: "Notes".into(),
                    style: Style::default()
                        .width(Length::Px(400.0))
                        .height(Length::Px(300.0))
                        .padding(PADDING),
                    toolbar: false,
                    read_only: self.read_only,
                    ..RichEditorOptions::default()
                },
                |op| op,
            )
        });
    }
}

fn frame(driver: &mut AppDriver<RichOp>, notes: &mut Notes, context: &mut Context) {
    driver.frame(notes, context, ROOT, &mut MonospaceMeasurer);
}

#[test]
fn clipboard_read_only_composition_and_scrolling_behave_like_the_code_editor() {
    let blocks: Vec<Block> = (0..60)
        .map(|n| Block::new(BlockKind::Paragraph, &format!("paragraph {n}")))
        .collect();
    let mut notes = Notes {
        document: RichDocument::from_blocks(blocks),
        read_only: false,
    };
    let mut driver = AppDriver::new(|| true);
    let mut context = Context::new();
    frame(&mut driver, &mut notes, &mut context);
    frame(&mut driver, &mut notes, &mut context);
    click(&mut context, cell(0, 0));
    key(&mut context, Key::ArrowRight, true);
    key(&mut context, Key::ArrowRight, true);
    assert!(context.request_clipboard(false));
    // The batch that carries the request services it.
    frame(&mut driver, &mut notes, &mut context);
    assert_eq!(context.take_clip().unwrap().text, "pa");

    // Preedit shows inline and leaves the document alone until the commit.
    context.event(Event::Text(TextEdit::Preedit {
        text: "にほ".into(),
        selection: None,
    }));
    assert!(context.composing_text());
    frame(&mut driver, &mut notes, &mut context);
    assert_eq!(notes.document.blocks()[0].text(), "paragraph 0");
    context.event(Event::Text(TextEdit::Commit("日本".into())));
    frame(&mut driver, &mut notes, &mut context);
    assert_eq!(notes.document.blocks()[0].text(), "日本ragraph 0");
    assert!(context.ime_cursor_rect().is_some());

    // Moving to the end scrolls the last paragraph into view.
    context.event(Event::Text(TextEdit::Move {
        direction: TextMove::DocumentEnd,
        select: false,
        word: false,
    }));
    frame(&mut driver, &mut notes, &mut context);
    frame(&mut driver, &mut notes, &mut context);
    let shown = |context: &Context, needle: &str| {
        context.scene().primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::RichText { spans, .. }
                if spans.iter().map(|span| span.text.as_str()).collect::<String>() == needle)
        })
    };
    assert!(shown(&context, "paragraph 59") && !shown(&context, "paragraph 1"));
    let caret = context.ime_cursor_rect().unwrap();
    assert!(caret.y + caret.height <= 300.0 - PADDING + 0.5);

    notes.read_only = true;
    driver.invalidate();
    frame(&mut driver, &mut notes, &mut context);
    assert!(!context.accepts_text());
    // A cut with a selection copies it and leaves the text in place.
    key(&mut context, Key::ArrowLeft, true);
    key(&mut context, Key::ArrowLeft, true);
    assert!(context.request_clipboard(true));
    frame(&mut driver, &mut notes, &mut context);
    assert_eq!(context.take_clip().unwrap().text, "59");
    assert_eq!(notes.document.blocks()[59].text(), "paragraph 59");
    key(&mut context, Key::Backspace, false);
    frame(&mut driver, &mut notes, &mut context);
    assert_eq!(notes.document.blocks()[59].text(), "paragraph 59");
}

#[test]
fn a_cut_removes_the_selection_and_puts_it_on_the_clipboard() {
    let mut notes = Notes {
        document: RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "paragraph 0")]),
        read_only: false,
    };
    let mut driver = AppDriver::new(|| true);
    let mut context = Context::new();
    frame(&mut driver, &mut notes, &mut context);
    frame(&mut driver, &mut notes, &mut context);
    click(&mut context, cell(0, 0));
    key(&mut context, Key::ArrowRight, true);
    key(&mut context, Key::ArrowRight, true);
    assert!(context.request_clipboard(true));
    frame(&mut driver, &mut notes, &mut context);
    assert_eq!(context.take_clip().unwrap().text, "pa");
    assert_eq!(notes.document.blocks()[0].text(), "ragraph 0");
    assert_eq!(notes.document.cursor(), at(0, 0));
}

#[test]
fn a_drag_held_below_the_editor_scrolls_it_by_the_clock_and_extends_the_selection() {
    let blocks = (0..60)
        .map(|n| Block::new(BlockKind::Paragraph, &format!("paragraph {n}")))
        .collect();
    let mut app = started(RichDocument::from_blocks(blocks));
    let first = |app: &Driven<State>| -> String {
        app.context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::RichText { spans, .. } => {
                    Some(spans.iter().map(|span| span.text.as_str()).collect())
                }
                _ => None,
            })
            .unwrap()
    };
    let tick = |app: &mut Driven<State>, milliseconds: u64| {
        app.context.set_now(Duration::from_millis(milliseconds));
        app.frame();
    };
    tick(&mut app, 0);
    app.context.event(Event::pointer_moved(cell(0, 2)));
    app.context.event(Event::pointer_down());
    // Below the 300 px editor, and then not moving.
    app.context
        .event(Event::pointer_moved(Point { x: 100.0, y: 400.0 }));
    tick(&mut app, 0);
    assert_eq!(first(&app), "paragraph 0");
    assert!(app.context.next_wake().is_some());
    tick(&mut app, 500);
    tick(&mut app, 1000);
    assert_ne!(first(&app), "paragraph 0");
    assert!(app.state().document.cursor().block > 10);
    assert_eq!(app.state().document.anchor(), at(0, 2));

    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.context.next_wake(), None);
    let stopped = first(&app);
    tick(&mut app, 3000);
    assert_eq!(first(&app), stopped);
}

#[test]
fn visual_moves_queued_before_a_frame_start_where_the_one_before_them_leads() {
    let long = "x".repeat(COLUMNS * 3 + 10);
    let mut app = started(RichDocument::from_blocks(vec![
        Block::new(BlockKind::Paragraph, &long),
        Block::new(BlockKind::Paragraph, "short"),
        Block::new(BlockKind::Paragraph, &long),
    ]));
    click(&mut app.context, cell(0, 0));
    app.frame();
    app.state_mut().document.set_cursor(at(0, 5), false);
    app.frame();
    // Two presses between frames are two visual lines.
    key(&mut app.context, Key::ArrowDown, false);
    key(&mut app.context, Key::ArrowDown, false);
    app.frame();
    assert_eq!(app.state().document.cursor(), at(0, COLUMNS * 2 + 5));
    // A line key goes to the end of the line the press before it reached.
    key(&mut app.context, Key::ArrowDown, false);
    key(&mut app.context, Key::End, false);
    app.frame();
    assert_eq!(app.state().document.cursor(), at(0, COLUMNS * 3 + 10));
    // Across blocks and back, in the column the first press took.
    key(&mut app.context, Key::ArrowDown, false);
    key(&mut app.context, Key::ArrowDown, true);
    app.frame();
    assert_eq!(app.state().document.cursor(), at(2, 5));
    assert_eq!(app.state().document.anchor(), at(1, 5));
    key(&mut app.context, Key::ArrowUp, false);
    key(&mut app.context, Key::ArrowUp, false);
    key(&mut app.context, Key::ArrowUp, false);
    app.frame();
    assert_eq!(app.state().document.cursor(), at(0, COLUMNS * 2 + 5));
}

#[test]
fn page_keys_queued_before_a_frame_page_twice() {
    let blocks: Vec<Block> = (0..40)
        .map(|n| Block::new(BlockKind::Paragraph, &format!("paragraph {n}")))
        .collect();
    let cursor = |frames_between: bool| {
        let mut app = started(RichDocument::from_blocks(blocks.clone()));
        click(&mut app.context, cell(0, 0));
        app.frame();
        for _ in 0..2 {
            key(&mut app.context, Key::PageDown, false);
            if frames_between {
                app.frame();
            }
        }
        app.frame();
        app.frame();
        app.state().document.cursor()
    };
    let stepped = cursor(true);
    assert!(stepped.block > 12, "{stepped:?}");
    assert_eq!(cursor(false), stepped);
}

/// The monospace measurer, counting the rich blocks it shapes.
struct Counting(usize);

impl TextMeasurer for Counting {
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        MonospaceMeasurer.measure_styled(text, style, width)
    }

    fn geometry(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextGeometry {
        MonospaceMeasurer.geometry(text, style, width)
    }

    fn geometry_rich(
        &mut self,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> TextGeometry {
        self.0 += 1;
        MonospaceMeasurer.geometry_rich(spans, style, width)
    }
}

/// Declares once more after a change made outside `update`, and returns how
/// many blocks were shaped for it.
fn shaped(
    driver: &mut AppDriver<RichOp>,
    notes: &mut Notes,
    context: &mut Context,
    measurer: &mut Counting,
) -> usize {
    measurer.0 = 0;
    driver.invalidate();
    driver.frame(notes, context, ROOT, measurer);
    measurer.0
}

#[test]
fn an_edit_reshapes_only_the_blocks_it_changed() {
    let blocks = (0..200)
        .map(|n| Block::new(BlockKind::Paragraph, &format!("paragraph {n}")))
        .collect();
    let mut notes = Notes {
        document: RichDocument::from_blocks(blocks),
        read_only: false,
    };
    let mut driver = AppDriver::new(|| true);
    let mut context = Context::new();
    let mut measurer = Counting(0);
    let mut shaped = |notes: &mut Notes| shaped(&mut driver, notes, &mut context, &mut measurer);
    assert_eq!(shaped(&mut notes), 200);
    assert_eq!(shaped(&mut notes), 0);

    // Moving the cursor shapes nothing; typing reshapes the one block.
    notes.document.set_cursor(at(100, 3), false);
    assert_eq!(shaped(&mut notes), 0);
    notes.document.apply(RichOp::Insert("x".into()));
    assert_eq!(shaped(&mut notes), 1);

    // Enter splits it: two new blocks, and the 99 after it move down.
    notes.document.apply(RichOp::Newline);
    assert_eq!(notes.document.blocks().len(), 201);
    assert!(shaped(&mut notes) <= 2);
    // Backspace at the start of the second half joins them again.
    notes.document.apply(RichOp::Backspace { word: false });
    assert_eq!(notes.document.blocks().len(), 200);
    assert!(shaped(&mut notes) <= 1);

    // An empty paragraph is shaped once, and removing it reshapes nothing.
    notes.document.set_cursor(at(150, 13), false);
    notes.document.apply(RichOp::Newline);
    assert_eq!(shaped(&mut notes), 1);
    notes.document.apply(RichOp::Backspace { word: false });
    assert_eq!(notes.document.blocks().len(), 200);
    assert_eq!(shaped(&mut notes), 0);

    // What the reused blocks show is what a fresh declaration shows.
    let last = notes.document.blocks().len() - 1;
    notes.document.set_cursor(at(last, 13), false);
    shaped(&mut notes);
    let mut fresh = Notes {
        document: notes.document.clone(),
        read_only: false,
    };
    let mut other = Context::new();
    AppDriver::new(|| true).frame(&mut fresh, &mut other, ROOT, &mut MonospaceMeasurer);
    assert_eq!(context.scene().primitives, other.scene().primitives);
}

#[test]
fn renumbering_a_list_does_not_reshape_its_items() {
    let items = (0..50)
        .map(|n| Block::new(BlockKind::Numbered, &format!("item {n}")))
        .collect();
    let mut notes = Notes {
        document: RichDocument::from_blocks(items),
        read_only: false,
    };
    let mut driver = AppDriver::new(|| true);
    let mut context = Context::new();
    let mut measurer = Counting(0);
    assert_eq!(
        shaped(&mut driver, &mut notes, &mut context, &mut measurer),
        50
    );
    // A new item in the middle renumbers every item after it.
    notes.document.set_cursor(at(20, 4), false);
    notes.document.apply(RichOp::Newline);
    assert_eq!(notes.document.blocks().len(), 51);
    assert!(shaped(&mut driver, &mut notes, &mut context, &mut measurer) <= 2);
}

#[test]
fn a_rich_editor_that_loses_the_keyboard_or_turns_read_only_drops_its_composition() {
    let drawn = |context: &Context| {
        context.scene().primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::RichText { spans, .. }
                if spans.iter().any(|span| span.text.contains("にほ")))
        })
    };
    let compose = |app: &mut Driven<State>| {
        click(&mut app.context, cell(0, 1));
        app.frame();
        app.context.event(Event::Text(TextEdit::Preedit {
            text: "にほ".into(),
            selection: Some((6, 6)),
        }));
        app.frame();
        assert!(drawn(&app.context));
    };
    let document = || RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "ab")]);

    let mut app = started(document());
    compose(&mut app);
    click(&mut app.context, Point { x: 630.0, y: 470.0 });
    app.frame();
    assert_eq!(app.context.focused(), None);
    assert!(!drawn(&app.context));

    let mut app = started(document());
    compose(&mut app);
    app.state_mut().read_only = true;
    app.frame();
    assert!(!app.context.composing_text());
    assert!(!drawn(&app.context));
}
