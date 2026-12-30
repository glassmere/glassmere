use glassmere_core::{
    Action, Context, Direction, Event, Key, Length, Modifiers, MonospaceMeasurer, NodeId, Style,
    TextWrap, Ui,
};
use glassmere_core::{Button, DialogOptions, Label};
use glassmere_scene::{Point, Primitive, Rect, Size};

const ROOT: Size = Size::new(600.0, 400.0);

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) {
    context.run(ROOT, &mut MonospaceMeasurer, view);
}

fn sized(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

/// A 300 by 200 view over a row of three 300 px buttons, then a tall spacer.
fn wide(ui: &mut Ui<'_>) {
    ui.keyed("view", |ui| {
        ui.scroll(sized(300.0, 200.0), |ui| {
            ui.keyed("strip", |ui| {
                ui.row(Style::default().gap(0.0), |ui| {
                    for key in ["first", "second", "third"] {
                        ui.keyed(key, |ui| {
                            ui.button(Button::new(key).enabled(true).style(sized(300.0, 40.0)))
                        });
                    }
                });
            });
            ui.keyed("tall", |ui| {
                ui.label(Label::new("").style(sized(10.0, 500.0)));
            });
        });
    });
}

fn find(context: &Context, path: &[&str]) -> NodeId {
    context.find(path).unwrap()
}

fn bounds(context: &Context, path: &[&str]) -> Rect {
    context.node(find(context, path)).unwrap().bounds
}

fn key(context: &mut Context, key: Key) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

fn thumbs(context: &Context) -> Vec<Rect> {
    let scrollbar = context.theme().scrollbar;
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, color, .. } if *color == scrollbar => Some(*rect),
            _ => None,
        })
        .collect()
}

#[test]
fn content_wider_than_a_scroll_view_scrolls_sideways_with_the_wheel_and_is_clipped() {
    let mut context = Context::new();
    frame(&mut context, wide);
    let view = find(&context, &["view"]);
    let scroll = context.node(view).unwrap().scroll.unwrap();
    assert_eq!((scroll.maximum_x, scroll.offset_x), (600.0, 0.0));
    assert!(scroll.maximum > 0.0, "and it still scrolls down");

    context.event(Event::pointer_moved(Point { x: 150.0, y: 100.0 }));
    assert!(context.event(Event::scroll(250.0, 0.0)));
    frame(&mut context, wide);
    assert_eq!(bounds(&context, &["view", "strip", "first"]).x, -250.0);
    assert_eq!(bounds(&context, &["view", "strip", "second"]).x, 50.0);
    // Children never paint or take clicks outside the view.
    let second = context
        .node(find(&context, &["view", "strip", "second"]))
        .unwrap();
    assert_eq!((second.clip.x, second.clip.width), (50.0, 250.0));
    assert_eq!(context.hit_test(Point { x: 320.0, y: 20.0 }), None);
    assert_eq!(
        context.hit_test(Point { x: 20.0, y: 20.0 }),
        Some(find(&context, &["view", "strip", "first"]))
    );

    // One diagonal gesture moves both axes; offsets clamp at their ends.
    context.event(Event::scroll(5000.0, 30.0));
    frame(&mut context, wide);
    let scroll = context.node(view).unwrap().scroll.unwrap();
    assert_eq!((scroll.offset_x, scroll.offset), (600.0, 30.0));
    assert!(!context.event(Event::scroll(10.0, 0.0)));
}

#[test]
fn both_scrollbars_show_only_where_there_is_somewhere_to_go() {
    let mut context = Context::new();
    frame(&mut context, wide);
    let bars = thumbs(&context);
    assert_eq!(bars.len(), 2);
    let across = bars.iter().find(|bar| bar.height == 4.0).unwrap();
    // A third of the content is in view, so the thumb is a third of the
    // track. The track keeps 2 px from the edges and stops short of the
    // corner the vertical bar runs into: 300 - 2 * 2 - 10.
    let track = 286.0;
    assert_eq!((across.x, across.y), (2.0, 194.0));
    assert!((across.width - track / 3.0).abs() < 0.01, "{across:?}");
    context.action(find(&context, &["view"]), Action::ScrollToX(600.0));
    frame(&mut context, wide);
    let across = thumbs(&context)
        .into_iter()
        .find(|bar| bar.height == 4.0)
        .unwrap();
    assert!(
        (across.x - (2.0 + track * 2.0 / 3.0)).abs() < 0.01,
        "{across:?}"
    );

    // Wrapped text and full-width children do not overflow: no sideways bar.
    let mut context = Context::new();
    let narrow = |ui: &mut Ui<'_>| {
        ui.keyed("view", |ui| {
            ui.scroll(sized(300.0, 200.0).padding(12.0), |ui| {
                ui.keyed("text", |ui| {
                    ui.label(
                        Label::new("a long paragraph that has to wrap inside the view ".repeat(8))
                            .style(
                                Style::default()
                                    .width(Length::Percent(1.0))
                                    .wrap(TextWrap::Word),
                            ),
                    );
                });
                ui.keyed("wide", |ui| {
                    ui.button(
                        Button::new("full width")
                            .enabled(true)
                            .style(Style::button().width(Length::Percent(1.0))),
                    )
                });
            });
        });
    };
    frame(&mut context, narrow);
    let scroll = context
        .node(find(&context, &["view"]))
        .unwrap()
        .scroll
        .unwrap();
    assert_eq!(scroll.maximum_x, 0.0);
    assert!(thumbs(&context).iter().all(|bar| bar.width == 4.0));
}

#[test]
fn a_bar_is_wide_only_while_the_pointer_is_on_it() {
    let page = |asking: bool| {
        move |ui: &mut Ui<'_>| {
            wide(ui);
            let options = DialogOptions::new("Sure?");
            ui.dialog("sure", asking, options, |_| (), |_| {});
        }
    };
    let widest = |context: &Context| {
        let widths = thumbs(context)
            .into_iter()
            .map(|bar| bar.width.min(bar.height));
        widths.fold(0.0, f32::max)
    };
    let mut context = Context::new();
    frame(&mut context, page(false));
    let view = bounds(&context, &["view"]);
    context.event(Event::pointer_moved(Point {
        x: view.x + view.width - 3.0,
        y: view.y + 20.0,
    }));
    frame(&mut context, page(false));
    assert_eq!(widest(&context), 8.0);
    // A dialog opens over the pointer, which does not move.
    frame(&mut context, page(true));
    assert_eq!(widest(&context), 4.0);
}

#[test]
fn arrow_keys_scroll_a_focused_view_and_focus_reveals_sideways() {
    let mut context = Context::new();
    frame(&mut context, wide);
    let view = find(&context, &["view"]);
    context.action(view, Action::Focus);
    key(&mut context, Key::ArrowRight);
    key(&mut context, Key::ArrowRight);
    key(&mut context, Key::ArrowLeft);
    frame(&mut context, wide);
    assert_eq!(context.node(view).unwrap().scroll.unwrap().offset_x, 40.0);

    // Focusing a button that is out of view brings all of it in.
    context.action(find(&context, &["view", "strip", "third"]), Action::Focus);
    frame(&mut context, wide);
    let third = bounds(&context, &["view", "strip", "third"]);
    assert_eq!((third.x, third.width), (0.0, 300.0));
    context.action(find(&context, &["view", "strip", "first"]), Action::Focus);
    frame(&mut context, wide);
    assert_eq!(bounds(&context, &["view", "strip", "first"]).x, 0.0);
}

#[test]
fn home_and_end_scroll_a_view_that_only_scrolls_sideways() {
    let mut context = Context::new();
    let sideways = |ui: &mut Ui<'_>| {
        ui.keyed("view", |ui| {
            ui.scroll(sized(300.0, 200.0), |ui| {
                ui.keyed("strip", |ui| {
                    ui.row(Style::default().gap(0.0), |ui| {
                        for key in ["first", "second", "third"] {
                            ui.keyed(key, |ui| {
                                ui.button(Button::new(key).enabled(true).style(sized(300.0, 40.0)))
                            });
                        }
                    });
                });
            });
        });
    };
    frame(&mut context, sideways);
    let view = find(&context, &["view"]);
    let scroll = |context: &Context| context.node(view).unwrap().scroll.unwrap();
    assert_eq!(
        (scroll(&context).maximum, scroll(&context).maximum_x),
        (0.0, 600.0)
    );
    context.action(view, Action::Focus);
    key(&mut context, Key::End);
    frame(&mut context, sideways);
    assert_eq!(scroll(&context).offset_x, 600.0);
    key(&mut context, Key::Home);
    frame(&mut context, sideways);
    assert_eq!(scroll(&context).offset_x, 0.0);

    // A view that scrolls both ways keeps Home and End for the vertical one.
    frame(&mut context, wide);
    let view = find(&context, &["view"]);
    context.action(view, Action::Focus);
    key(&mut context, Key::End);
    frame(&mut context, wide);
    let moved = context.node(view).unwrap().scroll.unwrap();
    assert_eq!((moved.offset, moved.offset_x), (moved.maximum, 0.0));
}

#[test]
fn the_innermost_view_that_can_still_move_takes_the_wheel() {
    let mut context = Context::new();
    let nested = |ui: &mut Ui<'_>| {
        ui.keyed("outer", |ui| {
            ui.scroll(sized(400.0, 300.0), |ui| {
                ui.keyed("content", |ui| {
                    ui.row(Style::default().gap(0.0), |ui| {
                        ui.keyed("inner", |ui| {
                            ui.scroll(sized(200.0, 100.0), |ui| {
                                ui.keyed("long", |ui| {
                                    ui.label(Label::new("").style(sized(260.0, 20.0)));
                                });
                            });
                        });
                        ui.keyed("rest", |ui| {
                            ui.label(Label::new("").style(sized(600.0, 20.0)));
                        });
                    });
                });
            });
        });
    };
    frame(&mut context, nested);
    context.event(Event::pointer_moved(Point { x: 50.0, y: 50.0 }));
    let offsets = |context: &Context| {
        let offset = |path: &[&str]| {
            context
                .node(find(context, path))
                .unwrap()
                .scroll
                .unwrap()
                .offset_x
        };
        (offset(&["outer", "content", "inner"]), offset(&["outer"]))
    };
    context.event(Event::scroll(50.0, 0.0));
    assert_eq!(offsets(&context), (50.0, 0.0));
    // The inner view has 10 px left; the gesture that exhausts it stays there,
    // and the next one moves the page.
    context.event(Event::scroll(50.0, 0.0));
    assert_eq!(offsets(&context), (60.0, 0.0));
    context.event(Event::scroll(50.0, 0.0));
    assert_eq!(offsets(&context), (60.0, 50.0));
}

#[test]
fn right_to_left_views_overflow_and_scroll_from_the_right() {
    let mut context = Context::new();
    context.set_direction(Direction::Rtl);
    frame(&mut context, wide);
    let view = find(&context, &["view"]);
    let scroll = context.node(view).unwrap().scroll.unwrap();
    assert_eq!((scroll.maximum_x, scroll.offset_x), (600.0, 0.0));
    // The first button sits at the start, which is the right edge of the view.
    let view_bounds = context.node(view).unwrap().bounds;
    let first = bounds(&context, &["view", "strip", "first"]);
    assert_eq!(first.x + first.width, view_bounds.x + view_bounds.width);
    let across = thumbs(&context)
        .into_iter()
        .find(|bar| bar.height == 4.0)
        .unwrap();
    assert_eq!(
        across.x + across.width,
        view_bounds.x + view_bounds.width - 2.0
    );

    // Scrolling physically left goes toward the end of the content.
    context.action(view, Action::ScrollByX(-250.0));
    frame(&mut context, wide);
    assert_eq!(context.node(view).unwrap().scroll.unwrap().offset_x, 250.0);
    let first = bounds(&context, &["view", "strip", "first"]);
    assert_eq!(
        first.x + first.width,
        view_bounds.x + view_bounds.width + 250.0
    );
    // Revealing the last button scrolls to the far left of the content.
    context.action(find(&context, &["view", "strip", "third"]), Action::Focus);
    frame(&mut context, wide);
    assert_eq!(
        bounds(&context, &["view", "strip", "third"]).x,
        view_bounds.x
    );
}

fn offsets(context: &Context) -> (f32, f32) {
    let scroll = context
        .node(find(context, &["view"]))
        .unwrap()
        .scroll
        .unwrap();
    (scroll.offset_x, scroll.offset)
}

fn press(context: &mut Context, at: Point) {
    context.event(Event::pointer_moved(at));
    context.event(Event::pointer_down());
}

#[test]
fn a_scrollbar_thumb_drags_and_its_track_pages() {
    let mut context = Context::new();
    frame(&mut context, wide);
    let maximum = context
        .node(find(&context, &["view"]))
        .unwrap()
        .scroll
        .unwrap()
        .maximum;

    // On the bar, it widens to show it can be taken.
    context.event(Event::pointer_moved(Point { x: 297.0, y: 5.0 }));
    frame(&mut context, wide);
    let down = thumbs(&context)
        .into_iter()
        .find(|bar| bar.x > 280.0)
        .unwrap();
    // Clear of the edge by 2 px.
    assert_eq!((down.x, down.width), (290.0, 8.0));

    // Taken in the middle, the thumb follows the pointer and stops at the end.
    press(
        &mut context,
        Point {
            x: 297.0,
            y: down.height / 2.0,
        },
    );
    context.event(Event::pointer_moved(Point { x: 0.0, y: 1000.0 }));
    context.event(Event::pointer_up());
    frame(&mut context, wide);
    assert_eq!(offsets(&context), (0.0, maximum));
    assert_eq!(
        context.hovered(),
        None,
        "nothing under the thumb was pressed"
    );

    // A press on the track before the thumb goes back a view.
    press(&mut context, Point { x: 297.0, y: 2.0 });
    context.event(Event::pointer_up());
    assert_eq!(offsets(&context), (0.0, maximum - 200.0));

    // Sideways: dragging the thumb half the room it has to travel is half
    // the way along the content.
    let travel = 286.0 * 2.0 / 3.0;
    press(&mut context, Point { x: 50.0, y: 198.0 });
    context.event(Event::pointer_moved(Point {
        x: 50.0 + travel / 2.0,
        y: 150.0,
    }));
    context.event(Event::pointer_up());
    assert!((offsets(&context).0 - 300.0).abs() < 0.01);
    press(&mut context, Point { x: 280.0, y: 198.0 });
    context.event(Event::pointer_up());
    assert_eq!(offsets(&context).0, 600.0);
}

#[test]
fn a_right_to_left_scrollbar_drags_toward_the_start() {
    let mut context = Context::new();
    context.set_direction(Direction::Rtl);
    frame(&mut context, wide);
    let view = context.node(find(&context, &["view"])).unwrap().bounds;
    let right = view.x + view.width;
    // The thumb starts at the right; dragging it left goes toward the end. A
    // quarter of its 286 * 2 / 3 of travel is a quarter of the way along, not
    // the half that mirrors onto itself.
    press(
        &mut context,
        Point {
            x: right - 50.0,
            y: 198.0,
        },
    );
    context.event(Event::pointer_moved(Point {
        x: right - 50.0 - 286.0 / 6.0,
        y: 198.0,
    }));
    context.event(Event::pointer_up());
    assert!((offsets(&context).0 - 150.0).abs() < 0.01);
    // The vertical bar is on the left edge.
    press(
        &mut context,
        Point {
            x: view.x + 2.0,
            y: 190.0,
        },
    );
    context.event(Event::pointer_up());
    assert_eq!(offsets(&context).1, 200.0);
}

/// What a bordered view scrolls is cut inside its border, so that it never
/// slides over the border, and its bar keeps clear of the border too.
#[test]
fn a_bordered_view_cuts_its_content_inside_the_border() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("view", |ui| {
            ui.scroll(sized(300.0, 200.0).border(3.0), |ui| {
                ui.label(Label::new("").style(sized(10.0, 900.0)));
            });
        });
    };
    frame(&mut context, view);
    let inside = Rect {
        x: 3.0,
        y: 3.0,
        width: 294.0,
        height: 194.0,
    };
    assert!(
        context
            .scene()
            .primitives
            .iter()
            .any(|primitive| *primitive == Primitive::PushClip(inside)),
        "no clip inside the border"
    );
    let down = thumbs(&context)[0];
    assert_eq!(
        (down.x + down.width, down.y),
        (300.0 - 3.0 - 2.0, 3.0 + 2.0)
    );
}

#[test]
fn a_target_taller_than_the_view_is_revealed_from_its_top() {
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("view", |ui| {
            ui.scroll(sized(300.0, 200.0), |ui| {
                ui.keyed("short", |ui| {
                    ui.button(Button::new("short").style(sized(100.0, 100.0)))
                });
                ui.keyed("tall", |ui| {
                    ui.button(Button::new("tall").style(sized(100.0, 500.0)))
                });
            });
        });
    };
    let mut context = Context::new();
    frame(&mut context, view);
    let tall = find(&context, &["view", "tall"]);
    context.action(tall, Action::ScrollIntoView);
    frame(&mut context, view);
    let top = bounds(&context, &["view"]).y;
    assert_eq!(bounds(&context, &["view", "tall"]).y, top);
}

#[test]
fn a_target_wider_than_the_view_is_revealed_from_its_start() {
    let offset = |rtl: bool| {
        let view = move |ui: &mut Ui<'_>| {
            let mut root = sized(300.0, 200.0);
            root.direction = Some(if rtl { Direction::Rtl } else { Direction::Ltr });
            ui.keyed("view", |ui| {
                ui.scroll(root, |ui| {
                    ui.keyed("wide", |ui| {
                        let style = sized(500.0, 40.0).shrink(0.0);
                        ui.button(Button::new("wide").style(style));
                    });
                });
            });
        };
        let mut context = Context::new();
        frame(&mut context, view);
        let wide = find(&context, &["view", "wide"]);
        let before = bounds(&context, &["view", "wide"]).x;
        context.action(wide, Action::ScrollIntoView);
        frame(&mut context, view);
        bounds(&context, &["view", "wide"]).x - before
    };
    // It shows its start already, on either side, and stays there.
    assert_eq!(offset(false), 0.0);
    assert_eq!(offset(true), 0.0);
}

#[test]
fn a_focus_ring_around_a_view_that_moves_is_damaged_where_it_was() {
    let view = |above: f32| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("page", |ui| {
                ui.column(sized(500.0, 300.0).padding(20.0), |ui| {
                    ui.keyed("above", |ui| {
                        ui.label(Label::new("").style(sized(10.0, above)));
                    });
                    ui.keyed("view", |ui| {
                        ui.scroll(sized(300.0, 100.0), |ui| {
                            for row in 0..20 {
                                ui.keyed(format!("{row}"), |ui| ui.label("row"));
                            }
                        });
                    });
                });
            });
        }
    };
    let mut context = Context::new();
    frame(&mut context, view(10.0));
    let id = find(&context, &["page", "view"]);
    key(&mut context, Key::Tab);
    assert!(context.action(id, Action::Focus));
    frame(&mut context, view(10.0));
    let old = bounds(&context, &["page", "view"]);
    // The ring is 2 px wide, around the view.
    let ring = Point {
        x: old.x + old.width + 1.0,
        y: old.y + old.height / 2.0,
    };
    frame(&mut context, view(60.0));
    assert!(
        context
            .damage_regions()
            .iter()
            .any(|region| region.contains(ring)),
        "{:?}",
        context.damage_regions()
    );
}

#[test]
fn a_focus_ring_goes_from_the_screen_with_the_focus_of_a_view_that_no_longer_scrolls() {
    let view = |tall: bool| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("view", |ui| {
                ui.scroll(sized(300.0, 200.0), |ui| {
                    let height = if tall { 500.0 } else { 50.0 };
                    ui.keyed("content", |ui| {
                        ui.label(Label::new("").style(sized(10.0, height)));
                    });
                });
            });
        }
    };
    let mut context = Context::new();
    frame(&mut context, view(true));
    let id = find(&context, &["view"]);
    assert!(context.action(id, Action::Focus));
    frame(&mut context, view(true));
    frame(&mut context, view(false));
    assert_eq!(context.focused(), None);
    let ring = Point { x: 1.0, y: 100.0 };
    let mut damage = context.damage_regions().iter();
    assert!(damage.any(|region| region.contains(ring)));
}

#[test]
fn assistive_technology_scrolls_a_disabled_view_as_the_wheel_does() {
    let mut context = Context::new();
    frame(&mut context, |ui| ui.enabled(false, wide));
    let view = find(&context, &["view"]);
    let third = find(&context, &["view", "strip", "third"]);
    assert!(context.action(view, Action::ScrollBy(30.0)));
    assert_eq!(offsets(&context), (0.0, 30.0));
    assert!(context.action(third, Action::ScrollIntoView));
    assert_eq!(offsets(&context), (600.0, 0.0));
    assert!(!context.action(third, Action::Activate));
    assert!(!context.action(third, Action::Focus));
}
