//! The list of scenarios: a name, what it measures and how it is built from
//! the applications and steps of the other modules.

use crate::apps::{
    Article, Change, Controls, ControlsMsg, Form, FormMsg, List, ListMsg, NODES, Outline,
    OutlineMsg, Picker, ROWS, SHOWN, Source, SourceMsg, Table, TableMsg, Wall, WallMsg,
    controls_part, part,
};
use crate::harness::{Step, WINDOW, frames, text_system};
use crate::steps::{Paint, Paints, Photo, Shapes, Visit};
use glassmere_core::{Action, Event, Key, TextEdit};
use glassmere_scene::{MonospaceMeasurer, Point, Rect, Size};
use std::time::Duration;

/// One scenario: its name, what it measures, and how it starts.
pub struct Scenario {
    pub name: &'static str,
    pub about: &'static str,
    /// Builds the scenario, which is not measured.
    pub build: fn() -> Box<dyn Step>,
}

fn form(change: Change) -> Box<dyn Step> {
    frames(Form::new(300, change), MonospaceMeasurer, |run| {
        run.frame([FormMsg::Tick]);
    })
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
        controls_frames(),
        applications(),
        lists(),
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
            build: || form(Change::Heading),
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
            build: || form(Change::Colours),
        },
        Scenario {
            name: "form/relayout",
            about: "every row a new text: measure, layout and paint as well",
            build: || form(Change::Texts),
        },
        Scenario {
            name: "form/one-row",
            about: "the text of one row changes, as most frames of an application go",
            build: || form(Change::OneRow),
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
                        debug_assert!(handled, "step {at}: the input reached no widget");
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
                    debug_assert!(handled, "step {at}: the input reached no widget");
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
                    debug_assert!(handled, "step {at}: the input reached no widget");
                    at += 1;
                    run.frame([]);
                })
            },
        },
        Scenario {
            name: "animation/transitions",
            about: "400 cells easing to a colour that changes every twentieth frame",
            build: || {
                let mut at = 0u64;
                frames(Wall { lit: true }, MonospaceMeasurer, move |run| {
                    at += 1;
                    // Sixteen milliseconds a frame.
                    run.context.set_now(Duration::from_millis(at * 16));
                    if at.is_multiple_of(20) {
                        run.frame([WallMsg::Retarget((at / 20).is_multiple_of(2))]);
                    } else {
                        run.frame([]);
                    }
                })
            },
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
            name: "editor/type",
            about: "a character typed into a 40,000-line document, or erased from it",
            build: || {
                let mut typed = false;
                frames(Source::new(40_000), MonospaceMeasurer, move |run| {
                    // Typed and erased in turn, so that the line stays the
                    // length it was however long the scenario runs.
                    typed = !typed;
                    run.frame([if typed {
                        SourceMsg::Type("x".into())
                    } else {
                        SourceMsg::Erase
                    }]);
                })
            },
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
