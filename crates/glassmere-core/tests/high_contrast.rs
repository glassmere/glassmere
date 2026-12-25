//! `Context::set_high_contrast`: a border round controls, and a theme neither
//! the style sheet's base nor `Effects::set_theme` can replace.
mod support;

use glassmere_core::{Button, Context, MonospaceMeasurer, StyleSheet, Theme, Ui};
use glassmere_scene::{Color, Primitive, Size};
use support::Driven;

fn run(context: &mut Context) {
    context.run(
        Size::new(300.0, 200.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.keyed("go", |ui| ui.button(Button::new("Go")));
        },
    );
}

/// How many primitives are drawn in `color`: quads, and strokes of paths.
fn drawn_in(context: &Context, color: Color) -> usize {
    context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| match primitive {
            Primitive::Quad { color: c, .. } => *c == color,
            Primitive::Path {
                stroke: Some(stroke),
                ..
            } => stroke.color == color,
            _ => false,
        })
        .count()
}

#[test]
fn a_control_has_a_border_only_while_high_contrast_is_on() {
    let mut context = Context::new();
    let track = context.theme().track;
    run(&mut context);
    assert!(!context.high_contrast());
    assert_eq!(drawn_in(&context, track), 0);

    context.set_high_contrast(true);
    run(&mut context);
    assert!(context.high_contrast());
    assert!(drawn_in(&context, track) > 0);

    context.set_high_contrast(false);
    run(&mut context);
    assert_eq!(drawn_in(&context, track), 0);
}

#[test]
fn a_style_sheets_tokens_apply_to_the_high_contrast_theme_but_not_its_base() {
    let sheet = StyleSheet::parse("theme light\ntoken accent #ff0000").unwrap();
    let mut context = Context::new();
    context.set_stylesheet(sheet.clone());
    assert_eq!(context.theme().name, "light", "the base applies as ever");

    context.set_high_contrast(true);
    context.set_theme(Theme::high_contrast());
    assert_eq!(context.theme().name, "high-contrast");
    assert_eq!(context.theme().accent, Color::rgb(255, 0, 0));
    assert_eq!(context.theme().window, Theme::high_contrast().window);

    // A sheet installed later does not put its base back either.
    context.set_stylesheet(sheet);
    assert_eq!(context.theme().name, "high-contrast");
    assert_eq!(context.theme().accent, Color::rgb(255, 0, 0));
}

#[test]
fn a_request_to_set_the_theme_is_ignored_while_high_contrast_is_on() {
    let mut app = Driven::new(Size::new(300.0, 200.0), (), |_, _| {});
    app.context.set_high_contrast(true);
    app.context.set_theme(Theme::high_contrast());

    app.effects(|_, effects| effects.set_theme(Theme::light()));
    app.frame();
    assert_eq!(app.context.theme().name, "high-contrast");

    app.context.set_high_contrast(false);
    app.effects(|_, effects| effects.set_theme(Theme::light()));
    app.frame();
    assert_eq!(app.context.theme().name, "light");
}

#[test]
fn switching_high_contrast_damages_the_borders_it_adds_and_removes() {
    let mut context = Context::new();
    run(&mut context);
    run(&mut context);
    for on in [true, false] {
        context.set_high_contrast(on);
        run(&mut context);
        assert!(!context.damage_regions().is_empty(), "turned {on}");
    }
}
