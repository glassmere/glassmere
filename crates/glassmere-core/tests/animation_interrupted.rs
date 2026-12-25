//! What animations do when something cuts them short: a second layout change
//! in mid-flight, a window dragged to another size, and reduced motion turned
//! on or off while they run.
mod support;

use glassmere_core::{
    Context, Easing, Effect, Label, Length, MonospaceMeasurer, Style, Transition, Ui,
};
use glassmere_scene::{Affine, Color, Point, Primitive, Rect, Size};
use std::time::Duration;
use support::bounds;

const ROOT: Size = Size::new(500.0, 400.0);

fn frame_at(context: &mut Context, milliseconds: u64, size: Size, view: impl FnOnce(&mut Ui<'_>)) {
    context.set_now(Duration::from_millis(milliseconds));
    context.run(size, &mut MonospaceMeasurer, view);
}

/// The layer whose bounds equal `rect`, as (opacity, transform).
fn layer(context: &Context, rect: Rect) -> Option<(f32, Affine)> {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::PushLayer {
                bounds,
                opacity,
                transform,
            } if *bounds == rect => Some((*opacity, *transform)),
            _ => None,
        })
}

/// How far the card is drawn from where layout put it, vertically.
fn drawn_offset(context: &Context) -> f32 {
    let rect = bounds(context, &["card"]);
    layer(context, rect).map_or(0.0, |(_, transform)| transform.f)
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// A card that eases between layouts over 100 ms, and a spacer above it that
/// moves it down when it is there.
fn page(spacer: bool) -> impl FnOnce(&mut Ui<'_>) {
    move |ui| {
        if spacer {
            ui.keyed("spacer", |ui| {
                ui.label(Label::new("").style(Style::default().height(Length::Px(100.0))));
            });
        }
        ui.keyed("card", |ui| {
            ui.label(Label::new("card").style(
                Style::default().layout_transition(Transition::new(100).easing(Easing::Linear)),
            ));
        });
    }
}

#[test]
fn a_layout_transition_interrupted_goes_on_from_where_the_node_is_drawn() {
    let mut context = Context::new();
    frame_at(&mut context, 0, ROOT, page(false));
    let top = bounds(&context, &["card"]).y;
    frame_at(&mut context, 1000, ROOT, page(true));
    let bottom = bounds(&context, &["card"]).y;
    assert!(bottom > top);
    assert!(close(drawn_offset(&context), top - bottom));
    // Three quarters of the way down, the card is sent back up.
    frame_at(&mut context, 1075, ROOT, page(true));
    assert!(close(drawn_offset(&context), (top - bottom) / 4.0));
    frame_at(&mut context, 1075, ROOT, page(false));
    // It starts from where it was drawn, not from where the last layout had
    // it, which would jump it the rest of the way down first.
    assert!(close(drawn_offset(&context), 0.75 * (bottom - top)));
    frame_at(&mut context, 1125, ROOT, page(false));
    assert!(close(drawn_offset(&context), 0.375 * (bottom - top)));
    assert!(context.animating());
    frame_at(&mut context, 1175, ROOT, page(false));
    assert_eq!(drawn_offset(&context), 0.0);
    assert!(!context.animating());
}

#[test]
fn a_layout_change_that_comes_with_a_window_resize_is_not_eased() {
    let mut context = Context::new();
    frame_at(&mut context, 0, ROOT, page(false));
    // The window grows as the card moves: following it live is the point.
    frame_at(&mut context, 1000, Size::new(520.0, 400.0), page(true));
    assert_eq!(drawn_offset(&context), 0.0);
    assert!(!context.animating());
    // The same change in a window of the same size is eased.
    frame_at(&mut context, 2000, Size::new(520.0, 400.0), page(false));
    assert!(drawn_offset(&context) != 0.0);
    assert!(context.animating());
}

#[test]
fn reduced_motion_turned_on_ends_a_layout_transition_at_once() {
    let mut context = Context::new();
    frame_at(&mut context, 0, ROOT, page(false));
    frame_at(&mut context, 1000, ROOT, page(true));
    frame_at(&mut context, 1050, ROOT, page(true));
    assert!(drawn_offset(&context) != 0.0);
    context.set_reduced_motion(true);
    frame_at(&mut context, 1060, ROOT, page(true));
    assert_eq!(drawn_offset(&context), 0.0);
    assert!(!context.animating());
    // Changes while it is on jump, and turning it off lets them ease again.
    frame_at(&mut context, 2000, ROOT, page(false));
    assert_eq!(drawn_offset(&context), 0.0);
    context.set_reduced_motion(false);
    frame_at(&mut context, 3000, ROOT, page(true));
    assert!(drawn_offset(&context) != 0.0);
    assert!(context.animating());
}

#[test]
fn reduced_motion_turned_on_ends_a_running_state_transition_at_once() {
    let red = Color(200, 0, 0, 255);
    let blue = Color(0, 0, 200, 255);
    let view = |color| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("box", |ui| {
                ui.label(
                    Label::new("x").style(
                        Style::default()
                            .background(color)
                            .transition(Transition::new(100).easing(Easing::Linear)),
                    ),
                );
            });
        }
    };
    let fill = |context: &Context| {
        let rect = bounds(context, &["box"]);
        context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Quad { rect: r, color, .. } if *r == rect => Some(*color),
                _ => None,
            })
    };
    let mut context = Context::new();
    frame_at(&mut context, 0, ROOT, view(red));
    frame_at(&mut context, 1000, ROOT, view(blue));
    frame_at(&mut context, 1050, ROOT, view(blue));
    assert!(fill(&context) != Some(blue) && context.animating());
    context.set_reduced_motion(true);
    frame_at(&mut context, 1060, ROOT, view(blue));
    assert_eq!(fill(&context), Some(blue));
    assert!(!context.animating());
}

#[test]
fn reduced_motion_turned_on_drops_the_ghosts_of_what_was_fading_out() {
    let view = |shown: bool| {
        move |ui: &mut Ui<'_>| {
            ui.label("always");
            if shown {
                ui.keyed("toast", |ui| {
                    ui.label(Label::new("Saved").style(Style::default().exit(Effect {
                        transition: Transition::new(200).easing(Easing::Linear),
                        ..Effect::fade(200)
                    })));
                });
            }
        }
    };
    let mut context = Context::new();
    frame_at(&mut context, 0, ROOT, view(true));
    let rect = bounds(&context, &["toast"]);
    frame_at(&mut context, 1000, ROOT, view(false));
    frame_at(&mut context, 1100, ROOT, view(false));
    assert!(layer(&context, rect).is_some());
    assert!(context.animating());
    context.set_reduced_motion(true);
    frame_at(&mut context, 1110, ROOT, view(false));
    assert!(layer(&context, rect).is_none());
    // Where the ghost was is painted over, not left on screen.
    let middle = Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    };
    assert!(
        context
            .damage_regions()
            .iter()
            .any(|region| region.contains(middle)),
        "{:?}",
        context.damage_regions()
    );
    assert!(!context.animating());
}
