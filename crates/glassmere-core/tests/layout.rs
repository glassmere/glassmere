mod support;

use glassmere_core::Label;
use glassmere_core::{
    Align, AutoFlow, Context, CustomWidget, GridArea, Justify, Length, MonospaceMeasurer, NodeId,
    Style, StyleSheet, Track, TrackSize, Ui, WidgetBuilder, WidgetInput,
};
use glassmere_scene::{Primitive, Rect, Size};
use std::cell::Cell;
use std::rc::Rc;
use support::misuse_reported;

const ROOT: Size = Size::new(500.0, 400.0);

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) -> glassmere_core::FrameStats {
    context.run(ROOT, &mut MonospaceMeasurer, view)
}

fn bounds(context: &Context, path: &[&str]) -> Rect {
    context.node(find(context, path)).unwrap().bounds
}

/// A child's rectangle relative to its grid's origin.
fn within(context: &Context, path: &[&str]) -> Rect {
    let grid = bounds(context, &path[..path.len() - 1]);
    let child = bounds(context, path);
    Rect {
        x: child.x - grid.x,
        y: child.y - grid.y,
        ..child
    }
}

fn find(context: &Context, path: &[&str]) -> NodeId {
    context
        .find(path)
        .unwrap_or_else(|| panic!("missing {path:?}"))
}

fn fixed(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

fn assert_rect(actual: Rect, x: f32, y: f32, width: f32, height: f32) {
    let close = |a: f32, b: f32| (a - b).abs() < 0.01;
    assert!(
        close(actual.x, x)
            && close(actual.y, y)
            && close(actual.width, width)
            && close(actual.height, height),
        "expected ({x}, {y}, {width}×{height}), got {actual:?}"
    );
}

#[test]
fn grid_auto_places_children_and_honors_explicit_areas_and_implicit_rows() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("grid", |ui| {
            ui.grid(
                Style::default()
                    .width(Length::Percent(1.0))
                    .columns(vec![Track::Fr(1.0), Track::Px(100.0), Track::Auto])
                    .auto_rows(vec![Track::Px(30.0)])
                    .gap(10.0),
                |ui| {
                    for key in ["a", "b", "c", "d", "e"] {
                        ui.keyed(key, |ui| ui.label(Label::new(key).style(fixed(50.0, 20.0))));
                    }
                    ui.keyed("wide", |ui| {
                        ui.label(
                            Label::new("wide").style(
                                Style::default()
                                    .width(Length::Percent(1.0))
                                    .height(Length::Px(20.0))
                                    .area(GridArea::span(1, 3, 3, 1)),
                            ),
                        );
                    });
                },
            );
        });
    };
    frame(&mut context, view);
    // Column widths: auto = 50 (content), fixed 100, fr = 500 - 150 - 2 gaps.
    assert_rect(bounds(&context, &["grid", "a"]), 0.0, 0.0, 50.0, 20.0);
    assert_rect(bounds(&context, &["grid", "b"]), 340.0, 0.0, 50.0, 20.0);
    assert_rect(bounds(&context, &["grid", "c"]), 450.0, 0.0, 50.0, 20.0);
    // Implicit rows are 30 tall; the second row starts after one gap.
    assert_rect(bounds(&context, &["grid", "d"]), 0.0, 40.0, 50.0, 20.0);
    assert_rect(bounds(&context, &["grid", "e"]), 340.0, 40.0, 50.0, 20.0);
    // The explicitly placed child spans all three columns on row three.
    assert_rect(bounds(&context, &["grid", "wide"]), 0.0, 80.0, 500.0, 20.0);
    assert_rect(bounds(&context, &["grid"]), 0.0, 0.0, 500.0, 110.0);
    // A grid is a group for accessibility and reuses nodes like any container.
    let stats = frame(&mut context, view);
    assert_eq!((stats.created, stats.layout_passes), (0, 0));
}

#[test]
fn repeat_minmax_and_percent_tracks_size_as_specified() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("grid", |ui| {
            ui.grid(
                Style::default()
                    .width(Length::Px(400.0))
                    .gap(0.0)
                    .columns(vec![
                        Track::repeat(2, vec![Track::Fr(1.0)]),
                        Track::MinMax(TrackSize::Px(50.0), TrackSize::Px(80.0)),
                        Track::Percent(0.25),
                    ]),
                |ui| {
                    for key in ["a", "b", "c", "d"] {
                        ui.keyed(key, |ui| {
                            ui.label(
                                Label::new(key).style(Style::default().height(Length::Px(10.0))),
                            );
                        });
                    }
                },
            );
        });
    });
    // CSS track sizing: 25% = 100, minmax(50, 80) grows to its 80 maximum while
    // free space remains, and the two fr tracks split the remaining 220. Items
    // without an explicit width stretch to their cell.
    assert_rect(bounds(&context, &["grid", "a"]), 0.0, 0.0, 110.0, 10.0);
    assert_rect(bounds(&context, &["grid", "b"]), 110.0, 0.0, 110.0, 10.0);
    assert_rect(bounds(&context, &["grid", "c"]), 220.0, 0.0, 80.0, 10.0);
    assert_rect(bounds(&context, &["grid", "d"]), 300.0, 0.0, 100.0, 10.0);
}

fn cells(ui: &mut Ui<'_>, keys: &[&str]) {
    for key in keys {
        ui.keyed(*key, |ui| {
            ui.label(Label::new(*key).style(Style::default().height(Length::Px(10.0))));
        });
    }
}

#[test]
fn row_and_column_gaps_are_separate_and_gap_sets_both() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("grid", |ui| {
            ui.grid(
                Style::default()
                    .width(Length::Px(400.0))
                    .columns(vec![Track::repeat(2, vec![Track::Px(100.0)])])
                    .gap(8.0)
                    .row_gap(5.0)
                    .column_gap(20.0),
                |ui| cells(ui, &["a", "b", "c", "d"]),
            );
        });
        ui.keyed("both", |ui| {
            ui.grid(
                Style::default()
                    .width(Length::Px(400.0))
                    .columns(vec![Track::repeat(2, vec![Track::Px(100.0)])])
                    .row_gap(5.0)
                    .gap(8.0),
                |ui| cells(ui, &["a", "b", "c"]),
            );
        });
    });
    assert_rect(bounds(&context, &["grid", "b"]), 120.0, 0.0, 100.0, 10.0);
    assert_rect(bounds(&context, &["grid", "c"]), 0.0, 15.0, 100.0, 10.0);
    assert_rect(bounds(&context, &["grid", "d"]), 120.0, 15.0, 100.0, 10.0);
    // `gap` after `row_gap` replaces it, so both gaps are 8.
    assert_rect(within(&context, &["both", "b"]), 108.0, 0.0, 100.0, 10.0);
    assert_rect(within(&context, &["both", "c"]), 0.0, 18.0, 100.0, 10.0);
}

#[test]
fn auto_fill_keeps_empty_tracks_and_auto_fit_collapses_them() {
    let mut context = Context::new();
    let grid = |tracks: Vec<Track>| {
        Style::default()
            .width(Length::Px(400.0))
            .gap(0.0)
            .columns(tracks)
    };
    let fluid = || vec![Track::MinMax(TrackSize::Px(100.0), TrackSize::Fr(1.0))];
    frame(&mut context, |ui| {
        ui.keyed("fill", |ui| {
            ui.grid(grid(vec![Track::auto_fill(fluid())]), |ui| {
                cells(ui, &["a", "b", "c", "d", "e"]);
            });
        });
        ui.keyed("fit", |ui| {
            ui.grid(grid(vec![Track::auto_fit(fluid())]), |ui| {
                cells(ui, &["a", "b"]);
            });
        });
        ui.keyed("fill-two", |ui| {
            ui.grid(grid(vec![Track::auto_fill(fluid())]), |ui| {
                cells(ui, &["a", "b"]);
            });
        });
    });
    // 400 wide holds four 100 tracks; the fifth child wraps to a second row.
    assert_rect(within(&context, &["fill", "d"]), 300.0, 0.0, 100.0, 10.0);
    assert_rect(within(&context, &["fill", "e"]), 0.0, 10.0, 100.0, 10.0);
    // Two children leave two empty tracks: auto-fill keeps them, auto-fit
    // collapses them and lets the two 1fr tracks take the whole width.
    assert_rect(
        within(&context, &["fill-two", "b"]),
        100.0,
        0.0,
        100.0,
        10.0,
    );
    assert_rect(within(&context, &["fit", "a"]), 0.0, 0.0, 200.0, 10.0);
    assert_rect(within(&context, &["fit", "b"]), 200.0, 0.0, 200.0, 10.0);
}

#[test]
fn counted_repeat_takes_minmax_tracks() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("grid", |ui| {
            ui.grid(
                Style::default()
                    .width(Length::Px(400.0))
                    .gap(0.0)
                    .columns(vec![
                        Track::Px(100.0),
                        Track::repeat(
                            2,
                            vec![Track::MinMax(TrackSize::Px(50.0), TrackSize::Fr(1.0))],
                        ),
                    ]),
                |ui| cells(ui, &["a", "b", "c"]),
            );
        });
    });
    assert_rect(bounds(&context, &["grid", "b"]), 100.0, 0.0, 150.0, 10.0);
    assert_rect(bounds(&context, &["grid", "c"]), 250.0, 0.0, 150.0, 10.0);
}

#[test]
fn dense_flow_fills_holes_that_sparse_flow_leaves() {
    let mut context = Context::new();
    let span = |columns| {
        Style::default()
            .height(Length::Px(10.0))
            .area(GridArea::auto_span(columns, 1))
    };
    let view = |flow: AutoFlow| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("grid", |ui| {
                ui.grid(
                    Style::default()
                        .width(Length::Px(300.0))
                        .gap(0.0)
                        .columns(vec![Track::repeat(3, vec![Track::Px(100.0)])])
                        .auto_flow(flow),
                    |ui| {
                        for (key, columns) in [("a", 2), ("b", 2), ("c", 1)] {
                            ui.keyed(key, |ui| ui.label(Label::new(key).style(span(columns))));
                        }
                    },
                );
            });
        }
    };
    frame(&mut context, view(AutoFlow::Row));
    // `b` does not fit beside `a`, so it starts row two and `c` follows it.
    assert_rect(bounds(&context, &["grid", "b"]), 0.0, 10.0, 200.0, 10.0);
    assert_rect(bounds(&context, &["grid", "c"]), 200.0, 10.0, 100.0, 10.0);
    frame(&mut context, view(AutoFlow::RowDense));
    // Dense packing sends `c` back to the hole beside `a`.
    assert_rect(bounds(&context, &["grid", "b"]), 0.0, 10.0, 200.0, 10.0);
    assert_rect(bounds(&context, &["grid", "c"]), 200.0, 0.0, 100.0, 10.0);
}

#[test]
fn column_flow_fills_columns_before_rows() {
    for flow in [AutoFlow::Column, AutoFlow::ColumnDense] {
        let mut context = Context::new();
        frame(&mut context, |ui| {
            ui.keyed("grid", |ui| {
                ui.grid(
                    Style::default()
                        .width(Length::Px(400.0))
                        .gap(0.0)
                        .rows(vec![Track::repeat(2, vec![Track::Px(10.0)])])
                        .auto_columns(vec![Track::Px(100.0)])
                        .auto_flow(flow),
                    |ui| cells(ui, &["a", "b", "c", "d"]),
                );
            });
        });
        assert_rect(bounds(&context, &["grid", "b"]), 0.0, 10.0, 100.0, 10.0);
        assert_rect(bounds(&context, &["grid", "c"]), 100.0, 0.0, 100.0, 10.0);
        assert_rect(bounds(&context, &["grid", "d"]), 100.0, 10.0, 100.0, 10.0);
    }
}

#[test]
fn dense_column_flow_fills_holes_that_sparse_column_flow_leaves() {
    let mut context = Context::new();
    let span = |rows| {
        Style::default()
            .height(Length::Percent(1.0))
            .area(GridArea::auto_span(1, rows))
    };
    let view = |flow: AutoFlow| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("grid", |ui| {
                ui.grid(
                    Style::default()
                        .width(Length::Px(400.0))
                        .gap(0.0)
                        .rows(vec![Track::repeat(3, vec![Track::Px(10.0)])])
                        .auto_columns(vec![Track::Px(100.0)])
                        .auto_flow(flow),
                    |ui| {
                        for (key, rows) in [("a", 2), ("b", 2), ("c", 1)] {
                            ui.keyed(key, |ui| ui.label(Label::new(key).style(span(rows))));
                        }
                    },
                );
            });
        }
    };
    frame(&mut context, view(AutoFlow::Column));
    // `b` does not fit under `a`, so it starts column two and `c` follows it.
    assert_rect(bounds(&context, &["grid", "b"]), 100.0, 0.0, 100.0, 20.0);
    assert_rect(bounds(&context, &["grid", "c"]), 100.0, 20.0, 100.0, 10.0);
    frame(&mut context, view(AutoFlow::ColumnDense));
    // Dense packing sends `c` back to the hole under `a`.
    assert_rect(bounds(&context, &["grid", "b"]), 100.0, 0.0, 100.0, 20.0);
    assert_rect(bounds(&context, &["grid", "c"]), 0.0, 20.0, 100.0, 10.0);
}

#[test]
fn children_are_placed_in_the_named_areas_of_the_template() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("page", |ui| {
            ui.grid(
                Style::default()
                    .width(Length::Px(400.0))
                    .gap(0.0)
                    .align_items(Align::Stretch)
                    .columns(vec![Track::Px(100.0), Track::Fr(1.0)])
                    .rows(vec![Track::Px(30.0), Track::Px(50.0), Track::Px(20.0)])
                    .areas(["head head", "side body", "foot ."]),
                |ui| {
                    // Declared out of template order on purpose.
                    for name in ["foot", "body", "side", "head"] {
                        ui.keyed(name, |ui| {
                            ui.label(
                                Label::new(name).style(Style::default().area_name(name.to_owned())),
                            );
                        });
                    }
                },
            );
        });
    });
    assert_rect(bounds(&context, &["page", "head"]), 0.0, 0.0, 400.0, 30.0);
    assert_rect(bounds(&context, &["page", "side"]), 0.0, 30.0, 100.0, 50.0);
    assert_rect(
        bounds(&context, &["page", "body"]),
        100.0,
        30.0,
        300.0,
        50.0,
    );
    assert_rect(bounds(&context, &["page", "foot"]), 0.0, 80.0, 100.0, 20.0);
}

#[test]
#[cfg_attr(debug_assertions, should_panic(expected = "same number of cells"))]
fn a_ragged_area_template_is_misuse() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.grid(Style::default().areas(["a a", "b"]), |_| {});
    });
    assert!(
        misuse_reported(&context, "same number of cells"),
        "not reported"
    );
}

#[test]
#[cfg_attr(debug_assertions, should_panic(expected = "not a rectangle"))]
fn an_l_shaped_area_is_misuse() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.grid(Style::default().areas(["a a", "a b"]), |_| {});
    });
    assert!(misuse_reported(&context, "not a rectangle"), "not reported");
}

#[test]
fn min_max_and_aspect_ratio_constrain_sizes() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().width(Length::Percent(1.0)), |ui| {
                ui.keyed("min", |ui| {
                    ui.container(
                        Style::default()
                            .width(Length::Percent(0.5))
                            .min_width(Length::Px(300.0))
                            .height(Length::Px(10.0)),
                        |_| {},
                    );
                });
                ui.keyed("max", |ui| {
                    ui.container(
                        Style::default()
                            .width(Length::Percent(1.0))
                            .max_width(Length::Px(100.0))
                            .height(Length::Px(10.0)),
                        |_| {},
                    );
                });
                ui.keyed("aspect", |ui| {
                    ui.container(
                        Style::default().width(Length::Px(200.0)).aspect_ratio(2.0),
                        |_| {},
                    );
                });
                ui.keyed("tall", |ui| {
                    ui.container(
                        Style::default()
                            .height(Length::Px(50.0))
                            .aspect_ratio(0.5)
                            .max_height(Length::Px(40.0)),
                        |_| {},
                    );
                });
            });
        });
    });
    assert_rect(bounds(&context, &["page", "min"]), 0.0, 0.0, 300.0, 10.0);
    assert_rect(bounds(&context, &["page", "max"]), 0.0, 22.0, 100.0, 10.0);
    assert_rect(
        bounds(&context, &["page", "aspect"]),
        0.0,
        44.0,
        200.0,
        100.0,
    );
    // max-height wins over the specified height; width follows the ratio.
    let tall = bounds(&context, &["page", "tall"]);
    assert_eq!(tall.height, 40.0);
    assert_eq!(tall.width, 20.0);
}

/// A row that spreads its children, a row that stretches one and a column
/// that puts one at the bottom.
fn alignment_page(ui: &mut Ui<'_>) {
    ui.keyed("page", |ui| {
        ui.column(
            Style::default().width(Length::Percent(1.0)).gap(0.0),
            |ui| {
                ui.keyed("centered", |ui| {
                    ui.row(
                        Style::default()
                            .width(Length::Percent(1.0))
                            .height(Length::Px(100.0))
                            .align_items(Align::Center)
                            .justify_content(Justify::SpaceBetween)
                            .gap(0.0),
                        |ui| {
                            ui.keyed("short", |ui| {
                                ui.label(Label::new("s").style(fixed(50.0, 20.0)));
                            });
                            ui.keyed("tall", |ui| {
                                ui.label(Label::new("t").style(fixed(50.0, 40.0)));
                            });
                            ui.keyed("end", |ui| {
                                ui.label(
                                    Label::new("e").style(fixed(50.0, 20.0).align_self(Align::End)),
                                );
                            });
                        },
                    );
                });
                ui.keyed("stretched", |ui| {
                    ui.row(
                        Style::default()
                            .width(Length::Percent(1.0))
                            .height(Length::Px(60.0))
                            .align_items(Align::Stretch)
                            .justify_content(Justify::Center)
                            .gap(0.0),
                        |ui| {
                            ui.keyed("fill", |ui| {
                                ui.label(
                                    Label::new("f")
                                        .style(Style::default().width(Length::Px(100.0))),
                                );
                            });
                        },
                    );
                });
                ui.keyed("vertical", |ui| {
                    ui.column(
                        Style::default()
                            .width(Length::Px(100.0))
                            .height(Length::Px(90.0))
                            .justify_content(Justify::End)
                            .align_items(Align::Center)
                            .gap(0.0),
                        |ui| {
                            ui.keyed("bottom", |ui| {
                                ui.label(Label::new("b").style(fixed(20.0, 30.0)));
                            });
                        },
                    );
                });
            },
        );
    });
}

#[test]
fn alignment_and_distribution_apply_to_rows_columns_and_children() {
    let mut context = Context::new();
    frame(&mut context, alignment_page);
    assert_rect(
        bounds(&context, &["page", "centered", "short"]),
        0.0,
        40.0,
        50.0,
        20.0,
    );
    assert_rect(
        bounds(&context, &["page", "centered", "tall"]),
        225.0,
        30.0,
        50.0,
        40.0,
    );
    assert_rect(
        bounds(&context, &["page", "centered", "end"]),
        450.0,
        80.0,
        50.0,
        20.0,
    );
    assert_rect(
        bounds(&context, &["page", "stretched", "fill"]),
        200.0,
        100.0,
        100.0,
        60.0,
    );
    assert_rect(
        bounds(&context, &["page", "vertical", "bottom"]),
        40.0,
        220.0,
        20.0,
        30.0,
    );
}

#[test]
fn children_shrink_only_when_asked_and_respect_minimums() {
    let mut context = Context::new();
    let row = |shrink: f32, minimum: Length| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("row", |ui| {
                ui.row(
                    Style::default().width(Length::Percent(1.0)).gap(0.0),
                    |ui| {
                        ui.keyed("first", |ui| {
                            ui.label(
                                Label::new("1")
                                    .style(fixed(400.0, 10.0).shrink(shrink).min_width(minimum)),
                            );
                        });
                        ui.keyed("second", |ui| {
                            ui.label(Label::new("2").style(fixed(400.0, 10.0).shrink(shrink)));
                        });
                    },
                );
            });
        }
    };
    frame(&mut context, row(0.0, Length::Auto));
    assert_rect(bounds(&context, &["row", "first"]), 0.0, 0.0, 400.0, 10.0);
    assert_rect(
        bounds(&context, &["row", "second"]),
        400.0,
        0.0,
        400.0,
        10.0,
    );
    frame(&mut context, row(1.0, Length::Auto));
    assert_rect(bounds(&context, &["row", "first"]), 0.0, 0.0, 250.0, 10.0);
    assert_rect(
        bounds(&context, &["row", "second"]),
        250.0,
        0.0,
        250.0,
        10.0,
    );
    frame(&mut context, row(1.0, Length::Px(300.0)));
    assert_rect(bounds(&context, &["row", "first"]), 0.0, 0.0, 300.0, 10.0);
    assert_rect(
        bounds(&context, &["row", "second"]),
        300.0,
        0.0,
        200.0,
        10.0,
    );
}

#[test]
fn baseline_alignment_lines_up_the_text_of_different_sizes() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("row", |ui| {
            ui.row(
                Style::default().align_items(Align::Baseline).gap(4.0),
                |ui| {
                    ui.keyed("small", |ui| {
                        ui.label(Label::new("small").style(Style::default().font_size(12.0)));
                    });
                    ui.keyed("large", |ui| {
                        ui.label(Label::new("large").style(Style::default().font_size(32.0)));
                    });
                    ui.keyed("padded", |ui| {
                        ui.label(
                            Label::new("pad").style(Style::default().font_size(16.0).padding(10.0)),
                        );
                    });
                },
            );
        });
    });
    let small = bounds(&context, &["row", "small"]);
    let large = bounds(&context, &["row", "large"]);
    let padded = bounds(&context, &["row", "padded"]);
    assert!(large.height > small.height);
    // The synthetic measurer puts the baseline at four fifths of the size,
    // and padding pushes it down with the text.
    let baseline = |rect: Rect, size: f32, padding: f32| rect.y + padding + size * 0.8;
    let line = baseline(large, 32.0, 0.0);
    let same = |value: f32| (value - line).abs() < 0.01;
    assert!(same(baseline(small, 12.0, 0.0)), "{small:?} against {line}");
    assert!(same(baseline(padded, 16.0, 10.0)), "{padded:?}");
    assert_eq!(large.y, 0.0, "the lowest baseline stays where it is");
    assert!(
        small.y > 0.0 && padded.y > 0.0,
        "the others move down to the shared line"
    );
    // Bottoms no longer line up, because a baseline is not a bottom.
    assert!(small.y + small.height != large.y + large.height);
}

#[test]
fn stylesheets_express_layout_constraints_tracks_and_alignment() {
    let sheet = StyleSheet::parse(
        r#"
        class card {
            min-width: 120; max-width: 50%; min-height: auto; max-height: 300
            aspect-ratio: 1.5
            shrink: 1
            align-items: center; justify-content: space-between
            align-self: end; justify-self: stretch
        }
        class gallery {
            columns: repeat(2, 1fr) minmax(100, 1fr) auto 25%
            rows: 40 auto
            auto-rows: minmax(30, auto)
        }
        class hero { area: 1 2 3 1 }
        class cell { area: 2 3 }
        class fluid {
            columns: repeat(auto-fill, minmax(120, 1fr)) repeat(auto-fit, 80)
            row-gap: 4; column-gap: 8
            auto-flow: row dense
            areas: "head head" "side ."
        }
        class both { row-gap: 4; gap: 10 }
        class head { area: head }
        class flowing { area: auto 2 3 1 }
        class down { auto-flow: column }
        "#,
    )
    .unwrap();
    let card = sheet.class("card").unwrap();
    assert_eq!(card.min_width, Length::Px(120.0));
    assert_eq!(card.max_width, Length::Percent(0.5));
    assert_eq!(card.min_height, Length::Auto);
    assert_eq!(card.max_height, Length::Px(300.0));
    assert_eq!(card.aspect_ratio, Some(1.5));
    assert_eq!(card.shrink, 1.0);
    assert_eq!(card.align_items, Align::Center);
    assert_eq!(card.justify_content, Justify::SpaceBetween);
    assert_eq!(card.align_self, Some(Align::End));
    assert_eq!(card.justify_self, Some(Align::Stretch));
    let gallery = sheet.class("gallery").unwrap();
    assert_eq!(
        gallery.columns,
        vec![
            Track::Repeat(2, vec![Track::Fr(1.0)]),
            Track::MinMax(TrackSize::Px(100.0), TrackSize::Fr(1.0)),
            Track::Auto,
            Track::Percent(0.25),
        ]
    );
    assert_eq!(gallery.rows, vec![Track::Px(40.0), Track::Auto]);
    assert_eq!(
        gallery.auto_rows,
        vec![Track::MinMax(TrackSize::Px(30.0), TrackSize::Auto)]
    );
    assert_eq!(
        sheet.class("hero").unwrap().area,
        Some(GridArea::span(1, 2, 3, 1))
    );
    assert_eq!(
        sheet.class("cell").unwrap().area,
        Some(GridArea::cell(2, 3))
    );
    let fluid = sheet.class("fluid").unwrap();
    assert_eq!(
        fluid.columns,
        vec![
            Track::AutoFill(vec![Track::MinMax(
                TrackSize::Px(120.0),
                TrackSize::Fr(1.0)
            )]),
            Track::AutoFit(vec![Track::Px(80.0)]),
        ]
    );
    assert_eq!((fluid.row_gap, fluid.column_gap), (Some(4.0), Some(8.0)));
    assert_eq!(fluid.auto_flow, AutoFlow::RowDense);
    assert_eq!(fluid.areas, vec!["head head", "side ."]);
    let both = sheet.class("both").unwrap();
    assert_eq!(
        (both.gap, both.row_gap, both.column_gap),
        (10.0, None, None)
    );
    let head = sheet.class("head").unwrap();
    assert_eq!((head.area, head.area_name.as_deref()), (None, Some("head")));
    assert_eq!(
        sheet.class("flowing").unwrap().area,
        Some(GridArea::span(0, 2, 3, 1))
    );
    assert_eq!(sheet.class("down").unwrap().auto_flow, AutoFlow::Column);
    let error = |text: &str| StyleSheet::parse(text).unwrap_err().message;
    assert!(error("class a { columns: repeat(some, 1fr) }").contains("invalid repeat count"));
    assert!(error("class a { auto-flow: dense column row }").contains("auto-flow is"));
    assert!(error("class a { areas: a b }").contains("quoted rows"));
    assert!(error("class a { areas: \"a a\" \"b\" }").contains("same number of cells"));
    assert!(error("class a { areas: \"a b\" \"b b\" }").contains("not a rectangle"));
    assert!(error("class a { columns: 1fr bogus }").contains("invalid number"));
    assert!(error("class a { columns: repeat(2, repeat(2, 1fr)) }").contains("nested repeat"));
    assert!(error("class a { align-items: middle }").contains("unknown alignment"));
    assert!(error("class a { justify-content: around }").contains("unknown justify-content"));
    assert!(error("class a { area: 1 }").contains("area needs"));
}

#[test]
fn a_container_tells_its_content_how_much_room_it_had() {
    let mut context = Context::new();
    let mut seen = Vec::new();
    let declare = |context: &mut Context, width: f32, seen: &mut Vec<f32>| {
        context.run(Size::new(width, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("page", |ui| {
                ui.responsive(
                    Style::default().width(Length::Percent(1.0)).padding(10.0),
                    |ui, room| {
                        seen.push(room);
                        // A narrow page stacks what a wide one puts in a row.
                        if room >= 300.0 {
                            ui.keyed("wide", |ui| {
                                ui.row(Style::default(), |ui| {
                                    ui.keyed("a", |ui| ui.label("a"));
                                    ui.keyed("b", |ui| ui.label("b"));
                                });
                            });
                        } else {
                            ui.keyed("narrow", |ui| {
                                ui.column(Style::default(), |ui| {
                                    ui.keyed("a", |ui| ui.label("a"));
                                });
                            });
                        }
                    },
                )
            });
        });
    };
    // Nothing has been laid out on the first frame, so the content is told
    // nothing and the narrow shape appears.
    declare(&mut context, 500.0, &mut seen);
    assert_eq!(seen, [0.0]);
    assert!(context.find(&["page", "narrow"]).is_some());

    // The second frame knows the room and changes shape.
    declare(&mut context, 500.0, &mut seen);
    assert_eq!(seen[1], 480.0);
    assert!(context.find(&["page", "wide"]).is_some());

    // And it changes back when the window is made smaller.
    declare(&mut context, 200.0, &mut seen);
    declare(&mut context, 200.0, &mut seen);
    assert_eq!(seen[3], 180.0);
    assert!(context.find(&["page", "narrow"]).is_some());
}

/// Where a line of text sits in a box larger than it is. The properties a
/// container places its children with place a leaf's own text, which is what
/// centres a glyph in a caption button.
#[test]
fn a_text_leaf_is_placed_in_its_box_by_the_same_properties_a_container_uses() {
    let mut context = Context::new();
    let boxed = |justify: Justify, align: Align| Style {
        width: Length::Px(200.0),
        height: Length::Px(100.0),
        justify_content: justify,
        align_items: align,
        padding: 0.0,
        ..Style::default()
    };
    let text = |context: &Context| {
        context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Text { rect, text, .. } if text == "x" => Some(*rect),
                _ => None,
            })
            .expect("the text")
    };

    frame(&mut context, |ui| {
        ui.keyed("one", |ui| {
            ui.label(Label::new("x").style(boxed(Justify::Start, Align::Start)));
        });
    });
    let start = text(&context);
    assert_eq!((start.x, start.y), (0.0, 0.0));

    frame(&mut context, |ui| {
        ui.keyed("one", |ui| {
            ui.label(Label::new("x").style(boxed(Justify::Center, Align::Center)));
        });
    });
    let centre = text(&context);
    assert!(centre.x > 0.0 && centre.x < 100.0, "{centre:?}");
    assert!(centre.y > 0.0 && centre.y < 50.0, "{centre:?}");

    frame(&mut context, |ui| {
        ui.keyed("one", |ui| {
            ui.label(Label::new("x").style(boxed(Justify::End, Align::End)));
        });
    });
    // At the end the text is moved by all the room the box has spare, which
    // is twice what centring moves it by.
    let end = text(&context);
    assert!((end.x - centre.x * 2.0).abs() < 0.01, "{end:?}");
    assert!((end.y - centre.y * 2.0).abs() < 0.01, "{end:?}");

    // Padding still comes first: the box the text is placed in is inside it.
    frame(&mut context, |ui| {
        ui.keyed("one", |ui| {
            ui.label(Label::new("x").style(Style {
                padding: 10.0,
                ..boxed(Justify::Center, Align::Center)
            }));
        });
    });
    let padded = text(&context);
    assert!((padded.x - centre.x).abs() < 0.01, "{padded:?}");
    assert!((padded.y - centre.y).abs() < 0.01, "{padded:?}");
}

#[test]
fn a_line_taller_than_its_padding_leaves_room_for_keeps_its_height() {
    use glassmere_scene::Primitive;
    let mut context = Context::new();
    let mut measurer = MonospaceMeasurer;
    let natural = {
        context.run(
            Size::new(200.0, 100.0),
            &mut measurer,
            |ui: &mut Ui<'_, ()>| {
                ui.label("gyp");
            },
        );
        context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Text { rect, .. } => Some(rect.height),
                _ => None,
            })
            .expect("the label's text")
    };
    // A box whose padding leaves less than the line: a cell of a dense grid.
    let tight = natural + 4.0;
    context.run(
        Size::new(200.0, 100.0),
        &mut measurer,
        |ui: &mut Ui<'_, ()>| {
            ui.label(Label::new("gyp").style(Style {
                height: Length::Px(tight),
                padding: 6.0,
                ..Style::default()
            }));
        },
    );
    let rect = context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("the label's text");
    assert_eq!(rect.height, natural, "the whole line is drawn");
    assert_eq!(rect.y, 2.0, "centred in its box");
}

#[test]
fn a_line_as_tall_as_its_box_is_painted_at_its_top_where_rounding_leaves_no_room() {
    let mut context = Context::new();
    // A line taller than the 40 of its box, in a box whose top is at a
    // height where the bottom edge minus the line is below the top.
    let top = 98.4_f32;
    assert!(top + 40.0 - 40.0 < top);
    frame(&mut context, |ui| {
        ui.keyed("page", |ui| {
            ui.column(
                Style {
                    gap: 0.0,
                    ..Style::default()
                },
                |ui| {
                    ui.label(Label::new("").style(fixed(10.0, top)));
                    ui.keyed("box", |ui| {
                        ui.label(Label::new("gyp").style(Style {
                            font_size: Some(36.0),
                            height: Length::Px(40.0),
                            padding: 1.0,
                            ..Style::default()
                        }));
                    });
                },
            );
        });
    });
    let cell = bounds(&context, &["page", "box"]);
    assert_eq!((cell.y, cell.height), (top, 40.0));
    let rect = context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("the label's text");
    assert_eq!((rect.y, rect.height), (top, 40.0));
}

#[test]
fn a_responsive_part_asks_for_the_frame_that_tells_it_its_room() {
    let mut context = Context::new();
    let declare = |context: &mut Context, beside: f32| {
        context.run(Size::new(500.0, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("page", |ui| {
                ui.row(Style::default().width(Length::Percent(1.0)), |ui| {
                    ui.keyed("beside", |ui| {
                        ui.column(Style::default().width(Length::Px(beside)), |_| {});
                    });
                    ui.keyed("room", |ui| {
                        ui.responsive(Style::default().grow(1.0), |ui, room| {
                            ui.label(format!("{room}"));
                        });
                    });
                });
            });
        });
    };
    declare(&mut context, 100.0);
    assert!(
        context.animating(),
        "nothing else would bring the second frame"
    );
    declare(&mut context, 100.0);
    declare(&mut context, 100.0);
    assert!(!context.animating());
    // Its room changes without the window: another frame is asked for.
    declare(&mut context, 200.0);
    assert!(context.animating());
}

/// A part whose size the application changes and changes back in the very next
/// declaration was told the size in between, and still learns the real one.
#[test]
fn a_responsive_part_learns_the_size_it_goes_back_to_at_once() {
    let mut driven = support::Driven::new(Size::new(600.0, 200.0), 500.0, |width: &f32, ui| {
        ui.column(Style::default().width(Length::Px(*width)), |ui| {
            let style = Style::default().width(Length::Percent(1.0));
            ui.responsive(style, |ui, room| ui.label(format!("{room} wide")));
        });
    });
    driven.frame();
    assert!(!driven.frame().declared, "it is settled");
    for width in [300.0, 500.0] {
        *driven.state_mut() = width;
        driven.frame();
    }
    driven.frame();
    assert!(support::shows(&driven.context, "500 wide"));
    assert!(!driven.frame().declared, "and it is settled again");
}

/// Likewise for a rail that is wider while the pointer is on it, which a quick
/// pointer crosses between two declarations.
#[test]
fn a_responsive_part_learns_the_size_it_has_once_the_pointer_has_left() {
    let mut driven = support::Driven::new(Size::new(600.0, 200.0), (), |(), ui| {
        let rail = ui.button(glassmere_core::Button::new("Rail"));
        let width = if rail.hovered() { 300.0 } else { 500.0 };
        ui.column(Style::default().width(Length::Px(width)), |ui| {
            let style = Style::default().width(Length::Percent(1.0));
            ui.responsive(style, |ui, room| ui.label(format!("{room} wide")));
        });
    });
    driven.frame();
    let rail = support::labelled(&driven.context, glassmere_core::Role::Button, "Rail");
    for x in [rail.x + 5.0, 590.0] {
        let point = glassmere_scene::Point { x, y: rail.y + 5.0 };
        let moved = glassmere_core::Event::pointer_moved(point);
        driven.context.event(moved);
        driven.frame();
    }
    driven.frame();
    assert!(support::shows(&driven.context, "500 wide"));
    assert!(!driven.frame().declared, "and it is settled again");
}

/// Likewise for a part inside another one that has less room until the outer one
/// has learned that it is narrow.
#[test]
fn a_responsive_part_learns_the_size_that_the_one_around_it_gives_back() {
    let mut driven = support::Driven::new(Size::new(600.0, 200.0), 500.0, |width: &f32, ui| {
        let full = Style::default().width(Length::Percent(1.0));
        ui.column(Style::default().width(Length::Px(*width)), |ui| {
            ui.responsive(full.clone(), |ui, room| {
                let main = if room >= 400.0 { 260.0 } else { 60.0 };
                ui.row(full.clone().gap(0.0), |ui| {
                    ui.column(Style::default().width(Length::Px(main)).shrink(0.0), |_| {});
                    let side = Style {
                        max_width: Length::Px(240.0),
                        ..Style::default().grow(1.0)
                    };
                    ui.responsive(side, |ui, room| {
                        ui.label(format!("{room} wide"));
                    });
                });
            });
        });
    });
    while driven.frame().declared {}
    assert!(support::shows(&driven.context, "240 wide"));
    *driven.state_mut() = 300.0;
    while driven.frame().declared {}
    assert!(support::shows(&driven.context, "240 wide"));
}

/// Likewise for a rail that is wider while the pointer is on it, and that a
/// dialog covers for a moment.
#[test]
fn a_responsive_part_learns_the_size_it_has_once_a_dialog_has_closed() {
    let mut driven = support::Driven::new(Size::new(600.0, 200.0), false, |open: &bool, ui| {
        let rail = ui.button(glassmere_core::Button::new("Rail"));
        let width = if rail.hovered() { 300.0 } else { 500.0 };
        ui.column(Style::default().width(Length::Px(width)), |ui| {
            let style = Style::default().width(Length::Percent(1.0));
            ui.responsive(style, |ui, room| ui.label(format!("{room} wide")));
        });
        let options = glassmere_core::DialogOptions::new("Over it");
        ui.dialog(
            "over",
            *open,
            options,
            support::on(|state: &mut bool, open| *state = open),
            |_| {},
        );
    });
    driven.frame();
    let rail = support::labelled(&driven.context, glassmere_core::Role::Button, "Rail");
    let point = glassmere_scene::Point {
        x: rail.x + 5.0,
        y: rail.y + 5.0,
    };
    driven
        .context
        .event(glassmere_core::Event::pointer_moved(point));
    while driven.frame().declared {}
    assert!(support::shows(&driven.context, "300 wide"));
    for open in [true, false] {
        *driven.state_mut() = open;
        driven.frame();
    }
    while driven.frame().declared {}
    assert!(support::shows(&driven.context, "300 wide"));
}

/// A responsive part that fills what a column `width` wide leaves of its row.
/// Returns the room it was told.
fn part_beside<M: 'static>(
    ui: &mut Ui<'_, M>,
    width: f32,
    content: impl FnOnce(&mut Ui<'_, M>, f32),
) -> f32 {
    let mut told = 0.0;
    let row = Style::default().width(Length::Percent(1.0)).gap(0.0);
    ui.row(row, |ui| {
        ui.column(
            Style::default().width(Length::Px(width)).shrink(0.0),
            |_| {},
        );
        told = ui.responsive(Style::default().grow(1.0), content);
    });
    told
}

/// Likewise when it is given back a second time, after a declaration that
/// moved nothing.
#[test]
fn a_responsive_part_learns_the_size_that_is_given_back_twice() {
    let told = Rc::new(Cell::new(0.0));
    let tell = told.clone();
    let mut driven = support::Driven::new(Size::new(500.0, 200.0), (), move |(), ui| {
        let full = Style::default().width(Length::Percent(1.0));
        ui.responsive(full, |ui, room| {
            // 240 is left once the part around it has learned its size.
            tell.set(part_beside(ui, room - 240.0, |_, _| {}));
        });
    });
    for width in [500.0, 300.0, 280.0] {
        driven.size.width = width;
        while driven.frame().declared {}
        assert_eq!(told.get(), 240.0, "in a window {width} wide");
    }
}

/// Likewise for the innermost of three, which goes back and forth while the
/// ones around it learn theirs.
#[test]
fn a_responsive_part_learns_its_size_once_all_around_it_have_learned_theirs() {
    let told = Rc::new(Cell::new(0.0));
    let tell = told.clone();
    let mut driven = support::Driven::new(Size::new(500.0, 200.0), (), move |(), ui| {
        let full = Style::default().width(Length::Percent(1.0));
        ui.responsive(full, |ui, room| {
            let beside = if room >= 400.0 { 100.0 } else { 0.0 };
            part_beside(ui, beside, |ui, room| {
                let beside = match room {
                    350.0.. => 160.0,
                    250.0.. => 260.0,
                    _ => 60.0,
                };
                tell.set(part_beside(ui, beside, |_, _| {}));
            });
        });
    });
    while driven.frame().declared {}
    assert_eq!(told.get(), 240.0);
    // It is 40 wide at first, then 240 and at last 40 again.
    driven.size.width = 300.0;
    while driven.frame().declared {}
    assert_eq!(told.get(), 40.0);
}

/// Likewise after an animation of its size that the view runs itself, however
/// long it is and whatever it goes through.
#[test]
fn a_responsive_part_learns_the_size_that_an_animation_ends_with() {
    let grows = |step: u32| 100.0 + step as f32;
    let flips = |step: u32| 100.0 + (step % 2) as f32;
    for (width, steps) in [(grows as fn(u32) -> f32, 300), (flips, 7), (flips, 8)] {
        let told = Rc::new(Cell::new(0.0));
        let (tell, step) = (told.clone(), Cell::new(0));
        let mut driven = support::Driven::new(Size::new(600.0, 200.0), (), move |(), ui| {
            step.set(steps.min(step.get() + 1));
            if step.get() < steps {
                ui.request_redraw();
            }
            let style = Style::default().width(Length::Px(width(step.get())));
            ui.column(style, |ui| {
                let full = Style::default().width(Length::Percent(1.0));
                tell.set(ui.responsive(full, |_, _| {}));
            });
        });
        while driven.frame().declared {}
        assert_eq!(told.get(), width(steps), "after {steps} steps");
    }
}

/// Asks for a declaration now and then, and counts how many follow each time.
fn declarations(driven: &mut support::Driven<()>) -> [usize; 3] {
    [(); 3].map(|()| {
        driven.state_mut();
        (0..200).filter(|_| driven.frame().declared).count()
    })
}

/// Only the side that something was built for has it built again: neither does
/// content that grows with every message double the declarations, nor does a
/// window that changes around it.
#[test]
fn what_goes_by_its_width_is_not_declared_again_for_its_height() {
    use glassmere_core::{Axis, SplitOptions};
    let size = Size::new(600.0, 800.0);
    let mut driven = support::Driven::new(size, 1, |lines: &usize, ui| {
        let labels = |ui: &mut Ui<'_, _>| {
            for line in 0..*lines {
                ui.label(format!("line {line}"));
            }
        };
        ui.responsive(Style::default(), |ui, _| labels(ui));
        let moved = support::on(|_: &mut usize, _| {});
        let options = SplitOptions {
            style: Style::default().width(Length::Px(300.0)),
            ..SplitOptions::default()
        };
        ui.split(0.5, Axis::Horizontal, options, moved, labels, |_| {});
    });
    while driven.frame().declared {}
    for _ in 0..3 {
        *driven.state_mut() += 1;
        assert!(driven.frame().declared);
        assert!(!driven.frame().declared, "{} lines", driven.state());
    }
    for size in [Size::new(600.0, 900.0), Size::new(700.0, 900.0)] {
        driven.size = size;
        assert!(driven.frame().declared);
        assert!(!driven.frame().declared, "a window of {size:?}");
    }
}

/// What opens moves the button from under the pointer, so that a new part is
/// there for one frame and another new one in its place from then on.
#[test]
fn a_responsive_part_that_takes_the_place_of_a_new_one_learns_its_size() {
    let mut driven = support::Driven::new(Size::new(600.0, 200.0), false, |open: &bool, ui| {
        let banner = Length::Px(if *open { 80.0 } else { 0.0 });
        ui.column(Style::default().height(banner).shrink(0.0), |_| {});
        let button = ui.button(glassmere_core::Button::new("Open"));
        if *open {
            let part = if button.hovered() {
                "over it"
            } else {
                "beside it"
            };
            ui.keyed(part, |ui| {
                let style = Style::default().width(Length::Percent(1.0));
                ui.responsive(style, |ui, room| ui.label(format!("{room} {part}")));
            });
        }
    });
    let button = support::labelled(&driven.context, glassmere_core::Role::Button, "Open");
    let point = glassmere_scene::Point {
        x: button.x + 5.0,
        y: button.y + 5.0,
    };
    let moved = glassmere_core::Event::pointer_moved(point);
    driven.context.event(moved);
    while driven.frame().declared {}
    *driven.state_mut() = true;
    while driven.frame().declared {}
    assert!(support::shows(&driven.context, "600 beside it"));
}

/// What it shows makes it narrow when it is wide and wide when it is narrow:
/// that has no end, and asks for no frame without one. Nor does it when what
/// it shows at either size is new each time, and has yet to learn its own.
#[test]
fn a_responsive_part_that_swings_with_its_own_size_comes_to_rest() {
    for new_in in [["", ""], ["wide", ""], ["narrow", ""], ["wide", "narrow"]] {
        let size = Size::new(600.0, 200.0);
        let mut driven = support::Driven::new(size, (), move |(), ui| {
            ui.row(Style::default(), |ui| {
                ui.responsive(Style::default(), |ui, room| {
                    let (shape, width) = if room >= 300.0 {
                        ("wide", 200.0)
                    } else {
                        ("narrow", 400.0)
                    };
                    ui.column(Style::default().width(Length::Px(width)), |ui| {
                        if new_in.contains(&shape) {
                            ui.keyed(shape, |ui| ui.responsive(Style::default(), |_, _| {}));
                        }
                    });
                });
            });
        });
        let counts = declarations(&mut driven);
        assert!(counts.iter().all(|it| *it < 5), "{new_in:?}: {counts:?}");
    }
}

/// Nor does what goes round three sizes.
#[test]
fn what_goes_round_three_sizes_with_its_own_comes_to_rest() {
    let next = |width: f32| match width {
        300.0.. => 100.0,
        150.0.. => 400.0,
        _ => 250.0,
    };
    let mut part = support::Driven::new(Size::new(600.0, 200.0), (), move |(), ui| {
        ui.row(Style::default(), |ui| {
            ui.responsive(Style::default(), |ui, room| {
                ui.column(Style::default().width(Length::Px(next(room))), |_| {});
            });
        });
    });
    let mut widget = support::Driven::new(Size::new(600.0, 200.0), (), move |(), ui| {
        ui.row(Style::default(), |ui| {
            let build = |input: &WidgetInput| CustomWidget {
                size: Size::new(next(input.size.width), 20.0),
                ..CustomWidget::default()
            };
            ui.widget(Style::default(), WidgetBuilder::new(build));
        });
    });
    for driven in [&mut part, &mut widget] {
        let counts = declarations(driven);
        assert!(counts.iter().all(|count| *count < 100), "{counts:?}");
    }
}

#[test]
fn a_responsive_size_tells_both_sides_inside_the_padding_and_follows_each() {
    let style = || {
        Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(10.0)
    };
    let mut driven = support::Driven::new(
        Size::new(600.0, 500.0),
        (300.0, 200.0),
        move |&(width, height): &(f32, f32), ui| {
            let around = Style::default()
                .width(Length::Px(width))
                .height(Length::Px(height));
            ui.column(around, |ui| {
                ui.responsive_size(style(), |ui, room: Size| {
                    ui.label(format!("{} by {}", room.width, room.height));
                });
            });
        },
    );
    assert!(support::shows(&driven.context, "0 by 0"), "nothing yet");
    driven.frame();
    assert!(support::shows(&driven.context, "280 by 180"));
    assert!(!driven.frame().declared, "it is settled");
    for (size, shown) in [
        ((300.0, 250.0), "280 by 230"),
        ((340.0, 250.0), "320 by 230"),
    ] {
        *driven.state_mut() = size;
        driven.frame();
        driven.frame();
        assert!(support::shows(&driven.context, shown), "{shown}");
        assert!(!driven.frame().declared, "and settled again");
    }
}

/// What a part did not ask for changes without it being declared again.
#[test]
fn only_a_responsive_size_is_declared_again_for_a_new_height_alone() {
    for both in [false, true] {
        let mut context = Context::new();
        let declare = |context: &mut Context, height: f32| {
            context.run(ROOT, &mut MonospaceMeasurer, |ui| {
                let around = Style::default()
                    .width(Length::Px(300.0))
                    .height(Length::Px(height));
                ui.column(around, |ui| {
                    let style = Style::default().grow(1.0);
                    if both {
                        ui.responsive_size(style, |_, _| {});
                    } else {
                        ui.responsive(style, |_, _| {});
                    }
                });
            });
        };
        for _ in 0..3 {
            declare(&mut context, 100.0);
        }
        assert!(!context.animating());
        declare(&mut context, 200.0);
        assert_eq!(context.animating(), both);
    }
}
