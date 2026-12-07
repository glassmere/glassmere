//! A widget of the application's own with a numeric value takes what assistive technology asks
//! of a slider: setting the number, and stepping it up or down.
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{
    Action, CustomWidget, EventArea, NumericValue, Role, Semantics, Style, Ui, UiEvent,
    WidgetBuilder, WidgetInput,
};
use glassmere_scene::Size;
use support::{Driven, act};

const ROOT: Size = Size::new(320.0, 240.0);

#[derive(Default)]
struct Dials {
    heard: Vec<UiEvent>,
    /// What the widget declares as its number: `Some((value, min, max, step))`.
    number: Option<(f64, f64, f64, f64)>,
    /// Whether the widget asks for keyboard events; without it `input` is the default.
    keyboard: bool,
}

fn dials(state: &Dials, ui: &mut Ui<'_, Msg<Dials>>) {
    let number = state.number;
    let input = if state.keyboard {
        EventArea::keyboard()
    } else {
        EventArea::default()
    };
    ui.keyed("dial", |ui| {
        ui.widget(
            Style::default(),
            WidgetBuilder::new(move |_: &WidgetInput| CustomWidget {
                size: Size::new(80.0, 80.0),
                semantics: Semantics {
                    role: Role::Slider,
                    label: "Gain".into(),
                    focusable: true,
                    numeric: number.map(|(value, min, max, step)| NumericValue {
                        value,
                        min,
                        max,
                        step,
                    }),
                    ..Semantics::default()
                },
                input,
                ..CustomWidget::default()
            })
            .on_event(|event| Some(act(move |s: &mut Dials| s.heard.push(event.clone())))),
        );
    });
}

fn driven(number: Option<(f64, f64, f64, f64)>) -> Driven<Dials> {
    Driven::new(
        ROOT,
        Dials {
            heard: Vec::new(),
            number,
            keyboard: true,
        },
        dials,
    )
}

/// Asks the widget to do `action`, and returns whether it took it and what it heard.
fn ask(driven: &mut Driven<Dials>, action: Action) -> (bool, Vec<UiEvent>) {
    let id = driven.context.find(&["dial"]).unwrap();
    let taken = driven.context.action(id, action);
    driven.frame();
    (taken, std::mem::take(&mut driven.state_mut().heard))
}

#[test]
fn a_number_set_by_assistive_technology_reaches_the_widget() {
    let mut driven = driven(Some((50.0, 0.0, 100.0, 5.0)));
    assert_eq!(
        ask(&mut driven, Action::SetNumber(70.0)),
        (true, vec![UiEvent::SetNumber(70.0)])
    );
}

#[test]
fn a_widget_that_asks_for_no_input_hears_the_number_too() {
    let mut driven = driven(Some((50.0, 0.0, 100.0, 5.0)));
    driven.state_mut().keyboard = false;
    driven.frame();
    assert_eq!(
        ask(&mut driven, Action::SetNumber(70.0)),
        (true, vec![UiEvent::SetNumber(70.0)])
    );
}

#[test]
fn a_number_outside_the_range_is_kept_inside_it() {
    let mut driven = driven(Some((50.0, 0.0, 100.0, 5.0)));
    assert_eq!(
        ask(&mut driven, Action::SetNumber(250.0)).1,
        [UiEvent::SetNumber(100.0)]
    );
    assert_eq!(
        ask(&mut driven, Action::SetNumber(-3.0)).1,
        [UiEvent::SetNumber(0.0)]
    );
}

#[test]
fn a_step_moves_the_number_by_the_step_of_the_widget() {
    let mut driven = driven(Some((50.0, 0.0, 100.0, 5.0)));
    assert_eq!(
        ask(&mut driven, Action::Increment),
        (true, vec![UiEvent::SetNumber(55.0)])
    );
    assert_eq!(
        ask(&mut driven, Action::Decrement),
        (true, vec![UiEvent::SetNumber(45.0)])
    );
}

#[test]
fn a_step_stops_at_the_ends_of_the_range() {
    let mut driven = driven(Some((98.0, 0.0, 100.0, 5.0)));
    assert_eq!(
        ask(&mut driven, Action::Increment).1,
        [UiEvent::SetNumber(100.0)]
    );
    let mut driven = self::driven(Some((2.0, 0.0, 100.0, 5.0)));
    assert_eq!(
        ask(&mut driven, Action::Decrement).1,
        [UiEvent::SetNumber(0.0)]
    );
}

#[test]
fn a_widget_without_a_number_cannot_be_stepped() {
    let mut driven = driven(None);
    assert_eq!(ask(&mut driven, Action::Increment), (false, Vec::new()));
    assert_eq!(ask(&mut driven, Action::Decrement), (false, Vec::new()));
}

#[test]
fn a_number_that_is_not_finite_is_refused() {
    let mut driven = driven(Some((50.0, 0.0, 100.0, 5.0)));
    assert_eq!(
        ask(&mut driven, Action::SetNumber(f64::NAN)),
        (false, Vec::new())
    );
}
