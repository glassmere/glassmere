//! Pins that a transition with a zero duration and a delay behaves like one
//! with a duration: the old value is shown during the delay, the node keeps
//! being redrawn meanwhile, and the new value appears when the delay has
//! passed.

use glassmere_core::Label;
use glassmere_core::{Context, MonospaceMeasurer, Style, Transition, Ui};
use glassmere_scene::{Color, Primitive, Size};
use std::time::Duration;

const ROOT: Size = Size::new(500.0, 400.0);
const RED: Color = Color(200, 0, 0, 255);
const BLUE: Color = Color(0, 0, 200, 255);

fn frame_at(context: &mut Context, milliseconds: u64, color: Color, transition: Transition) {
    context.set_now(Duration::from_millis(milliseconds));
    context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.keyed("box", |ui| {
            ui.label(
                Label::new("x").style(Style::default().background(color).transition(transition)),
            );
        });
    });
}

fn quad_color(context: &Context) -> Option<Color> {
    let rect = context
        .node(context.find(&["box"]).unwrap())
        .unwrap()
        .bounds;
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Quad { rect: r, color, .. } if *r == rect => Some(*color),
            _ => None,
        })
}

#[test]
fn a_zero_duration_with_a_delay_holds_the_old_value_then_switches() {
    let instant = Transition::new(0).delay(50);
    let mut context = Context::new();
    frame_at(&mut context, 0, RED, instant);
    frame_at(&mut context, 1000, BLUE, instant);
    assert_eq!(quad_color(&context), Some(RED));
    assert!(context.animating());
    frame_at(&mut context, 1049, BLUE, instant);
    assert_eq!(quad_color(&context), Some(RED));
    assert!(context.animating());
    frame_at(&mut context, 1050, BLUE, instant);
    assert_eq!(quad_color(&context), Some(BLUE));
    assert!(!context.animating());
}

#[test]
fn a_zero_duration_without_a_delay_shows_the_new_value_at_once() {
    let instant = Transition::new(0);
    let mut context = Context::new();
    frame_at(&mut context, 0, RED, instant);
    frame_at(&mut context, 1000, BLUE, instant);
    assert_eq!(quad_color(&context), Some(BLUE));
    assert!(!context.animating());
}

#[test]
fn a_zero_and_a_nonzero_duration_both_hold_the_old_value_for_the_delay() {
    for duration in [0, 100] {
        let transition = Transition::new(duration).delay(50);
        let mut context = Context::new();
        frame_at(&mut context, 0, RED, transition);
        frame_at(&mut context, 1000, BLUE, transition);
        frame_at(&mut context, 1040, BLUE, transition);
        assert_eq!(quad_color(&context), Some(RED), "duration {duration}");
    }
}
