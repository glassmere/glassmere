//! What a slider writes as its caption and value.
#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::Ui;
use glassmere_core::app::Action as Msg;
use glassmere_scene::Size;
use glassmere_widgets::UiWidgets;
use support::{Driven, on};

struct State;

fn caption(view: fn(&State, &mut Ui<'_, Msg<State>>)) -> String {
    let app = Driven::new(Size::new(400.0, 200.0), State, view);
    let id = app.context.find(&["slider"]).unwrap();
    app.context.details(id).unwrap().text
}

fn ignore() -> impl Fn(f64) -> Msg<State> {
    on(|_: &mut State, _: f64| {})
}

#[test]
fn the_caption_has_the_decimals_of_the_value_when_the_start_has_more_than_the_step() {
    let text = caption(|_, ui| {
        ui.keyed("slider", |ui| {
            ui.slider("Size", 1.5, 0.5..=10.5, 1.0, ignore())
        });
    });
    assert_eq!(text, "Size: 1.5");
}

#[test]
fn a_value_that_is_all_but_zero_has_no_sign() {
    let text = caption(|_, ui| {
        ui.keyed("slider", |ui| {
            ui.slider("Pan", 0.0, -0.9..=0.9, 0.3, ignore())
        });
    });
    assert_eq!(text, "Pan: 0.0");
}

#[test]
fn a_slider_without_a_label_writes_the_value_alone() {
    let text = caption(|_, ui| {
        ui.keyed("slider", |ui| ui.slider("", 4.0, 0.0..=10.0, 1.0, ignore()));
    });
    assert_eq!(text, "4");
}

#[test]
fn a_range_caption_has_the_decimals_of_its_ends() {
    let text = caption(|_, ui| {
        ui.keyed("slider", |ui| {
            ui.range_slider("", 0.5..=2.5, 0.5..=10.5, 1.0, on(|_: &mut State, _| {}))
        });
    });
    assert_eq!(text, "0.5 \u{2013} 2.5");
}

/// The numbers of a slider often come from `f32`s, whose steps add up to a
/// little beside the value they stand for.
#[test]
fn a_caption_shows_no_rounding_errors() {
    let text = caption(|_, ui| {
        ui.keyed("slider", |ui| {
            let step = f64::from(0.1_f32);
            ui.slider("Level", 0.1, -100.0..=100.0, step, ignore())
        });
    });
    assert_eq!(text, "Level: 0.1");
    let text = caption(|_, ui| {
        ui.keyed("slider", |ui| {
            let (end, step) = (f64::from(0.3_f32), f64::from(0.1_f32));
            ui.slider("Pan", 0.0, -end..=end, step, ignore())
        });
    });
    assert_eq!(text, "Pan: 0.0");
}

#[test]
fn a_caption_has_the_decimals_of_an_end_between_two_steps() {
    let text = caption(|_, ui| {
        ui.keyed("slider", |ui| {
            ui.slider("Size", 3.0, 0.0..=2.5, 1.0, ignore())
        });
    });
    assert_eq!(text, "Size: 2.5");
}
