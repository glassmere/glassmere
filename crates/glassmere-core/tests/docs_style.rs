//! What the documentation of `Style`, `Length`, `Track` and the state paints
//! says about sizes, grids, direction, the pointer and dialogs, pinned where
//! it is not obvious from reading the code.
mod support;

use glassmere_core::{
    Action, Button, Context, DialogOptions, Direction, Event, GridArea, Justify, Key, Length,
    Modifiers, MonospaceMeasurer, Paint, Style, Track, TrackSize, Transform, Ui,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Size};
use support::{Driven, center, click, on};

fn run(context: &mut Context, size: Size, view: impl FnOnce(&mut Ui<'_>)) {
    context.run(size, &mut MonospaceMeasurer, view);
}

fn at(context: &Context, path: &[&str]) -> Rect {
    context.node(context.find(path).unwrap()).unwrap().bounds
}

fn px(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

/// `count` empty children keyed "a", "b" and so on.
fn kids(ui: &mut Ui<'_>, count: usize, style: impl Fn(usize) -> Style) {
    for (index, key) in ["a", "b", "c", "d", "e"]
        .into_iter()
        .take(count)
        .enumerate()
    {
        ui.keyed(key, |ui| ui.container(style(index), |_| {}));
    }
}

/// A grid of two children with no height of their own, as wide as `width`.
fn grid(columns: Vec<Track>, width: f32) -> Context {
    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("p", |ui| {
            ui.grid(px(width, 50.0).gap(0.0).columns(columns), |ui| {
                kids(ui, 2, |_| Style::default().height(Length::Px(10.0)));
            });
        });
    });
    context
}

fn widths(context: &Context) -> [f32; 2] {
    ["a", "b"].map(|key| at(context, &["p", key]).width)
}

/// A percentage is of the room inside the parent's padding and border, in a
/// row or column and in the tracks of a grid; for a grid item it is of its
/// grid area.
#[test]
fn percentages_are_of_the_room_inside_padding_and_border() {
    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("column", |ui| {
            ui.column(px(200.0, 100.0).padding(20.0).border(5.0), |ui| {
                kids(ui, 1, |_| {
                    Style::default()
                        .width(Length::Percent(1.0))
                        .height(Length::Px(10.0))
                });
            });
        });
    });
    assert_eq!(at(&context, &["column", "a"]).width, 150.0);

    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("p", |ui| {
            ui.grid(
                px(400.0, 100.0)
                    .gap(0.0)
                    .padding(10.0)
                    .border(5.0)
                    .columns(vec![Track::Percent(0.5), Track::Percent(0.5)]),
                |ui| kids(ui, 2, |_| Style::default().height(Length::Px(10.0))),
            );
        });
    });
    assert_eq!(widths(&context), [185.0, 185.0]);

    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("p", |ui| {
            ui.grid(
                px(400.0, 100.0)
                    .gap(0.0)
                    .padding(10.0)
                    .columns(vec![Track::Px(100.0), Track::Px(100.0)]),
                |ui| {
                    kids(ui, 2, |index| {
                        let half = Style::default()
                            .width(Length::Percent(0.5))
                            .height(Length::Px(10.0));
                        if index == 0 {
                            half
                        } else {
                            half.area(GridArea::span(1, 2, 2, 1))
                        }
                    });
                },
            );
        });
    });
    // Half of one 100 px cell, and half of the 200 px the second one spans.
    assert_eq!(widths(&context), [50.0, 100.0]);
}

/// `Justify::Start` is the default, and in a grid the auto-sized tracks still
/// fill the container, as with `Justify::Stretch`; tracks of a fixed size are
/// packed at the start.
#[test]
fn start_leaves_the_auto_tracks_of_a_grid_stretched() {
    for justify in [Justify::Start, Justify::Stretch] {
        let mut context = Context::new();
        run(&mut context, Size::new(500.0, 400.0), |ui| {
            ui.keyed("p", |ui| {
                ui.grid(
                    px(300.0, 50.0)
                        .gap(0.0)
                        .justify_content(justify)
                        .columns(vec![Track::Auto, Track::Auto]),
                    |ui| kids(ui, 2, |_| Style::default().height(Length::Px(10.0))),
                );
            });
        });
        assert_eq!(widths(&context), [150.0, 150.0], "{justify:?}");
    }
    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("p", |ui| {
            ui.grid(
                px(300.0, 50.0)
                    .gap(0.0)
                    .columns(vec![Track::Px(50.0), Track::Px(50.0)]),
                |ui| kids(ui, 2, |_| Style::default().height(Length::Px(10.0))),
            );
        });
    });
    assert_eq!(at(&context, &["p", "b"]).x, 50.0);
}

/// The distribution along a row, with three 40 px children in 300 px.
#[test]
fn justify_distributes_the_children_of_a_row() {
    let xs = |justify: Justify| {
        let mut context = Context::new();
        run(&mut context, Size::new(500.0, 400.0), |ui| {
            ui.keyed("p", |ui| {
                ui.row(px(300.0, 50.0).gap(0.0).justify_content(justify), |ui| {
                    kids(ui, 3, |_| px(40.0, 10.0));
                });
            });
        });
        ["a", "b", "c"].map(|key| at(&context, &["p", key]).x)
    };
    assert_eq!(xs(Justify::Start), [0.0, 40.0, 80.0]);
    assert_eq!(xs(Justify::Stretch), [0.0, 40.0, 80.0]);
    assert_eq!(xs(Justify::Center), [90.0, 130.0, 170.0]);
    assert_eq!(xs(Justify::End), [180.0, 220.0, 260.0]);
    assert_eq!(xs(Justify::SpaceBetween), [0.0, 130.0, 260.0]);
    // 60 between neighbours and half of that at each end.
    assert_eq!(xs(Justify::SpaceAround), [30.0, 130.0, 230.0]);
    assert_eq!(xs(Justify::SpaceEvenly), [45.0, 130.0, 215.0]);

    // Along a column `Stretch` leaves the children at the start too.
    let ys = |justify: Justify| {
        let mut context = Context::new();
        run(&mut context, Size::new(500.0, 400.0), |ui| {
            ui.keyed("p", |ui| {
                ui.column(px(100.0, 300.0).gap(0.0).justify_content(justify), |ui| {
                    kids(ui, 2, |_| px(40.0, 10.0));
                });
            });
        });
        ["a", "b"].map(|key| at(&context, &["p", key]).y)
    };
    assert_eq!(ys(Justify::Stretch), ys(Justify::Start));
    assert_eq!(ys(Justify::Start), [0.0, 10.0]);
}

/// Across a row: `Stretch` fills children that have no height, `Start` keeps
/// their own size.
#[test]
fn stretch_fills_only_children_without_a_size_of_their_own() {
    let heights = |align: glassmere_core::Align| {
        let mut context = Context::new();
        run(&mut context, Size::new(500.0, 400.0), |ui| {
            ui.keyed("p", |ui| {
                ui.row(px(300.0, 50.0).gap(0.0).align_items(align), |ui| {
                    kids(ui, 2, |index| {
                        if index == 0 {
                            Style::default().width(Length::Px(40.0))
                        } else {
                            px(40.0, 10.0)
                        }
                    });
                });
            });
        });
        ["a", "b"].map(|key| at(&context, &["p", key]).height)
    };
    assert_eq!(heights(glassmere_core::Align::Stretch), [50.0, 10.0]);
    assert_eq!(heights(glassmere_core::Align::Start), [0.0, 10.0]);
}

/// Track sizes: `Fr` shares in proportion, `MinMax` holds its minimum and
/// takes a share, a `Repeat` of 0 is one, repeats inside repeats are `Auto`
/// tracks and an `AutoFill` of tracks without a definite size repeats once.
#[test]
fn tracks_size_as_their_documentation_says() {
    assert_eq!(
        widths(&grid(vec![Track::Fr(2.0), Track::Fr(1.0)], 300.0)),
        [200.0, 100.0]
    );
    // Items that need more than the share they would get keep what they need.
    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("p", |ui| {
            ui.grid(
                px(300.0, 50.0)
                    .gap(0.0)
                    .columns(vec![Track::Fr(1.0), Track::Fr(1.0)]),
                |ui| {
                    kids(ui, 2, |index| {
                        px(if index == 0 { 250.0 } else { 10.0 }, 10.0)
                    });
                },
            );
        });
    });
    assert_eq!(
        at(&context, &["p", "b"]).x,
        250.0,
        "the first track keeps what its item needs"
    );
    let min_max = vec![
        Track::MinMax(TrackSize::Px(120.0), TrackSize::Fr(1.0)),
        Track::Px(100.0),
    ];
    assert_eq!(widths(&grid(min_max.clone(), 400.0)), [300.0, 100.0]);
    assert_eq!(widths(&grid(min_max, 200.0)), [120.0, 100.0]);
    // An `Fr` as the minimum is `Auto`: it follows the content and the maximum.
    let fr_first = vec![
        Track::MinMax(TrackSize::Fr(1.0), TrackSize::Px(100.0)),
        Track::Px(50.0),
    ];
    assert_eq!(widths(&grid(fr_first, 300.0)), [100.0, 50.0]);

    let at_x = |context: &Context| ["a", "b"].map(|key| at(context, &["p", key]).x);
    let zero = grid(vec![Track::repeat(0, vec![Track::Px(100.0)])], 350.0);
    assert_eq!(
        at_x(&zero),
        [0.0, 0.0],
        "one repetition, so b is on row two"
    );
    let nested = grid(
        vec![Track::repeat(
            2,
            vec![Track::repeat(2, vec![Track::Px(50.0)])],
        )],
        350.0,
    );
    assert_eq!(widths(&nested), [175.0, 175.0], "two auto tracks");
    for tracks in [vec![Track::Auto], vec![Track::Fr(1.0)]] {
        let once = grid(vec![Track::auto_fill(tracks)], 350.0);
        assert_eq!(at_x(&once), [0.0, 0.0]);
        assert_eq!(widths(&once), [350.0, 350.0]);
    }
    let definite = grid(vec![Track::auto_fill(vec![Track::Px(100.0)])], 350.0);
    assert_eq!(at_x(&definite), [0.0, 100.0]);
    let with_maximum = grid(
        vec![Track::auto_fill(vec![Track::MinMax(
            TrackSize::Px(100.0),
            TrackSize::Fr(1.0),
        )])],
        350.0,
    );
    // Three fit, and share the width.
    assert!((widths(&with_maximum)[0] - 350.0 / 3.0).abs() < 0.01);
}

/// An aspect ratio fills in the missing size, and is ignored when it is not
/// finite and positive.
#[test]
fn aspect_ratio_follows_the_one_size_that_is_set() {
    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("p", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("a", |ui| {
                    ui.container(
                        Style::default().width(Length::Px(100.0)).aspect_ratio(2.0),
                        |_| {},
                    );
                });
                ui.keyed("b", |ui| {
                    ui.container(
                        Style::default().height(Length::Px(100.0)).aspect_ratio(2.0),
                        |_| {},
                    );
                });
                ui.keyed("c", |ui| {
                    ui.container(
                        Style::default()
                            .width(Length::Px(100.0))
                            .aspect_ratio(f32::NAN),
                        |_| {},
                    );
                });
                ui.keyed("d", |ui| {
                    ui.container(
                        Style::default().width(Length::Px(100.0)).aspect_ratio(-1.0),
                        |_| {},
                    );
                });
            });
        });
    });
    let size = |key: &str| {
        let rect = at(&context, &["p", key]);
        (rect.width, rect.height)
    };
    assert_eq!(size("a"), (100.0, 50.0));
    assert_eq!(size("b"), (200.0, 100.0));
    assert_eq!(size("c"), (100.0, 0.0));
    assert_eq!(size("d"), (100.0, 0.0));
}

/// A `GridArea` with a line of 0 is placed by auto-flow and still spans, and
/// a span of 0 is one.
#[test]
fn a_grid_area_with_a_line_of_zero_still_spans() {
    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("p", |ui| {
            ui.grid(
                px(300.0, 100.0)
                    .gap(0.0)
                    .columns(vec![Track::Px(100.0); 3])
                    .rows(vec![Track::Px(30.0); 3]),
                |ui| {
                    kids(ui, 2, |index| {
                        if index == 0 {
                            Style::default().area(GridArea::span(0, 2, 2, 1))
                        } else {
                            Style::default().area(GridArea::span(1, 3, 0, 0))
                        }
                    });
                },
            );
        });
    });
    let (a, b) = (at(&context, &["p", "a"]), at(&context, &["p", "b"]));
    assert_eq!((a.x, a.y, a.width), (0.0, 30.0, 200.0));
    assert_eq!((b.x, b.y, b.width), (0.0, 60.0, 100.0));
}

/// A transform is only painted: hit testing keeps the untransformed bounds,
/// and in a right-to-left window the translation is the same pixels.
#[test]
fn a_transform_moves_the_paint_and_not_the_hit_area_in_either_direction() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut context = Context::new();
        context.set_direction(direction);
        run(&mut context, Size::new(500.0, 400.0), |ui| {
            ui.keyed("b", |ui| {
                ui.button(
                    Button::new("Hi")
                        .style(Style::button().transform(Transform::translate(200.0, 0.0))),
                )
            });
        });
        let id = context.find(&["b"]).unwrap();
        let bounds = at(&context, &["b"]);
        let inside = Point {
            x: bounds.x + 5.0,
            y: bounds.y + 5.0,
        };
        let moved = Point {
            x: inside.x + 200.0,
            y: inside.y,
        };
        assert_eq!(context.hit_test(inside), Some(id), "{direction:?}");
        assert_eq!(context.hit_test(moved), None, "{direction:?}");
        let shift = context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::PushLayer { transform, .. } => Some((transform.e, transform.f)),
                _ => None,
            })
            .expect("the transformed node is drawn in a layer");
        assert_eq!(shift, (200.0, 0.0), "{direction:?}");
    }
}

/// `offset` and `offset_end` are measured from the corners of the parent's
/// box, border and padding included, and from the same physical corners in a
/// right-to-left window.
#[test]
fn offsets_are_physical_and_measured_from_the_outer_corners() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut context = Context::new();
        context.set_direction(direction);
        run(&mut context, Size::new(500.0, 400.0), |ui| {
            ui.keyed("p", |ui| {
                ui.container(px(200.0, 100.0).padding(20.0).border(5.0), |ui| {
                    ui.keyed("a", |ui| {
                        ui.container(px(10.0, 10.0).offset(3.0, 4.0), |_| {});
                    });
                    ui.keyed("b", |ui| {
                        ui.container(px(10.0, 10.0).offset_end(3.0, 4.0), |_| {});
                    });
                });
            });
        });
        let parent = at(&context, &["p"]);
        let (a, b) = (at(&context, &["p", "a"]), at(&context, &["p", "b"]));
        assert_eq!(
            (a.x - parent.x, a.y - parent.y),
            (3.0, 4.0),
            "{direction:?}"
        );
        assert_eq!(
            (
                parent.x + parent.width - (b.x + b.width),
                parent.height - (b.y + b.height)
            ),
            (3.0, 4.0),
            "{direction:?}"
        );
    }
}

/// The `shrink` of `Style::web()` is the node's own: the children of a web
/// container that set none still overflow it.
#[test]
fn the_shrink_of_a_web_container_is_not_given_to_its_children() {
    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("p", |ui| {
            ui.row(
                Style::web()
                    .width(Length::Px(200.0))
                    .height(Length::Px(50.0)),
                |ui| kids(ui, 3, |_| px(100.0, 10.0)),
            );
        });
    });
    assert_eq!(widths(&context), [100.0, 100.0]);
}

const HOVER: Color = Color(1, 2, 3, 255);

/// A hover override applies to the node the pointer reaches: a widget that
/// takes a press, or a node that blocks the pointer. Over a plain container
/// nothing is hovered.
#[test]
fn a_hover_paint_needs_a_node_that_takes_the_pointer() {
    for blocks in [false, true] {
        let mut context = Context::new();
        let view = |ui: &mut Ui<'_>| {
            ui.keyed("card", |ui| {
                ui.container(
                    px(100.0, 50.0)
                        .blocks_pointer(blocks)
                        .on_hover(Paint::background(HOVER)),
                    |_| {},
                );
            });
        };
        run(&mut context, Size::new(500.0, 400.0), view);
        let card = at(&context, &["card"]);
        context.event(Event::pointer_moved(Point {
            x: card.x + 10.0,
            y: card.y + 10.0,
        }));
        run(&mut context, Size::new(500.0, 400.0), view);
        let painted =
            context.scene().primitives.iter().any(
                |primitive| matches!(primitive, Primitive::Quad { color, .. } if *color == HOVER),
            );
        assert_eq!(painted, blocks);
        assert_eq!(context.hovered().is_some(), blocks);
    }
}

#[derive(Default)]
struct Dialogs {
    open: bool,
    dismissed: usize,
    modal: bool,
}

fn dialog_page(state: &Dialogs, ui: &mut Ui<'_, glassmere_core::app::Action<Dialogs>>) {
    ui.keyed("behind", |ui| {
        ui.button(
            Button::new("Behind").style(
                Style::button()
                    .width(Length::Percent(1.0))
                    .height(Length::Percent(1.0)),
            ),
        )
    });
    ui.dialog(
        "confirm",
        state.open,
        DialogOptions::new("Title").modal(state.modal),
        on(|s: &mut Dialogs, open: bool| {
            if !open {
                s.dismissed += 1;
            }
            s.open = open;
        }),
        |ui| {
            ui.keyed("ok", |ui| ui.button("OK"));
        },
    );
}

/// A dialog that is not modal paints no scrim and lets the pointer through
/// outside its panel, but not under it; Escape reaches it only while focus is
/// inside it, and a click outside the panel does not dismiss it. A modal one
/// takes both.
#[test]
fn dismissing_a_dialog_that_is_not_modal() {
    let size = Size::new(600.0, 400.0);
    for modal in [false, true] {
        let mut driven = Driven::new(
            size,
            Dialogs {
                open: true,
                modal,
                ..Dialogs::default()
            },
            dialog_page,
        );
        let behind = driven.context.find(&["behind"]).unwrap();
        let layer = driven.context.find(&["$dialog:confirm"]).unwrap();
        let corner = Point { x: 5.0, y: 5.0 };
        let panel = center(&driven.context, &["$dialog:confirm", "$panel"]);
        let panel_hit = driven.context.hit_test(panel).unwrap();
        assert_ne!(
            panel_hit, behind,
            "the panel is over the page, modal or not"
        );
        assert_eq!(
            driven.context.hit_test(corner),
            Some(if modal { layer } else { behind })
        );
        // Focus on the page, which a modal dialog does not allow.
        driven.context.action(behind, Action::Focus);
        let escape = |driven: &mut Driven<Dialogs>| {
            driven.context.event(Event::KeyDown {
                key: Key::Escape,
                modifiers: Modifiers::default(),
                repeat: false,
            });
            driven.context.event(Event::KeyUp(Key::Escape));
            driven.frame();
        };
        escape(&mut driven);
        assert_eq!(driven.state().dismissed, usize::from(modal), "{modal}");
        if modal {
            continue;
        }
        click(&mut driven.context, corner);
        driven.frame();
        assert_eq!(driven.state().dismissed, 0, "a click outside the panel");
        let ok = driven
            .context
            .find(&["$dialog:confirm", "$panel", "ok"])
            .unwrap();
        driven.context.action(ok, Action::Focus);
        escape(&mut driven);
        assert_eq!(driven.state().dismissed, 1, "Escape with focus inside");
        assert!(!driven.state().open);
    }
}

/// Children that give way do so in proportion to their `shrink` and their
/// size, as in CSS: 200 px of children in 100 px lose 1 to 3.
#[test]
fn shrinking_is_in_proportion_to_the_factor_and_the_size() {
    let mut context = Context::new();
    run(&mut context, Size::new(500.0, 400.0), |ui| {
        ui.keyed("p", |ui| {
            ui.row(px(200.0, 50.0).gap(0.0), |ui| {
                kids(ui, 2, |index| {
                    px(if index == 0 { 100.0 } else { 300.0 }, 10.0).shrink(1.0)
                });
            });
        });
    });
    assert_eq!(widths(&context), [50.0, 150.0]);
}

/// `justify_self` places a grid item along the inline axis of its cell, from
/// the start side.
#[test]
fn justify_self_places_a_grid_item_in_its_cell() {
    use glassmere_core::Align;
    for (direction, expected) in [
        (
            Direction::Ltr,
            [(0.0, 40.0), (30.0, 40.0), (60.0, 40.0), (0.0, 100.0)],
        ),
        (
            Direction::Rtl,
            [(60.0, 40.0), (30.0, 40.0), (0.0, 40.0), (0.0, 100.0)],
        ),
    ] {
        let mut context = Context::new();
        context.set_direction(direction);
        let view = |ui: &mut Ui<'_>| {
            ui.keyed("p", |ui| {
                ui.grid(
                    px(100.0, 100.0)
                        .gap(0.0)
                        .columns(vec![Track::Px(100.0)])
                        .rows(vec![Track::Px(10.0); 4]),
                    |ui| {
                        for (key, align) in [
                            ("a", Align::Start),
                            ("b", Align::Center),
                            ("c", Align::End),
                            ("d", Align::Stretch),
                        ] {
                            ui.keyed(key, |ui| {
                                ui.container(
                                    Style::default()
                                        .height(Length::Px(10.0))
                                        .justify_self(align)
                                        .width(if align == Align::Stretch {
                                            Length::Auto
                                        } else {
                                            Length::Px(40.0)
                                        }),
                                    |_| {},
                                );
                            });
                        }
                    },
                );
            });
        };
        run(&mut context, Size::new(500.0, 400.0), view);
        let grid = at(&context, &["p"]);
        let got = ["a", "b", "c", "d"].map(|key| {
            let rect = at(&context, &["p", key]);
            (rect.x - grid.x, rect.width)
        });
        assert_eq!(got, expected, "{direction:?}");
    }
}

/// Outside a grid `justify_self` does nothing.
#[test]
fn justify_self_is_for_grid_items_only() {
    use glassmere_core::Align;
    for row in [true, false] {
        let mut context = Context::new();
        run(&mut context, Size::new(500.0, 400.0), |ui| {
            ui.keyed("p", |ui| {
                let body = |ui: &mut Ui<'_>| {
                    kids(ui, 1, |_| px(40.0, 10.0).justify_self(Align::End));
                };
                if row {
                    ui.row(px(300.0, 100.0), body);
                } else {
                    ui.column(px(300.0, 100.0), body);
                }
            });
        });
        assert_eq!(at(&context, &["p", "a"]).x, 0.0, "row: {row}");
    }
}

/// The lines of a wrapping row, 100 px tall with two lines of 10 px: unset
/// they are stretched as `Stretch` stretches them, and `Start` packs them.
#[test]
fn unset_align_content_stretches_the_lines_of_a_wrapping_row() {
    let lines = |align_content: Option<Justify>| {
        let mut context = Context::new();
        run(&mut context, Size::new(500.0, 400.0), |ui| {
            ui.keyed("p", |ui| {
                let style = px(100.0, 100.0).gap(0.0).wrap_items(true);
                let style = match align_content {
                    Some(justify) => style.align_content(justify),
                    None => style,
                };
                ui.row(style, |ui| {
                    kids(ui, 4, |_| px(40.0, 10.0));
                });
            });
        });
        ["a", "c"].map(|key| at(&context, &["p", key]).y)
    };
    assert_eq!(lines(None), [0.0, 50.0]);
    assert_eq!(lines(Some(Justify::Stretch)), [0.0, 50.0]);
    assert_eq!(lines(Some(Justify::Start)), [0.0, 10.0]);
}
