mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Animation, Context, DialogOptions, Easing, Effect, Event, Keyframe, Length, MonospaceMeasurer,
    Paint, Repeat, Style, StyleSheet, Transform, Transition, Ui,
};
use glassmere_core::{Button, Label, PopoverOptions, Shadow};
use glassmere_scene::{Affine, Color, Point, Primitive, Rect, Size};
use std::time::Duration;
use support::{Driven, act, bounds};

const ROOT: Size = Size::new(500.0, 400.0);
const RED: Color = Color(200, 0, 0, 255);
const BLUE: Color = Color(0, 0, 200, 255);

fn frame_at(context: &mut Context, milliseconds: u64, view: impl FnOnce(&mut Ui<'_>)) {
    context.set_now(Duration::from_millis(milliseconds));
    context.run(ROOT, &mut MonospaceMeasurer, view);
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

fn quad_color(context: &Context, rect: Rect) -> Option<Color> {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Quad { rect: r, color, .. } if *r == rect => Some(*color),
            _ => None,
        })
}

fn balanced(context: &Context) {
    let mut depth = 0i32;
    for primitive in &context.scene().primitives {
        match primitive {
            Primitive::PushLayer { .. } => depth += 1,
            Primitive::PopLayer => depth -= 1,
            _ => {}
        }
        assert!(depth >= 0);
    }
    assert_eq!(depth, 0);
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn easing_curves_hit_their_endpoints_and_bend_the_right_way() {
    for easing in [
        Easing::Linear,
        Easing::EaseIn,
        Easing::EaseOut,
        Easing::EaseInOut,
        Easing::CubicBezier(0.2, 0.0, 0.0, 1.0),
    ] {
        assert!(close(easing.apply(0.0), 0.0), "{easing:?}");
        assert!(close(easing.apply(1.0), 1.0), "{easing:?}");
    }
    assert!(close(Easing::Linear.apply(0.25), 0.25));
    assert!(Easing::EaseIn.apply(0.5) < 0.5);
    assert!(Easing::EaseOut.apply(0.5) > 0.5);
    assert!(close(Easing::EaseInOut.apply(0.5), 0.5));
    // Overshooting control points are allowed on the value axis.
    assert!(Easing::CubicBezier(0.3, 2.0, 0.7, 2.0).apply(0.5) > 1.0);
}

#[test]
fn transitions_interpolate_state_changes_retarget_from_the_current_value_and_settle() {
    let mut context = Context::new();
    let view = |color: Color| {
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
    frame_at(&mut context, 0, view(RED));
    let rect = bounds(&context, &["box"]);
    // No transition on first appearance.
    assert_eq!(quad_color(&context, rect), Some(RED));
    assert!(!context.animating());

    frame_at(&mut context, 1000, view(BLUE));
    assert_eq!(quad_color(&context, rect), Some(RED));
    assert!(context.animating());
    frame_at(&mut context, 1050, view(BLUE));
    assert_eq!(quad_color(&context, rect), Some(Color(100, 0, 100, 255)));

    // Interrupt half way: the way back starts from the mixed colour.
    frame_at(&mut context, 1050, view(RED));
    frame_at(&mut context, 1100, view(RED));
    assert_eq!(quad_color(&context, rect), Some(Color(150, 0, 50, 255)));
    frame_at(&mut context, 1200, view(RED));
    assert_eq!(quad_color(&context, rect), Some(RED));
    assert!(!context.animating());

    // Settled nodes are served from the paint cache again.
    context.set_now(Duration::from_millis(1300));
    let stats = context.run(ROOT, &mut MonospaceMeasurer, view(RED));
    assert!(!stats.scene_rebuilt);
}

#[test]
fn hover_state_can_animate_opacity_and_transform_through_a_layer() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("lift", |ui| {
            ui.button(
                Button::new("Lift").enabled(true).style(
                    Style::button()
                        .transition(Transition::new(100).easing(Easing::Linear))
                        .on_hover(Paint {
                            opacity: Some(0.5),
                            transform: Some(Transform::scale(1.2)),
                            ..Paint::default()
                        }),
                ),
            )
        });
    };
    frame_at(&mut context, 0, view);
    let rect = bounds(&context, &["lift"]);
    assert!(layer(&context, rect).is_none());
    context.event(Event::pointer_moved(Point {
        x: rect.x + 5.0,
        y: rect.y + 5.0,
    }));
    frame_at(&mut context, 0, view);
    frame_at(&mut context, 50, view);
    let (opacity, transform) = layer(&context, rect).unwrap();
    assert!(close(opacity, 0.75));
    assert!(close(transform.a, 1.1) && close(transform.d, 1.1));
    // Scaling happens about the center, so the center stays put.
    let center = Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    };
    let moved = transform.apply(center);
    assert!(close(moved.x, center.x) && close(moved.y, center.y));
    balanced(&context);
    // Hit testing keeps using the layout bounds: just outside them is not on
    // the button, though the scaled button is drawn over that point.
    assert_eq!(context.hovered(), context.find(&["lift"]));
    context.event(Event::pointer_moved(Point {
        x: rect.x - 1.0,
        y: center.y,
    }));
    frame_at(&mut context, 50, view);
    assert_eq!(context.hovered(), None);
}

#[test]
fn enter_effects_play_once_and_exit_effects_leave_a_fading_ghost() {
    let mut context = Context::new();
    let view = |shown: bool| {
        move |ui: &mut Ui<'_>| {
            ui.label("always");
            if shown {
                ui.keyed("toast", |ui| {
                    ui.label(
                        Label::new("Saved").style(
                            Style::default()
                                .enter(Effect {
                                    transition: Transition::new(100).easing(Easing::Linear),
                                    ..Effect::slide(0.0, 20.0, 100)
                                })
                                .exit(Effect {
                                    transition: Transition::new(200).easing(Easing::Linear),
                                    ..Effect::fade(200)
                                }),
                        ),
                    );
                });
            }
        }
    };
    frame_at(&mut context, 0, view(false));
    frame_at(&mut context, 100, view(true));
    let rect = bounds(&context, &["toast"]);
    let (opacity, transform) = layer(&context, rect).unwrap();
    assert!(close(opacity, 0.0) && close(transform.f, 20.0));
    frame_at(&mut context, 150, view(true));
    let (opacity, transform) = layer(&context, rect).unwrap();
    assert!(close(opacity, 0.5) && close(transform.f, 10.0));
    frame_at(&mut context, 200, view(true));
    assert!(layer(&context, rect).is_none());
    assert!(!context.animating());

    // Removal: the node is gone at once, its image fades for 200 ms.
    frame_at(&mut context, 1000, view(false));
    assert!(context.find(&["toast"]).is_none());
    assert!(context.animating());
    frame_at(&mut context, 1100, view(false));
    let (opacity, _) = layer(&context, rect).unwrap();
    assert!(close(opacity, 0.5));
    balanced(&context);
    frame_at(&mut context, 1200, view(false));
    assert!(layer(&context, rect).is_none());
    assert!(!context.animating());
}

#[test]
fn an_exiting_node_damages_where_its_ghost_is_and_not_the_window() {
    let mut context = Context::new();
    let view = |shown: bool| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("panel", |ui| {
                ui.column(
                    Style {
                        width: Length::Px(200.0),
                        height: Length::Px(100.0),
                        ..Style::default()
                    },
                    |ui| {
                        ui.label("always");
                        if shown {
                            ui.keyed("toast", |ui| {
                                ui.label(Label::new("Saved").style(Style::default().exit(
                                    Effect {
                                        transition: Transition::new(200).easing(Easing::Linear),
                                        ..Effect::slide(0.0, 20.0, 200)
                                    },
                                )));
                            });
                        }
                    },
                );
            });
            ui.keyed("elsewhere", |ui| {
                ui.label("elsewhere");
            });
        }
    };
    frame_at(&mut context, 0, view(true));
    let panel = bounds(&context, &["panel"]);
    let toast = context
        .node(context.find(&["panel", "toast"]).unwrap())
        .unwrap();
    let toast_bounds = toast.bounds;
    let elsewhere = bounds(&context, &["elsewhere"]);
    // The frame it is removed on: its parent is declared again.
    frame_at(&mut context, 1000, view(false));
    assert!(
        context
            .damage_regions()
            .iter()
            .all(|damage| damage.intersect(panel) == *damage)
    );
    // Two in flight, then the one it ends on, which repaints what the ghost
    // drew the frame before. All of it is where the ghost is on its way down,
    // inside the panel and clear of the rest of the window.
    let around = Rect {
        x: toast_bounds.x - 1.0,
        y: toast_bounds.y - 1.0,
        width: toast_bounds.width + 2.0,
        height: toast_bounds.height + 22.0,
    };
    for at in [1100, 1199, 1200] {
        frame_at(&mut context, at, view(false));
        let damage = context.damage_regions();
        assert_eq!(damage.len(), 1, "at {at} ms");
        assert!(damage[0].intersect(around.intersect(panel)) == damage[0]);
        assert!(damage[0].y + damage[0].height >= toast_bounds.y + toast_bounds.height);
        assert!(damage[0].intersect(elsewhere).height == 0.0);
    }
    assert!(!context.animating());
    frame_at(&mut context, 1300, view(false));
    assert!(context.damage_regions().is_empty());
}

#[test]
fn layout_transitions_draw_from_the_old_rectangle_toward_the_new_one() {
    let mut context = Context::new();
    let view = |spacer: bool| {
        move |ui: &mut Ui<'_>| {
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
    };
    frame_at(&mut context, 0, view(false));
    let before = bounds(&context, &["card"]);
    assert!(layer(&context, before).is_none());
    frame_at(&mut context, 1000, view(true));
    let after = bounds(&context, &["card"]);
    assert!(after.y > before.y);
    // Layout is final at once; only the drawing lags behind.
    let (_, transform) = layer(&context, after).unwrap();
    assert!(close(transform.f, before.y - after.y));
    frame_at(&mut context, 1050, view(true));
    let (_, transform) = layer(&context, after).unwrap();
    assert!(close(transform.f, (before.y - after.y) / 2.0));
    frame_at(&mut context, 1100, view(true));
    assert!(layer(&context, after).is_none());
    assert!(!context.animating());
}

#[test]
fn keyframes_loop_alternate_finish_and_freeze_under_reduced_motion() {
    let mut context = Context::new();
    let view = |repeat: Repeat| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("pulse", |ui| {
                ui.label(
                    Label::new("x").style(
                        Style::default().animation(
                            Animation::new(
                                vec![
                                    Keyframe::at(0.0).opacity(1.0),
                                    Keyframe::at(1.0).opacity(0.0),
                                ],
                                100,
                            )
                            .repeat(repeat)
                            .alternate(true),
                        ),
                    ),
                );
            });
        }
    };
    let opacity = |context: &Context| {
        let rect = bounds(context, &["pulse"]);
        layer(context, rect).map_or(1.0, |(opacity, _)| opacity)
    };
    frame_at(&mut context, 0, view(Repeat::Forever));
    assert!(close(opacity(&context), 1.0));
    frame_at(&mut context, 50, view(Repeat::Forever));
    assert!(close(opacity(&context), 0.5));
    // Second iteration runs backwards: three quarters in is a quarter of the way.
    frame_at(&mut context, 175, view(Repeat::Forever));
    assert!(close(opacity(&context), 0.75));
    frame_at(&mut context, 100_050, view(Repeat::Forever));
    assert!(context.animating());

    // A changed animation restarts; two alternating runs end where they began.
    frame_at(&mut context, 200_000, view(Repeat::Count(2)));
    frame_at(&mut context, 200_050, view(Repeat::Count(2)));
    assert!(close(opacity(&context), 0.5));
    frame_at(&mut context, 200_300, view(Repeat::Count(2)));
    assert!(close(opacity(&context), 1.0));
    assert!(!context.animating());

    context.set_reduced_motion(true);
    frame_at(&mut context, 300_000, view(Repeat::Forever));
    frame_at(&mut context, 300_050, view(Repeat::Forever));
    assert!(!context.animating());
    // A run that has a last frame holds it, from the first frame on.
    frame_at(&mut context, 300_100, view(Repeat::Count(1)));
    assert!(close(opacity(&context), 0.0), "{}", opacity(&context));
    assert!(!context.animating());
}

/// Under reduced motion an animation shows where it would end: an endless
/// one its last keyframe, a counted one where its final iteration ends.
#[test]
fn reduced_motion_holds_where_the_animation_ends() {
    let held = |milliseconds: u64, repeat: Repeat, alternate: bool| {
        let mut context = Context::new();
        context.set_reduced_motion(true);
        frame_at(&mut context, 0, move |ui: &mut Ui<'_>| {
            ui.keyed("pulse", |ui| {
                ui.label(
                    Label::new("x").style(
                        Style::default().animation(
                            Animation::new(
                                vec![
                                    Keyframe::at(0.0).opacity(1.0),
                                    Keyframe::at(1.0).opacity(0.0),
                                ],
                                milliseconds,
                            )
                            .repeat(repeat)
                            .alternate(alternate),
                        ),
                    ),
                );
            });
        });
        assert!(!context.animating());
        layer(&context, bounds(&context, &["pulse"])).map_or(1.0, |(opacity, _)| opacity)
    };
    for milliseconds in [1, 100, 333, 700, 1000, 2500] {
        for alternate in [false, true] {
            for repeat in [Repeat::Once, Repeat::Count(1), Repeat::Forever] {
                let opacity = held(milliseconds, repeat, alternate);
                assert!(
                    close(opacity, 0.0),
                    "{milliseconds} ms {repeat:?} alternate {alternate}: {opacity}"
                );
            }
        }
        // Two alternating runs end where they began, three where the first ended.
        assert!(close(held(milliseconds, Repeat::Count(2), true), 1.0));
        assert!(close(held(milliseconds, Repeat::Count(3), true), 0.0));
        assert!(close(held(milliseconds, Repeat::Count(2), false), 0.0));
    }
}

#[test]
fn a_looping_animation_keeps_its_phase_after_days() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("fade", |ui| {
            ui.label(
                Label::new("x").style(
                    Style::default().animation(
                        Animation::new(
                            vec![
                                Keyframe::at(0.0).opacity(1.0),
                                Keyframe::at(1.0).opacity(0.0),
                            ],
                            100,
                        )
                        .repeat(Repeat::Forever),
                    ),
                ),
            );
        });
    };
    frame_at(&mut context, 0, view);
    // Three days and 30 ms: 30% into a cycle, where an f32 count of cycles
    // lands on a quarter.
    frame_at(&mut context, 3 * 24 * 3_600_000 + 30, view);
    let rect = bounds(&context, &["fade"]);
    let (opacity, _) = layer(&context, rect).unwrap();
    assert!(close(opacity, 0.7), "{opacity}");
}

#[test]
fn reduced_motion_jumps_transitions_and_skips_enter_and_exit() {
    let mut context = Context::new();
    context.set_reduced_motion(true);
    let view = |shown: bool, color: Color| {
        move |ui: &mut Ui<'_>| {
            if shown {
                ui.keyed("box", |ui| {
                    ui.label(
                        Label::new("x").style(
                            Style::default()
                                .background(color)
                                .transition(Transition::new(100))
                                .enter(Effect::fade(100))
                                .exit(Effect::fade(100)),
                        ),
                    );
                });
            }
        }
    };
    frame_at(&mut context, 0, view(true, RED));
    let rect = bounds(&context, &["box"]);
    assert!(layer(&context, rect).is_none());
    frame_at(&mut context, 10, view(true, BLUE));
    assert_eq!(quad_color(&context, rect), Some(BLUE));
    frame_at(&mut context, 20, view(false, BLUE));
    assert!(layer(&context, rect).is_none());
    assert!(!context.animating());
}

#[test]
fn stylesheets_declare_transitions_transforms_and_effects() {
    let sheet = StyleSheet::parse(
        "class card {\n\
         opacity: 0.9\n\
         scale: 1.5 2\n\
         rotate: 45\n\
         transition: 150ms ease-in-out 20ms\n\
         layout-transition: 0.2s cubic-bezier(0.2, 0, 0, 1)\n\
         enter-opacity: 0\n\
         enter-translate: 0 12\n\
         enter-transition: 120ms linear\n\
         exit-scale: 0.8\n\
         hover.opacity: 0.5\n\
         hover.translate: 0 -2\n\
         }",
    )
    .unwrap();
    let style = sheet.class("card").unwrap();
    assert_eq!(style.opacity, 0.9);
    assert_eq!(style.transform.scale, (1.5, 2.0));
    assert_eq!(style.transform.rotate, 45.0);
    assert_eq!(
        style.transition.as_deref(),
        Some(&Transition::new(150).easing(Easing::EaseInOut).delay(20))
    );
    assert_eq!(
        style.layout_transition.as_deref(),
        Some(&Transition::new(200).easing(Easing::CubicBezier(0.2, 0.0, 0.0, 1.0)))
    );
    let enter = style.enter.as_deref().unwrap();
    assert_eq!(enter.opacity, 0.0);
    assert_eq!(enter.transform.translate, (0.0, 12.0));
    assert_eq!(
        enter.transition,
        Transition::new(120).easing(Easing::Linear)
    );
    let exit = style.exit.as_deref().unwrap();
    assert_eq!((exit.opacity, exit.transform.scale), (1.0, (0.8, 0.8)));
    let hover = style.states.as_ref().unwrap().hover;
    assert_eq!(hover.opacity, Some(0.5));
    assert_eq!(hover.transform.unwrap().translate, (0.0, -2.0));

    assert!(StyleSheet::parse("class a {\ntransition: fast\n}").is_err());
    assert!(StyleSheet::parse("class a {\ntranslate: 1\n}").is_err());
}

/// Whether the confirm dialog is open; the dialog sends its closing.
struct Confirm {
    open: bool,
}

fn confirm_view(state: &Confirm, ui: &mut Ui<'_, Message<Confirm>>) {
    ui.dialog(
        "confirm",
        state.open,
        DialogOptions::new("Sure?").style(Style::default().exit(Effect {
            transition: Transition::new(100).easing(Easing::Linear),
            ..Effect::zoom(0.9, 100)
        })),
        |open| act(move |s: &mut Confirm| s.open = open),
        |ui| {
            ui.label("body");
        },
    );
}

fn frame_on(app: &mut Driven<Confirm>, milliseconds: u64) {
    app.context.set_now(Duration::from_millis(milliseconds));
    app.frame();
}

#[test]
fn a_dialog_panel_with_an_exit_effect_fades_after_the_dialog_closes() {
    let layers = |context: &Context| {
        context
            .scene()
            .primitives
            .iter()
            .filter(|primitive| matches!(primitive, Primitive::PushLayer { .. }))
            .count()
    };
    let mut app = Driven::new(ROOT, Confirm { open: true }, confirm_view);
    assert_eq!(layers(&app.context), 0);
    // Escape reaches the app as the dialog's message, which closes it.
    app.send(|s: &mut Confirm| s.open = false);
    frame_on(&mut app, 1000);
    frame_on(&mut app, 1050);
    // The scrim's and the panel's.
    assert_eq!(layers(&app.context), 2);
    assert!(app.context.animating());
    balanced(&app.context);
    frame_on(&mut app, 1100);
    assert_eq!(layers(&app.context), 0);
    assert!(!app.context.animating());
}

/// One box that turns from `RED` to `BLUE` at `retarget_ms`.
struct Fade {
    name: &'static str,
    transition: Transition,
    retarget_ms: u64,
}

/// The background of every box at every time, from one context holding all
/// the boxes, and whether anything is still animating after the last frame.
fn fades(boxes: &[&Fade], times: &[u64]) -> (Vec<Vec<Color>>, bool) {
    let mut context = Context::new();
    let mut rects = Vec::new();
    let mut colors = Vec::new();
    for (index, &time) in times.iter().enumerate() {
        frame_at(&mut context, time, |ui| {
            for fade in boxes {
                let color = if time >= fade.retarget_ms { BLUE } else { RED };
                ui.keyed(fade.name, |ui| {
                    ui.label(
                        Label::new("x").style(
                            Style::default()
                                .background(color)
                                .transition(fade.transition),
                        ),
                    );
                });
            }
        });
        if index == 0 {
            rects = boxes
                .iter()
                .map(|fade| bounds(&context, &[fade.name]))
                .collect();
        }
        colors.push(
            rects
                .iter()
                .map(|&rect| quad_color(&context, rect).unwrap())
                .collect(),
        );
    }
    (colors, context.animating())
}

fn every_16_ms(frames: u64) -> Vec<u64> {
    (0..frames).map(|frame| frame * 16).collect()
}

/// Each box moves as it does when it is the only one in its context.
fn assert_alone_the_same(boxes: &[&Fade], times: &[u64]) -> Vec<Vec<Color>> {
    let (together, _) = fades(boxes, times);
    for (index, fade) in boxes.iter().enumerate() {
        let (alone, _) = fades(&[fade], times);
        for (frame, time) in times.iter().enumerate() {
            assert_eq!(
                together[frame][index], alone[frame][0],
                "box {} at {time} ms",
                fade.name
            );
        }
    }
    together
}

#[test]
fn boxes_sharing_a_transition_and_a_start_move_as_if_alone_and_settle_together() {
    let transition = Transition::new(300).easing(Easing::EaseInOut);
    let boxes = ["a", "b", "c"].map(|name| Fade {
        name,
        transition,
        retarget_ms: 16,
    });
    let boxes = boxes.iter().collect::<Vec<_>>();
    let times = every_16_ms(26);
    let together = assert_alone_the_same(&boxes, &times);
    assert!(together.iter().any(|row| row[0] != RED && row[0] != BLUE));
    for row in &together {
        assert!(row.iter().all(|&color| color == row[0]));
    }
    // 300 ms after the retarget at 16 ms.
    let settled = times.iter().position(|&time| time >= 316).unwrap();
    assert!(together[settled].iter().all(|&color| color == BLUE));
    let (_, animating) = fades(&boxes, &times);
    assert!(!animating);
    let (_, animating) = fades(&boxes, &times[..settled]);
    assert!(animating);
}

#[test]
fn a_box_started_a_frame_later_follows_the_first_one_a_frame_behind() {
    let transition = Transition::new(300).easing(Easing::EaseInOut);
    let first = Fade {
        name: "a",
        transition,
        retarget_ms: 16,
    };
    let second = Fade {
        name: "b",
        transition,
        retarget_ms: 32,
    };
    let times = every_16_ms(26);
    let together = assert_alone_the_same(&[&first, &second], &times);
    let mut apart = 0;
    for frame in 2..times.len() {
        assert_eq!(together[frame][1], together[frame - 1][0], "frame {frame}");
        apart += usize::from(together[frame][1] != together[frame][0]);
    }
    assert!(apart > 10);
}

#[test]
fn boxes_whose_transitions_differ_in_one_input_each_keep_their_own_progress() {
    let base = Transition::new(300).easing(Easing::CubicBezier(0.2, 0.0, 0.0, 1.0));
    let pairs = [
        (base, Transition::new(360).easing(base.easing)),
        (base, base.delay(48)),
        (base.easing(Easing::EaseIn), base.easing(Easing::EaseOut)),
        (base, base.easing(Easing::CubicBezier(0.25, 0.0, 0.0, 1.0))),
        (base, base.easing(Easing::CubicBezier(0.2, 0.2, 0.0, 1.0))),
        (base, base.easing(Easing::CubicBezier(0.2, 0.0, 0.3, 1.0))),
        (base, base.easing(Easing::CubicBezier(0.2, 0.0, 0.0, 0.7))),
    ];
    let times = every_16_ms(30);
    for (first, second) in pairs {
        let first = Fade {
            name: "a",
            transition: first,
            retarget_ms: 16,
        };
        let second = Fade {
            name: "b",
            transition: second,
            retarget_ms: 16,
        };
        let together = assert_alone_the_same(&[&first, &second], &times);
        assert!(
            together.iter().any(|row| row[0] != row[1]),
            "{:?} and {:?} never differ",
            first.transition,
            second.transition
        );
    }
}

#[test]
fn boxes_started_less_than_a_millisecond_apart_keep_their_own_progress() {
    let transition = Transition::new(10).easing(Easing::EaseInOut);
    // Both boxes are 5 whole milliseconds in at the last frame, but at
    // 5.4 ms and 5.1 ms of their own.
    let retargets = [("a", 16_100), ("b", 16_400)];
    let times = [0, 16_100, 16_400, 21_500];
    let at = |boxes: &[(&'static str, u64)]| {
        let mut context = Context::new();
        let mut colors = Vec::new();
        for &time in &times {
            context.set_now(Duration::from_micros(time));
            context.run(ROOT, &mut MonospaceMeasurer, |ui| {
                for &(name, retarget) in boxes {
                    let color = if time >= retarget { BLUE } else { RED };
                    ui.keyed(name, |ui| {
                        ui.label(
                            Label::new("x")
                                .style(Style::default().background(color).transition(transition)),
                        );
                    });
                }
            });
            let rects = boxes.iter().map(|&(name, _)| bounds(&context, &[name]));
            colors.push(
                rects
                    .map(|rect| quad_color(&context, rect).unwrap())
                    .collect::<Vec<_>>(),
            );
        }
        colors
    };
    let together = at(&retargets);
    let last = together.last().unwrap();
    assert_ne!(last[0], last[1]);
    for (index, retarget) in retargets.iter().enumerate() {
        let alone = at(&[*retarget]);
        for (frame, row) in together.iter().enumerate() {
            assert_eq!(
                row[index], alone[frame][0],
                "box {} frame {frame}",
                retarget.0
            );
        }
    }
}

/// An exit that slides `down`, 200 ms, linear.
fn sliding(down: f32) -> Effect {
    Effect {
        transition: Transition::new(200).easing(Easing::Linear),
        ..Effect::slide(0.0, down, 200)
    }
}

fn damaged_at(context: &Context, x: f32, y: f32) -> bool {
    context
        .damage_regions()
        .iter()
        .any(|region| region.contains(Point { x, y }))
}

/// What is around the ghost's layer: the clip just before it.
fn ghost_clip(context: &Context) -> Rect {
    let primitives = &context.scene().primitives;
    let layer = primitives
        .iter()
        .rposition(|primitive| matches!(primitive, Primitive::PushLayer { .. }))
        .unwrap();
    match primitives[layer - 1] {
        Primitive::PushClip(clip) => clip,
        ref other => panic!("{other:?}"),
    }
}

/// A 200 by 100 `page`, scrolled or not, with a label that leaves with
/// `effect` when `shown` turns false.
fn leaving(scrolls: bool, effect: Effect, shown: bool) -> impl FnOnce(&mut Ui<'_>) {
    move |ui| {
        let size = Style::default()
            .width(Length::Px(200.0))
            .height(Length::Px(100.0));
        let content = move |ui: &mut Ui<'_>| {
            if shown {
                ui.keyed("note", |ui| {
                    ui.label(Label::new("Saved").style(Style::default().exit(effect)));
                });
            }
        };
        ui.keyed("page", |ui| {
            if scrolls {
                ui.scroll(size, content);
            } else {
                ui.column(size, content);
            }
        });
    }
}

#[test]
fn a_ghost_in_a_scroll_area_is_cut_by_the_viewport_and_not_by_where_it_was() {
    for scrolls in [false, true] {
        let mut context = Context::new();
        frame_at(&mut context, 0, leaving(scrolls, sliding(200.0), true));
        let note = bounds(&context, &["page", "note"]);
        let page = bounds(&context, &["page"]);
        frame_at(&mut context, 1000, leaving(scrolls, sliding(200.0), false));
        // A quarter of the way it is 50 px down, out of its old box.
        frame_at(&mut context, 1050, leaving(scrolls, sliding(200.0), false));
        assert_eq!(ghost_clip(&context), page);
        let x = note.x + note.width / 2.0;
        assert!(damaged_at(&context, x, note.y + 60.0));
        assert!(!damaged_at(&context, x, page.y + page.height + 1.0));
        // Where it was last drawn is painted over when it goes.
        frame_at(&mut context, 1300, leaving(scrolls, sliding(200.0), false));
        assert!(damaged_at(&context, x, note.y + 60.0));
        assert!(!context.animating());
    }
}

#[test]
fn a_ghost_that_grows_is_damaged_past_its_old_box() {
    let effect = Effect {
        transition: Transition::new(200).easing(Easing::Linear),
        ..Effect::zoom(2.0, 200)
    };
    let mut context = Context::new();
    frame_at(&mut context, 0, leaving(false, effect, true));
    let note = bounds(&context, &["page", "note"]);
    frame_at(&mut context, 1000, leaving(false, effect, false));
    frame_at(&mut context, 1150, leaving(false, effect, false));
    // 1.75 times as tall about its middle.
    let below = note.y + note.height * 1.3;
    assert!(damaged_at(&context, note.x + note.width / 2.0, below));
    assert_eq!(ghost_clip(&context), bounds(&context, &["page"]));
    frame_at(&mut context, 1300, leaving(false, effect, false));
    assert!(damaged_at(&context, note.x + note.width / 2.0, below));
}

/// The panel of a dialog or a popover, `open` or closing, with a shadow and a
/// slide on its way out.
fn panel(popover: bool, open: bool) -> impl FnOnce(&mut Ui<'_>) {
    move |ui| {
        let style = Style::default()
            .shadow(Shadow::new(RED, 8.0))
            .exit(sliding(20.0));
        ui.keyed("layer", |ui| {
            if popover {
                ui.button("anchor");
                let options = PopoverOptions {
                    style,
                    ..PopoverOptions::default()
                };
                ui.popover(
                    open,
                    options,
                    |_| (),
                    |ui| {
                        ui.label("body");
                    },
                );
            } else {
                let options = DialogOptions::new("Sure?").style(style);
                ui.dialog(
                    "panel",
                    open,
                    options,
                    |_| (),
                    |ui| {
                        ui.label("body");
                    },
                );
            }
        });
    }
}

#[test]
fn the_ghost_of_a_panel_keeps_its_shadow_and_is_cut_by_the_window_only() {
    for popover in [false, true] {
        let mut context = Context::new();
        frame_at(&mut context, 0, panel(popover, true));
        frame_at(&mut context, 100, panel(popover, true));
        let shadow = context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Shadow {
                    rect, color: RED, ..
                } => Some(*rect),
                _ => None,
            })
            .unwrap();
        frame_at(&mut context, 1000, panel(popover, false));
        frame_at(&mut context, 1100, panel(popover, false));
        let window = Rect {
            x: 0.0,
            y: 0.0,
            width: ROOT.width,
            height: ROOT.height,
        };
        assert_eq!(ghost_clip(&context), window, "popover {popover}");
        // Half way down, the shadow reaches 10 px below where it did.
        let x = shadow.x + shadow.width / 2.0;
        assert!(damaged_at(&context, x, shadow.y + shadow.height + 12.0));
        frame_at(&mut context, 1300, panel(popover, false));
        assert!(damaged_at(&context, x, shadow.y + shadow.height + 12.0));
    }
}

#[test]
fn a_ghost_stays_under_the_layers_its_ancestors_put_around_it() {
    let view = |shown: bool| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("page", |ui| {
                let style = Style::default()
                    .width(Length::Px(200.0))
                    .height(Length::Px(100.0))
                    .opacity(0.7)
                    .transform(Transform::translate(100.0, 0.0));
                ui.column(style, |ui| {
                    if shown {
                        ui.keyed("note", |ui| {
                            ui.label(
                                Label::new("Saved").style(Style::default().exit(sliding(20.0))),
                            );
                        });
                    }
                });
            });
        }
    };
    let mut context = Context::new();
    frame_at(&mut context, 0, view(true));
    let note = bounds(&context, &["page", "note"]);
    frame_at(&mut context, 1000, view(false));
    frame_at(&mut context, 1100, view(false));
    // The page's layer, which holds nothing now, and the one around the ghost.
    let around: Vec<_> = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::PushLayer {
                opacity, transform, ..
            } if *opacity == 0.7 => Some(*transform),
            _ => None,
        })
        .collect();
    assert_eq!(around, [Affine::translate(100.0, 0.0); 2]);
    // Damaged where it is drawn, 100 px to the right of its box.
    let x = note.x + note.width / 2.0 + 100.0;
    assert!(damaged_at(&context, x, note.y + note.height / 2.0 + 10.0));
    frame_at(&mut context, 1300, view(false));
    assert!(damaged_at(&context, x, note.y + note.height / 2.0 + 10.0));
}

fn linear(effect: Effect) -> Effect {
    Effect {
        transition: Transition::new(100).easing(Easing::Linear),
        ..effect
    }
}

/// A modal dialog whose panel zooms in and out, fading from nothing.
fn zooming(open: bool, effects: bool) -> impl FnOnce(&mut Ui<'_>) {
    move |ui| {
        let effect = linear(Effect {
            opacity: 0.0,
            ..Effect::zoom(0.5, 100)
        });
        let mut style = Style::default();
        if effects {
            style = style.enter(effect).exit(effect);
        }
        let options = DialogOptions::new("Sure?").style(style);
        ui.dialog("confirm", open, options, |_| (), |ui| ui.label("body"));
    }
}

/// How opaque each scrim in the scene is, the layers around it counted in,
/// and that none of them moves it.
fn scrims(context: &Context) -> Vec<f32> {
    let scrim = context.theme().scrim;
    let mut open = Vec::new();
    let mut found = Vec::new();
    for primitive in &context.scene().primitives {
        match primitive {
            Primitive::PushLayer {
                opacity, transform, ..
            } => open.push((*opacity, *transform)),
            Primitive::PopLayer => {
                open.pop();
            }
            Primitive::Quad { rect, color, .. }
                if (rect.width, rect.height) == (ROOT.width, ROOT.height)
                    && (color.0, color.1, color.2) == (scrim.0, scrim.1, scrim.2) =>
            {
                assert!(open.iter().all(|(_, transform)| transform.is_identity()));
                let layers: f32 = open.iter().map(|(opacity, _)| opacity).product();
                found.push(layers * f32::from(color.3) / f32::from(scrim.3));
            }
            _ => {}
        }
    }
    found
}

/// The opacity of every layer of the scene.
fn opacities(context: &Context) -> Vec<f32> {
    let layers = context.scene().primitives.iter();
    layers
        .filter_map(|primitive| match primitive {
            Primitive::PushLayer { opacity, .. } => Some(*opacity),
            _ => None,
        })
        .collect()
}

fn scrim_is(context: &Context, expected: f32) {
    let found = scrims(context);
    assert!(
        matches!(found[..], [one] if close(one, expected)),
        "{found:?}, not {expected}"
    );
}

#[test]
fn the_scrim_fades_with_the_effects_of_its_panel_and_stays_where_it_is() {
    let mut context = Context::new();
    frame_at(&mut context, 0, zooming(true, true));
    // Nothing of it is painted yet.
    assert!(scrims(&context).is_empty());
    frame_at(&mut context, 50, zooming(true, true));
    scrim_is(&context, 0.5);
    // The panel's layer alone: it is not faded a second time around it.
    assert_eq!(opacities(&context), [0.5]);
    frame_at(&mut context, 100, zooming(true, true));
    scrim_is(&context, 1.0);
    assert!(opacities(&context).is_empty());

    frame_at(&mut context, 1000, zooming(false, true));
    scrim_is(&context, 1.0);
    frame_at(&mut context, 1050, zooming(false, true));
    scrim_is(&context, 0.5);
    balanced(&context);
    // The scrim's ghost is under the panel's, over the page.
    assert_eq!(opacities(&context), [0.5, 0.5]);
    assert!(context.animating());
    frame_at(&mut context, 1100, zooming(false, true));
    assert!(scrims(&context).is_empty());
    assert!(!context.animating());
}

#[test]
fn a_dialog_reopened_while_it_leaves_has_one_scrim_that_goes_on_from_there() {
    let mut context = Context::new();
    frame_at(&mut context, 0, zooming(true, true));
    frame_at(&mut context, 100, zooming(true, true));
    frame_at(&mut context, 1000, zooming(false, true));
    frame_at(&mut context, 1050, zooming(false, true));
    frame_at(&mut context, 1050, zooming(true, true));
    scrim_is(&context, 0.5);
    frame_at(&mut context, 1100, zooming(true, true));
    scrim_is(&context, 0.75);
    frame_at(&mut context, 1150, zooming(true, true));
    scrim_is(&context, 1.0);
}

#[test]
fn the_scrim_comes_and_goes_at_once_without_effects_or_with_reduced_motion() {
    for (effects, reduced) in [(false, false), (true, true)] {
        let mut context = Context::new();
        context.set_reduced_motion(reduced);
        frame_at(&mut context, 0, zooming(true, effects));
        scrim_is(&context, 1.0);
        frame_at(&mut context, 1000, zooming(false, effects));
        assert!(scrims(&context).is_empty());
        assert!(!context.animating());
    }
}
