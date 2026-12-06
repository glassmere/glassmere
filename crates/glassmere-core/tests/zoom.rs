//! The window zoom: what `Effects::set_zoom` asks for reaches every window's
//! context once, out-of-range values are clamped, and `zoom_step` walks the
//! browser-like steps.
mod support;

use glassmere_core::{MAX_ZOOM, MIN_ZOOM, ZOOM_STEPS, zoom_step};
use glassmere_scene::{Primitive, Size};
use support::Driven;

const ROOT: Size = Size::new(300.0, 200.0);

/// The zoom the view saw when it last declared.
fn driven() -> Driven<f32> {
    Driven::new(ROOT, 0.0, |_: &f32, ui| {
        let zoom = ui.zoom();
        ui.label(format!("{zoom}"));
    })
}

#[test]
fn a_new_context_draws_at_the_system_scale() {
    let app = driven();
    assert_eq!(app.context.zoom(), 1.0);
}

#[test]
fn set_zoom_reaches_the_context_and_the_view() {
    let mut app = driven();
    app.frame();
    app.effects(|_, effects| effects.set_zoom(1.5));
    app.frame();
    assert_eq!(app.context.zoom(), 1.5);
    app.frame();
    let drawn = app.context.scene().primitives.iter().any(|primitive| {
        matches!(primitive, Primitive::Text { text, .. } | Primitive::StyledText { text, .. } if text == "1.5")
    });
    assert!(drawn, "the next declaration sees the new zoom");
}

#[test]
fn a_request_applies_once_so_the_keys_can_change_it_afterwards() {
    let mut app = driven();
    app.effects(|_, effects| effects.set_zoom(2.0));
    app.frame();
    assert!(app.context.set_zoom(1.25), "what the zoom keys do");
    app.frame();
    assert_eq!(
        app.context.zoom(),
        1.25,
        "the old request is not applied again"
    );
    app.effects(|_, effects| effects.set_zoom(2.0));
    app.frame();
    assert_eq!(
        app.context.zoom(),
        2.0,
        "a new request is, even with the same value"
    );
}

#[test]
fn out_of_range_and_not_finite_zooms_are_clamped() {
    let mut app = driven();
    assert!(app.context.set_zoom(10.0));
    assert_eq!(app.context.zoom(), MAX_ZOOM);
    assert!(app.context.set_zoom(0.01));
    assert_eq!(app.context.zoom(), MIN_ZOOM);
    assert!(app.context.set_zoom(f32::NAN));
    assert_eq!(app.context.zoom(), 1.0);
    assert!(!app.context.set_zoom(1.0), "no change, nothing to redraw");
}

#[test]
fn zoom_steps_walk_the_list_and_stop_at_the_ends() {
    assert_eq!(zoom_step(1.0, true), 1.1);
    assert_eq!(zoom_step(1.0, false), 0.9);
    assert_eq!(zoom_step(1.05, true), 1.1, "between steps goes to the next");
    assert_eq!(zoom_step(1.05, false), 1.0);
    assert_eq!(zoom_step(MAX_ZOOM, true), MAX_ZOOM);
    assert_eq!(zoom_step(MIN_ZOOM, false), MIN_ZOOM);
    assert_eq!(
        zoom_step(f32::NAN, true),
        1.1,
        "not a number steps from 1.0"
    );
    let mut zoom = MIN_ZOOM;
    let mut seen = vec![zoom];
    while zoom < MAX_ZOOM {
        zoom = zoom_step(zoom, true);
        seen.push(zoom);
    }
    assert_eq!(seen, ZOOM_STEPS);
}
