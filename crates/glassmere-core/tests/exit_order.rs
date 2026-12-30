//! What fades out keeps its place in the stack: over what it covered, and
//! under what covered it.

use glassmere_core::{
    Context, DialogOptions, Easing, Effect, Length, MonospaceMeasurer, PopoverOptions, Style,
    Transition, Ui,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Size};
use std::time::Duration;

const ROOT: Size = Size::new(400.0, 300.0);
const GONE: Color = Color(255, 0, 0, 255);
const LOW: Color = Color(0, 255, 0, 255);
const HIGH: Color = Color(0, 0, 255, 255);

fn fade() -> Effect {
    Effect {
        transition: Transition::new(100).easing(Easing::Linear),
        ..Effect::fade(100)
    }
}

fn frame(context: &mut Context, millis: u64, view: impl FnOnce(&mut Ui<'_>)) {
    context.set_now(Duration::from_millis(millis));
    context.run(ROOT, &mut MonospaceMeasurer, view);
}

/// A box of `color` over the whole of what it is in, out of the flow.
fn sheet(ui: &mut Ui<'_>, name: &str, color: Color, style: Style) {
    let style = Style {
        offset: Some((0.0, 0.0)),
        width: Length::Percent(1.0),
        height: Length::Percent(1.0),
        background: Some(color),
        ..style
    };
    ui.keyed(name, |ui| ui.container(style, |_| {}));
}

fn leaving() -> Style {
    Style::default().exit(fade())
}

/// The colours of `GONE`, `LOW` and `HIGH` in the order they are drawn, and
/// that every clip and layer is closed by its own kind.
fn stack(context: &Context) -> Vec<Color> {
    let mut open = Vec::new();
    let mut found = Vec::new();
    for primitive in &context.scene().primitives {
        match primitive {
            Primitive::PushClip(_) => open.push(false),
            Primitive::PushLayer { .. } => open.push(true),
            Primitive::PopClip => assert_eq!(open.pop(), Some(false)),
            Primitive::PopLayer => assert_eq!(open.pop(), Some(true)),
            Primitive::Quad { color, .. } if [GONE, LOW, HIGH].contains(color) => {
                found.push(*color);
            }
            _ => {}
        }
    }
    assert!(open.is_empty());
    found
}

/// The clip that is left around the quad of `GONE`, layers not looked at.
fn clip_of_gone(context: &Context) -> Rect {
    let mut open = vec![Rect {
        x: 0.0,
        y: 0.0,
        width: ROOT.width,
        height: ROOT.height,
    }];
    for primitive in &context.scene().primitives {
        let last = open[open.len() - 1];
        match primitive {
            Primitive::PushClip(clip) => open.push(last.intersect(*clip)),
            Primitive::PopClip => {
                open.pop();
            }
            Primitive::Quad { color: GONE, .. } => return last,
            _ => {}
        }
    }
    panic!("not drawn");
}

#[test]
fn a_sibling_declared_after_it_or_lifted_over_it_covers_it() {
    // Declared after it, and lifted over it from before it.
    for lifted in [false, true] {
        let view = |shown: bool| {
            move |ui: &mut Ui<'_>| {
                sheet(ui, "low", LOW, Style::default());
                if lifted {
                    sheet(ui, "high", HIGH, Style::default().z_index(10));
                }
                if shown {
                    sheet(ui, "gone", GONE, leaving());
                }
                if !lifted {
                    sheet(ui, "high", HIGH, Style::default());
                }
            }
        };
        let mut context = Context::new();
        frame(&mut context, 0, view(true));
        assert_eq!(stack(&context), [LOW, GONE, HIGH]);
        for millis in [1000, 1050] {
            frame(&mut context, millis, view(false));
            assert_eq!(stack(&context), [LOW, GONE, HIGH], "{lifted} {millis}");
        }
        frame(&mut context, 1100, view(false));
        assert_eq!(stack(&context), [LOW, HIGH]);
    }
}

#[test]
fn one_lifted_over_what_follows_it_stays_over_it() {
    let view = |shown: bool| {
        move |ui: &mut Ui<'_>| {
            if shown {
                sheet(ui, "gone", GONE, leaving().z_index(10));
            }
            sheet(ui, "low", LOW, Style::default());
            sheet(ui, "high", HIGH, Style::default().z_index(20));
        }
    };
    let mut context = Context::new();
    frame(&mut context, 0, view(true));
    frame(&mut context, 1000, view(false));
    assert_eq!(stack(&context), [LOW, GONE, HIGH]);
}

/// A dialog, modal or not, or a popover, over a page.
#[derive(Clone, Copy, Debug)]
enum Over {
    Modal,
    Dialog,
    Popover,
}

fn over(ui: &mut Ui<'_>, what: Over) {
    let content = |ui: &mut Ui<'_>| sheet(ui, "high", HIGH, Style::default());
    match what {
        Over::Popover => ui.popover(true, PopoverOptions::default(), |_| (), content),
        Over::Modal | Over::Dialog => {
            let modal = matches!(what, Over::Modal);
            let options = DialogOptions {
                modal,
                ..DialogOptions::new("On top")
            };
            ui.dialog("dialog", true, options, |_| (), content);
        }
    }
}

#[test]
fn a_dialog_or_a_popover_covers_it_also_one_that_opens_as_it_goes() {
    for what in [Over::Modal, Over::Dialog, Over::Popover] {
        for before in [true, false] {
            let view = |shown: bool| {
                move |ui: &mut Ui<'_>| {
                    ui.keyed("anchor", |ui| ui.button("Anchor"));
                    if before || !shown {
                        ui.keyed("over", |ui| over(ui, what));
                    }
                    if shown {
                        sheet(ui, "gone", GONE, leaving().z_index(3));
                    }
                }
            };
            let mut context = Context::new();
            frame(&mut context, 0, view(true));
            for millis in [1000, 1050] {
                frame(&mut context, millis, view(false));
                assert_eq!(stack(&context), [GONE, HIGH], "{what:?} {before}");
            }
        }
    }
}

#[test]
fn a_dialog_that_closes_under_another_stays_under_it() {
    let view = |shown: bool| {
        move |ui: &mut Ui<'_>| {
            for (name, open, color) in [("first", shown, GONE), ("second", true, HIGH)] {
                let options = DialogOptions::new(name).style(leaving());
                ui.dialog(
                    name,
                    open,
                    options,
                    |_| (),
                    |ui| {
                        sheet(ui, "sheet", color, Style::default());
                    },
                );
            }
        }
    };
    let mut context = Context::new();
    frame(&mut context, 0, view(true));
    frame(&mut context, 1000, view(false));
    assert_eq!(stack(&context), [GONE, HIGH]);
}

#[test]
fn a_popover_that_closes_as_a_modal_dialog_opens_is_under_the_dialog() {
    for before in [true, false] {
        let view = |shown: bool| {
            move |ui: &mut Ui<'_>| {
                ui.keyed("anchor", |ui| ui.button("Anchor"));
                let options = PopoverOptions {
                    style: leaving(),
                    ..PopoverOptions::default()
                };
                ui.keyed("popover", |ui| {
                    let content = |ui: &mut Ui<'_>| sheet(ui, "gone", GONE, Style::default());
                    ui.popover(shown, options, |_| (), content);
                });
                sheet(ui, "low", LOW, Style::default());
                if before || !shown {
                    over(ui, Over::Modal);
                }
            }
        };
        let mut context = Context::new();
        frame(&mut context, 0, view(true));
        frame(&mut context, 1000, view(false));
        assert_eq!(stack(&context), [LOW, GONE, HIGH], "{before}");
    }
}

#[test]
fn what_takes_its_place_is_drawn_under_it() {
    let view = |first: bool| {
        move |ui: &mut Ui<'_>| {
            if first {
                sheet(ui, "a", GONE, leaving());
            } else {
                sheet(ui, "b", LOW, leaving());
            }
            sheet(ui, "high", HIGH, Style::default());
        }
    };
    let mut context = Context::new();
    frame(&mut context, 0, view(true));
    frame(&mut context, 1000, view(false));
    assert_eq!(stack(&context), [LOW, GONE, HIGH]);
}

#[test]
fn it_keeps_its_place_when_what_followed_it_or_what_held_it_goes_too() {
    let view = |step: usize| {
        move |ui: &mut Ui<'_>| {
            if step < 3 {
                ui.keyed("holder", |ui| {
                    ui.container(Style::default(), |ui| {
                        sheet(ui, "low", LOW, Style::default());
                        if step < 1 {
                            sheet(ui, "gone", GONE, leaving());
                        }
                        if step < 2 {
                            ui.keyed("next", |ui| ui.label("next"));
                        }
                    });
                });
            }
            sheet(ui, "high", HIGH, Style::default());
        }
    };
    let mut context = Context::new();
    frame(&mut context, 0, view(0));
    frame(&mut context, 1000, view(1));
    assert_eq!(stack(&context), [LOW, GONE, HIGH]);
    frame(&mut context, 1020, view(2));
    assert_eq!(stack(&context), [LOW, GONE, HIGH]);
    frame(&mut context, 1040, view(3));
    assert_eq!(stack(&context), [GONE, HIGH]);
    frame(&mut context, 1100, view(3));
    assert_eq!(stack(&context), [HIGH]);
}

#[test]
fn a_container_that_shrinks_without_it_does_not_cut_it() {
    let view = |shown: bool| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("list", |ui| {
                ui.column(Style::default(), |ui| {
                    if shown {
                        let row = Style {
                            width: Length::Px(100.0),
                            height: Length::Px(40.0),
                            background: Some(GONE),
                            ..leaving()
                        };
                        ui.keyed("row", |ui| ui.container(row, |_| {}));
                    }
                });
            });
            sheet(ui, "high", HIGH, Style::default());
        }
    };
    let mut context = Context::new();
    frame(&mut context, 0, view(true));
    let whole = clip_of_gone(&context);
    assert!((whole.width, whole.height) == (100.0, 40.0));
    frame(&mut context, 1000, view(false));
    let list = context.node(context.find(&["list"]).unwrap()).unwrap();
    assert!(list.bounds.height < 40.0);
    assert_eq!(clip_of_gone(&context), whole);
    assert_eq!(stack(&context), [GONE, HIGH]);
}

/// The layer of a translucent container is made to reach as far as what fades
/// in it, which can change every pixel of it, so all of them are repainted.
#[test]
fn a_translucent_container_is_repainted_whole_while_something_fades_in_it() {
    let view = |shown: bool| {
        move |ui: &mut Ui<'_>| {
            let page = Style {
                width: Length::Px(300.0),
                height: Length::Px(200.0),
                ..Style::default().opacity(0.5)
            };
            ui.keyed("page", |ui| {
                ui.container(page, |ui| {
                    if shown {
                        let row = Style {
                            width: Length::Px(20.0),
                            height: Length::Px(20.0),
                            background: Some(GONE),
                            ..leaving()
                        };
                        ui.keyed("row", |ui| ui.container(row, |_| {}));
                    }
                    sheet(ui, "high", HIGH, Style::default());
                });
            });
        }
    };
    let mut context = Context::new();
    frame(&mut context, 0, view(true));
    frame(&mut context, 1000, view(false));
    let far = Point { x: 290.0, y: 190.0 };
    // The frame it still fades on, and the one it is gone on.
    for millis in [1050, 1100] {
        frame(&mut context, millis, view(false));
        let regions = context.damage_regions();
        assert!(regions.iter().any(|region| region.contains(far)));
    }
    assert_eq!(stack(&context), [HIGH]);
}

/// One layer holds both what fades and what covers it, or the first would show
/// through the second. It reaches past a container that shrank.
#[test]
fn it_fades_in_the_layer_of_a_translucent_container_also_past_its_new_box() {
    let view = |shown: bool| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("list", |ui| {
                ui.column(Style::default().opacity(0.5), |ui| {
                    if shown {
                        let row = Style {
                            width: Length::Px(100.0),
                            height: Length::Px(40.0),
                            background: Some(GONE),
                            ..leaving()
                        };
                        ui.keyed("row", |ui| ui.container(row, |_| {}));
                    }
                    sheet(ui, "high", HIGH, Style::default());
                });
            });
        }
    };
    let mut context = Context::new();
    frame(&mut context, 0, view(true));
    let whole = clip_of_gone(&context);
    frame(&mut context, 1000, view(false));
    assert_eq!(stack(&context), [GONE, HIGH]);
    assert_eq!(clip_of_gone(&context), whole);
    let translucent = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::PushLayer {
                bounds, opacity, ..
            } if *opacity == 0.5 => Some(*bounds),
            _ => None,
        });
    let layers: Vec<Rect> = translucent.collect();
    assert!(matches!(layers[..], [layer] if layer.union(whole) == layer));
}
