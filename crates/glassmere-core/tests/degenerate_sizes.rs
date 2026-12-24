//! A window with no room, or less than none, still declares, lays out and
//! paints: nothing panics and every box and primitive stays finite.
use glassmere_core::{
    Button, Context, Edges, Label, Length, MonospaceMeasurer, Style, Theme, Track, Ui,
};
use glassmere_scene::{Primitive, Size};
use glassmere_widgets::UiWidgets;

fn view(ui: &mut Ui<'_>) {
    ui.keyed("column", |ui| {
        ui.column(Style::default(), |ui| {
            ui.label(Label::new("A label of some length"));
            ui.button(Button::new("Button"));
            ui.switch("Wi-Fi", true, |_| ());
            ui.text_input("Name", "Ada", |_| ());
            ui.slider("Volume", 5.0, 0.0..=10.0, 1.0, |_| ());
            ui.scroll(
                Style::default()
                    .width(Length::Px(80.0))
                    .height(Length::Px(40.0)),
                |ui| {
                    for index in 0..6 {
                        ui.keyed(index.to_string(), |ui| ui.label(format!("Item {index}")));
                    }
                },
            );
        });
    });
}

#[test]
fn a_window_of_no_size_or_a_negative_one_paints_without_panicking_and_stays_finite() {
    for (width, height) in [
        (0.0, 0.0),
        (1.0, 1.0),
        (0.0, 300.0),
        (400.0, 0.0),
        (-5.0, -5.0),
        (-1.0, 300.0),
    ] {
        let mut context = Context::new();
        // A real size first, so the sizes after it change a tree that exists.
        for size in [Size::new(400.0, 300.0), Size::new(width, height)] {
            context.run(size, &mut MonospaceMeasurer, view);
            for node in context.snapshots() {
                let b = node.bounds;
                let at = format!("{width}x{height}, {:?}", node.semantics.role);
                assert!(
                    [b.x, b.y, b.width, b.height].iter().all(|v| v.is_finite()),
                    "{at}: {b:?}"
                );
                assert!(b.width >= 0.0 && b.height >= 0.0, "{at}: {b:?}");
            }
            for primitive in &context.scene().primitives {
                if let Primitive::Quad { rect, .. }
                | Primitive::Text { rect, .. }
                | Primitive::StyledText { rect, .. } = primitive
                {
                    assert!(
                        [rect.x, rect.y, rect.width, rect.height]
                            .iter()
                            .all(|v| v.is_finite()),
                        "{width}x{height}: {rect:?}"
                    );
                }
            }
        }
    }
}

/// A style number that is not finite, as a division by zero in the application
/// gives, counts as not set and leaves every box finite.
#[test]
fn a_style_number_that_is_not_finite_leaves_every_box_finite() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let styles = [
            Style::default().margin(value),
            Style::default().offset(value, value),
            Style::default().offset_end(value, value),
            Style::default().width(Length::Px(value)),
            Style::default().width(Length::Percent(value)),
            Style::default().min_width(Length::Px(value)),
            Style::default().max_width(Length::Px(value)),
            Style::default().basis(Length::Px(value)),
            Style::default().padding(value),
            Style::default().padding_sides(Edges::all(value)),
            Style::default().border(value),
            Style::default().border_sides(Edges::all(value)),
            Style::default().gap(value),
            Style::default().font_size(value),
            Style::default().line_height(value),
            Style::default().letter_spacing(value),
        ];
        for (index, style) in styles.into_iter().enumerate() {
            let mut context = Context::new();
            context.run(Size::new(300.0, 200.0), &mut MonospaceMeasurer, |ui| {
                ui.keyed("row", |ui| {
                    ui.row(style.clone(), |ui| {
                        ui.keyed("a", |ui| {
                            ui.column(style.clone(), |ui| {
                                ui.label("x");
                            });
                        });
                        ui.label("after");
                    });
                });
            });
            for node in context.snapshots() {
                let b = node.bounds;
                assert!(
                    [b.x, b.y, b.width, b.height].iter().all(|v| v.is_finite()),
                    "style {index}, {value}: {b:?}"
                );
            }
        }
    }
}

/// Infinity over infinity is not a number, which left every growing or
/// shrinking box of a row 0 wide.
#[test]
fn a_grow_or_shrink_that_is_not_finite_counts_as_not_set() {
    let row = |child: Style| {
        let mut context = Context::new();
        context.run(Size::new(300.0, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.row(Style::default().width(Length::Px(300.0)), |ui| {
                for key in ["a", "b"] {
                    ui.keyed(key, |ui| {
                        ui.column(child.clone(), |ui| {
                            ui.label("hello");
                        });
                    });
                }
            });
        });
        context
            .snapshots()
            .iter()
            .map(|node| node.bounds)
            .collect::<Vec<_>>()
    };
    let wide = Length::Px(500.0);
    for value in [f32::INFINITY, f32::NAN] {
        assert_eq!(row(Style::default().grow(value)), row(Style::default()));
        assert_eq!(
            row(Style::default().basis(wide).shrink(value)),
            row(Style::default().basis(wide))
        );
    }
}

/// Only the proportion of weights counts, so an application may use what it
/// shows for them, such as a number of bytes.
#[test]
fn weights_as_large_as_a_number_of_bytes_keep_their_proportion() {
    let widths = |parent: Style, child: fn(f32) -> Style| {
        let mut context = Context::new();
        context.run(Size::new(500.0, 200.0), &mut MonospaceMeasurer, |ui| {
            let grid = !parent.columns.is_empty();
            let parent = parent.clone().width(Length::Px(500.0)).gap(0.0);
            let children = |ui: &mut Ui<'_>| {
                for (key, bytes) in [("a", 4e12), ("b", 1e12)] {
                    ui.keyed(key, |ui| ui.container(child(bytes), |_| {}));
                }
            };
            ui.keyed("bar", |ui| {
                if grid {
                    ui.grid(parent, children);
                } else {
                    ui.row(parent, children);
                }
            });
        });
        ["a", "b"].map(|key| {
            let id = context.find(&["bar", key]).unwrap();
            context.node(id).unwrap().bounds.width.round()
        })
    };
    let row = Style::default();
    let grows = |bytes| Style::default().basis(Length::Px(0.0)).grow(bytes);
    assert_eq!(widths(row.clone(), grows), [400.0, 100.0]);
    let shrinks = |bytes| Style::default().basis(Length::Px(500.0)).shrink(bytes);
    assert_eq!(widths(row.clone(), shrinks), [100.0, 400.0]);
    let grid = row.columns(vec![Track::Fr(4e12), Track::Fr(1e12)]);
    assert_eq!(widths(grid, |_| Style::default()), [400.0, 100.0]);
}

/// Infinite bounds, which huge numbers add up to, are neither drawn nor hit,
/// and a line measured as infinitely wide failed an assertion.
#[test]
fn a_huge_style_number_leaves_every_box_finite() {
    let huge = f32::MAX;
    let styles = [
        Style::default().margin(huge),
        Style::default().offset(huge, huge),
        Style::default().width(Length::Px(huge)),
        Style::default().basis(Length::Px(huge)),
        Style::default().basis(Length::Percent(huge)),
        Style::default().min_width(Length::Percent(huge)),
        Style::default().padding(huge),
        Style::default().border_sides(Edges::all(huge)),
        Style::default().gap(huge),
        Style::default().font_size(huge),
        Style::default().line_height(huge),
        Style::default().letter_spacing(huge),
        Style::default().grow(huge),
        Style::default().shrink(huge),
        Style::default().aspect_ratio(huge),
        Style::default().aspect_ratio(f32::MIN_POSITIVE),
    ];
    for (index, style) in styles.into_iter().enumerate() {
        let mut context = Context::new();
        context.run(Size::new(300.0, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("row", |ui| {
                ui.row(style.clone(), |ui| {
                    ui.keyed("a", |ui| {
                        ui.column(style.clone(), |ui| {
                            ui.label("x");
                        });
                    });
                    ui.label("after");
                });
            });
        });
        for node in context.snapshots() {
            let b = node.bounds;
            assert!(
                [b.x, b.y, b.width, b.height].iter().all(|v| v.is_finite()),
                "style {index}: {b:?}"
            );
        }
    }
}

/// A theme's text size that is not finite reached the measurer as it was.
#[test]
fn a_theme_text_size_that_is_not_finite_counts_as_not_set() {
    for value in [f32::NAN, f32::INFINITY, f32::MAX] {
        let mut context = Context::new();
        let mut theme = Theme::light();
        theme.font_size = value;
        context.set_theme(theme);
        context.run(Size::new(300.0, 200.0), &mut MonospaceMeasurer, view);
        for node in context.snapshots() {
            let b = node.bounds;
            assert!(
                [b.x, b.y, b.width, b.height].iter().all(|v| v.is_finite()),
                "{value}: {b:?}"
            );
        }
    }
}
