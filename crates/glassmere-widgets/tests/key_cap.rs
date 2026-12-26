//! `Ui::key_cap` in a button made with `Ui::button_with`: its ink is the
//! button's in every state, so it meets the contrast of the label beside it
//! in every built-in theme.
#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::app::Action;
use glassmere_core::{Button, Context, Event, MIN_TEXT_CONTRAST, Role, Shortcut, Style, Theme, Ui};
use glassmere_scene::{Color, Primitive, Size};
use glassmere_widgets::{KeyCap, UiWidgets};
use support::{Driven, center};

const ROOT: Size = Size::new(400.0, 200.0);

#[derive(Default)]
struct Page;

fn view(enabled: bool) -> impl Fn(&Page, &mut Ui<'_, Action<Page>>) {
    move |_, ui| {
        ui.keyed("edit", |ui| {
            ui.button_with(Button::new("Edit").enabled(enabled), |ui| {
                ui.keyed("name", |ui| ui.label("Edit"));
                ui.keyed("cap", |ui| ui.key_cap("F2"));
            });
        });
    }
}

/// The colour the scene draws `text` in.
fn ink(context: &Context, text: &str) -> Color {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text {
                text: drawn, color, ..
            }
            | Primitive::StyledText {
                text: drawn, color, ..
            } if drawn == text => Some(*color),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the scene draws no {text:?}"))
}

/// The fill of the node at `path`.
fn fill(context: &Context, path: &[&str]) -> Color {
    let bounds = context.node(context.find(path).unwrap()).unwrap().bounds;
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Quad { rect, color, .. } if *rect == bounds => Some(*color),
            _ => None,
        })
        .expect("the button is filled")
}

/// The colour of the stroke of the border.
fn border(context: &Context) -> Color {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Path {
                stroke: Some(stroke),
                ..
            } => Some(stroke.color),
            _ => None,
        })
        .expect("the cap has a border")
}

/// A button in `theme` in a state, and what it and its key cap are drawn in.
fn shown(theme: &Theme, state: &str) -> (Driven<Page>, Color, Color, Color, Color) {
    let mut driven = Driven::new(ROOT, Page, view(state != "disabled"));
    driven.context.set_theme(theme.clone());
    driven.frame();
    let at = center(&driven.context, &["edit", "cap"]);
    match state {
        "hovered" => {
            driven.context.event(Event::pointer_moved(at));
        }
        "pressed" => {
            driven.context.event(Event::pointer_moved(at));
            driven.context.event(Event::pointer_down());
        }
        _ => {}
    }
    driven.frame();
    let context = &driven.context;
    let colors = (
        fill(context, &["edit"]),
        ink(context, "Edit"),
        ink(context, "F2"),
        border(context),
    );
    (driven, colors.0, colors.1, colors.2, colors.3)
}

#[test]
fn the_key_cap_is_drawn_in_the_ink_of_the_label_beside_it_in_every_state_and_theme() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        for state in ["rest", "hovered", "pressed", "disabled"] {
            let (_, fill, label, cap, border) = shown(&theme, state);
            assert_eq!((cap, border), (label, label), "{state}");
            let ratio = cap.contrast_ratio(fill);
            // A disabled control is exempt from the minimum, and keeps what
            // the theme gives its text.
            if state == "disabled" {
                assert_eq!(cap, theme.text_disabled);
            } else {
                assert!(ratio >= MIN_TEXT_CONTRAST, "{state}: {ratio:.2}:1");
            }
        }
    }
}

#[test]
fn a_key_cap_is_a_box_around_its_text_that_a_style_resizes_and_a_shortcut_makes() {
    let driven = Driven::new(ROOT, Page, |_, ui: &mut Ui<'_, Action<Page>>| {
        ui.keyed("label", |ui| ui.label("F2"));
        ui.keyed("cap", |ui| ui.key_cap("F2"));
        ui.keyed("roomy", |ui| {
            ui.key_cap(KeyCap::new("F2").style(Style::default().padding(10.0)));
        });
        ui.keyed("shortcut", |ui| ui.key_cap(&Shortcut::primary('s')));
    });
    let width = |key: &str| support::bounds(&driven.context, &[key]).width;
    assert!(width("cap") > width("label"), "a box around the text");
    assert!(width("roomy") > width("cap"), "the style's padding");
    let described = Shortcut::primary('s').describe();
    assert!(
        driven
            .context
            .snapshots()
            .iter()
            .any(|node| node.semantics.role == Role::Label && node.semantics.label == described)
    );
}

/// Every border drawn that can be seen: its width and colour.
fn borders(context: &Context) -> Vec<(f32, Color)> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Path {
                stroke: Some(stroke),
                ..
            } => Some((stroke.width, stroke.color)),
            _ => None,
        })
        .filter(|(_, color)| color.3 > 0)
        .collect()
}

#[test]
fn a_key_cap_takes_the_border_and_the_background_of_its_style() {
    let red = Color::rgb(220, 38, 38);
    let fill_color = Color::rgb(1, 2, 3);
    let drawn = |style: Style| {
        let driven = Driven::new(ROOT, Page, move |_, ui: &mut Ui<'_, Action<Page>>| {
            ui.keyed("cap", |ui| {
                ui.key_cap(KeyCap::new("F2").style(style.clone()));
            });
        });
        let context = &driven.context;
        // No quad or line of the node's own border beside the cap's.
        let quads = context
            .scene()
            .primitives
            .iter()
            .filter(|primitive| matches!(primitive, Primitive::Quad { color, .. } if color.3 > 0))
            .count();
        let ink = ink(context, "F2");
        (borders(context), quads, ink, context.scene().clone())
    };
    let base = Style::default().padding(3.0).radius(4.0);

    let (lines, _, ink, _) = drawn(base.clone());
    assert_eq!(lines, [(1.0, ink)]);

    let mut colored = base.clone();
    colored.border_color = Some(red);
    assert_eq!(drawn(colored.clone()).0, [(1.0, red)]);

    let mut wide = base.clone();
    wide.border = 2.0;
    let (lines, quads, ink, _) = drawn(wide);
    assert_eq!((lines, quads), (vec![(2.0, ink)], 0));

    colored.border = 3.0;
    colored.background = Some(fill_color);
    let (lines, quads, _, scene) = drawn(colored);
    assert_eq!((lines, quads), (vec![(3.0, red)], 1));
    assert!(scene.primitives.iter().any(
        |primitive| matches!(primitive, Primitive::Quad { color, radius, .. }
            if *color == fill_color && *radius == 4.0)
    ));
}
