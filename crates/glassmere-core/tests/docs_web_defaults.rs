//! Pins the defaults `docs/from-the-web.md` says differ from the web: a gap
//! of 12, children that do not shrink, children that keep their own size
//! across the axis, and a width that includes padding and border.
use glassmere_core::{Align, Context, Length, MonospaceMeasurer, Style, Ui};
use glassmere_scene::{Rect, Size};

fn bounds(context: &Context, path: &[&str]) -> Rect {
    context.node(context.find(path).unwrap()).unwrap().bounds
}

fn panel(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

/// Three 100 px panels in a 200 px row, under `row`.
fn three(row: Style) -> Context {
    let mut context = Context::new();
    context.run(
        Size::new(400.0, 300.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.keyed("row", |ui| {
                ui.row(row.clone().width(Length::Px(200.0)), |ui| {
                    for key in ["a", "b", "c"] {
                        ui.keyed(key, |ui| ui.container(panel(100.0, 40.0), |_| {}));
                    }
                });
            });
        },
    );
    context
}

#[test]
fn a_default_row_has_a_gap_of_12_and_its_children_overflow() {
    let context = three(Style::default());
    let (a, b, c) = (
        bounds(&context, &["row", "a"]),
        bounds(&context, &["row", "b"]),
        bounds(&context, &["row", "c"]),
    );
    assert_eq!((a.width, b.width, c.width), (100.0, 100.0, 100.0));
    assert_eq!(b.x - (a.x + a.width), 12.0);
    assert_eq!(c.x - (b.x + b.width), 12.0);
}

#[test]
fn a_web_row_has_no_gap_and_its_children_shrink_when_they_are_given_shrink() {
    let context = three(Style::web());
    let (a, b) = (
        bounds(&context, &["row", "a"]),
        bounds(&context, &["row", "b"]),
    );
    // `Style::web()` is the container's own shrink; the children opt in.
    assert_eq!(b.x, a.x + a.width, "no gap");
    assert_eq!(
        a.width, 100.0,
        "the children keep their default shrink of 0"
    );

    let mut context = Context::new();
    context.run(
        Size::new(400.0, 300.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.keyed("row", |ui| {
                ui.row(Style::web().width(Length::Px(200.0)), |ui| {
                    for key in ["a", "b", "c"] {
                        ui.keyed(key, |ui| {
                            ui.container(panel(100.0, 40.0).shrink(1.0), |_| {});
                        });
                    }
                });
            });
        },
    );
    let width = bounds(&context, &["row", "a"]).width;
    assert!((width - 200.0 / 3.0).abs() < 0.01, "{width}");
}

#[test]
fn children_keep_their_height_by_default_and_fill_it_when_stretched() {
    let run = |align: Option<Align>| {
        let mut context = Context::new();
        context.run(
            Size::new(400.0, 300.0),
            &mut MonospaceMeasurer,
            |ui: &mut Ui<'_>| {
                ui.keyed("row", |ui| {
                    let mut style = Style::default()
                        .width(Length::Px(200.0))
                        .height(Length::Px(80.0));
                    if let Some(align) = align {
                        style = style.align_items(align);
                    }
                    ui.row(style, |ui| {
                        ui.keyed("child", |ui| {
                            ui.container(Style::default().width(Length::Px(50.0)), |ui| {
                                ui.label("x");
                            });
                        });
                    });
                });
            },
        );
        bounds(&context, &["row", "child"]).height
    };
    assert!(run(None) < 80.0);
    assert_eq!(run(Some(Align::Stretch)), 80.0);
}

#[test]
fn a_width_includes_padding_and_border() {
    let mut context = Context::new();
    context.run(
        Size::new(400.0, 300.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.keyed("box", |ui| {
                ui.container(panel(100.0, 60.0).padding(10.0).border(2.0), |_| {});
            });
        },
    );
    let rect = bounds(&context, &["box"]);
    assert_eq!((rect.width, rect.height), (100.0, 60.0));
}
