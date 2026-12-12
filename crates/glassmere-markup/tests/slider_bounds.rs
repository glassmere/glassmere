//! A slider whose bounds come from data that is not a number is handled by the
//! slider's own check of its bounds, not by a `clamp` that panics on NaN. A
//! debug build stops with the slider's message, as for any misuse of a
//! slider; a release build leaves the slider out and goes on. A maximum below
//! the minimum is raised to it first, so the check sees no range at all.
use glassmere_core::DiagnosticKind;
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

/// Shows a slider with `properties`: the harness when it was shown, or the
/// message of the slider's check when it refused the bounds, which is the
/// panic of a debug build and the diagnostic of a release build.
fn shown(properties: &str, values: Values) -> Result<Harness<View>, String> {
    let markup = Markup::parse(&format!(
        "column {{ slider \"Volume\" {{ {properties} }} }}"
    ))
    .unwrap();
    let harness = catch_unwind(AssertUnwindSafe(|| {
        Harness::app(Size::new(300.0, 200.0), View { markup, values })
    }))
    .map_err(|payload| {
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| {
                payload
                    .downcast_ref::<&str>()
                    .map(|text| (*text).to_owned())
            })
            .unwrap_or_default()
    })?;
    let refused = harness
        .context()
        .diagnostics()
        .iter()
        .find(|entry| entry.kind == DiagnosticKind::Misuse)
        .map(|entry| entry.message.clone());
    refused.map_or(Ok(harness), Err)
}

const REFUSED: &str = "slider requires finite ordered bounds";

#[test]
fn a_slider_min_that_is_not_a_number_is_left_to_the_sliders_check() {
    let mut text = Values::new();
    text.set("lo", "nan");
    let mut number = Values::new();
    number.set("lo", f64::NAN);
    for (properties, values) in [
        ("min: 0 / 0", Values::new()),
        ("min: lo", text),
        ("min: lo; max: 10; value: 5", number),
    ] {
        let message = shown(properties, values).err().expect(properties);
        assert!(message.contains(REFUSED), "{properties}: {message}");
        assert!(message.contains("min NaN"), "{properties}: {message}");
    }
}

#[test]
fn a_slider_max_that_is_not_a_number_or_below_the_min_is_raised_to_the_min() {
    // The bounds are then no range, and the slider's check says so.
    for (properties, bounds) in [
        ("max: 0 / 0", "min 0, max 0"),
        ("min: 10; max: 5; value: 7", "min 10, max 10"),
        ("min: -3; max: -8", "min -3, max -3"),
    ] {
        let message = shown(properties, Values::new()).err().expect(properties);
        assert!(message.contains(REFUSED), "{properties}: {message}");
        assert!(message.contains(bounds), "{properties}: {message}");
    }
}

#[test]
fn a_slider_value_that_is_not_a_number_is_shown_as_its_minimum() {
    for (properties, minimum) in [
        ("min: 0; max: 10; value: 0 / 0", 0.0),
        ("min: 5; max: 10; value: 0 / 0", 5.0),
    ] {
        let harness = shown(properties, Values::new())
            .unwrap_or_else(|message| panic!("{properties}: {message}"));
        let slider = harness.context().node(harness.by_label("Volume")).unwrap();
        let numeric = slider.numeric.unwrap();
        assert_eq!(
            (numeric.value, numeric.min, numeric.max),
            (minimum, minimum, 10.0),
            "{properties}"
        );
    }
}
