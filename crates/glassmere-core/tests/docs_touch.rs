//! Pins what `docs/platform.md` and `docs/accessibility.md` say: a third
//! finger on a gesture area is not ignored, the mouse does not pan a gesture
//! area unless it asks to, a touch never brings up a tooltip, and a capturing event area that
//! consumes cannot keep Tab from the widgets.
mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    AreaBuilder, Button, Context, Event, EventArea, GestureBuilder, GestureResponse, Key, Length,
    Modifiers, MonospaceMeasurer, Style, TOOLTIP_DELAY, Tooltip, TouchPhase, Ui, UiEvent,
};
use glassmere_scene::{Point, Primitive, Size};
use std::time::Duration;
use support::{Driven, act, on};

const ROOT: Size = Size::new(600.0, 500.0);

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn touch(context: &mut Context, id: u64, phase: TouchPhase, position: Point) {
    context.event(Event::Touch {
        id,
        phase,
        position,
        force: None,
        pen: None,
    });
}

#[derive(Default)]
struct Canvas {
    gesture: GestureResponse,
    reports: usize,
}

fn canvas(_: &Canvas, ui: &mut Ui<'_, Action<Canvas>>) {
    ui.keyed("canvas", |ui| {
        ui.gesture_area(
            Style::default()
                .width(Length::Px(400.0))
                .height(Length::Px(300.0)),
            GestureBuilder::new().on_gesture(on(|s: &mut Canvas, gesture: GestureResponse| {
                s.gesture = gesture;
                s.reports += 1;
            })),
            |_| {},
        );
    });
}

fn report(driven: &mut Driven<Canvas>) -> GestureResponse {
    let before = driven.state().reports;
    driven.frame();
    if driven.state().reports > before {
        driven.state().gesture
    } else {
        GestureResponse::default()
    }
}

/// The third finger of an area moves the picture against one of the other
/// two: it does not go unheard.
#[test]
fn a_third_finger_is_not_ignored() {
    let mut driven = Driven::new(ROOT, Canvas::default(), canvas);
    touch(
        &mut driven.context,
        1,
        TouchPhase::Started,
        at(150.0, 200.0),
    );
    touch(
        &mut driven.context,
        2,
        TouchPhase::Started,
        at(250.0, 200.0),
    );
    touch(
        &mut driven.context,
        3,
        TouchPhase::Started,
        at(200.0, 100.0),
    );
    report(&mut driven);
    touch(&mut driven.context, 3, TouchPhase::Moved, at(200.0, 60.0));
    let gesture = report(&mut driven);
    assert!(gesture.changed(), "{gesture:?}");
}

/// A press and drag of the mouse over a gesture area that did not ask for
/// `mouse_pans` reports no pan.
#[test]
fn the_mouse_does_not_pan_a_gesture_area() {
    let mut driven = Driven::new(ROOT, Canvas::default(), canvas);
    report(&mut driven);
    driven.context.event(Event::pointer_moved(at(100.0, 100.0)));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_moved(at(180.0, 160.0)));
    driven.context.event(Event::pointer_up());
    let gesture = report(&mut driven);
    assert!(
        !gesture.changed() && gesture.tapped.is_none(),
        "{gesture:?}"
    );
}

fn tipped(ui: &mut Ui<'_>) {
    ui.keyed("button", |ui| {
        ui.button(
            Button::new("Save").style(
                Style::button()
                    .width(Length::Px(100.0))
                    .height(Length::Px(40.0))
                    .offset(100.0, 100.0),
            ),
        );
    });
    ui.tooltip_with(Tooltip::new("Saves the document"));
}

fn shown(context: &Context) -> bool {
    context.scene().primitives.iter().any(|primitive| {
        matches!(primitive, Primitive::StyledText { text, .. } if text == "Saves the document")
    })
}

/// A finger resting on a widget with a tooltip, for longer than the mouse
/// would need, brings none up; the mouse does.
#[test]
fn a_touch_never_brings_up_a_tooltip() {
    let mut context = Context::new();
    let run = |context: &mut Context| context.run(ROOT, &mut MonospaceMeasurer, tipped);
    context.set_now(Duration::ZERO);
    run(&mut context);
    touch(&mut context, 1, TouchPhase::Started, at(150.0, 120.0));
    for step in 1..=10u32 {
        context.set_now(TOOLTIP_DELAY * step);
        run(&mut context);
        assert!(!shown(&context), "after {step} delays");
    }
    touch(&mut context, 1, TouchPhase::Ended, at(150.0, 120.0));
    context.set_now(TOOLTIP_DELAY * 12);
    run(&mut context);
    assert!(!shown(&context));

    context.event(Event::pointer_moved(at(150.0, 120.0)));
    context.set_now(TOOLTIP_DELAY * 20);
    run(&mut context);
    assert!(shown(&context), "the mouse does");
}

fn key(context: &mut Context, key: Key) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

#[derive(Default)]
struct Heard(Vec<UiEvent>);

fn guarded(_: &Heard, ui: &mut Ui<'_, Action<Heard>>) {
    ui.keyed("area", |ui| {
        ui.event_area(
            Style::default(),
            AreaBuilder::new(EventArea::keyboard().capturing().consuming())
                .on_event(|event| Some(act(move |heard: &mut Heard| heard.0.push(event.clone())))),
            |ui| {
                ui.keyed("first", |ui| {
                    ui.button(Button::new("First").enabled(true));
                });
                ui.keyed("second", |ui| {
                    ui.button(Button::new("Second").enabled(true));
                });
            },
        );
    });
}

fn focused_key(context: &Context) -> String {
    context
        .focused()
        .and_then(|id| context.details(id))
        .map_or_else(|| "none".into(), |details| details.key)
}

/// A capturing, consuming keyboard area hears Tab once the focus is inside it,
/// and the focus moves on all the same.
#[test]
fn an_event_area_cannot_trap_tab() {
    let mut driven = Driven::new(ROOT, Heard::default(), guarded);
    key(&mut driven.context, Key::Tab);
    assert_eq!(focused_key(&driven.context), "first");
    key(&mut driven.context, Key::Tab);
    assert_eq!(focused_key(&driven.context), "second");
    driven.frame();
    let tabs = driven
        .state()
        .0
        .iter()
        .filter(|event| matches!(event, UiEvent::Key { key: Key::Tab, .. }))
        .count();
    // The first Tab came before the focus was inside the area.
    assert_eq!(tabs, 1);
}
