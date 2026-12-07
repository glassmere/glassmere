//! A slider whose bounds come from data that is not a number is handled by the
//! slider's own check of its bounds, not by a `clamp` that panics on NaN. A
//! debug build stops with the slider's message, as for any misuse of a
//! slider; a release build leaves the slider out and goes on.
use glassmere_core::{App, Effects, Ui};
use glassmere_markup::{Markup, MarkupEvent, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;
use std::panic::{AssertUnwindSafe, catch_unwind};

struct View {
    markup: Markup,
    values: Values,
}

impl App for View {
    type Message = MarkupEvent;
    fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.markup.show(ui, &self.values, |event| event);
    }
}

/// Shows a slider with `properties` and returns the message it stopped with.
fn stopped_with(properties: &str, values: Values) -> Option<String> {
    let markup = Markup::parse(&format!(
        "column {{ slider \"Volume\" {{ {properties} }} }}"
    ))
    .unwrap();
    let shown = catch_unwind(AssertUnwindSafe(|| {
        Harness::app(Size::new(300.0, 200.0), View { markup, values });
    }));
    let payload = shown.err()?;
    Some(
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| {
                payload
                    .downcast_ref::<&str>()
                    .map(|text| (*text).to_owned())
            })
            .unwrap_or_default(),
    )
}

fn only_the_sliders_own_check_may_stop_it(message: Option<String>) {
    if let Some(message) = message {
        assert!(
            message.contains("slider requires finite ordered bounds"),
            "{message}"
        );
    }
}

#[test]
fn a_slider_min_that_is_not_a_number_is_left_to_the_sliders_check() {
    only_the_sliders_own_check_may_stop_it(stopped_with("min: 0 / 0", Values::new()));
    let mut values = Values::new();
    values.set("lo", "nan");
    only_the_sliders_own_check_may_stop_it(stopped_with("min: lo", values));
    let mut values = Values::new();
    values.set("lo", f64::NAN);
    only_the_sliders_own_check_may_stop_it(stopped_with("min: lo; max: 10; value: 5", values));
}

#[test]
fn a_slider_max_or_value_that_is_not_a_number_is_left_to_the_sliders_check() {
    only_the_sliders_own_check_may_stop_it(stopped_with("max: 0 / 0", Values::new()));
    // The value of a slider with finite bounds is read as its minimum.
    assert_eq!(
        stopped_with("min: 0; max: 10; value: 0 / 0", Values::new()),
        None
    );
}
