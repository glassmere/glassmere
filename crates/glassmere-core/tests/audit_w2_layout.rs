//! Scratch exploration for the styling documentation audit (layout).
use glassmere_core::*;
use glassmere_scene::{Rect, Size};
mod support;

const WINDOW: Size = Size::new(600.0, 600.0);

fn bounds(context: &Context, path: &[&str]) -> Rect {
    context.node(context.find(path).unwrap()).unwrap().bounds
}

fn panel(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

fn run(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) {
    context.set_misuse_panics_for_audit();
    context.run(WINDOW, &mut MonospaceMeasurer, view);
}

trait Audit {
    fn set_misuse_panics_for_audit(&mut self);
}
impl Audit for Context {
    fn set_misuse_panics_for_audit(&mut self) {}
}

#[test]
fn baseline() {
    let mut context = Context::new();
    run(&mut context, |ui| {
        ui.keyed("page", |ui| {
            ui.row(
                Style::default().align_items(Align::Baseline).gap(0.0),
                |ui| {
                    ui.keyed("small", |ui| {
                        ui.label(Label::new("a").style(Style::default().font_size(12.0)))
                    });
                    ui.keyed("big", |ui| {
                        ui.label(Label::new("b").style(Style::default().font_size(32.0)))
                    });
                },
            )
        });
    });
    let small = bounds(&context, &["page", "small"]);
    let big = bounds(&context, &["page", "big"]);
    println!("baseline small {small:?} big {big:?}");
    let mut context = Context::new();
    run(&mut context, |ui| {
        ui.keyed("page", |ui| {
            ui.row(Style::default().align_items(Align::Start).gap(0.0), |ui| {
                ui.keyed("small", |ui| {
                    ui.label(Label::new("a").style(Style::default().font_size(12.0)))
                });
                ui.keyed("big", |ui| {
                    ui.label(Label::new("b").style(Style::default().font_size(32.0)))
                });
            })
        });
    });
    println!(
        "start small {:?} big {:?}",
        bounds(&context, &["page", "small"]),
        bounds(&context, &["page", "big"])
    );
}

#[test]
fn grid_percent() {
    let mut context = Context::new();
    run(&mut context, |ui| {
        ui.keyed("g", |ui| {
            ui.grid(
                Style::default()
                    .width(Length::Px(400.0))
                    .columns(vec![Track::Fr(1.0), Track::Fr(1.0)])
                    .gap(0.0),
                |ui| {
                    ui.keyed("a", |ui| {
                        ui.container(
                            Style::default()
                                .width(Length::Percent(0.5))
                                .height(Length::Px(10.0)),
                            |_| {},
                        )
                    });
                    ui.keyed("b", |ui| {
                        ui.container(Style::default().height(Length::Px(10.0)), |_| {})
                    });
                },
            )
        });
    });
    println!(
        "pct a {:?} auto b {:?}",
        bounds(&context, &["g", "a"]),
        bounds(&context, &["g", "b"])
    );
}

fn cell(ui: &mut Ui<'_>, key: &'static str, area: Option<GridArea>, name: Option<&str>) {
    ui.keyed(key, |ui| {
        let mut style = Style::default().height(Length::Px(10.0));
        if let Some(area) = area {
            style = style.area(area);
        }
        if let Some(name) = name {
            style = style.area_name(name.to_owned());
        }
        ui.container(style, |_| {});
    });
}

#[test]
fn grid_fill_fit_dense_areas() {
    for fit in [false, true] {
        let mut context = Context::new();
        run(&mut context, |ui| {
            ui.keyed("g", |ui| {
                let inner = vec![Track::MinMax(TrackSize::Px(120.0), TrackSize::Fr(1.0))];
                ui.grid(
                    Style::default()
                        .width(Length::Px(500.0))
                        .columns(vec![if fit {
                            Track::auto_fit(inner)
                        } else {
                            Track::auto_fill(inner)
                        }])
                        .gap(0.0),
                    |ui| {
                        cell(ui, "a", None, None);
                        cell(ui, "b", None, None);
                    },
                )
            });
        });
        println!(
            "fit={fit}: a {:?} b {:?}",
            bounds(&context, &["g", "a"]),
            bounds(&context, &["g", "b"])
        );
    }
    for flow in [
        AutoFlow::Row,
        AutoFlow::RowDense,
        AutoFlow::Column,
        AutoFlow::ColumnDense,
    ] {
        let mut context = Context::new();
        run(&mut context, |ui| {
            ui.keyed("g", |ui| {
                ui.grid(
                    Style::default()
                        .width(Length::Px(300.0))
                        .columns(vec![Track::Px(100.0); 3])
                        .auto_flow(flow)
                        .gap(0.0),
                    |ui| {
                        cell(ui, "a", Some(GridArea::auto_span(2, 1)), None);
                        cell(ui, "b", Some(GridArea::auto_span(2, 1)), None);
                        cell(ui, "c", None, None);
                    },
                )
            });
        });
        println!(
            "{flow:?}: a {:?} b {:?} c {:?}",
            bounds(&context, &["g", "a"]),
            bounds(&context, &["g", "b"]),
            bounds(&context, &["g", "c"])
        );
    }
    // areas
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
                    cell(ui, "foot", None, Some("foot"));
                    cell(ui, "body", None, Some("body"));
                    cell(ui, "head", None, Some("head"));
                    cell(ui, "nothing", None, Some("missing"));
                    cell(ui, "side", None, Some("side"));
                },
            )
        });
    });
    for key in ["foot", "body", "head", "nothing", "side"] {
        println!("area {key}: {:?}", bounds(&context, &["g", key]));
    }
}

#[test]
fn sheet_theme_pins() {
    let mut context = Context::new();
    context.set_stylesheet(StyleSheet::parse("theme dark\ntoken accent #1a9c8f").unwrap());
    context.set_theme(Theme::light());
    println!("pinned theme: {}", context.theme().name);
    let mut context = Context::new();
    context.set_stylesheet(StyleSheet::parse("token accent #1a9c8f").unwrap());
    context.set_theme(Theme::light());
    println!(
        "unpinned theme: {} accent {:?}",
        context.theme().name,
        context.theme().accent
    );
}

#[test]
fn grid_percent_more() {
    for columns in [
        vec![Track::Px(100.0), Track::Px(300.0)],
        vec![],
        vec![Track::Auto, Track::Auto],
    ] {
        let mut context = Context::new();
        let label = format!("{columns:?}");
        run(&mut context, |ui| {
            ui.keyed("g", |ui| {
                ui.grid(
                    Style::default()
                        .width(Length::Px(400.0))
                        .columns(columns)
                        .gap(0.0),
                    |ui| {
                        ui.keyed("a", |ui| {
                            ui.container(
                                Style::default()
                                    .width(Length::Percent(0.5))
                                    .height(Length::Px(10.0)),
                                |_| {},
                            )
                        });
                        ui.keyed("b", |ui| {
                            ui.container(
                                Style::default()
                                    .width(Length::Percent(0.5))
                                    .height(Length::Px(10.0)),
                                |_| {},
                            )
                        });
                    },
                )
            });
        });
        println!(
            "{label}: a {:?} b {:?}",
            bounds(&context, &["g", "a"]),
            bounds(&context, &["g", "b"])
        );
    }
}

#[test]
fn wrap_shrink_and_width() {
    let tile = |shrink: f32| {
        Style::default()
            .width(Length::Px(40.0))
            .height(Length::Px(20.0))
            .shrink(shrink)
    };
    for (wrap, shrink) in [(false, 1.0), (true, 1.0)] {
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
                            ui.keyed(name, |ui| ui.container(tile(shrink), |_| {}));
                        }
                    },
                )
            });
        });
        println!(
            "wrap={wrap} shrink={shrink}: a {:?} e {:?}",
            bounds(&context, &["row", "a"]),
            bounds(&context, &["row", "e"])
        );
    }
    for (parent_align, label) in [(Align::Start, "start"), (Align::Stretch, "stretch")] {
        let mut context = Context::new();
        context.run(Size::new(100.0, 300.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("page", |ui| {
                ui.column(Style::default().align_items(parent_align), |ui| {
                    ui.keyed("row", |ui| {
                        ui.row(Style::default().gap(0.0).wrap_items(true), |ui| {
                            for name in ["a", "b", "c", "d", "e"] {
                                ui.keyed(name, |ui| ui.container(tile(0.0), |_| {}));
                            }
                        })
                    });
                })
            });
        });
        println!(
            "parent {label}: row {:?} e {:?}",
            bounds(&context, &["page", "row"]),
            bounds(&context, &["page", "row", "e"])
        );
    }
    // percent
    let mut context = Context::new();
    context.run(Size::new(100.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().align_items(Align::Start), |ui| {
                ui.keyed("row", |ui| {
                    ui.row(
                        Style::default()
                            .width(Length::Percent(1.0))
                            .gap(0.0)
                            .wrap_items(true),
                        |ui| {
                            for name in ["a", "b", "c", "d", "e"] {
                                ui.keyed(name, |ui| ui.container(tile(0.0), |_| {}));
                            }
                        },
                    )
                });
            })
        });
    });
    println!(
        "percent: row {:?} e {:?}",
        bounds(&context, &["page", "row"]),
        bounds(&context, &["page", "row", "e"])
    );
}

#[test]
fn dock_zone_in_rtl() {
    for direction in [Direction::Ltr, Direction::Rtl] {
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
        let panels = vec![
            DockPanel::new("files", "Files"),
            DockPanel::new("editor", "Editor"),
        ];
        let mut context = Context::new();
        context.set_direction(direction);
        context.run(WINDOW, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
            ui.keyed("dock", |ui| {
                ui.dock(
                    &layout,
                    &panels,
                    DockOptions::default(),
                    |_| (),
                    |ui, id| ui.label(format!("content:{id}")),
                )
            });
        });
        let files = support::labelled(&context, Role::Label, "content:files");
        let editor = support::labelled(&context, Role::Label, "content:editor");
        println!("{direction:?}: files x {} editor x {}", files.x, editor.x);
    }
}

#[test]
fn offset_in_rtl() {
    let mut context = Context::new();
    context.set_direction(Direction::Rtl);
    context.run(WINDOW, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.keyed("page", |ui| {
            ui.container(panel(300.0, 200.0), |ui| {
                ui.keyed("pin", |ui| {
                    ui.container(panel(20.0, 20.0).offset(10.0, 15.0), |_| {})
                });
                ui.keyed("flow", |ui| ui.container(panel(20.0, 20.0), |_| {}));
            })
        });
    });
    println!(
        "page {:?} pin {:?} flow {:?}",
        bounds(&context, &["page"]),
        bounds(&context, &["page", "pin"]),
        bounds(&context, &["page", "flow"])
    );
}

#[test]
fn margins_add() {
    let mut context = Context::new();
    run(&mut context, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().gap(0.0), |ui| {
                ui.keyed("a", |ui| ui.container(panel(50.0, 20.0).margin(12.0), |_| {}));
                ui.keyed("b", |ui| ui.container(panel(50.0, 20.0).margin(12.0), |_| {}));
            })
        });
    });
    let (a, b) = (bounds(&context, &["page", "a"]), bounds(&context, &["page", "b"]));
    println!("margins: a bottom {} b top {} gap {}", a.y + a.height, b.y, b.y - (a.y + a.height));
}

#[test]
fn bad_areas_in_debug_mode() {
    let result = std::panic::catch_unwind(|| {
        let mut context = Context::new();
        context.run(WINDOW, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
            ui.grid(Style::default().areas(["a b", "c"]), |ui| {
                ui.label("x");
            });
        });
    });
    let message = result
        .unwrap_err()
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    println!("debug build panics with: {message}");
}

#[test]
fn click_on_unfocusable_keeps_focus() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("before", |ui| ui.button("Before"));
        ui.keyed("quiet", |ui| {
            ui.button(Button::new("Quiet").style(Style::button().focusable(false)))
        });
    };
    context.run(WINDOW, &mut MonospaceMeasurer, view);
    let before = context.find(&["before"]).unwrap();
    context.action(before, Action::Focus);
    context.run(WINDOW, &mut MonospaceMeasurer, view);
    println!("focused before click: {:?}", context.focused() == Some(before));
    let quiet = bounds(&context, &["quiet"]);
    context.event(Event::PointerMoved(glassmere_scene::Point {
        x: quiet.x + quiet.width / 2.0,
        y: quiet.y + quiet.height / 2.0,
    }));
    context.event(Event::PointerDown);
    context.event(Event::PointerUp);
    context.run(WINDOW, &mut MonospaceMeasurer, view);
    println!(
        "after click on the quiet button: focused = {:?}, still before = {}",
        context.focused(),
        context.focused() == Some(before)
    );
    // a click on a plain container
    let before_bounds = bounds(&context, &["before"]);
    context.action(before, Action::Focus);
    context.run(WINDOW, &mut MonospaceMeasurer, view);
    context.event(Event::PointerMoved(glassmere_scene::Point { x: 500.0, y: 500.0 }));
    context.event(Event::PointerDown);
    context.event(Event::PointerUp);
    context.run(WINDOW, &mut MonospaceMeasurer, view);
    println!("after click on empty space: focused = {:?}", context.focused());
    let _ = before_bounds;
}
