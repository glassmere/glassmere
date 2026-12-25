//! Driving a third-party widget headlessly, with the same harness the
//! framework's own controls are tested with.
use dial_widget::{Dial, DialMsg};
use glassmere::{
    Action, App, Effects, Event, Key, Length, Modifiers, Point, PointerButton, Primitive, Size,
    Style, Ui,
};
use glassmere_testing::Harness;

const ROOT: Size = Size::new(320.0, 240.0);
const DIAMETER: f32 = 120.0;

#[derive(Clone, Debug)]
enum Msg {
    Dial(DialMsg),
}

#[derive(Default)]
struct Page {
    dial: Dial,
    changes: usize,
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Dial(message) => {
                if self.dial.update(message) {
                    self.changes += 1;
                }
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                self.dial.view(ui, "dial", "Gain", DIAMETER, Msg::Dial);
                // Somewhere for the focus to go.
                ui.keyed("after", |ui| ui.button("After"));
            });
        });
    }
}

fn app(value: f64) -> Harness<Page> {
    Harness::app(
        ROOT,
        Page {
            dial: Dial::new(value),
            changes: 0,
        },
    )
}

/// The middle of the dial, in window coordinates.
fn centre(harness: &Harness<Page>) -> Point {
    harness.center(harness.find(&["page", "dial"]))
}

#[test]
fn the_keyboard_turns_it_and_tab_still_leaves_it() {
    let mut harness = app(0.5);
    harness.run();
    let dial = harness.find(&["page", "dial"]);
    harness.focus(dial);
    assert_eq!(harness.context().focused(), Some(dial), "it takes focus");

    harness.press(Key::ArrowUp);
    assert!((harness.state().dial.value() - 0.55).abs() < 1e-9);
    harness.press(Key::ArrowDown);
    harness.press(Key::ArrowDown);
    assert!((harness.state().dial.value() - 0.45).abs() < 1e-9);
    harness.press_shift(Key::ArrowUp);
    assert!((harness.state().dial.value() - 0.46).abs() < 1e-9, "finer");
    harness.press(Key::Home);
    assert_eq!(harness.state().dial.value(), 0.0);
    harness.press(Key::End);
    assert_eq!(harness.state().dial.value(), 1.0);
    assert_eq!(harness.state().changes, 6);

    // The dial keeps the keys it uses, but never the ones the frame needs.
    harness.press(Key::Tab);
    assert_ne!(harness.context().focused(), Some(dial));
}

#[test]
fn a_drag_turns_it_from_where_it_was_grabbed() {
    let mut harness = app(0.25);
    harness.run();
    let at = centre(&harness);
    harness.event(Event::pointer_moved(at));
    harness.event(Event::pointer_down());
    harness.run();
    // Ninety pixels up is half of the dial's travel.
    harness.event(Event::pointer_moved(Point {
        x: at.x + 40.0,
        y: at.y - 90.0,
    }));
    harness.run();
    assert!((harness.state().dial.value() - 0.75).abs() < 1e-9);
    harness.event(Event::pointer_up());
    harness.run();
    // Moving after the release does nothing.
    harness.event(Event::pointer_moved(Point {
        x: at.x,
        y: at.y - 200.0,
    }));
    harness.run();
    assert!((harness.state().dial.value() - 0.75).abs() < 1e-9);
}

#[test]
fn ctrl_and_click_resets_it_and_another_button_does_nothing() {
    let mut harness = app(0.6);
    harness.run();
    let at = centre(&harness);
    harness.event(Event::pointer_moved(at));
    // A middle press starts no drag.
    harness.event(Event::PointerDown {
        button: PointerButton::Middle,
        modifiers: Modifiers::default(),
    });
    harness.event(Event::pointer_moved(Point {
        x: at.x,
        y: at.y - 90.0,
    }));
    harness.run();
    assert!((harness.state().dial.value() - 0.6).abs() < 1e-9);

    let ctrl = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    harness.click_with(
        harness.find(&["page", "dial"]),
        PointerButton::Primary,
        ctrl,
    );
    assert_eq!(harness.state().dial.value(), 0.0);
}

#[test]
fn it_says_what_it_holds() {
    let mut harness = app(0.7);
    harness.run();
    let announced = harness.snapshot_accessibility();
    assert!(
        announced.contains("Slider \"Gain\"")
            && announced.contains("value=\"70%\"")
            && announced.contains("number=70.0"),
        "{announced}"
    );
    assert_eq!(harness.by_label("Gain"), harness.find(&["page", "dial"]));
}

#[derive(Clone, Debug)]
enum Scrolling {
    Dial(DialMsg),
}

#[derive(Default)]
struct Scroller {
    dial: Dial,
}

impl App for Scroller {
    type Message = Scrolling;

    fn update(&mut self, message: Scrolling, _: &mut Effects<'_, Scrolling>) {
        let Scrolling::Dial(message) = message;
        self.dial.update(message);
    }

    fn view(&self, ui: &mut Ui<'_, Scrolling>) {
        ui.keyed("page", |ui| {
            ui.scroll(
                Style {
                    height: Length::Px(160.0),
                    width: Length::Percent(1.0),
                    ..Style::default()
                },
                |ui| {
                    self.dial
                        .view(ui, "dial", "Gain", DIAMETER, Scrolling::Dial);
                    ui.keyed("below", |ui| ui.button("Below"));
                    for line in 0..20 {
                        ui.keyed(format!("filler{line}"), |ui| ui.label("Filler"));
                    }
                },
            );
        });
    }
}

/// The reason the dial captures and consumes: an arrow key belongs to the
/// widget that has the focus, not to the page it sits on.
#[test]
fn an_arrow_key_turns_the_dial_without_scrolling_the_page_under_it() {
    let mut harness = Harness::app(Size::new(320.0, 200.0), Scroller::default());
    harness.run();
    let scroll = harness.find(&["page"]);
    let offset = |harness: &Harness<Scroller>| {
        harness
            .context()
            .node(scroll)
            .expect("the scroll")
            .scroll
            .expect("a scroll state")
            .offset
    };

    // A plain button inside the same page leaves the arrow key to it.
    harness.focus(harness.find(&["page", "below"]));
    harness.press(Key::ArrowDown);
    assert!(offset(&harness) > 0.0, "the page scrolls for a button");

    let dial = harness.find(&["page", "dial"]);
    harness.focus(dial);
    let before = offset(&harness);
    harness.press(Key::ArrowDown);
    assert!((harness.state().dial.value() - 0.0).abs() < 1e-9, "at zero");
    harness.press(Key::ArrowUp);
    assert!((harness.state().dial.value() - 0.05).abs() < 1e-9);
    assert_eq!(offset(&harness), before, "and the page stayed where it was");
}

/// What assistive technology asks of a slider: a number, or a step up or down.
#[test]
fn assistive_technology_sets_it_and_steps_it() {
    let mut harness = app(0.5);
    harness.run();
    let dial = harness.find(&["page", "dial"]);
    let ask = |harness: &mut Harness<Page>, action| {
        let taken = harness.action(dial, action);
        harness.run();
        taken
    };

    assert!(ask(&mut harness, Action::SetNumber(70.0)));
    assert!((harness.state().dial.value() - 0.7).abs() < 1e-9);
    assert!(ask(&mut harness, Action::Increment));
    assert!((harness.state().dial.value() - 0.75).abs() < 1e-9);
    assert!(ask(&mut harness, Action::Decrement));
    assert!(ask(&mut harness, Action::Decrement));
    assert!((harness.state().dial.value() - 0.65).abs() < 1e-9);
    // The range ends at the ends of the dial.
    assert!(ask(&mut harness, Action::SetNumber(500.0)));
    assert_eq!(harness.state().dial.value(), 1.0);
    assert_eq!(harness.state().changes, 5);
}

/// The wheel turned away from the user is up, as on the built-in slider.
#[test]
fn the_wheel_turns_it_up_when_rolled_up() {
    let mut harness = app(0.5);
    harness.run();
    harness.focus(harness.find(&["page", "dial"]));
    let at = centre(&harness);
    harness.event(Event::pointer_moved(at));
    harness.event(Event::Scroll {
        delta_x: 0.0,
        delta_y: -18.0,
        modifiers: Modifiers::default(),
    });
    harness.run();
    assert!((harness.state().dial.value() - 0.6).abs() < 1e-9);
}

#[test]
fn a_value_that_is_no_number_leaves_it_where_it_was() {
    assert_eq!(Dial::new(f64::NAN).value(), 0.0);
    let mut dial = Dial::new(0.5);
    dial.set_value(f64::NAN);
    assert_eq!(dial.value(), 0.5);
}

/// The ticks past the value are drawn too: they show how far it can turn.
#[test]
fn the_unlit_ticks_show_on_the_face() {
    let mut harness = app(0.0);
    harness.run();
    let face = harness.context().theme().control;
    let small: Vec<_> = harness
        .context()
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, color, .. } if rect.width == 5.0 => Some(*color),
            _ => None,
        })
        .collect();
    assert_eq!(small.len(), 25);
    assert!(small.iter().all(|color| *color != face), "{small:?}");
}

/// A wheel only passing over the dial scrolls the page, as it does past the
/// built-in slider.
#[test]
fn the_wheel_scrolls_the_page_past_a_dial_without_the_focus() {
    let mut harness = Harness::app(Size::new(320.0, 200.0), Scroller::default());
    harness.run();
    let dial = harness.find(&["page", "dial"]);
    harness.event(Event::pointer_moved(harness.center(dial)));
    harness.event(Event::Scroll {
        delta_x: 0.0,
        delta_y: 18.0,
        modifiers: Modifiers::default(),
    });
    harness.run();
    let page = harness.context().node(harness.find(&["page"])).unwrap();
    assert!(page.scroll.unwrap().offset > 0.0);
    assert_eq!(harness.state().dial.value(), 0.0);
}
