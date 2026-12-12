//! Pins what `docs/styling.md` says about layout, focus and themes where nothing else in the
//! test suite does: baseline alignment, percentage widths in a grid, repeated tracks, dense
//! flow, named areas, wrapping against shrinking, margins that add, what a click on a node
//! that is not focusable does, which values stay physical in a right-to-left window, and a
//! sheet whose `theme` line fixes the theme.
mod support;

use glassmere_core::{
    Action, Align, AutoFlow, Button, Context, Direction, DockLayout, DockNode, DockOptions,
    DockPanel, DockTarget, DockZone, Event, GridArea, Label, Length, MonospaceMeasurer, Role,
    Style, StyleSheet, Theme, Track, TrackSize, Ui,
};
use glassmere_scene::{Point, Rect, Size};
use support::bounds;

const WINDOW: Size = Size::new(600.0, 600.0);

fn run(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) {
    context.run(WINDOW, &mut MonospaceMeasurer, view);
}

fn panel(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

#[test]
fn baseline_alignment_follows_the_text_and_not_the_bottoms_of_the_boxes() {
    let row = |align: Align| {
        let mut context = Context::new();
        run(&mut context, |ui| {
            ui.keyed("page", |ui| {
                ui.row(Style::default().align_items(align).gap(0.0), |ui| {
                    ui.keyed("small", |ui| {
                        ui.label(Label::new("a").style(Style::default().font_size(12.0)));
                    });
                    ui.keyed("big", |ui| {
                        ui.label(Label::new("b").style(Style::default().font_size(32.0)));
                    });
                });
            });
        });
        (
            bounds(&context, &["page", "small"]),
            bounds(&context, &["page", "big"]),
        )
    };
    let (small, big) = row(Align::Start);
    assert_eq!(small.y, big.y, "start: both at the top");
    // The synthetic measurer puts the baseline at four fifths of the size.
    let baselines = |(small, big): (Rect, Rect)| (small.y + 12.0 * 0.8, big.y + 32.0 * 0.8);
    let (small_line, big_line) = baselines(row(Align::Center));
    assert!(
        (small_line - big_line).abs() > 1.0,
        "centred, the texts are on lines of their own"
    );
    let (small, big) = row(Align::Baseline);
    let (small_line, big_line) = baselines((small, big));
    assert!(
        (small_line - big_line).abs() < 0.01,
        "the text of both sits on one line: {small_line} and {big_line}"
    );
    assert!(
        small.y > big.y,
        "the smaller text is moved down to the baseline"
    );
    assert!(
        small.y + small.height < big.y + big.height,
        "the bottoms of the boxes are not lined up"
    );
}

fn item(width: Length) -> Style {
    Style::default().width(width).height(Length::Px(10.0))
}

fn grid_of(columns: Vec<Track>, flow: AutoFlow, items: &[(&str, Style)]) -> Context {
    let mut context = Context::new();
    run(&mut context, |ui| {
        ui.keyed("g", |ui| {
            ui.grid(
                Style::default()
                    .width(Length::Px(400.0))
                    .columns(columns)
                    .auto_flow(flow)
                    .gap(0.0),
                |ui| {
                    for (key, style) in items {
                        ui.keyed(*key, |ui| ui.container(style.clone(), |_| {}));
                    }
                },
            );
        });
    });
    context
}

#[test]
fn a_percentage_width_in_a_grid_is_a_fraction_of_the_cell() {
    let half = || item(Length::Percent(0.5));
    let fr = grid_of(
        vec![Track::Fr(1.0), Track::Fr(1.0)],
        AutoFlow::Row,
        &[("a", half()), ("b", item(Length::Auto))],
    );
    assert_eq!(
        bounds(&fr, &["g", "a"]).width,
        100.0,
        "half of a 200 px cell"
    );
    assert_eq!(bounds(&fr, &["g", "b"]).width, 200.0, "auto fills the cell");
    let fixed = grid_of(
        vec![Track::Px(100.0), Track::Px(300.0)],
        AutoFlow::Row,
        &[("a", half()), ("b", half())],
    );
    assert_eq!(bounds(&fixed, &["g", "a"]).width, 50.0);
    assert_eq!(bounds(&fixed, &["g", "b"]).width, 150.0);
}

#[test]
fn auto_fit_lets_the_columns_that_have_children_grow_and_auto_fill_keeps_the_empty_ones() {
    let columns = |fit: bool| {
        let tracks = vec![Track::MinMax(TrackSize::Px(100.0), TrackSize::Fr(1.0))];
        vec![if fit {
            Track::auto_fit(tracks)
        } else {
            Track::auto_fill(tracks)
        }]
    };
    let items = [("a", item(Length::Auto)), ("b", item(Length::Auto))];
    // 400 px holds four columns of at least 100.
    let fill = grid_of(columns(false), AutoFlow::Row, &items);
    assert_eq!(bounds(&fill, &["g", "a"]).width, 100.0);
    assert_eq!(bounds(&fill, &["g", "b"]).x, 100.0);
    let fit = grid_of(columns(true), AutoFlow::Row, &items);
    assert_eq!(bounds(&fit, &["g", "a"]).width, 200.0);
    assert_eq!(bounds(&fit, &["g", "b"]).x, 200.0);
}

#[test]
fn dense_flow_fills_a_hole_with_a_later_smaller_child() {
    let columns = || vec![Track::Px(100.0); 3];
    let wide = || item(Length::Auto).area(GridArea::auto_span(2, 1));
    let items = [("a", wide()), ("b", wide()), ("c", item(Length::Auto))];
    let sparse = grid_of(columns(), AutoFlow::Row, &items);
    assert_eq!(
        bounds(&sparse, &["g", "c"]).y,
        10.0,
        "after b, in the order written"
    );
    let dense = grid_of(columns(), AutoFlow::RowDense, &items);
    let (a, c) = (bounds(&dense, &["g", "a"]), bounds(&dense, &["g", "c"]));
    assert_eq!((c.x, c.y), (200.0, a.y), "c took the hole a left");
}

#[test]
fn a_child_takes_a_named_area_wherever_it_is_declared_and_an_unknown_name_goes_past_the_rows() {
    let mut context = Context::new();
    run(&mut context, |ui| {
        ui.keyed("g", |ui| {
            ui.grid(
                Style::default()
                    .width(Length::Px(300.0))
                    .columns(vec![Track::Px(100.0); 2])
                    .rows(vec![Track::Px(20.0); 3])
                    .areas(["head head", "side body", "foot ."])
                    .gap(0.0),
                |ui| {
                    for (key, name) in [
                        ("foot", "foot"),
                        ("body", "body"),
                        ("head", "head"),
                        ("lost", "missing"),
                        ("side", "side"),
                    ] {
                        ui.keyed(key, |ui| {
                            ui.container(item(Length::Auto).area_name(name.to_owned()), |_| {});
                        });
                    }
                },
            );
        });
    });
    let at = |key: &str| {
        let rect = bounds(&context, &["g", key]);
        (rect.x, rect.y)
    };
    assert_eq!(at("head"), (0.0, 0.0));
    assert_eq!(at("side"), (0.0, 20.0));
    assert_eq!(at("body"), (100.0, 20.0));
    assert_eq!(at("foot"), (0.0, 40.0));
    assert!(at("lost").1 >= 60.0, "below the three explicit rows");
}

/// Release builds leave the grid out and report a diagnostic instead; that needs a release test.
#[cfg(debug_assertions)]
#[test]
fn a_ragged_areas_template_panics_in_a_debug_build_with_the_reason() {
    let result = std::panic::catch_unwind(|| {
        let mut context = Context::new();
        run(&mut context, |ui| {
            ui.grid(Style::default().areas(["a b", "c"]), |ui| {
                ui.label("x");
            });
        });
    });
    let message = result.unwrap_err().downcast_ref::<String>().cloned();
    assert_eq!(
        message.as_deref(),
        Some("every row of `areas` needs the same number of cells")
    );
}

#[test]
fn wrapping_starts_a_new_line_where_shrinking_would_squeeze() {
    let tile = Style::default()
        .width(Length::Px(40.0))
        .height(Length::Px(20.0))
        .shrink(1.0);
    let last = |wrap: bool| {
        let mut context = Context::new();
        run(&mut context, |ui| {
            ui.keyed("row", |ui| {
                ui.row(
                    Style::default()
                        .width(Length::Px(100.0))
                        .gap(0.0)
                        .wrap_items(wrap),
                    |ui| {
                        for name in ["a", "b", "c", "d", "e"] {
                            ui.keyed(name, |ui| ui.container(tile.clone(), |_| {}));
                        }
                    },
                );
            });
        });
        bounds(&context, &["row", "e"])
    };
    let squeezed = last(false);
    assert_eq!((squeezed.x, squeezed.y, squeezed.width), (80.0, 0.0, 20.0));
    let wrapped = last(true);
    assert_eq!((wrapped.x, wrapped.y, wrapped.width), (0.0, 40.0, 40.0));
}

#[test]
fn margins_of_neighbours_add_and_do_not_collapse() {
    let mut context = Context::new();
    run(&mut context, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().gap(0.0), |ui| {
                ui.keyed("a", |ui| {
                    ui.container(panel(50.0, 20.0).margin(12.0), |_| {});
                });
                ui.keyed("b", |ui| {
                    ui.container(panel(50.0, 20.0).margin(12.0), |_| {});
                });
            });
        });
    });
    let (a, b) = (
        bounds(&context, &["page", "a"]),
        bounds(&context, &["page", "b"]),
    );
    assert_eq!(b.y - (a.y + a.height), 24.0);
}

#[test]
fn a_click_on_a_node_that_is_not_focusable_takes_focus_away_like_a_click_on_nothing() {
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("before", |ui| ui.button("Before"));
        ui.keyed("quiet", |ui| {
            ui.button(Button::new("Quiet").style(Style::button().focusable(false)))
        });
    };
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, view);
    let before = context.find(&["before"]).unwrap();
    context.action(before, Action::Focus);
    assert_eq!(context.focused(), Some(before));
    let quiet = bounds(&context, &["quiet"]);
    context.event(Event::pointer_moved(Point {
        x: quiet.x + quiet.width / 2.0,
        y: quiet.y + quiet.height / 2.0,
    }));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
    assert_eq!(context.focused(), None);
}

#[test]
fn offset_is_physical_and_a_dock_zone_is_not() {
    let mut context = Context::new();
    context.set_direction(Direction::Rtl);
    run(&mut context, |ui| {
        ui.keyed("page", |ui| {
            ui.container(panel(300.0, 200.0), |ui| {
                ui.keyed("pin", |ui| {
                    ui.container(panel(20.0, 20.0).offset(10.0, 15.0), |_| {});
                });
                ui.keyed("flow", |ui| ui.container(panel(20.0, 20.0), |_| {}));
            });
        });
    });
    let page = bounds(&context, &["page"]);
    let (pin, flow) = (
        bounds(&context, &["page", "pin"]),
        bounds(&context, &["page", "flow"]),
    );
    assert_eq!(
        pin.x,
        page.x + 10.0,
        "from the left edge, as in a left-to-right window"
    );
    assert_eq!(
        flow.x,
        page.x + page.width - 20.0,
        "while the flow starts at the right"
    );

    // `DockZone::Left` is the first side of a split: the left in a left-to-right
    // window and the right in a right-to-left one.
    let editor_beside_files = |direction: Direction| {
        let mut layout = DockLayout::new(DockNode::row(
            0.5,
            DockNode::tabs(["files"]),
            DockNode::tabs(["editor"]),
        ));
        assert!(layout.move_panel(
            "editor",
            DockTarget::Group {
                anchor: "files".into(),
                zone: DockZone::Left,
            },
        ));
        let panels = [
            DockPanel::new("files", "Files"),
            DockPanel::new("editor", "Editor"),
        ];
        let mut context = Context::new();
        context.set_direction(direction);
        run(&mut context, |ui| {
            ui.keyed("dock", |ui| {
                ui.dock(
                    &layout,
                    &panels,
                    DockOptions::default(),
                    |_| (),
                    |ui, id| ui.label(format!("content:{id}")),
                );
            });
        });
        let files = support::labelled(&context, Role::Label, "content:files");
        let editor = support::labelled(&context, Role::Label, "content:editor");
        editor.x < files.x
    };
    assert!(editor_beside_files(Direction::Ltr));
    assert!(!editor_beside_files(Direction::Rtl));
}

#[test]
fn a_theme_line_in_a_sheet_fixes_the_theme_and_tokens_alone_follow_it() {
    let mut context = Context::new();
    context.set_stylesheet(StyleSheet::parse("theme dark\ntoken accent #1a9c8f").unwrap());
    context.set_theme(Theme::light());
    assert_eq!(context.theme().name, "dark");

    let mut context = Context::new();
    context.set_stylesheet(StyleSheet::parse("token accent #1a9c8f").unwrap());
    context.set_theme(Theme::light());
    assert_eq!(context.theme().name, "light");
    assert_eq!(
        context.theme().accent,
        glassmere_scene::Color(26, 156, 143, 255)
    );
}
