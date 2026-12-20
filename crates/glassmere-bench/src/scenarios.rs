//! The list of scenarios: a name, what it measures and how it is built from
//! the applications and steps of the other modules.

use crate::apps::{
    Article, CELLS, Change, Controls, ControlsMsg, Form, FormMsg, List, ListMsg, NODES, Outline,
    OutlineMsg, Panes, Picker, ROWS, SHOWN, Sidebar, Source, SourceMsg, TABS, Tabbed, Table,
    TableMsg, Wall, WallMsg, controls_part, part,
};
use crate::harness::{Measure, Step, WINDOW, frames, text_system};
use crate::steps::{Paint, Paints, Photo, Shapes, Visit};
use glassmere_core::{Action, App, Context, Event, ItemId, Key, Modifiers, TextEdit, TextMove};
use glassmere_scene::{MonospaceMeasurer, Point, Rect, Size};
use std::time::Duration;

/// One scenario: its name, what it measures, and how it starts.
pub struct Scenario {
    pub name: &'static str,
    pub about: &'static str,
    /// Builds the scenario, which is not measured.
    pub build: fn() -> Box<dyn Step>,
}

fn form(rows: usize, change: Change) -> Box<dyn Step> {
    frames(Form::new(rows, change), MonospaceMeasurer, |run| {
        run.frame([FormMsg::Tick]);
    })
}

/// The wall of `cells` cells, retargeted every twentieth frame.
fn wall(cells: usize) -> Box<dyn Step> {
    let mut at = 0u64;
    frames(Wall::new(cells), MonospaceMeasurer, move |run| {
        at += 1;
        // Sixteen milliseconds a frame.
        run.context.set_now(Duration::from_millis(at * 16));
        if at.is_multiple_of(20) {
            run.frame([WallMsg::Retarget((at / 20).is_multiple_of(2))]);
        } else {
            run.frame([]);
        }
    })
}

/// The table, taken to a pseudo-random row each frame, so that every row it
/// shows is new.
fn jump(measurer: impl Measure + 'static) -> Box<dyn Step> {
    // xorshift64 from a fixed seed.
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    frames(Table::new(), measurer, move |run| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        run.frame([TableMsg::Reveal((random % ROWS as u64) as usize)]);
    })
}

/// A character typed into a document of `lines` lines, or erased from it.
fn typing(lines: usize) -> Box<dyn Step> {
    let mut typed = false;
    frames(Source::new(lines), MonospaceMeasurer, move |run| {
        // Typed and erased in turn, so that the line stays the length it was
        // however long the scenario runs.
        typed = !typed;
        run.frame([if typed {
            SourceMsg::Type("x".into())
        } else {
            SourceMsg::Erase
        }]);
    })
}

/// Gives the widget at `path` the keyboard, as a click on it would.
fn focus(context: &mut Context, path: &[&str]) {
    let widget = context.find(path).expect("the widget the keys go to");
    assert!(
        context.action(widget, Action::Focus),
        "{path:?} refused the focus"
    );
}

/// The box of the widget at `path`.
fn bounds(context: &Context, path: &[&str]) -> Rect {
    let widget = context.find(path).expect("the widget");
    context.node(widget).expect("the widget").bounds
}

/// Rows the selection of `table/select` and `tree/select` moves down before
/// Home takes it back to the top, so that it stays in the data however long
/// the scenario runs.
const SELECT_LAP: usize = 50_000;

/// `ArrowDown` in the rows at `rows`, from the first row on, and Home after
/// `SELECT_LAP` of them. `selected` says which row is selected, which Home
/// is checked against.
fn select_down<A: App + 'static>(
    app: A,
    rows: &'static [&'static str],
    selected: fn(&A) -> Option<ItemId>,
) -> Box<dyn Step> {
    let mut at = 0usize;
    frames(app, MonospaceMeasurer, move |run| {
        if at == 0 {
            focus(&mut run.context, rows);
        }
        let home = at.is_multiple_of(SELECT_LAP);
        let handled = run.key(if home { Key::Home } else { Key::ArrowDown });
        assert!(handled, "step {at}: the key reached no widget");
        run.frame([]);
        if home {
            assert_eq!(selected(&run.app), Some(ItemId(0)), "step {at}: Home");
        }
        at += 1;
    })
}

/// Lines the caret of `editor/cursor` moves down before it goes back to the
/// top.
const CURSOR_LAP: usize = 10_000;

/// Lines the selection of `editor/select` grows by before it is dropped and
/// starts again at the top.
const SELECT_LINES: usize = 1_000;

/// The caret to the top of the document, as Ctrl+Home does, which drops a
/// selection.
fn to_top() -> Event {
    Event::Text(TextEdit::Move {
        direction: TextMove::DocumentStart,
        select: false,
        word: false,
    })
}

/// The line the caret of an editor is on.
fn caret_line(source: &Source) -> usize {
    let document = source.document();
    document.position(document.primary().cursor).0
}

/// Every scenario, in the order they are listed and run.
///
/// # Panics
///
/// A scenario's `build` panics when the app it measures lacks a widget it
/// drives, such as the combo box at `page/pick`.
#[must_use]
pub fn scenarios() -> Vec<Scenario> {
    [
        form_frames(),
        form_input(),
        input_processing(),
        controls_frames(),
        applications(),
        collections(),
        editor(),
        lists(),
        sizes(),
        panes(),
        rendering(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The form declared again, changed in every way and resized.
fn form_frames() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "form/idle",
            about: "1,200 widgets and a frame with no input: nothing should run",
            build: || {
                frames(Form::new(300, Change::Heading), MonospaceMeasurer, |run| {
                    run.frame([]);
                })
            },
        },
        Scenario {
            name: "form/redeclare",
            about: "1,200 widgets declared again and found unchanged: declare and reconcile",
            build: || form(300, Change::Heading),
        },
        Scenario {
            name: "form/memo",
            about: "the same, each row behind Ui::memo: what skipping a subtree costs",
            build: || {
                frames(Form::memoized(300), MonospaceMeasurer, |run| {
                    run.frame([FormMsg::Tick]);
                })
            },
        },
        Scenario {
            name: "form/repaint",
            about: "every row a new colour: declare, reconcile and paint",
            build: || form(300, Change::Colours),
        },
        Scenario {
            name: "form/relayout",
            about: "every row a new text: measure, layout and paint as well",
            build: || form(300, Change::Texts),
        },
        Scenario {
            name: "form/one-row",
            about: "the text of one row changes, as most frames of an application go",
            build: || form(300, Change::OneRow),
        },
        Scenario {
            name: "form/resize",
            about: "the same form in a window that changes width every frame",
            build: || {
                let mut wide = false;
                frames(
                    Form::new(300, Change::Heading),
                    MonospaceMeasurer,
                    move |run| {
                        wide = !wide;
                        run.size = Size::new(if wide { 1200.0 } else { 1000.0 }, 800.0);
                        run.frame([]);
                    },
                )
            },
        },
    ]
}

/// The form under the pointer, the wheel and the keys.
fn form_input() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "form/hover",
            about: "the pointer moves to another widget: a hit test and two repaints",
            build: || {
                let mut at = 0usize;
                frames(
                    Form::new(300, Change::Heading),
                    MonospaceMeasurer,
                    move |run| {
                        // The field, the checkbox and the button of one row
                        // after another.
                        at += 1;
                        let over = part(&run.context, at / 3 % SHOWN, 1 + at % 3);
                        run.context.event(Event::pointer_moved(Point {
                            x: over.x + over.width / 2.0,
                            y: over.y + over.height / 2.0,
                        }));
                        run.frame([]);
                    },
                )
            },
        },
        Scenario {
            name: "form/scroll",
            about: "the wheel scrolls the form: every box moves, nothing is declared",
            build: || {
                let mut at = 0usize;
                frames(
                    Form::new(300, Change::Heading),
                    MonospaceMeasurer,
                    move |run| {
                        if at == 0 {
                            run.context
                                .event(Event::pointer_moved(Point { x: 600.0, y: 400.0 }));
                        }
                        // Down sixteen notches, then back up them.
                        let down = (at / 16).is_multiple_of(2);
                        at += 1;
                        run.context
                            .event(Event::scroll(0.0, if down { 120.0 } else { -120.0 }));
                        run.frame([]);
                    },
                )
            },
        },
        Scenario {
            name: "form/interact",
            about: "a checkbox clicked, a field focused, typed in and erased, Tab, a button",
            build: || {
                let mut at = 0usize;
                frames(
                    Form::new(300, Change::Heading),
                    MonospaceMeasurer,
                    move |run| {
                        let row = at / 6 % 8;
                        let handled = match at % 6 {
                            0 => run.click(part(&run.context, row, 2)),
                            1 => run.click(part(&run.context, row, 1)),
                            2 => run.context.event(Event::Text(TextEdit::Insert("a".into()))),
                            3 => run
                                .context
                                .event(Event::Text(TextEdit::Backspace { word: false })),
                            4 => run.key(Key::Tab),
                            _ => run.click(part(&run.context, row, 3)),
                        };
                        assert!(handled, "step {at}: the input reached no widget");
                        at += 1;
                        run.frame([]);
                    },
                )
            },
        },
    ]
}

/// The settings page: a switch, radio buttons, a progress bar, a spinner and
/// a collapsible section in each row, declared, hovered and used.
fn controls_frames() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "controls/redeclare",
            about: "100 rows of a switch, radios, progress, spinner and section declared again, found unchanged",
            build: || {
                frames(Controls::new(100), MonospaceMeasurer, |run| {
                    run.frame([ControlsMsg::Tick]);
                })
            },
        },
        Scenario {
            name: "controls/hover",
            about: "the pointer moves to the next part of a row, then of the next row: a hit test and two repaints",
            build: || {
                let mut at = 0usize;
                frames(Controls::new(100), MonospaceMeasurer, move |run| {
                    at += 1;
                    let over = controls_part(&run.context, at / 8 % SHOWN, at % 8);
                    run.context.event(Event::pointer_moved(Point {
                        x: over.x + over.width / 2.0,
                        y: over.y + over.height / 2.0,
                    }));
                    run.frame([]);
                })
            },
        },
        Scenario {
            name: "controls/interact",
            about: "a switch and a radio clicked, ArrowDown in the radios, Enter on a section header, Tab",
            build: || {
                let mut at = 0usize;
                frames(Controls::new(100), MonospaceMeasurer, move |run| {
                    let row = at / 5 % 8;
                    let handled = match at % 5 {
                        0 => run.click(controls_part(&run.context, row, 1)),
                        1 => run.click(controls_part(&run.context, row, 2 + row % 3)),
                        2 => run.key(Key::ArrowDown),
                        3 => {
                            let header = run
                                .context
                                .find(&["controls", &row.to_string(), "section", "$header"])
                                .expect("the section header");
                            // The section opens when the key is let go.
                            run.context.action(header, Action::Focus)
                                && run.key(Key::Enter)
                                && run.context.event(Event::KeyUp(Key::Enter))
                        }
                        _ => run.key(Key::Tab),
                    };
                    assert!(handled, "step {at}: the input reached no widget");
                    at += 1;
                    run.frame([]);
                })
            },
        },
    ]
}

/// The form measured with real shaping, then the other applications.
fn applications() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "form/relayout-shaped",
            about: "form/relayout with real text shaping in place of the monospace measurer",
            build: || {
                frames(Form::new(300, Change::Texts), text_system(), |run| {
                    run.frame([FormMsg::Tick]);
                })
            },
        },
        Scenario {
            name: "combo/navigate",
            about: "a combo box opened, three arrow keys, Enter, and a frame after",
            build: || {
                let mut at = 0usize;
                frames(Picker::new(), MonospaceMeasurer, move |run| {
                    let handled = match at % 6 {
                        0 => {
                            let combo = run.context.find(&["page", "pick"]).expect("the combo box");
                            run.context.action(combo, Action::Expand)
                        }
                        1..=3 => run.key(Key::ArrowDown),
                        4 => run.key(Key::Enter),
                        _ => true,
                    };
                    assert!(handled, "step {at}: the input reached no widget");
                    at += 1;
                    run.frame([]);
                })
            },
        },
        Scenario {
            name: "animation/transitions",
            about: "400 cells easing to a colour that changes every twentieth frame",
            build: || wall(CELLS),
        },
        Scenario {
            name: "table/scroll",
            about: "a grid of 1,000,000 rows scrolled ten rows a frame",
            build: || {
                let mut row = 0;
                frames(Table::new(), MonospaceMeasurer, move |run| {
                    row = (row + 10) % (ROWS - 100);
                    run.frame([TableMsg::Reveal(row)]);
                })
            },
        },
        Scenario {
            name: "tree/scroll",
            about: "a tree of 100,000 expanded nodes scrolled ten rows a frame",
            build: || {
                let mut row = 0;
                frames(Outline::new(), MonospaceMeasurer, move |run| {
                    row = (row + 10) % (NODES - 100);
                    run.frame([OutlineMsg::Reveal(row)]);
                })
            },
        },
        Scenario {
            name: "table/scroll-unrevised",
            about: "table/scroll with a model that gives no row revisions: every row declared",
            build: || {
                let mut row = 0;
                frames(Table::unrevised(), MonospaceMeasurer, move |run| {
                    row = (row + 10) % (ROWS - 100);
                    run.frame([TableMsg::Reveal(row)]);
                })
            },
        },
        Scenario {
            name: "tree/scroll-unrevised",
            about: "tree/scroll with a model that gives no row revisions: every row declared",
            build: || {
                let mut row = 0;
                frames(Outline::unrevised(), MonospaceMeasurer, move |run| {
                    row = (row + 10) % (NODES - 100);
                    run.frame([OutlineMsg::Reveal(row)]);
                })
            },
        },
        Scenario {
            name: "editor/type",
            about: "a character typed into a 40,000-line document, or erased from it",
            build: || typing(40_000),
        },
        Scenario {
            name: "text/wrap-resize",
            about: "40 wrapped paragraphs in a window dragged narrower and wider, with real shaping",
            build: || {
                let mut at = 0usize;
                frames(Article::new(), text_system(), move |run| {
                    // Thirty widths eight pixels apart, there and back, as
                    // a window being resized passes through them.
                    at += 1;
                    let along = at % 60;
                    let notch = if along < 30 { along } else { 60 - along };
                    run.size = Size::new(900.0 + notch as f32 * 8.0, 800.0);
                    run.frame([]);
                })
            },
        },
    ]
}

/// The table and the tree, moved about as a user does.
fn collections() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "table/jump",
            about: "a grid of 1,000,000 rows jumps to a pseudo-random row each frame",
            build: || jump(MonospaceMeasurer),
        },
        Scenario {
            name: "table/jump-shaped",
            about: "table/jump with real text shaping in place of the monospace measurer",
            build: || jump(text_system()),
        },
        Scenario {
            name: "table/select",
            about: "ArrowDown moves the selection to the next row of a grid of 1,000,000 rows",
            build: || select_down(Table::new(), &["grid", "$rows"], Table::selected),
        },
        Scenario {
            name: "table/cell",
            about: "the text of one visible cell of a grid of 1,000,000 rows changes",
            build: || {
                let mut at = 0usize;
                frames(Table::new(), MonospaceMeasurer, move |run| {
                    // The six columns of each of the first twenty rows, which
                    // are on screen, in turn.
                    let (row, column) = (at % (2 * SHOWN), at / (2 * SHOWN) % 6);
                    at += 1;
                    run.frame([TableMsg::Cell(row, column, format!("edit {at}"))]);
                })
            },
        },
        Scenario {
            name: "tree/toggle",
            about: "the first branch of a tree of 100,000 nodes collapsed, then expanded",
            build: || {
                let mut open = true;
                frames(Outline::new(), MonospaceMeasurer, move |run| {
                    open = !open;
                    run.frame([OutlineMsg::Collapse(open)]);
                })
            },
        },
        Scenario {
            name: "tree/select",
            about: "ArrowDown moves the selection to the next node of a tree of 100,000 nodes",
            build: || select_down(Outline::new(), &["tree"], Outline::selected),
        },
    ]
}

/// The code editor, in the document the others use, under the keys and the wheel.
fn editor() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "editor/cursor",
            about: "ArrowDown moves the caret one line down in a 40,000-line document, \
                    back to the top after 10,000 lines",
            build: || {
                let mut at = 0usize;
                frames(Source::new(40_000), MonospaceMeasurer, move |run| {
                    if at == 0 {
                        focus(&mut run.context, &["editor", "$area"]);
                    }
                    let top = at % CURSOR_LAP == CURSOR_LAP - 1;
                    let handled = if top {
                        run.context.event(to_top())
                    } else {
                        run.key(Key::ArrowDown)
                    };
                    assert!(handled, "step {at}: the key reached no widget");
                    run.frame([]);
                    if top {
                        assert_eq!(caret_line(&run.app), 0, "step {at}: back to the top");
                    }
                    at += 1;
                })
            },
        },
        Scenario {
            name: "editor/select",
            about: "Shift+ArrowDown extends the selection by a line in a 40,000-line document, \
                    which restarts at the top after 1,000 lines",
            build: || {
                let mut at = 0usize;
                frames(Source::new(40_000), MonospaceMeasurer, move |run| {
                    if at == 0 {
                        focus(&mut run.context, &["editor", "$area"]);
                    }
                    let restart = at % SELECT_LINES == SELECT_LINES - 1;
                    let handled = if restart {
                        run.context.event(to_top())
                    } else {
                        run.context.event(Event::KeyDown {
                            key: Key::ArrowDown,
                            modifiers: Modifiers {
                                shift: true,
                                ..Modifiers::default()
                            },
                            repeat: false,
                        })
                    };
                    assert!(handled, "step {at}: the key reached no widget");
                    run.frame([]);
                    if restart {
                        let selection = run.app.document().primary();
                        assert_eq!(selection.anchor, selection.cursor, "step {at}: collapsed");
                        assert_eq!(caret_line(&run.app), 0, "step {at}: back to the top");
                    }
                    at += 1;
                })
            },
        },
        Scenario {
            name: "editor/scroll",
            about: "the wheel scrolls a 40,000-line document down, then back up",
            build: || {
                let mut at = 0usize;
                frames(Source::new(40_000), MonospaceMeasurer, move |run| {
                    if at == 0 {
                        // Over the editor, which is the top 320 pixels.
                        run.context
                            .event(Event::pointer_moved(Point { x: 600.0, y: 160.0 }));
                    }
                    // Down sixteen notches, then back up them.
                    let down = (at / 16).is_multiple_of(2);
                    let handled = run
                        .context
                        .event(Event::scroll(0.0, if down { 120.0 } else { -120.0 }));
                    assert!(handled, "step {at}: the wheel reached no widget");
                    at += 1;
                    run.frame([]);
                })
            },
        },
    ]
}

/// Input handled and nothing else: the event, with no frame after it.
fn input_processing() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "input/pointer-move",
            about: "the pointer moves to another widget of the form, and no frame follows",
            build: || {
                let mut at = 0usize;
                let mut targets = Vec::new();
                frames(
                    Form::new(300, Change::Heading),
                    MonospaceMeasurer,
                    move |run| {
                        if targets.is_empty() {
                            // The field, the checkbox and the button of each
                            // row on screen, found once.
                            targets = (0..3 * SHOWN)
                                .map(|at| {
                                    let over = part(&run.context, at / 3, 1 + at % 3);
                                    Point {
                                        x: over.x + over.width / 2.0,
                                        y: over.y + over.height / 2.0,
                                    }
                                })
                                .collect();
                        }
                        let handled = run
                            .context
                            .event(Event::pointer_moved(targets[at % targets.len()]));
                        assert!(handled, "step {at}: the pointer reached no widget");
                        at += 1;
                    },
                )
            },
        },
        Scenario {
            name: "input/key",
            about: "Tab moves the focus to the next widget of the form, and no frame follows",
            build: || {
                let mut at = 0usize;
                frames(
                    Form::new(300, Change::Heading),
                    MonospaceMeasurer,
                    move |run| {
                        assert!(run.key(Key::Tab), "step {at}: Tab reached no widget");
                        at += 1;
                    },
                )
            },
        },
    ]
}

/// The scenarios that grow what another measures, to see how a step scales.
fn sizes() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "form/redeclare-100",
            about: "form/redeclare with 25 rows: 100 widgets",
            build: || form(25, Change::Heading),
        },
        Scenario {
            name: "form/redeclare-1000",
            about: "form/redeclare with 250 rows: 1,000 widgets",
            build: || form(250, Change::Heading),
        },
        Scenario {
            name: "form/redeclare-10000",
            about: "form/redeclare with 2,500 rows: 10,000 widgets",
            build: || form(2_500, Change::Heading),
        },
        Scenario {
            name: "form/relayout-100",
            about: "form/relayout with 25 rows: 100 widgets",
            build: || form(25, Change::Texts),
        },
        Scenario {
            name: "form/relayout-1000",
            about: "form/relayout with 250 rows: 1,000 widgets",
            build: || form(250, Change::Texts),
        },
        Scenario {
            name: "form/relayout-10000",
            about: "form/relayout with 2,500 rows: 10,000 widgets",
            build: || form(2_500, Change::Texts),
        },
        Scenario {
            name: "form/repaint-1000",
            about: "form/repaint with 250 rows: 1,000 widgets",
            build: || form(250, Change::Colours),
        },
        Scenario {
            name: "form/repaint-10000",
            about: "form/repaint with 2,500 rows: 10,000 widgets",
            build: || form(2_500, Change::Colours),
        },
        Scenario {
            name: "form/one-row-10000",
            about: "form/one-row with 2,500 rows: 10,000 widgets",
            build: || form(2_500, Change::OneRow),
        },
        Scenario {
            name: "form/one-row-100000",
            about: "form/one-row with 25,000 rows: 100,000 widgets",
            build: || form(25_000, Change::OneRow),
        },
        Scenario {
            name: "animation/transitions-1000",
            about: "animation/transitions with 1,000 cells",
            build: || wall(1_000),
        },
        Scenario {
            name: "animation/transitions-10000",
            about: "animation/transitions with 10,000 cells",
            build: || wall(10_000),
        },
        Scenario {
            name: "editor/type-10mb",
            about: "editor/type in a document of 125,000 lines and 10,013,890 bytes",
            build: || typing(125_000),
        },
    ]
}

/// One keyed child added to a long list and removed again.
fn lists() -> Vec<Scenario> {
    fn toggle_child(labels: usize) -> Box<dyn Step> {
        frames(List::new(labels), MonospaceMeasurer, |run| {
            run.frame([ListMsg::Toggle]);
        })
    }
    vec![
        Scenario {
            name: "list/toggle-child-1000",
            about: "one keyed child added to, then removed from, a list of 1,000 labels",
            build: || toggle_child(1_000),
        },
        Scenario {
            name: "list/toggle-child-10000",
            about: "the same among 10,000 labels",
            build: || toggle_child(10_000),
        },
    ]
}

/// Tabs switched, a divider dragged and a pane scrolled.
fn panes() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "tabs/switch",
            about: "a click on the next of ten tabs, each over a page of 100 widgets of its own",
            build: || {
                let mut at = 0usize;
                let mut tabs = Vec::new();
                frames(Tabbed::new(), MonospaceMeasurer, move |run| {
                    if tabs.is_empty() {
                        tabs = (0..TABS)
                            .map(|tab| bounds(&run.context, &["tabs", "$strip", &tab.to_string()]))
                            .collect();
                    }
                    at += 1;
                    let handled = run.click(tabs[at % TABS]);
                    assert!(handled, "step {at}: the click reached no widget");
                    run.frame([]);
                })
            },
        },
        Scenario {
            name: "split/resize",
            about: "the divider between two panes of 100 widgets each dragged 8 pixels a frame",
            build: || {
                let mut at = 0usize;
                let mut grab = Point { x: 0.0, y: 0.0 };
                frames(Panes::new(), MonospaceMeasurer, move |run| {
                    if at == 0 {
                        let divider = bounds(&run.context, &["split", "$divider"]);
                        grab = Point {
                            x: divider.x + divider.width / 2.0,
                            y: divider.y + divider.height / 2.0,
                        };
                        run.context.event(Event::pointer_moved(grab));
                        assert!(run.context.event(Event::pointer_down()), "the divider");
                    }
                    // Forty notches right, then back left, one more than the
                    // other way so that no step leaves it where it was.
                    let along = at % 80;
                    let notch = if along < 40 { along } else { 80 - along };
                    let x = grab.x + 8.0 * (notch + 1) as f32;
                    let handled = run
                        .context
                        .event(Event::pointer_moved(Point { x, y: grab.y }));
                    assert!(handled, "step {at}: the pointer reached no widget");
                    at += 1;
                    run.frame([]);
                })
            },
        },
        Scenario {
            name: "split/scroll",
            about: "the wheel scrolls a pane of 50 rows beside a pane of 1,000 widgets",
            build: || {
                let mut at = 0usize;
                frames(Sidebar, MonospaceMeasurer, move |run| {
                    if at == 0 {
                        run.context
                            .event(Event::pointer_moved(Point { x: 300.0, y: 400.0 }));
                    }
                    // Down eight notches, then back up them.
                    let down = (at / 8).is_multiple_of(2);
                    at += 1;
                    let handled = run
                        .context
                        .event(Event::scroll(0.0, if down { 120.0 } else { -120.0 }));
                    assert!(handled, "step {at}: the wheel scrolled nothing");
                    run.frame([]);
                })
            },
        },
    ]
}

/// The CPU renderer, a message to pixels, and text shaping.
fn rendering() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "render-cpu/full",
            about: "the CPU renderer painting the whole form at 1200 by 800",
            build: || Box::new(Paints::new(Change::Colours, Paint::Whole)),
        },
        Scenario {
            name: "render-cpu/damage",
            about: "the same scene with one row's rectangle damaged",
            build: || {
                Box::new(Paints::new(
                    Change::Colours,
                    Paint::Rectangle(Rect {
                        x: 0.0,
                        y: 200.0,
                        width: WINDOW.width,
                        height: 48.0,
                    }),
                ))
            },
        },
        Scenario {
            name: "render-cpu/photo-cold",
            about: "a 3 MP photo drawn at thumbnail size by a renderer that has not seen it: \
                    the filtering on the render thread",
            build: || Box::new(Photo::new(Visit::Cold)),
        },
        Scenario {
            name: "render-cpu/photo-revisit",
            about: "the same photo repainted by a hover after frames that did not draw it",
            build: || Box::new(Photo::new(Visit::Revisit)),
        },
        Scenario {
            name: "pipeline/one-row",
            about: "one row's text changes and the CPU renderer paints the damage: \
                    a message to pixels",
            build: || Box::new(Paints::new(Change::OneRow, Paint::Frame)),
        },
        Scenario {
            name: "text/shape-cold",
            about: "100 lines of text shaped for the first time",
            build: || {
                Box::new(Shapes {
                    text: text_system(),
                    lines: vec![String::new(); 100],
                    cold: true,
                    round: 0,
                })
            },
        },
        Scenario {
            name: "text/shape-warm",
            about: "the same 100 lines asked for again: the cache alone",
            build: || {
                Box::new(Shapes {
                    text: text_system(),
                    lines: (0..100)
                        .map(|line| format!("Line {line} of the same round, shaped"))
                        .collect(),
                    cold: false,
                    round: 0,
                })
            },
        },
    ]
}
