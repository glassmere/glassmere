//! `Response::pressed` is observed state like `hovered`: reading it makes a
//! change in it declare the view again; a button nobody read only repaints.
mod support;

use glassmere_core::{
    Action, App, AppDriver, Button, Context, DialogOptions, Effects, Event, FrameStats, Key,
    Length, Modifiers, MonospaceMeasurer, PopoverOptions, Style, TextInput, TouchPhase, Ui,
};
use glassmere_scene::{Point, Size};
use std::cell::Cell;
use support::{Driven, act, center};

type Handler<S> = glassmere_core::app::Action<S>;

#[derive(Clone)]
enum Msg {
    Click,
}

struct Probe {
    read: bool,
    seen: Cell<bool>,
}

impl App for Probe {
    type Message = Msg;

    fn update(&mut self, Msg::Click: Msg, _: &mut Effects<'_, Msg>) {}

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let response = ui.keyed("b", |ui| {
            ui.button(Button::new("Hold").on_click(Msg::Click))
        });
        if self.read {
            self.seen.set(response.pressed());
        }
    }
}

/// The frames of the pointer moving over the button and of the press, and
/// whether the declaration after the press read it held and the one after the
/// release read it let go.
fn run(read: bool) -> (FrameStats, FrameStats, bool) {
    let mut app = Probe {
        read,
        seen: Cell::new(false),
    };
    let mut driver = AppDriver::new(|| true);
    let mut context = Context::new();
    let size = Size::new(300.0, 200.0);
    let mut frame = |app: &mut Probe, context: &mut Context| {
        driver.frame(app, context, size, &mut MonospaceMeasurer)
    };
    for _ in 0..3 {
        frame(&mut app, &mut context);
    }
    let button = context.find(&["b"]).expect("the button");
    let bounds = context.node(button).unwrap().bounds;
    let at = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };
    context.event(Event::pointer_moved(at));
    let hovered = frame(&mut app, &mut context);
    context.event(Event::pointer_down());
    let pressed = frame(&mut app, &mut context);
    let seen_pressed = app.seen.get();
    context.event(Event::pointer_up());
    frame(&mut app, &mut context);
    (hovered, pressed, seen_pressed && !app.seen.get())
}

#[test]
fn reading_pressed_observes_the_widget() {
    let (hovered, pressed, seen) = run(true);
    assert!(
        hovered.declared,
        "a read widget declares when the pointer reaches it"
    );
    assert!(pressed.declared, "pressing declares");
    assert!(seen, "pressed() was true while held and false after");
}

#[test]
fn a_widget_nobody_read_only_repaints_on_hover() {
    let (hovered, pressed, _) = run(false);
    for (what, stats) in [("hover", hovered), ("press", pressed)] {
        assert!(!stats.declared, "{what} did not declare");
        assert!(stats.scene_rebuilt, "{what} repainted");
    }
}

const PAGE: Size = Size::new(300.0, 200.0);

/// Buttons under each other, and the one the view last read the pointer over.
struct Rows {
    rows: Vec<u32>,
    hovered: Cell<Option<u32>>,
}

/// The frames a host runs before it waits for input.
fn settle<S>(driven: &mut Driven<S>) {
    driven.frame();
    for _ in 0..10 {
        if !driven.context.animating() {
            return;
        }
        driven.frame();
    }
    panic!("the view is declared without end");
}

/// Buttons that show whether they are held, in a memo or beside it.
struct Pads {
    memo: bool,
    off: bool,
    held: Cell<[bool; 2]>,
}

fn pads(memo: bool) -> Driven<Pads> {
    let state = Pads {
        memo,
        off: false,
        held: Cell::new([false; 2]),
    };
    let declare = |state: &Pads, ui: &mut Ui<'_, Handler<Pads>>| {
        state.held.set(["a", "b"].map(|key| {
            let button = Button::new(key).on_click(act(|_: &mut Pads| {}));
            ui.keyed(key, |ui| ui.button(button)).pressed()
        }));
    };
    Driven::new(PAGE, state, move |state, ui| {
        ui.enabled(!state.off, |ui| {
            if state.memo {
                ui.keyed("memo", |ui| {
                    ui.memo(&state.off, Style::default(), |ui| declare(state, ui));
                });
            } else {
                declare(state, ui);
            }
        });
    })
}

fn finger(driven: &mut Driven<Pads>, id: u64, phase: TouchPhase, position: Point) {
    driven.context.event(Event::Touch {
        id,
        phase,
        position,
        force: None,
        pen: None,
    });
    settle(driven);
}

#[test]
fn the_view_hears_of_every_finger_and_key_that_holds_a_button() {
    for memo in [false, true] {
        let mut driven = pads(memo);
        let path = |key| if memo { vec!["memo", key] } else { vec![key] };
        let [a, b] = ["a", "b"].map(|key| center(&driven.context, &path(key)));
        finger(&mut driven, 0, TouchPhase::Started, a);
        assert_eq!(driven.state().held.get(), [true, false], "memo {memo}");
        finger(&mut driven, 1, TouchPhase::Started, b);
        assert_eq!(driven.state().held.get(), [true, true], "memo {memo}");
        finger(&mut driven, 0, TouchPhase::Cancelled, a);
        finger(&mut driven, 1, TouchPhase::Cancelled, b);
        assert_eq!(driven.state().held.get(), [false, false], "memo {memo}");

        let button = driven.context.find(&path("a")).unwrap();
        driven.context.action(button, Action::Focus);
        settle(&mut driven);
        driven.context.event(Event::KeyDown {
            key: Key::Space,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        settle(&mut driven);
        assert_eq!(driven.state().held.get(), [true, false], "memo {memo}");
    }
}

/// What the view shows for a held button must not outlast the press.
#[test]
fn the_view_hears_of_a_press_that_its_declaration_ends() {
    let mut driven = pads(false);
    let at = center(&driven.context, &["a"]);
    finger(&mut driven, 0, TouchPhase::Started, at);
    assert_eq!(driven.state().held.get(), [true, false]);
    driven.state_mut().off = true;
    settle(&mut driven);
    assert_eq!(driven.state().held.get(), [false, false]);
}

#[test]
fn the_view_hears_of_a_button_that_slid_under_a_resting_pointer() {
    let state = Rows {
        rows: vec![0, 1, 2],
        hovered: Cell::new(None),
    };
    let mut driven = Driven::new(PAGE, state, |state, ui| {
        state.hovered.set(None);
        for &row in &state.rows {
            let button = Button::new("Row").on_click(act(|_: &mut Rows| {}));
            if ui.keyed(row.to_string(), |ui| ui.button(button)).hovered() {
                state.hovered.set(Some(row));
            }
        }
    });
    let first = center(&driven.context, &["0"]);
    driven.context.event(Event::pointer_moved(first));
    settle(&mut driven);
    assert_eq!(driven.state().hovered.get(), Some(0));
    driven.state_mut().rows.remove(0);
    settle(&mut driven);
    assert_eq!(driven.state().hovered.get(), Some(1));
}

/// No declaration came with the pointer: the view does not read whether it is
/// over the button that is clicked.
#[test]
fn the_view_hears_of_a_button_that_a_click_slides_under_the_pointer() {
    let state = Rows {
        rows: vec![1, 2],
        hovered: Cell::new(None),
    };
    let mut driven = Driven::new(PAGE, state, |state, ui| {
        if state.rows.len() == 2 {
            let close = Button::new("Close").on_click(act(|state: &mut Rows| {
                state.rows.pop();
            }));
            ui.keyed("close", |ui| ui.button(close));
        }
        state.hovered.set(None);
        for &row in &state.rows {
            let button = Button::new("Close").on_click(act(|_: &mut Rows| {}));
            if ui.keyed(row.to_string(), |ui| ui.button(button)).hovered() {
                state.hovered.set(Some(row));
            }
        }
    });
    let close = center(&driven.context, &["close"]);
    support::click(&mut driven.context, close);
    settle(&mut driven);
    assert_eq!(
        driven.context.hovered(),
        driven.context.find(&["1"]),
        "the row took its place"
    );
    assert_eq!(driven.state().hovered.get(), Some(1));
}

/// A host may ask for a context menu where the pointer has not been before,
/// and only the frame after it finds what is there.
#[test]
fn the_view_hears_of_the_button_under_a_context_menu_asked_for_elsewhere() {
    let state = Rows {
        rows: vec![0, 1],
        hovered: Cell::new(None),
    };
    let mut driven = Driven::new(PAGE, state, |state, ui| {
        state.hovered.set(None);
        for &row in &state.rows {
            let button = Button::new("Row").on_click(act(|_: &mut Rows| {}));
            if ui.keyed(row.to_string(), |ui| ui.button(button)).hovered() {
                state.hovered.set(Some(row));
            }
        }
    });
    for row in ["0", "1"] {
        let at = center(&driven.context, &[row]);
        driven.context.event(Event::ContextMenu(at));
        driven.frame();
    }
    settle(&mut driven);
    assert_eq!(driven.context.hovered(), driven.context.find(&["1"]));
    assert_eq!(driven.state().hovered.get(), Some(1));
}

/// What the row shows takes the hover from it. A view that heard of that
/// would take it away again, and show it again, without end.
#[test]
fn what_a_hovered_row_shows_under_the_pointer_stays() {
    let place = || {
        Style::button()
            .width(Length::Px(100.0))
            .height(Length::Px(40.0))
            .offset(10.0, 10.0)
    };
    let mut driven = Driven::new(PAGE, (), move |(), ui| {
        let stage = Style::default()
            .width(Length::Px(200.0))
            .height(Length::Px(100.0));
        ui.container(stage, |ui| {
            let row = Button::new("Row").style(place()).on_click(act(|()| {}));
            if ui.keyed("row", |ui| ui.button(row)).hovered() {
                let delete = Button::new("Delete").style(place()).on_click(act(|()| {}));
                ui.keyed("delete", |ui| ui.button(delete));
            }
        });
    });
    for x in [30.0, 31.0, 32.0] {
        driven
            .context
            .event(Event::pointer_moved(Point { x, y: 30.0 }));
        settle(&mut driven);
        assert!(support::shows(&driven.context, "Delete"), "at {x}");
    }
}

/// So does a popover with the focus of the field that it is shown for.
#[test]
fn what_a_focused_field_shows_in_a_popover_stays() {
    let mut driven = Driven::new(PAGE, (), |(), ui| {
        let field = ui.keyed("field", |ui| {
            ui.text_input(TextInput::new("City"), "", |_| act(|()| {}))
        });
        let options = PopoverOptions::default();
        ui.popover(
            field.focused(),
            options,
            |_| act(|()| {}),
            |ui| {
                ui.button("Bratislava");
            },
        );
    });
    let field = driven.context.find(&["field"]).unwrap();
    driven.context.action(field, Action::Focus);
    settle(&mut driven);
    assert!(support::shows(&driven.context, "Bratislava"));
}

/// The click moves the focus, which the view reads, and closes the dialog in
/// one declaration.
#[test]
fn the_view_hears_of_the_focus_that_a_clicked_button_gives_back() {
    let mut driven = Driven::new(PAGE, false, |open: &bool, ui| {
        let edit = ui.keyed("edit", |ui| ui.button("Edit"));
        let shown = if edit.focused() { "in" } else { "out" };
        ui.keyed("shown", |ui| ui.label(shown));
        let options = DialogOptions::new("Name");
        ui.dialog(
            "name",
            *open,
            options,
            |_| act(|_| {}),
            |ui| {
                let field = ui.text_input(TextInput::new("Name"), "", |_| act(|_| {}));
                ui.label(if field.focused() { "typing" } else { "" });
                let ok = Button::new("OK").on_click(act(|open: &mut bool| *open = false));
                ui.keyed("ok", |ui| ui.button(ok));
            },
        );
    });
    let edit = driven.context.find(&["edit"]).unwrap();
    driven.context.action(edit, Action::Focus);
    settle(&mut driven);
    *driven.state_mut() = true;
    settle(&mut driven);
    assert!(support::shows(&driven.context, "typing"));
    let ok = center(&driven.context, &["$dialog:name", "$panel", "ok"]);
    support::click(&mut driven.context, ok);
    settle(&mut driven);
    assert_eq!(driven.context.focused(), Some(edit));
    assert!(support::shows(&driven.context, "in"));
}
