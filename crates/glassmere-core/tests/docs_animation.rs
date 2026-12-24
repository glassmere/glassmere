//! Pins what the doc comments of `animation.rs` say about easing, transitions,
//! transforms, effects and keyframe animations.

use glassmere_core::Label;
use glassmere_core::{
    Animation, Context, Easing, Effect, Keyframe, MonospaceMeasurer, Repeat, Style, Transform,
    Transition, Ui,
};
use glassmere_scene::{Affine, Color, Point, Primitive, Rect, Size};
use std::time::Duration;

const ROOT: Size = Size::new(500.0, 400.0);
const RED: Color = Color(200, 0, 0, 255);
const BLUE: Color = Color(0, 0, 200, 255);

fn frame_at(context: &mut Context, milliseconds: u64, view: impl FnOnce(&mut Ui<'_>)) {
    context.set_now(Duration::from_millis(milliseconds));
    context.run(ROOT, &mut MonospaceMeasurer, view);
}

fn bounds(context: &Context) -> Rect {
    context
        .node(context.find(&["box"]).unwrap())
        .unwrap()
        .bounds
}

/// The first layer drawn for the node, as (opacity, transform).
fn layer(context: &Context) -> Option<(f32, Affine)> {
    let rect = bounds(context);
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

fn quad_color(context: &Context) -> Option<Color> {
    let rect = bounds(context);
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Quad { rect: r, color, .. } if *r == rect => Some(*color),
            _ => None,
        })
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

fn centre(rect: Rect) -> Point {
    Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    }
}

fn boxed(style: Style) -> impl FnOnce(&mut Ui<'_>) {
    move |ui: &mut Ui<'_>| {
        ui.keyed("box", |ui| ui.label(Label::new("x").style(style)));
    }
}

#[test]
fn the_named_curves_are_the_listed_bezier_curves_and_bend_as_described() {
    for (named, listed) in [
        (Easing::EaseIn, Easing::CubicBezier(0.42, 0.0, 1.0, 1.0)),
        (Easing::EaseOut, Easing::CubicBezier(0.0, 0.0, 0.58, 1.0)),
        (Easing::EaseInOut, Easing::CubicBezier(0.42, 0.0, 0.58, 1.0)),
    ] {
        for step in 0..=20 {
            let t = step as f32 / 20.0;
            assert_eq!(named.apply(t), listed.apply(t), "{named:?} at {t}");
        }
    }
    let samples = |easing: Easing| -> Vec<f32> {
        (0..=100).map(|i| easing.apply(i as f32 / 100.0)).collect()
    };
    let speeds = |values: &[f32]| -> Vec<f32> { values.windows(2).map(|w| w[1] - w[0]).collect() };
    let ease_in = speeds(&samples(Easing::EaseIn));
    assert!(ease_in.windows(2).all(|w| w[1] >= w[0] - 1e-4));
    assert!(
        ease_in[0] < 0.01 && ease_in[99] > 0.015,
        "{} {}",
        ease_in[0],
        ease_in[99]
    );
    let ease_out = speeds(&samples(Easing::EaseOut));
    assert!(ease_out.windows(2).all(|w| w[1] <= w[0] + 1e-4));
    assert!(
        ease_out[0] > 0.015 && ease_out[99] < 0.01,
        "{} {}",
        ease_out[0],
        ease_out[99]
    );
    let both = speeds(&samples(Easing::EaseInOut));
    assert!(both[0] < 0.01 && both[99] < 0.01 && both[50] > 0.015);
    assert!(both[..50].windows(2).all(|w| w[1] >= w[0] - 1e-4));
    assert!(both[50..].windows(2).all(|w| w[1] <= w[0] + 1e-4));
    // Linear is the identity, and the input is clamped to 0..=1.
    assert_eq!(Easing::Linear.apply(0.3), 0.3);
    assert_eq!(Easing::Linear.apply(-2.0), 0.0);
    assert!(close(Easing::EaseIn.apply(5.0), 1.0));
    // The x values are clamped to 0..=1; the y values are not.
    for t in [0.1, 0.5, 0.9] {
        assert_eq!(
            Easing::CubicBezier(-3.0, 0.2, 7.0, 1.5).apply(t),
            Easing::CubicBezier(0.0, 0.2, 1.0, 1.5).apply(t)
        );
    }
    assert!(Easing::CubicBezier(0.3, 2.0, 0.7, 2.0).apply(0.5) > 1.0);
}

#[test]
fn a_delay_holds_the_old_value_for_any_duration() {
    let view = |color: Color, transition: Transition| {
        boxed(Style::default().background(color).transition(transition))
    };
    // 100 ms after a 50 ms delay.
    let slow = Transition::new(100).easing(Easing::Linear).delay(50);
    let mut context = Context::new();
    frame_at(&mut context, 0, view(RED, slow));
    frame_at(&mut context, 1000, view(BLUE, slow));
    frame_at(&mut context, 1040, view(BLUE, slow));
    assert_eq!(quad_color(&context), Some(RED));
    frame_at(&mut context, 1100, view(BLUE, slow));
    assert_eq!(quad_color(&context), Some(Color(100, 0, 100, 255)));
    frame_at(&mut context, 1150, view(BLUE, slow));
    assert_eq!(quad_color(&context), Some(BLUE));
    frame_at(&mut context, 1151, view(BLUE, slow));
    assert!(!context.animating());

    // A zero duration holds the old value for the delay too, then switches.
    let instant = Transition::new(0).delay(50);
    let mut context = Context::new();
    frame_at(&mut context, 0, view(RED, instant));
    frame_at(&mut context, 1000, view(BLUE, instant));
    assert_eq!(quad_color(&context), Some(RED));
    assert!(context.animating());
    frame_at(&mut context, 1049, view(BLUE, instant));
    assert_eq!(quad_color(&context), Some(RED));
    assert!(context.animating());
    frame_at(&mut context, 1050, view(BLUE, instant));
    assert_eq!(quad_color(&context), Some(BLUE));
    assert!(!context.animating());

    // Without a delay it switches at once.
    let at_once = Transition::new(0);
    let mut context = Context::new();
    frame_at(&mut context, 0, view(RED, at_once));
    frame_at(&mut context, 1000, view(BLUE, at_once));
    assert_eq!(quad_color(&context), Some(BLUE));
    assert!(!context.animating());
}

#[test]
fn transforms_move_right_and_down_scale_and_rotate_clockwise_about_the_center() {
    let mut context = Context::new();
    let at = |transform: Transform| boxed(Style::default().transform(transform));
    frame_at(&mut context, 0, at(Transform::translate(10.0, 20.0)));
    let (_, affine) = layer(&context).unwrap();
    let c = centre(bounds(&context));
    let moved = affine.apply(c);
    assert_eq!((moved.x - c.x, moved.y - c.y), (10.0, 20.0));

    let mut context = Context::new();
    frame_at(&mut context, 0, at(Transform::scale(2.0)));
    let (_, affine) = layer(&context).unwrap();
    let rect = bounds(&context);
    let c = centre(rect);
    let corner = affine.apply(Point {
        x: rect.x,
        y: rect.y,
    });
    assert!(close(corner.x, c.x - rect.width) && close(corner.y, c.y - rect.height));
    let kept = affine.apply(c);
    assert!(close(kept.x, c.x) && close(kept.y, c.y));

    let mut context = Context::new();
    frame_at(&mut context, 0, at(Transform::rotate(90.0)));
    let (_, affine) = layer(&context).unwrap();
    let c = centre(bounds(&context));
    // A point to the right of the center ends up below it.
    let turned = affine.apply(Point {
        x: c.x + 10.0,
        y: c.y,
    });
    assert!(close(turned.x, c.x) && close(turned.y, c.y + 10.0));

    let mut context = Context::new();
    frame_at(&mut context, 0, at(Transform::default()));
    assert!(layer(&context).is_none());
    assert!(Transform::default().is_identity());
    assert!(Transform::IDENTITY.is_identity() && !Transform::scale(2.0).is_identity());
}

#[test]
fn keyframe_values_multiply_opacity_combine_transforms_and_replace_colors() {
    let mut context = Context::new();
    // A stop that sets nothing does not pull the value back to the style's.
    let animation = Animation::new(
        vec![
            Keyframe::at(0.0)
                .opacity(0.5)
                .transform(Transform::translate(10.0, 0.0))
                .background(BLUE),
            Keyframe::at(1.0),
        ],
        100,
    );
    let style = Style::default()
        .opacity(0.5)
        .transform(Transform::scale(2.0))
        .background(RED)
        .animation(animation);
    for time in [0, 50, 500] {
        frame_at(&mut context, time, boxed(style.clone()));
        let (opacity, affine) = layer(&context).unwrap();
        assert!(close(opacity, 0.25), "opacity {opacity} at {time}");
        let c = centre(bounds(&context));
        let moved = affine.apply(c);
        assert!(close(moved.x, c.x + 10.0) && close(moved.y, c.y));
        assert!(close(affine.a, 2.0));
        assert_eq!(quad_color(&context), Some(BLUE));
    }
}

#[test]
fn a_stop_that_sets_nothing_holds_its_neighbours_value_between_them() {
    let mut context = Context::new();
    let animation = Animation::new(
        vec![
            Keyframe::at(0.0).opacity(1.0),
            Keyframe::at(0.5),
            Keyframe::at(1.0).opacity(0.0),
        ],
        100,
    );
    let style = Style::default().animation(animation);
    frame_at(&mut context, 0, boxed(style.clone()));
    for (time, expected) in [(25, 1.0), (45, 1.0), (60, 0.0), (90, 0.0)] {
        frame_at(&mut context, time, boxed(style.clone()));
        let opacity = layer(&context).map_or(1.0, |(opacity, _)| opacity);
        assert!(close(opacity, expected), "{opacity} at {time}");
    }
}

#[test]
fn repeat_counts_end_on_the_last_keyframe_unless_alternating_ends_on_a_backwards_run() {
    let opacity_after = |repeat: Repeat, alternate: bool, time: u64| {
        let mut context = Context::new();
        let animation = Animation::new(
            vec![
                Keyframe::at(0.0).opacity(1.0),
                Keyframe::at(1.0).opacity(0.0),
            ],
            100,
        )
        .repeat(repeat)
        .alternate(alternate);
        let style = Style::default().animation(animation);
        frame_at(&mut context, 0, boxed(style.clone()));
        frame_at(&mut context, time, boxed(style.clone()));
        let still = context.animating();
        (layer(&context).map_or(1.0, |(opacity, _)| opacity), still)
    };
    // Once holds the last keyframe; a count of zero plays once.
    assert_eq!(opacity_after(Repeat::Once, false, 500), (0.0, false));
    assert_eq!(opacity_after(Repeat::Once, true, 500), (0.0, false));
    assert!(opacity_after(Repeat::Count(0), false, 50).1);
    assert_eq!(opacity_after(Repeat::Count(0), false, 500), (0.0, false));
    assert_eq!(opacity_after(Repeat::Count(3), false, 500), (0.0, false));
    // Three alternating runs end forwards, two end backwards.
    assert_eq!(opacity_after(Repeat::Count(3), true, 500), (0.0, false));
    assert_eq!(opacity_after(Repeat::Count(2), true, 500), (1.0, false));
    // Forever keeps going.
    assert!(opacity_after(Repeat::Forever, false, 10_000).1);
}

#[test]
fn an_enter_effect_scales_the_resting_opacity_and_combines_with_the_resting_transform() {
    let mut context = Context::new();
    let resting = Transform {
        translate: (5.0, 0.0),
        scale: (2.0, 2.0),
        rotate: 0.0,
    };
    let effect = Effect {
        opacity: 0.5,
        transform: Transform {
            translate: (10.0, 0.0),
            scale: (0.5, 0.5),
            rotate: 0.0,
        },
        transition: Transition::new(100).easing(Easing::Linear),
    };
    let style = Style::default()
        .opacity(0.5)
        .transform(resting)
        .enter(effect);
    frame_at(&mut context, 0, |_: &mut Ui<'_>| {});
    frame_at(&mut context, 100, boxed(style.clone()));
    let (opacity, affine) = layer(&context).unwrap();
    let c = centre(bounds(&context));
    let moved = affine.apply(c);
    // Opacities multiply; offsets add; scales multiply.
    assert!(close(opacity, 0.25));
    assert!(close(moved.x, c.x + 15.0) && close(affine.a, 1.0));
    frame_at(&mut context, 300, boxed(style));
    let (opacity, affine) = layer(&context).unwrap();
    let moved = affine.apply(c);
    assert!(close(opacity, 0.5));
    assert!(close(moved.x, c.x + 5.0) && close(affine.a, 2.0));
}

#[test]
fn an_exit_effect_ends_at_the_effect_opacity_times_the_resting_opacity() {
    let mut context = Context::new();
    let effect = Effect {
        opacity: 0.5,
        transform: Transform::IDENTITY,
        transition: Transition::new(100).easing(Easing::Linear),
    };
    let style = Style::default().opacity(0.5).exit(effect);
    frame_at(&mut context, 0, boxed(style));
    frame_at(&mut context, 1000, |_: &mut Ui<'_>| {});
    frame_at(&mut context, 1099, |_: &mut Ui<'_>| {});
    let opacities: Vec<f32> = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::PushLayer { opacity, .. } => Some(*opacity),
            _ => None,
        })
        .collect();
    let product: f32 = opacities.iter().product();
    assert!(close(product, 0.5 * 0.505), "{opacities:?}");
}
