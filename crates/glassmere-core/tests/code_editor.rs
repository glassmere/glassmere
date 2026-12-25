mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    App, AppDriver, CaretMovement, CodeEditorOptions, Context, Diagnostic, DockLayout, DockNode,
    DockOptions, DockPanel, EditorCommand, Effects, Event, FindState, FrameStats, HighlightSpan,
    Highlighter, Key, Length, Modifiers, MonospaceMeasurer, PointerButton, Role, Severity, Style,
    TOOLTIP_DELAY, TextDocument, TextEdit, TextMove, TextOp, TouchPhase, Ui,
};
use glassmere_scene::{Color, Point, Primitive, Size};
use std::cell::RefCell;
use std::time::Duration;
use support::{Driven, Host, click, labelled, on};

const ROOT: Size = Size::new(640.0, 400.0);
const SIZE: f32 = 14.0;
const ADVANCE: f32 = SIZE * 0.6;
const LINE: f32 = SIZE * 1.4;
const PADDING: f32 = 8.0;

struct State {
    document: TextDocument,
    read_only: bool,
    line_numbers: bool,
    auto_close: bool,
    diagnostics: Vec<Diagnostic>,
    font_size: f32,
}

impl State {
    fn new(text: &str) -> Self {
        Self {
            document: TextDocument::from_text(text),
            read_only: false,
            line_numbers: false,
            auto_close: false,
            diagnostics: Vec::new(),
            font_size: SIZE,
        }
    }
}

fn editor(state: &State, ui: &mut Ui<'_, Action<State>>) {
    ui.keyed("editor", |ui| {
        ui.code_editor(
            &state.document,
            CodeEditorOptions {
                label: "Source".into(),
                style: Style::default()
                    .width(Length::Px(600.0))
                    .height(Length::Px(216.0))
                    .padding(PADDING),
                font_size: state.font_size,
                line_numbers: state.line_numbers,
                read_only: state.read_only,
                diagnostics: &state.diagnostics,
                auto_close: state.auto_close,
                ..CodeEditorOptions::default()
            },
            on(|s: &mut State, op: TextOp| s.document.apply(op)),
        );
    });
}

/// A declared editor, after a second frame so that it has settled.
fn started(text: &str) -> Driven<State> {
    let mut app = Driven::new(ROOT, State::new(text), editor);
    app.frame();
    app
}

/// An editor with a find bar. It is a real `App`, not closures on a state:
/// `update` applies each op with `FindState::apply`, which needs the
/// `Effects` of the batch for the clipboard.
struct Finder {
    document: TextDocument,
    find: FindState,
    read_only: bool,
    width: f32,
    height: f32,
}

impl App for Finder {
    type Message = TextOp;

    fn update(&mut self, op: TextOp, effects: &mut Effects<'_, TextOp>) {
        self.find.apply(&mut self.document, op, effects);
    }

    fn view(&self, ui: &mut Ui<'_, TextOp>) {
        ui.keyed("editor", |ui| {
            ui.code_editor(
                &self.document,
                CodeEditorOptions {
                    label: "Source".into(),
                    style: Style::default()
                        .width(Length::Px(self.width))
                        .height(Length::Px(self.height))
                        .padding(PADDING),
                    font_size: SIZE,
                    read_only: self.read_only,
                    find: Some(&self.find),
                    ..CodeEditorOptions::default()
                },
                |op| op,
            );
        });
    }
}

struct Rig {
    app: Finder,
    driver: AppDriver<TextOp>,
    context: Context,
}

impl Rig {
    fn new(text: &str) -> Self {
        Self::sized(text, 1000.0, 216.0, FindState::default())
    }

    /// An editor of this size, in a root tall enough for it, with this state.
    fn sized(text: &str, width: f32, height: f32, find: FindState) -> Self {
        let mut rig = Self {
            app: Finder {
                document: TextDocument::from_text(text),
                find,
                read_only: false,
                width,
                height,
            },
            driver: AppDriver::new(|| true),
            context: Context::new(),
        };
        rig.frame();
        rig
    }

    fn frame(&mut self) -> FrameStats {
        self.driver.frame(
            &mut self.app,
            &mut self.context,
            Size::new(1200.0, 400.0),
            &mut MonospaceMeasurer,
        )
    }
}

/// A point inside the cell at `(line, column)` of an editor without a gutter
/// that is scrolled to the top.
fn cell(line: usize, column: usize) -> Point {
    Point {
        x: PADDING + column as f32 * ADVANCE + 1.0,
        y: PADDING + line as f32 * LINE + 4.0,
    }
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

/// Texts of the rich lines in the scene, top to bottom.
fn lines(context: &Context) -> Vec<String> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::RichText { spans, .. } => {
                Some(spans.iter().map(|span| span.text.as_str()).collect())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn typing_keys_and_undo_edit_the_app_owned_document_at_declaration() {
    let mut app = started("fn main() {\n}");
    assert!(!app.context.accepts_text());
    click(&mut app.context, cell(0, 11));
    assert!(app.context.accepts_text());
    // Input is queued: the document changes when the editor is declared.
    key(&mut app.context, Key::Enter, false);
    insert(&mut app.context, "l");
    insert(&mut app.context, "et");
    assert_eq!(app.state().document.text(), "fn main() {\n}");
    let stats = app.frame();
    assert!(stats.messages > 0 && stats.declared);
    assert_eq!(app.state().document.text(), "fn main() {\n    let\n}");
    assert_eq!(app.frame().messages, 0);
    assert_eq!(lines(&app.context), ["fn main() {", "    let", "}"]);

    key(&mut app.context, Key::Home, false);
    key(&mut app.context, Key::Tab, false);
    key(&mut app.context, Key::End, true);
    app.context
        .event(Event::Text(TextEdit::Backspace { word: false }));
    app.frame();
    assert_eq!(app.state().document.line(1), "        ");
    app.context.event(Event::Text(TextEdit::Undo));
    app.context.event(Event::Text(TextEdit::Undo));
    app.frame();
    assert_eq!(app.state().document.line(1), "    let");
    app.context.event(Event::Text(TextEdit::Move {
        direction: TextMove::DocumentEnd,
        select: false,
        word: false,
    }));
    key(&mut app.context, Key::Backspace, false);
    app.frame();
    assert_eq!(app.state().document.text(), "fn main() {\n    let\n");
}

#[test]
fn only_visible_lines_are_declared_and_scrolling_follows_wheel_pages_and_the_caret() {
    let text: String = (0..100_000).map(|n| format!("line {n}\n")).collect();
    let mut app = started(&text);
    app.state_mut().line_numbers = true;
    app.frame();
    let shown = lines(&app.context);
    assert_eq!(shown[0], "line 0");
    // 200 px of content fit ten full lines and part of another.
    assert_eq!(shown.len(), 11);
    assert!(
        app.context
            .scene()
            .primitives
            .iter()
            .any(|primitive| matches!(
                primitive,
                Primitive::StyledText { text, .. } if text == "1"
            ))
    );

    app.context
        .event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
    app.context.event(Event::scroll(0.0, LINE * 5000.0));
    app.frame();
    assert_eq!(lines(&app.context)[0], "line 5000");
    // The wheel moves the view, not the caret.
    assert_eq!(app.state().document.primary().cursor, 0);

    // A caret move brings the view back to it, and paging scrolls with it.
    click(&mut app.context, Point { x: 100.0, y: 100.0 });
    app.frame();
    key(&mut app.context, Key::PageDown, false);
    app.frame();
    app.frame();
    let (line, _) = app
        .state()
        .document
        .position(app.state().document.primary().cursor);
    assert!(line > 5000 + 8 && line < 5000 + 20, "{line}");
    assert!(lines(&app.context).contains(&format!("line {line}")));
    app.context.event(Event::Text(TextEdit::Move {
        direction: TextMove::DocumentEnd,
        select: false,
        word: false,
    }));
    app.frame();
    app.frame();
    assert!(lines(&app.context).contains(&"line 99999".to_owned()));
}

#[test]
fn the_declared_lines_are_the_lines_of_the_document_wherever_the_view_is() {
    // Lines of every length, a few longer than a leaf of the text rope.
    let body = |count: usize, trailing: &str| -> String {
        let mut text = String::new();
        for n in 0..count {
            if n > 0 {
                text.push('\n');
            }
            let length = if n % 700 == 3 { 1_100 + n % 50 } else { n % 41 };
            text.push_str(&format!("{n:>4} "));
            text.extend((0..length).map(|k| char::from(b'a' + ((n + k) % 26) as u8)));
        }
        text.push_str(trailing);
        text
    };
    for trailing in ["", "\n"] {
        let mut app = started(&body(5_000, trailing));
        let check = |app: &Driven<State>| {
            let shown = lines(&app.context);
            let document = &app.state().document;
            // Every line starts with its number, which says which line it is.
            let numbers: Vec<usize> = shown
                .iter()
                .map(|text| text.split_whitespace().next().unwrap().parse().unwrap())
                .collect();
            assert!(numbers.len() > 5);
            assert!(numbers.windows(2).all(|pair| pair[1] == pair[0] + 1));
            for (text, number) in shown.iter().zip(&numbers) {
                assert_eq!(*text, document.line(*number), "line {number}");
            }
            (numbers[0], numbers[numbers.len() - 1])
        };
        assert_eq!(check(&app).0, 0);
        app.context
            .event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
        app.context.event(Event::scroll(0.0, LINE * 2_500.0));
        app.frame();
        assert!(check(&app).0 > 2_000);
        // Text moves go to the focused editor.
        click(&mut app.context, Point { x: 100.0, y: 100.0 });
        app.frame();
        app.context.event(Event::Text(TextEdit::Move {
            direction: TextMove::DocumentEnd,
            select: false,
            word: false,
        }));
        app.frame();
        app.frame();
        assert_eq!(check(&app).1, 4_999);
    }
}

#[test]
fn clicks_drags_and_multi_clicks_place_carets_and_select_words_and_lines() {
    let mut app = started("let alpha = beta;\nsecond line\nthird");
    click(&mut app.context, cell(1, 3));
    app.frame();
    assert_eq!(
        app.state()
            .document
            .position(app.state().document.primary().cursor),
        (1, 3)
    );
    // Past the end of a line and below the last line clamp.
    click(&mut app.context, cell(2, 40));
    app.frame();
    assert_eq!(
        app.state()
            .document
            .position(app.state().document.primary().cursor),
        (2, 5)
    );

    app.context.event(Event::pointer_moved(cell(0, 4)));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_moved(cell(1, 6)));
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(
        app.state().document.selected_text(),
        "alpha = beta;\nsecond"
    );

    app.context.event(Event::pointer_moved(cell(0, 13)));
    app.context.event(shift_down());
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.state().document.selected_text(), "alpha = b");

    // Double and triple clicks need to be close in time and place.
    app.context.set_now(Duration::from_secs(10));
    click(&mut app.context, cell(0, 6));
    app.context.set_now(Duration::from_millis(10_100));
    click(&mut app.context, cell(0, 6));
    app.frame();
    assert_eq!(app.state().document.selected_text(), "alpha");
    app.context.set_now(Duration::from_millis(10_200));
    click(&mut app.context, cell(0, 6));
    app.frame();
    assert_eq!(app.state().document.selected_text(), "let alpha = beta;\n");
    app.context.set_now(Duration::from_secs(20));
    click(&mut app.context, cell(0, 6));
    app.frame();
    assert!(app.state().document.primary().is_caret());
}

/// A single click puts the caret at the nearer side of a letter; a double one
/// takes the word of the letter whichever half of it was hit.
#[test]
fn a_double_click_takes_the_word_of_the_letter_under_the_pointer() {
    for (column, word) in [
        (0.25, "alpha"),
        (4.25, "alpha"),
        (4.75, "alpha"),
        (5.25, " "),
        (5.75, " "),
        (6.75, "("),
        (7.25, "beta"),
        (10.75, "beta"),
        (11.25, ")"),
        (11.75, ")"),
        // Past the end of the line, and on the line without a letter.
        (30.0, ")"),
    ] {
        let mut app = started("alpha (beta)\n\n");
        let at = |line: f32| Point {
            x: PADDING + column * ADVANCE,
            y: PADDING + (line + 0.5) * LINE,
        };
        for _ in 0..2 {
            click(&mut app.context, at(0.0));
            app.frame();
        }
        assert_eq!(app.state().document.selected_text(), word, "{column}");
        for _ in 0..2 {
            click(&mut app.context, at(1.0));
            app.frame();
        }
        assert_eq!(app.state().document.selected_text(), "", "{column}");
    }
}

#[test]
fn copy_and_cut_reach_the_clipboard_in_the_batch_and_read_only_blocks_edits() {
    let mut rig = Rig::new("one\ntwo\nthree");
    rig.frame();
    assert!(!rig.context.request_clipboard(false));
    click(&mut rig.context, cell(1, 1));
    rig.frame();
    // No selection: the whole line. The batch that carries the request
    // services it, so the text is out after that one frame.
    assert!(rig.context.request_clipboard(false));
    assert!(rig.context.take_clip().is_none());
    rig.frame();
    assert_eq!(rig.context.take_clip().unwrap().text, "two\n");
    assert!(rig.context.take_clip().is_none());

    rig.context.event(Event::Text(TextEdit::SelectAll));
    rig.app.read_only = true;
    rig.driver.invalidate();
    rig.frame();
    assert!(!rig.context.accepts_text());
    // Cut degrades to copy, and edits are ignored.
    rig.context.request_clipboard(true);
    key(&mut rig.context, Key::Delete, false);
    key(&mut rig.context, Key::Enter, false);
    rig.frame();
    assert_eq!(rig.context.take_clip().unwrap().text, "one\ntwo\nthree");
    assert_eq!(rig.app.document.text(), "one\ntwo\nthree");

    rig.app.read_only = false;
    rig.driver.invalidate();
    rig.frame();
    rig.context.request_clipboard(true);
    rig.frame();
    assert_eq!(rig.context.take_clip().unwrap().text, "one\ntwo\nthree");
    assert_eq!(rig.app.document.text(), "");
}

#[test]
fn a_read_only_editor_says_so_to_assistive_technology() {
    let mut app = started("one");
    let read_only = |app: &Driven<State>| {
        let id = app.context.find(&["editor", "$area"]).unwrap();
        app.context.node(id).unwrap().semantics.read_only
    };
    assert!(!read_only(&app));
    app.state_mut().read_only = true;
    app.frame();
    assert!(read_only(&app));
}

struct Keywords {
    calls: Vec<usize>,
}

impl Highlighter for Keywords {
    fn highlight(&mut self, document: &TextDocument, line: usize) -> Vec<HighlightSpan> {
        self.calls.push(line);
        let text = document.line(line);
        text.match_indices("let")
            .map(|(start, word)| HighlightSpan {
                range: start..start + word.len(),
                color: Color(200, 80, 80, 255),
                weight: Some(700),
                italic: false,
            })
            .collect()
    }
}

#[test]
fn highlighters_colour_visible_lines_only() {
    // The view only has `&State`: the highlighter is a `RefCell` of the state.
    struct Highlighted {
        document: TextDocument,
        highlighter: RefCell<Keywords>,
    }
    let text: String = (0..1000).map(|n| format!("let x{n} = let;\n")).collect();
    let mut app = Driven::new(
        ROOT,
        Highlighted {
            document: TextDocument::from_text(&text),
            highlighter: RefCell::new(Keywords { calls: Vec::new() }),
        },
        |state: &Highlighted, ui| {
            ui.keyed("editor", |ui| {
                ui.code_editor(
                    &state.document,
                    CodeEditorOptions {
                        highlighter: Some(&state.highlighter),
                        ..CodeEditorOptions::default()
                    },
                    on(|s: &mut Highlighted, op: TextOp| s.document.apply(op)),
                );
            });
        },
    );
    app.state().highlighter.borrow_mut().calls.clear();
    app.state_mut();
    app.frame();
    let calls = app.state().highlighter.borrow().calls.clone();
    assert!(!calls.is_empty() && calls.len() < 50, "{}", calls.len());
    // Each declared line once, in order, and nothing else.
    assert!(calls.windows(2).all(|pair| pair[1] == pair[0] + 1));
    let context = &app.context;
    let Some(Primitive::RichText { spans, .. }) = context
        .scene()
        .primitives
        .iter()
        .find(|primitive| matches!(primitive, Primitive::RichText { .. }))
    else {
        panic!("no rich line");
    };
    let shape: Vec<_> = spans
        .iter()
        .map(|span| (span.text.as_str(), span.color.is_some(), span.weight))
        .collect();
    assert_eq!(
        shape,
        [
            ("let", true, Some(700)),
            (" x0 = ", false, None),
            ("let", true, Some(700)),
            (";", false, None),
        ]
    );
}

/// Says that everything between double quotes is a string.
struct Quoted;

impl Highlighter for Quoted {
    fn highlight(&mut self, _document: &TextDocument, _line: usize) -> Vec<HighlightSpan> {
        Vec::new()
    }

    fn strings_and_comments(
        &mut self,
        document: &TextDocument,
        line: usize,
    ) -> Vec<std::ops::Range<usize>> {
        let text = document.line(line);
        let quotes: Vec<usize> = text.match_indices('"').map(|(at, _)| at).collect();
        quotes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[open, close]| *open..*close + 1)
            .collect()
    }
}

#[test]
fn a_bracket_in_a_string_is_not_marked_as_the_partner_of_one_in_code() {
    struct Highlighted {
        document: TextDocument,
        highlighter: Option<RefCell<Quoted>>,
    }
    let mut app = Driven::new(
        ROOT,
        Highlighted {
            document: TextDocument::from_text("(\")\""),
            highlighter: None,
        },
        |state: &Highlighted, ui| {
            ui.keyed("editor", |ui| {
                ui.code_editor(
                    &state.document,
                    CodeEditorOptions {
                        highlighter: state
                            .highlighter
                            .as_ref()
                            .map(|cell| cell as &RefCell<dyn Highlighter>),
                        ..CodeEditorOptions::default()
                    },
                    on(|s: &mut Highlighted, op: TextOp| s.document.apply(op)),
                );
            });
        },
    );
    // The caret after `(`: without a highlighter the `)` in the string pairs.
    click(&mut app.context, cell(0, 1));
    app.frame();
    app.frame();
    let text = app.context.theme().text;
    let mark = Color(text.0, text.1, text.2, 28);
    assert_eq!(quads(&app.context, mark), 2);
    app.state_mut().highlighter = Some(RefCell::new(Quoted));
    app.frame();
    assert_eq!(quads(&app.context, mark), 0);
}

#[test]
fn composition_shows_inline_and_escape_then_tab_leaves_the_editor() {
    let mut app = started("ab");
    click(&mut app.context, cell(0, 1));
    app.frame();
    let caret = app.context.ime_cursor_rect().unwrap();
    assert!((caret.x - (PADDING + ADVANCE)).abs() < 0.5 && caret.y == PADDING);

    app.context.event(Event::Text(TextEdit::Preedit {
        text: "にほ".into(),
        selection: None,
    }));
    assert!(app.context.composing_text());
    app.frame();
    // The document is untouched while the line shows the preedit text.
    assert_eq!(app.state().document.text(), "ab");
    assert_eq!(lines(&app.context), ["aにほb"]);
    app.context
        .event(Event::Text(TextEdit::Commit("日本".into())));
    assert!(!app.context.composing_text());
    app.frame();
    app.frame();
    assert_eq!(app.state().document.text(), "a日本b");
    assert_eq!(lines(&app.context), ["a日本b"]);

    let editor = app.context.focused().unwrap();
    let node = app.context.node(editor).unwrap();
    assert_eq!(node.semantics.role, Role::MultilineTextInput);
    assert_eq!(node.semantics.label, "Source");
    assert_eq!(node.value.as_deref(), Some("a日本b"));

    // Tab indents; after Escape it moves focus on.
    key(&mut app.context, Key::Tab, false);
    app.frame();
    assert_eq!(app.context.focused(), Some(editor));
    // Column three pads with one space to the next four-column stop.
    assert_eq!(app.state().document.text(), "a日本 b");
    // The editor is the only focusable node here, so focus wraps back to it;
    // what matters is that this Tab went to focus navigation, not the text.
    key(&mut app.context, Key::Escape, false);
    key(&mut app.context, Key::Tab, false);
    app.frame();
    assert_eq!(app.state().document.text(), "a日本 b");
}

/// One quad a grapheme leaves seams between them where they fall between
/// pixels, as at 125% scale.
#[test]
fn a_selection_is_one_rectangle_for_each_line_it_covers() {
    let mut app = started("let alpha = beta;\nsecond line\nthird");
    app.context.event(Event::pointer_moved(cell(0, 4)));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_moved(cell(2, 3)));
    app.context.event(Event::pointer_up());
    app.frame();
    // The tail that shows a selected line break is part of its line's.
    assert_eq!(quads(&app.context, app.context.theme().highlight), 3);
}

fn quads(context: &Context, color: Color) -> usize {
    context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, Primitive::Quad { color: c, .. } if *c == color))
        .count()
}

/// Clicks the centre of the first node with this role and label, then lets
/// the batch run.
fn press(rig: &mut Rig, role: Role, label: &str) {
    let bounds = labelled(&rig.context, role, label);
    click(
        &mut rig.context,
        Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        },
    );
    rig.frame();
    rig.frame();
}

#[test]
fn find_and_replace_search_step_wrap_and_replace_from_the_bar_and_the_keyboard() {
    let mut rig = Rig::new("foo bar\nFoo foo\nfoobar foo");
    rig.frame();
    // Select the first word, then Ctrl+F: the bar opens searching for it.
    rig.context.set_now(Duration::from_secs(1));
    click(&mut rig.context, cell(0, 1));
    rig.context.set_now(Duration::from_millis(1100));
    click(&mut rig.context, cell(0, 1));
    rig.frame();
    let editor = rig.context.focused();
    rig.context.event(Event::Editor(EditorCommand::Find));
    rig.frame();
    rig.frame();
    assert!(rig.app.find.open);
    assert_eq!(rig.app.find.query, "foo");
    assert_eq!(rig.app.find.matches().len(), 5);
    // The query field took focus, so typing edits the query, not the document.
    assert_ne!(rig.context.focused(), editor);
    rig.context.event(Event::Text(TextEdit::SelectAll));
    insert(&mut rig.context, "foo");
    rig.frame();
    assert_eq!(rig.app.document.text(), "foo bar\nFoo foo\nfoobar foo");

    // Enter in the field and F3 step through matches; Shift+F3 goes back and wraps.
    key(&mut rig.context, Key::Enter, false);
    rig.frame();
    assert_eq!(rig.app.document.primary().range(), 8..11);
    rig.context.event(Event::Editor(EditorCommand::FindNext));
    rig.frame();
    assert_eq!(rig.app.document.primary().range(), 12..15);
    // Three steps in one batch: each resolves against the document the
    // one before left.
    for _ in 0..3 {
        rig.context
            .event(Event::Editor(EditorCommand::FindPrevious));
    }
    rig.frame();
    assert_eq!(rig.app.document.primary().range(), 23..26);

    // Options narrow the matches, from the bar's check boxes.
    press(&mut rig, Role::Checkbox, "Match case");
    press(&mut rig, Role::Checkbox, "Whole word");
    assert!(rig.app.find.case_sensitive, "case");
    assert!(rig.app.find.whole_word, "word");
    assert_eq!(rig.app.find.matches(), [0..3, 12..15, 23..26]);

    // Ctrl+H adds the replace row; one replacement, then all, each one undo step.
    rig.context.event(Event::Editor(EditorCommand::Replace));
    rig.frame();
    rig.frame();
    assert!(rig.app.find.replace);
    press(&mut rig, Role::TextInput, "Replace with");
    rig.context.event(Event::Text(TextEdit::SelectAll));
    insert(&mut rig.context, "qux");
    rig.frame();
    assert_eq!(rig.app.find.replacement, "qux");
    press(&mut rig, Role::Button, "Replace");
    assert_eq!(rig.app.document.text(), "foo bar\nFoo foo\nfoobar qux");
    press(&mut rig, Role::Button, "Replace all");
    assert_eq!(rig.app.document.text(), "qux bar\nFoo qux\nfoobar qux");
    // The button holds the focus; Undo goes to the text once it has it back.
    let area = labelled(&rig.context, Role::MultilineTextInput, "Source");
    click(
        &mut rig.context,
        Point {
            x: area.x + PADDING + 1.0,
            y: area.y + PADDING + 4.0,
        },
    );
    rig.context.event(Event::Text(TextEdit::Undo));
    rig.frame();
    assert_eq!(rig.app.document.text(), "foo bar\nFoo foo\nfoobar qux");
    rig.context.event(Event::Text(TextEdit::Undo));
    rig.frame();
    assert_eq!(rig.app.document.text(), "foo bar\nFoo foo\nfoobar foo");

    // Escape in the bar closes it and gives the focus back to the text.
    press(&mut rig, Role::TextInput, "Find");
    key(&mut rig.context, Key::Escape, false);
    rig.frame();
    rig.frame();
    assert!(!rig.app.find.open);
    assert_eq!(rig.context.focused(), editor);
}

#[test]
fn find_with_the_bar_open_and_the_caret_in_the_text_selects_the_query() {
    let mut rig = Rig::new("foo bar");
    click(&mut rig.context, cell(0, 7));
    rig.frame();
    let editor = rig.context.focused();
    rig.context.event(Event::Editor(EditorCommand::Find));
    rig.frame();
    insert(&mut rig.context, "bar");
    rig.frame();
    let query = rig.context.focused();
    // Escape-free way back into the text, with the bar still open.
    let area = labelled(&rig.context, Role::MultilineTextInput, "Source");
    click(
        &mut rig.context,
        Point {
            x: area.x + PADDING + 1.0,
            y: area.y + PADDING + 4.0,
        },
    );
    rig.frame();
    assert_eq!(rig.context.focused(), editor);

    rig.context.event(Event::Editor(EditorCommand::Find));
    rig.frame();
    assert_eq!(rig.context.focused(), query);
    assert_eq!(rig.context.selected_text(), Some("bar"));
    insert(&mut rig.context, "foo");
    rig.frame();
    assert_eq!(rig.app.find.query, "foo");
    assert_eq!(rig.app.document.text(), "foo bar");
}

#[test]
fn a_find_bar_that_opens_again_has_its_last_query_selected() {
    let mut rig = Rig::new("foo bar");
    click(&mut rig.context, cell(0, 7));
    rig.frame();
    for query in ["bar", "foo"] {
        rig.context.event(Event::Editor(EditorCommand::Find));
        rig.frame();
        rig.frame();
        insert(&mut rig.context, query);
        rig.frame();
        assert_eq!(rig.app.find.query, query);
        key(&mut rig.context, Key::Escape, false);
        rig.frame();
        rig.frame();
    }
}

/// Keys that come within the frame of the one that opens or closes the bar
/// go where they go once it is open or closed.
#[test]
fn keys_right_after_find_and_escape_go_to_the_bar_and_the_text() {
    let mut rig = Rig::new("foo bar");
    let settle = |rig: &mut Rig| {
        rig.frame();
        while rig.context.animating() {
            rig.frame();
        }
    };
    click(&mut rig.context, cell(0, 7));
    settle(&mut rig);
    rig.context.event(Event::Editor(EditorCommand::Find));
    insert(&mut rig.context, "ba");
    insert(&mut rig.context, "r");
    settle(&mut rig);
    assert_eq!(rig.app.find.query, "bar");
    assert_eq!(rig.app.document.text(), "foo bar");

    // The same with the bar open, the keyboard in the text and one more
    // command before the text.
    let text = labelled(&rig.context, Role::MultilineTextInput, "Source");
    let end = Point {
        x: text.x + PADDING + 200.0,
        y: text.y + PADDING + 4.0,
    };
    click(&mut rig.context, end);
    settle(&mut rig);
    rig.context.event(Event::Editor(EditorCommand::Find));
    rig.context.event(Event::Editor(EditorCommand::FindNext));
    insert(&mut rig.context, "o");
    settle(&mut rig);
    assert_eq!(rig.app.find.query, "o");
    assert_eq!(rig.app.document.text(), "foo bar");

    key(&mut rig.context, Key::Escape, false);
    key(&mut rig.context, Key::End, false);
    insert(&mut rig.context, "!");
    settle(&mut rig);
    assert!(!rig.app.find.open);
    assert_eq!(rig.app.find.query, "o");
    assert_eq!(rig.app.document.text(), "foo bar!");
}

/// An editor in the first of two dock tabs. Find next shows the other one.
struct Tabbed {
    finder: Finder,
    layout: DockLayout,
}

impl App for Tabbed {
    type Message = TextOp;

    fn update(&mut self, op: TextOp, effects: &mut Effects<'_, TextOp>) {
        if op == TextOp::Command(EditorCommand::FindNext) {
            self.layout.activate("b");
        }
        self.finder.update(op, effects);
    }

    fn view(&self, ui: &mut Ui<'_, TextOp>) {
        let panels = [DockPanel::new("a", "A"), DockPanel::new("b", "B")];
        let ignored = |_| TextOp::Undo;
        ui.dock(
            &self.layout,
            &panels,
            DockOptions::default(),
            ignored,
            |ui, id| {
                if id == "a" {
                    self.finder.view(ui);
                }
            },
        );
    }
}

/// The keyboard was in the hidden bar, which took what was typed next.
#[test]
fn a_find_bar_in_a_tab_that_is_hidden_does_not_take_the_keyboard() {
    let page = Tabbed {
        finder: Rig::new("foo").app,
        layout: DockLayout::new(DockNode::tabs(["a", "b"])),
    };
    let mut host = Host::new(page, Size::new(1200.0, 400.0));
    host.frame();
    let text = labelled(&host.context, Role::MultilineTextInput, "Source");
    let inside = Point {
        x: text.x + PADDING,
        y: text.y + PADDING,
    };
    click(&mut host.context, inside);
    host.frame();
    host.context.event(Event::Editor(EditorCommand::Find));
    host.frame();
    assert!(host.context.focused().is_some());
    host.context.event(Event::Editor(EditorCommand::Find));
    host.context.event(Event::Editor(EditorCommand::FindNext));
    host.frame();
    assert_eq!(host.context.focused(), None);
}

#[test]
fn several_cursors_come_from_alt_click_next_occurrence_and_vertical_adds() {
    let mut app = started("one two\none two\none two");
    click(&mut app.context, cell(0, 0));
    app.context
        .event(Event::Editor(EditorCommand::AddCursorAt(cell(1, 0))));
    app.context
        .event(Event::Editor(EditorCommand::AddCursorBelow));
    insert(&mut app.context, "> ");
    app.frame();
    assert_eq!(
        app.state().document.text(),
        "> one two\n> one two\n> one two"
    );
    assert_eq!(app.state().document.selections().len(), 3);
    // Three carets are painted.
    app.frame();

    // Escape collapses to the primary cursor.
    key(&mut app.context, Key::Escape, false);
    app.frame();
    assert_eq!(app.state().document.selections().len(), 1);

    // Ctrl+D: the word, then its next occurrences.
    click(&mut app.context, cell(0, 7));
    for _ in 0..3 {
        app.context
            .event(Event::Editor(EditorCommand::SelectNextOccurrence));
    }
    insert(&mut app.context, "2");
    app.frame();
    assert_eq!(app.state().document.text(), "> one 2\n> one 2\n> one 2");
    app.context.event(Event::Text(TextEdit::Undo));
    app.frame();
    assert_eq!(
        app.state().document.text(),
        "> one two\n> one two\n> one two"
    );
}

#[test]
fn brackets_pair_while_typing_and_the_partner_of_the_bracket_at_the_caret_is_marked() {
    let mut app = started("");
    app.state_mut().auto_close = true;
    click(&mut app.context, cell(0, 0));
    // One batch per keystroke: each edit resolves against the declared document.
    for text in ["f", "(", "[", "x", "]"] {
        insert(&mut app.context, text);
        app.frame();
    }
    app.frame();
    assert_eq!(app.state().document.text(), "f([x])");
    assert_eq!(app.state().document.primary().cursor, 5);
    // The caret sits after `]`: it and its `[` are marked.
    app.frame();
    let text = app.context.theme().text;
    assert_eq!(quads(&app.context, Color(text.0, text.1, text.2, 28)), 2);
    for key_press in [Key::ArrowLeft, Key::ArrowLeft, Key::Backspace] {
        key(&mut app.context, key_press, false);
        app.frame();
    }
    // Backspace inside `[|x]` is a plain delete; inside an empty pair it takes both.
    assert_eq!(app.state().document.text(), "f(x])");
    app.context.event(Event::Text(TextEdit::Undo));
    app.frame();
    for key_press in [Key::ArrowRight, Key::Backspace, Key::Backspace] {
        key(&mut app.context, key_press, false);
        app.frame();
    }
    assert_eq!(app.state().document.text(), "f()");
}

#[test]
fn diagnostics_underline_mark_the_gutter_and_show_their_message_on_hover() {
    let mut app = started("let x = 1;\nlet y = oops;\nlet z = 3;");
    app.state_mut().line_numbers = true;
    app.state_mut().diagnostics = vec![
        Diagnostic {
            range: 19..23,
            severity: Severity::Error,
            message: "cannot find value `oops`".into(),
        },
        Diagnostic {
            range: 4..5,
            severity: Severity::Warning,
            message: "unused variable".into(),
        },
    ];
    app.frame();
    app.frame();
    let error = Color(229, 83, 75, 255);
    let warning = Color(229, 192, 70, 255);
    // One underline and one gutter dot each.
    assert_eq!(quads(&app.context, error), 2);
    assert_eq!(quads(&app.context, warning), 2);

    // Resting on the error shows its message next to the pointer.
    let gutter = ADVANCE * 2.0 + 26.0;
    let over = Point {
        x: PADDING + gutter + 9.0 * ADVANCE,
        y: PADDING + LINE + 4.0,
    };
    app.context.set_now(Duration::from_secs(5));
    app.context.event(Event::pointer_moved(over));
    assert_eq!(
        app.context.next_wake(),
        Some(Duration::from_secs(5) + TOOLTIP_DELAY)
    );
    app.context.set_now(Duration::from_secs(5) + TOOLTIP_DELAY);
    app.frame();
    assert!(lines_and_labels(&app.context).contains(&"cannot find value `oops`".to_owned()));
    // Moving to plain text hides it and nothing new is due.
    app.context.event(Event::pointer_moved(Point {
        x: over.x,
        y: PADDING + 2.0 * LINE + 4.0,
    }));
    assert_eq!(app.context.next_wake(), None);
    app.frame();
    assert!(!lines_and_labels(&app.context).contains(&"cannot find value `oops`".to_owned()));
}

fn lines_and_labels(context: &Context) -> Vec<String> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::StyledText { text, .. } | Primitive::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Moves the host clock and runs a frame, as a host does when a wake is due.
fn at(app: &mut Driven<State>, milliseconds: u64) {
    app.context.set_now(Duration::from_millis(milliseconds));
    app.frame();
}

/// The number the first declared line ends with.
fn first_line(context: &Context) -> usize {
    lines(context)[0]
        .trim_start_matches("line ")
        .parse()
        .unwrap()
}

/// Where the first declared line starts, which is left of the editor's
/// content while the view is scrolled sideways.
fn text_left(context: &Context) -> f32 {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::RichText { rect, .. } => Some(rect.x),
            _ => None,
        })
        .unwrap()
}

/// The top of the first declared line, from that of the editor's content.
fn first_top(context: &Context) -> f32 {
    let top = context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::RichText { rect, .. } => Some(rect.y),
            _ => None,
        });
    top.unwrap() - PADDING
}

#[test]
fn a_drag_held_below_or_above_the_editor_scrolls_it_by_the_clock_until_release() {
    let text: String = (0..1000).map(|n| format!("line {n}\n")).collect();
    let mut app = started(&text);
    at(&mut app, 0);
    app.context.event(Event::pointer_moved(cell(1, 2)));
    app.context.event(Event::pointer_down());
    // Below the 216 px editor, not moving again from here on.
    app.context
        .event(Event::pointer_moved(Point { x: 100.0, y: 300.0 }));
    at(&mut app, 0);
    assert_eq!(first_line(&app.context), 0);
    assert!(app.context.next_wake().is_some());

    at(&mut app, 400);
    at(&mut app, 500);
    let top = first_line(&app.context);
    assert!(top > 5, "{top}");
    at(&mut app, 1000);
    assert!(first_line(&app.context) > top);
    // The selection follows what comes into view.
    let (line, _) = app
        .state()
        .document
        .position(app.state().document.primary().cursor);
    assert!(line > first_line(&app.context), "{line}");
    assert!(app.state().document.selected_text().starts_with("ne 1\n"));

    // The further out the pointer is, the faster the scroll.
    let before = first_line(&app.context);
    at(&mut app, 1100);
    let near = first_line(&app.context) - before;
    app.context
        .event(Event::pointer_moved(Point { x: 100.0, y: 900.0 }));
    let before = first_line(&app.context);
    at(&mut app, 1200);
    assert!(first_line(&app.context) - before > near);

    // Above the editor it scrolls back up.
    app.context
        .event(Event::pointer_moved(Point { x: 100.0, y: 2.0 }));
    let before = first_line(&app.context);
    at(&mut app, 1700);
    assert!(first_line(&app.context) < before);

    app.context.event(Event::pointer_up());
    app.frame();
    let stopped = first_line(&app.context);
    assert_eq!(app.context.next_wake(), None);
    at(&mut app, 3000);
    assert_eq!(first_line(&app.context), stopped);
}

#[test]
fn a_drag_held_past_the_side_scrolls_sideways_and_selects_along_the_line() {
    let line = "x".repeat(300);
    let mut app = started(&format!("{line}\nshort"));
    at(&mut app, 0);
    app.context.event(Event::pointer_moved(cell(0, 2)));
    app.context.event(Event::pointer_down());
    app.context
        .event(Event::pointer_moved(Point { x: 630.0, y: 20.0 }));
    at(&mut app, 0);
    at(&mut app, 400);
    at(&mut app, 500);
    assert!(text_left(&app.context) < PADDING - 50.0);
    assert!(app.state().document.selected_text().len() > 50);
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.context.next_wake(), None);
}

/// The clock alone moves the view: a caret put on a line or a character that
/// the edge cuts is not scrolled into view as well, which took a line or a
/// character with every frame.
#[test]
fn a_drag_held_outside_the_editor_scrolls_as_far_at_every_frame_rate() {
    let below: String = (0..1000).map(|n| format!("line {n}\n")).collect();
    let beside = "x".repeat(300);
    // Ten pixels past the text, where 220 are scrolled in a second.
    for (text, outside) in [
        (&below, Point { x: 100.0, y: 218.0 }),
        (&beside, Point { x: 602.0, y: 20.0 }),
    ] {
        for tick in [4, 20, 100] {
            let mut app = started(text);
            at(&mut app, 0);
            app.context.event(Event::pointer_moved(cell(0, 2)));
            app.context.event(Event::pointer_down());
            app.context.event(Event::pointer_moved(outside));
            for now in (0..=1000).step_by(tick) {
                at(&mut app, now);
            }
            let scrolled = if outside.y > 200.0 {
                first_line(&app.context) as f32 * LINE - first_top(&app.context)
            } else {
                PADDING - text_left(&app.context)
            };
            assert!((scrolled - 220.0).abs() < 1.0, "{tick} ms: {scrolled}");
        }
    }
}

#[test]
fn a_drag_that_moves_no_further_selects_no_more() {
    // The lines scroll sideways, so a bar covers the bottom of the text box,
    // and line 10 with it.
    let text = format!("{}\n", "x".repeat(300)).repeat(40);
    for (place, line) in [
        (Point { x: 588.0, y: 20.0 }, 0),
        (Point { x: 100.0, y: 205.0 }, 9),
        (Point { x: 100.0, y: 207.5 }, 9),
    ] {
        let mut app = started(&text);
        app.context.event(Event::pointer_moved(cell(0, 2)));
        app.context.event(Event::pointer_down());
        app.context.event(Event::pointer_moved(place));
        app.frame();
        let cursor = app.state().document.primary().cursor;
        assert_eq!(app.state().document.position(cursor).0, line, "{place:?}");
        for _ in 0..3 {
            app.context.event(Event::pointer_moved(place));
            app.frame();
            assert_eq!(app.state().document.primary().cursor, cursor, "{place:?}");
        }
    }
}

/// The view does not scroll away from under a press beside the edge, which
/// made a selection of the slightest move of the pointer.
#[test]
fn a_press_at_the_right_edge_selects_what_it_is_on_though_the_pointer_shakes() {
    let press = |clicks: usize| {
        let mut app = started(&"word ".repeat(60));
        for click in 0..clicks {
            if click > 0 {
                app.context.event(Event::pointer_up());
            }
            app.context
                .event(Event::pointer_moved(Point { x: 582.0, y: 20.0 }));
            app.context.event(Event::pointer_down());
            app.frame();
        }
        app.context
            .event(Event::pointer_moved(Point { x: 581.0, y: 20.0 }));
        app.frame();
        app.state().document.primary().range()
    };
    assert_eq!(press(1), 68..68);
    assert_eq!(press(2), 65..69);
}

/// The caret is the document's, which only a message moves.
#[test]
fn a_finger_that_rests_places_the_caret_as_a_tap_does() {
    for held in [20, 600] {
        let mut app = started("alpha beta gamma");
        let finger = |phase| Event::Touch {
            id: 1,
            phase,
            position: cell(0, 9),
            force: None,
            pen: None,
        };
        app.context.event(finger(TouchPhase::Started));
        at(&mut app, held);
        app.context.event(finger(TouchPhase::Ended));
        app.frame();
        let caret = app.state().document.primary().cursor;
        assert_eq!(caret, 9, "after {held} ms");
    }
}

/// In a line with right-to-left text the arrow keys move to a position, as a
/// press does.
#[test]
fn arrow_keys_keep_room_beside_the_caret_whatever_the_direction_of_the_line() {
    let room = |start: &str| {
        let mut app = started(&format!("{start}{}", "x".repeat(300)));
        app.context.set_caret_movement(CaretMovement::Visual);
        app.context.event(Event::pointer_moved(cell(0, 0)));
        app.context.event(Event::pointer_down());
        app.context.event(Event::pointer_up());
        app.frame();
        for _ in 0..90 {
            key(&mut app.context, Key::ArrowRight, false);
            app.frame();
        }
        600.0 - PADDING - app.context.ime_cursor_rect().unwrap().x
    };
    let plain = room("");
    assert!((plain - 2.0 * ADVANCE).abs() < 1.0, "{plain}");
    let mixed = room("x\u{5d0}\u{5d1}\u{5d2} ");
    assert!((mixed - plain).abs() < 1.0, "{mixed}, {plain}");
}

#[test]
fn long_lines_scroll_sideways_with_the_horizontal_wheel_and_the_scrollbar() {
    let mut app = started(&format!("{}\nshort", "x".repeat(300)));
    assert_eq!(text_left(&app.context), PADDING);
    app.context
        .event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
    // Shift with the vertical wheel arrives from the host as this.
    app.context.event(Event::scroll(100.0, 0.0));
    app.frame();
    assert_eq!(text_left(&app.context), PADDING - 100.0);
    app.context.event(Event::scroll(-30.0, 0.0));
    app.frame();
    assert_eq!(text_left(&app.context), PADDING - 70.0);
    // The end of the longest line is the end of the range.
    app.context.event(Event::scroll(100_000.0, 0.0));
    app.frame();
    let end = text_left(&app.context);
    let range = 302.0 * ADVANCE - (600.0 - PADDING * 2.0);
    assert!((end - (PADDING - range)).abs() < 1.0, "{end}");
    // The wheel moves the view, not the caret.
    assert_eq!(app.state().document.primary().cursor, 0);

    // A bar along the bottom edge takes the thumb, and dragging it scrolls.
    let bar = Point {
        x: PADDING + 600.0 - 2.0 * PADDING - 20.0,
        y: 216.0 - 2.0,
    };
    app.context.event(Event::pointer_moved(bar));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_moved(Point {
        x: bar.x - 200.0,
        ..bar
    }));
    app.context.event(Event::pointer_up());
    app.frame();
    assert!(text_left(&app.context) > end);
}

/// The bottom of the last line once the editor is scrolled to its end.
fn last_line_bottom(text: &str) -> f32 {
    let mut app = started(text);
    app.context
        .event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
    app.context.event(Event::scroll(0.0, 100_000.0));
    app.frame();
    app.context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::RichText { rect, .. } => Some(rect.y + rect.height),
            _ => None,
        })
        .fold(f32::MIN, f32::max)
}

#[test]
fn scrolled_to_its_end_the_last_line_stays_clear_of_the_horizontal_scrollbar() {
    let lines: String = (0..30).map(|n| format!("\nline {n}")).collect();
    // The bar along the bottom edge, at its widest while the pointer is on it,
    // starts 10 px above the editor's bottom.
    let bar_top = 216.0 - 10.0;
    let bottom = last_line_bottom(&format!("{}{lines}", "x".repeat(300)));
    assert!(
        bottom <= bar_top,
        "{bottom} runs under the bar at {bar_top}"
    );
    // Without a long line there is no bar, and nothing is kept free for one.
    let bottom = last_line_bottom(&format!("short{lines}"));
    assert!((bottom - (216.0 - PADDING)).abs() < 0.5, "{bottom}");
}

#[test]
fn the_caret_is_kept_in_view_sideways_when_it_moves_and_not_when_the_wheel_scrolls() {
    let mut app = started(&format!("{}\nshort", "x".repeat(300)));
    click(&mut app.context, cell(0, 0));
    app.frame();
    key(&mut app.context, Key::End, false);
    app.frame();
    app.frame();
    let caret = app.context.ime_cursor_rect().unwrap();
    assert!(caret.x > 0.0 && caret.x + caret.width <= PADDING + 584.0 + 0.5);
    assert!(text_left(&app.context) < PADDING - 1000.0);

    key(&mut app.context, Key::Home, false);
    app.frame();
    app.frame();
    assert_eq!(text_left(&app.context), PADDING);

    // Scrolling away leaves the caret where it is until it moves again.
    app.context
        .event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
    app.context.event(Event::scroll(400.0, 0.0));
    app.frame();
    assert_eq!(text_left(&app.context), PADDING - 400.0);
    key(&mut app.context, Key::ArrowRight, false);
    app.frame();
    app.frame();
    assert!((text_left(&app.context) - (PADDING - ADVANCE)).abs() < 0.01);
}

/// How far the editor scrolls sideways, found by sending the wheel far past
/// the end and back. The pointer is over the editor.
fn range_x(app: &mut Driven<State>) -> f32 {
    app.context.event(Event::scroll(100_000.0, 0.0));
    app.frame();
    let range = PADDING - text_left(&app.context);
    app.context.event(Event::scroll(-100_000.0, 0.0));
    app.frame();
    range
}

#[test]
fn the_horizontal_range_comes_from_the_widest_line_wherever_the_view_is_scrolled() {
    // The long line is far below the first screen.
    let mut text: String = (0..200)
        .map(|n| {
            format!(
                "line {n}
"
            )
        })
        .collect();
    text.push_str(&"x".repeat(300));
    let mut app = started(&text);
    app.context
        .event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
    let range = 302.0 * ADVANCE - (600.0 - PADDING * 2.0);
    assert!((range_x(&mut app) - range).abs() < 1.0);

    app.context.event(Event::scroll(0.0, LINE * 100_000.0));
    app.frame();
    assert!(
        lines(&app.context)
            .iter()
            .any(|line| line.starts_with("xxx"))
    );
    assert!((range_x(&mut app) - range).abs() < 1.0);

    // An edit that makes another line the widest moves the range to it, also
    // once that line is out of view again.
    app.state_mut().document.set_selection(0, 0);
    app.state_mut()
        .document
        .apply(TextOp::Insert("z".repeat(500)));
    app.frame();
    app.frame();
    app.context.event(Event::scroll(0.0, LINE * 100_000.0));
    app.frame();
    assert!(
        lines(&app.context)
            .iter()
            .all(|line| !line.starts_with("zzz"))
    );
    let longer = 508.0 * ADVANCE - (600.0 - PADDING * 2.0);
    assert!((range_x(&mut app) - longer).abs() < 1.0);
}

#[test]
fn find_steps_through_and_replaces_matches_that_span_lines() {
    let mut rig = Rig::new("one\ntwo\nthree\none\ntwo");
    rig.app.find.query = "e\ntw".into();
    click(&mut rig.context, cell(0, 1));
    rig.context.event(Event::Editor(EditorCommand::Find));
    rig.frame();
    rig.frame();
    rig.context.event(Event::Editor(EditorCommand::FindNext));
    rig.frame();
    assert_eq!(rig.app.document.primary().range(), 2..6);
    rig.context.event(Event::Editor(EditorCommand::FindNext));
    rig.frame();
    assert_eq!(rig.app.document.primary().range(), 16..20);
    assert_eq!(rig.app.find.matches(), [2..6, 16..20]);

    rig.app.find.replacement = "-".into();
    rig.context.event(Event::Editor(EditorCommand::Replace));
    rig.frame();
    rig.frame();
    press(&mut rig, Role::Button, "Replace all");
    assert_eq!(rig.app.document.text(), "on-o\nthree\non-o");
}

#[test]
fn replace_all_leaves_one_caret_so_typing_afterwards_inserts_once() {
    let mut rig = Rig::new("x a x\nb x c x\nx");
    rig.app.find.query = "x".into();
    rig.app.find.replacement = "y".into();
    click(&mut rig.context, cell(0, 1));
    let editor = rig.context.focused();
    rig.context.event(Event::Editor(EditorCommand::Replace));
    rig.frame();
    rig.frame();
    assert_eq!(rig.app.find.matches().len(), 5);
    press(&mut rig, Role::Button, "Replace all");
    assert_eq!(rig.app.document.text(), "y a y\nb y c y\ny");
    assert_eq!(rig.app.document.selections().len(), 1);

    press(&mut rig, Role::TextInput, "Find");
    key(&mut rig.context, Key::Escape, false);
    rig.frame();
    rig.frame();
    assert_eq!(rig.context.focused(), editor);
    insert(&mut rig.context, "X");
    rig.frame();
    assert_eq!(rig.app.document.text(), "y a y\nb y c y\nyX");

    // The typing is one step and the replacement is one more.
    rig.context.event(Event::Text(TextEdit::Undo));
    rig.frame();
    assert_eq!(rig.app.document.text(), "y a y\nb y c y\ny");
    rig.context.event(Event::Text(TextEdit::Undo));
    rig.frame();
    assert_eq!(rig.app.document.text(), "x a x\nb x c x\nx");
}

#[test]
fn replace_leaves_one_caret_whatever_it_selects_next() {
    let mut rig = Rig::new("x a x");
    rig.app.find.query = "x".into();
    rig.app.find.replacement = "y".into();
    click(&mut rig.context, cell(0, 0));
    rig.context.event(Event::Editor(EditorCommand::Replace));
    rig.frame();
    rig.frame();
    // Each press selects or replaces one match; the last has no next one.
    for text in ["x a x", "y a x", "y a y"] {
        press(&mut rig, Role::Button, "Replace");
        assert_eq!(rig.app.document.text(), text);
        assert_eq!(rig.app.document.selections().len(), 1, "{text}");
    }
}

#[test]
fn an_editor_that_loses_the_keyboard_or_turns_read_only_drops_its_composition() {
    let compose = |app: &mut Driven<State>| {
        click(&mut app.context, cell(0, 1));
        app.frame();
        app.context.event(Event::Text(TextEdit::Preedit {
            text: "にほ".into(),
            selection: Some((6, 6)),
        }));
        app.frame();
        assert_eq!(lines(&app.context), ["aにほb"]);
    };

    let mut app = started("ab");
    compose(&mut app);
    // A press outside every widget takes the keyboard.
    click(&mut app.context, Point { x: 630.0, y: 390.0 });
    app.frame();
    assert_eq!(app.context.focused(), None);
    assert_eq!(lines(&app.context), ["ab"]);

    let mut app = started("ab");
    compose(&mut app);
    app.state_mut().read_only = true;
    app.frame();
    assert!(!app.context.composing_text());
    assert_eq!(lines(&app.context), ["ab"]);
}

/// A press of the primary button with Shift held.
fn shift_down() -> Event {
    Event::PointerDown {
        button: PointerButton::Primary,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    }
}

/// The number a message was given as argument `name`.
fn number(args: &[(&str, glassmere_core::MessageArg)], name: &str) -> String {
    match args.iter().find(|(key, _)| *key == name) {
        Some((_, glassmere_core::MessageArg::Number(number))) => number.to_string(),
        _ => panic!("no number {name}"),
    }
}

/// German texts for the find bar, longer than the English ones.
struct German;

impl glassmere_core::Messages for German {
    fn locale(&self) -> &str {
        "de"
    }

    fn text(&self, key: &str, args: &[(&str, glassmere_core::MessageArg)]) -> Option<String> {
        let text = match key {
            "glassmere-find" => "Suchen".into(),
            "glassmere-find-previous" => "Vorheriger".into(),
            "glassmere-find-next" => "Nächster".into(),
            "glassmere-find-match-case" => "Groß-/Kleinschreibung".into(),
            "glassmere-find-whole-word" => "Ganzes Wort".into(),
            "glassmere-find-regex" => "Regulärer Ausdruck".into(),
            "glassmere-find-none" => "Keine Ergebnisse".into(),
            "glassmere-find-position" => {
                format!("{} von {}", number(args, "index"), number(args, "total"))
            }
            "glassmere-find-total" => format!("{} Ergebnisse", number(args, "total")),
            "glassmere-replace" => "Ersetzen".into(),
            "glassmere-replace-all" => "Alle ersetzen".into(),
            _ => return None,
        };
        Some(text)
    }
}

/// Arabic count texts: a right-to-left language whose forms differ in length.
struct Arabic;

impl glassmere_core::Messages for Arabic {
    fn locale(&self) -> &str {
        "ar"
    }

    fn text(&self, key: &str, args: &[(&str, glassmere_core::MessageArg)]) -> Option<String> {
        let text = match key {
            "glassmere-find-none" => "لا توجد نتائج".into(),
            "glassmere-find-position" => {
                format!("{} من {}", number(args, "index"), number(args, "total"))
            }
            "glassmere-find-total" => format!("{} نتيجة", number(args, "total")),
            _ => return None,
        };
        Some(text)
    }
}

/// A rig with the bar open for "ab" over twelve matches, in a language.
fn find_rig(language: &str, width: f32, height: f32) -> Rig {
    let mut find = FindState::default();
    find.open = true;
    find.replace = true;
    find.query = "ab".into();
    let mut rig = Rig::sized(&"ab ".repeat(12), width, height, find);
    rig.app.find.refresh(&rig.app.document);
    match language {
        "German" => rig.context.set_messages(Some(Box::new(German))),
        "Arabic" => {
            rig.context.set_messages(Some(Box::new(Arabic)));
            rig.context.set_direction(glassmere_core::Direction::Rtl);
        }
        _ => {}
    }
    rig.frame();
    rig.frame();
    rig
}

fn bar_height(rig: &Rig) -> f32 {
    support::bounds(&rig.context, &["editor", "$find"]).height
}

#[test]
fn the_find_bar_wraps_to_fit_a_narrow_editor_in_any_language_and_direction() {
    let document = TextDocument::from_text("ab ab ab");
    let mut find = FindState::default();
    find.open = true;
    find.replace = true;
    find.query = "ab".into();
    find.refresh(&document);
    for german in [false, true] {
        for direction in [
            glassmere_core::Direction::Ltr,
            glassmere_core::Direction::Rtl,
        ] {
            for width in [1100.0, 700.0, 480.0, 320.0] {
                let mut context = Context::new();
                context.set_direction(direction);
                if german {
                    context.set_messages(Some(Box::new(German)));
                }
                for _ in 0..2 {
                    context.run(Size::new(1200.0, 600.0), &mut MonospaceMeasurer, |ui| {
                        ui.keyed("editor", |ui| {
                            ui.code_editor(
                                &document,
                                CodeEditorOptions {
                                    label: "Source".into(),
                                    style: Style::default()
                                        .width(Length::Px(width))
                                        .height(Length::Px(400.0)),
                                    find: Some(&find),
                                    ..CodeEditorOptions::default()
                                },
                                |_| (),
                            );
                        });
                    });
                }
                let editor = support::bounds(&context, &["editor"]);
                let case = format!("{width} px, {direction:?}, German {german}");
                let mut nodes = vec![context.find(&["editor", "$find"]).unwrap()];
                let mut controls = 0;
                while let Some(id) = nodes.pop() {
                    let node = context.node(id).unwrap();
                    let b = node.bounds;
                    assert!(
                        b.x >= editor.x - 0.5
                            && b.y >= editor.y - 0.5
                            && b.x + b.width <= editor.x + editor.width + 0.5
                            && b.y + b.height <= editor.y + editor.height + 0.5,
                        "{case}: {:?} at {b:?} is outside the editor at {editor:?}",
                        node.semantics.label,
                    );
                    controls += 1;
                    nodes.extend(node.children);
                }
                assert!(controls >= 12, "{case}: only {controls} nodes in the bar");
                // The text is still below the bar, with room for two lines.
                let area = support::bounds(&context, &["editor", "$area"]);
                let bar = support::bounds(&context, &["editor", "$find"]);
                assert!(
                    area.y >= bar.y + bar.height,
                    "{case}: the text overlaps the bar"
                );
                assert!(area.height >= 2.0 * 20.0, "{case}: the text has {area:?}");
            }
        }
    }
}

#[test]
fn the_find_bar_counts_a_single_match_in_the_singular() {
    let mut find = FindState::default();
    find.open = true;
    find.query = "ab".into();
    // The caret is at the start, off the one match, so the bar counts it.
    let mut rig = Rig::sized("cd ab", 1000.0, 216.0, find);
    rig.app.find.refresh(&rig.app.document);
    rig.frame();
    rig.frame();
    assert!(support::shows(&rig.context, "1 result"));
    assert!(!support::shows(&rig.context, "1 results"));
}

#[test]
fn stepping_through_matches_never_changes_the_height_of_the_find_bar() {
    for language in ["English", "German", "Arabic"] {
        for width in [1100.0, 700.0, 480.0, 320.0] {
            let mut rig = find_rig(language, width, 400.0);
            let height = bar_height(&rig);
            let case = format!("{language}, {width} px");
            // From "12 results" through "1 of 12" to "12 of 12" and round again.
            for step in 0..14 {
                rig.context.event(Event::Editor(EditorCommand::FindNext));
                rig.frame();
                assert_eq!(bar_height(&rig), height, "{case}, step {step}");
            }
            // No match and no query have their own words, and the same room.
            for query in ["zz", ""] {
                rig.app.find.query = query.into();
                rig.app.find.refresh(&rig.app.document);
                rig.frame();
                rig.frame();
                assert_eq!(bar_height(&rig), height, "{case}, query {query:?}");
            }
        }
    }
}

#[test]
fn the_find_bar_takes_two_lines_at_the_width_of_the_localization_example() {
    // 704 px: the example's 760 px window less its padding.
    let rig = find_rig("English", 704.0, 400.0);
    // A line of the bar is 44 px, with the 6 px between lines.
    assert!(bar_height(&rig) <= 2.0 * 44.0 + 6.0, "{}", bar_height(&rig));
}

#[test]
fn the_text_keeps_room_for_three_lines_below_the_find_bar_at_any_width() {
    for language in ["English", "German", "Arabic"] {
        for width in [1100.0, 700.0, 480.0, 320.0] {
            let rig = find_rig(language, width, 400.0);
            let area = support::bounds(&rig.context, &["editor", "$area"]);
            assert!(
                area.height >= 3.0 * LINE + 2.0 * PADDING,
                "{language}, {width} px: the text has {area:?} below a bar of {}",
                bar_height(&rig)
            );
        }
    }
}

fn press_at(context: &mut Context, at: Point) {
    context.event(Event::pointer_moved(at));
    context.event(Event::pointer_down());
}

/// A pointer that jitters after a double or triple click must not shrink the
/// word or line it took; dragging on extends from it.
#[test]
fn a_drag_after_a_double_or_triple_click_keeps_what_the_click_took() {
    let mut app = started("alpha beta gamma\ndelta");
    app.context.set_now(Duration::from_secs(10));
    click(&mut app.context, cell(0, 8));
    app.context.set_now(Duration::from_millis(10_100));
    press_at(&mut app.context, cell(0, 8));
    app.frame();
    assert_eq!(app.state().document.selected_text(), "beta");
    app.context.event(Event::pointer_moved(cell(0, 8)));
    app.frame();
    assert_eq!(app.state().document.selected_text(), "beta");
    app.context.event(Event::pointer_moved(cell(0, 2)));
    app.frame();
    assert_eq!(app.state().document.selected_text(), "pha beta");
    app.context.event(Event::pointer_moved(cell(0, 13)));
    app.frame();
    assert_eq!(app.state().document.selected_text(), "beta ga");
    app.context.event(Event::pointer_up());

    app.context.set_now(Duration::from_secs(20));
    click(&mut app.context, cell(0, 8));
    app.context.set_now(Duration::from_millis(20_100));
    click(&mut app.context, cell(0, 8));
    app.context.set_now(Duration::from_millis(20_200));
    press_at(&mut app.context, cell(0, 8));
    app.frame();
    app.context.event(Event::pointer_moved(cell(0, 9)));
    app.frame();
    app.context.event(Event::pointer_up());
    assert_eq!(app.state().document.selected_text(), "alpha beta gamma\n");
}

#[test]
fn shift_click_in_quick_succession_extends_and_takes_no_word() {
    let mut app = started("alpha beta gamma");
    app.context.set_now(Duration::from_secs(10));
    click(&mut app.context, cell(0, 0));
    app.frame();
    for at in [8_u64, 9] {
        app.context
            .set_now(Duration::from_millis(10_000 + at * 100));
        app.context.event(Event::pointer_moved(cell(0, 8)));
        app.context.event(shift_down());
        app.context.event(Event::pointer_up());
        app.frame();
        assert_eq!(app.state().document.selected_text(), "alpha be");
    }
}

#[test]
fn an_editor_of_unbounded_height_declares_without_panicking() {
    for height in [f32::INFINITY, f32::MAX, f32::NAN] {
        let view = move |state: &State, ui: &mut Ui<'_, Action<State>>| {
            let options = CodeEditorOptions {
                style: Style::default().height(Length::Px(height)),
                ..CodeEditorOptions::default()
            };
            ui.code_editor(
                &state.document,
                options,
                on(|s: &mut State, op: TextOp| s.document.apply(op)),
            );
        };
        Driven::new(ROOT, State::new("a\nb"), view).frame();
    }
}

#[test]
fn a_new_font_size_shapes_the_lines_again() {
    let mut app = started("abcdefgh");
    click(&mut app.context, cell(0, 8));
    app.frame();
    let small = app.context.ime_cursor_rect().unwrap().x;
    app.state_mut().font_size = 28.0;
    app.frame();
    app.frame();
    let large = app.context.ime_cursor_rect().unwrap().x;
    assert!(
        (large - PADDING - 2.0 * (small - PADDING)).abs() < 0.5,
        "{small} {large}"
    );
}

#[test]
fn escape_applies_to_one_tab_only() {
    let mut app = Driven::new(ROOT, State::new("ab"), |state, ui| {
        editor(state, ui);
        ui.button("after");
    });
    app.frame();
    click(&mut app.context, cell(0, 0));
    app.frame();
    let area = app.context.focused().unwrap();
    key(&mut app.context, Key::Escape, false);
    key(&mut app.context, Key::Tab, false);
    app.frame();
    assert_ne!(app.context.focused(), Some(area));
    key(&mut app.context, Key::Tab, true);
    app.frame();
    assert_eq!(app.context.focused(), Some(area));
    key(&mut app.context, Key::Tab, false);
    app.frame();
    assert_eq!(app.context.focused(), Some(area));
    assert_eq!(app.state().document.text(), "    ab");
}

#[test]
fn an_edit_brings_an_unmoved_caret_back_into_view() {
    let text: String = (0..200).map(|n| format!("line {n}\n")).collect();
    let mut app = started(&text);
    click(&mut app.context, cell(0, 0));
    app.frame();
    app.context.event(Event::pointer_moved(cell(2, 2)));
    app.context.event(Event::scroll(0.0, LINE * 100.0));
    app.frame();
    assert!(!lines(&app.context).contains(&"line 0".to_owned()));
    key(&mut app.context, Key::Delete, false);
    app.frame();
    app.frame();
    assert_eq!(app.state().document.line(0), "ine 0");
    assert_eq!(lines(&app.context)[0], "ine 0");
}

#[test]
fn marks_after_a_composition_move_with_the_text() {
    let mut app = started("ab cd");
    click(&mut app.context, cell(0, 0));
    app.frame();
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "XY".into(),
        selection: None,
    }));
    app.state_mut().diagnostics = vec![Diagnostic {
        range: 3..5,
        severity: Severity::Error,
        message: "bad".into(),
    }];
    app.frame();
    let underline = app
        .context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Quad { rect, .. } if rect.height == 2.0 => Some(*rect),
            _ => None,
        })
        .unwrap();
    assert!(
        (underline.x - (PADDING + 5.0 * ADVANCE)).abs() < 0.5,
        "{underline:?}"
    );
}

#[test]
fn the_caret_stays_in_view_in_an_editor_narrower_than_two_characters() {
    let mut app = Driven::new(ROOT, State::new("abcdef"), |state: &State, ui| {
        ui.keyed("area", |ui| {
            ui.code_editor(
                &state.document,
                CodeEditorOptions {
                    style: Style::default()
                        .width(Length::Px(12.0))
                        .height(Length::Px(100.0)),
                    font_size: 16.0,
                    line_numbers: false,
                    ..CodeEditorOptions::default()
                },
                on(|s: &mut State, op: TextOp| s.document.apply(op)),
            );
        });
    });
    app.frame();
    let id = app.context.find(&["area", "$area"]).unwrap();
    let bounds = app.context.node(id).unwrap().bounds;
    click(
        &mut app.context,
        Point {
            x: bounds.x + 1.0,
            y: bounds.y + 5.0,
        },
    );
    app.context.event(Event::Text(TextEdit::Move {
        direction: TextMove::End,
        select: false,
        word: false,
    }));
    app.frame();
    app.frame();
    let bounds = app.context.node(id).unwrap().bounds;
    let caret = app.context.ime_cursor_rect().unwrap();
    // A caret out of view is clipped to nothing.
    assert!(caret.width > 0.0, "{caret:?} {bounds:?}");
}

#[test]
fn a_new_editor_taller_than_guessed_shows_all_its_lines_without_input() {
    let document = TextDocument::from_text(&"line\n".repeat(300));
    let mut driven = Driven::new(Size::new(400.0, 2000.0), document, |document, ui| {
        ui.column(Style::default().height(Length::Percent(1.0)), |ui| {
            let options = CodeEditorOptions {
                style: Style::default().grow(1.0),
                ..CodeEditorOptions::default()
            };
            ui.text_area(document, options, |_| {
                std::rc::Rc::new(|_: &mut TextDocument| {})
            });
        });
    });
    driven.frame();
    // 2000 pixels hold ninety lines and more of the default size.
    assert!(lines(&driven.context).len() > 90);
    assert!(!driven.frame().declared, "and it is settled");
}
