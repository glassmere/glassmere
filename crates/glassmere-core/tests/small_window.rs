//! In a small window, 320 by 240 or 400 by 300, the built-in pieces stay
//! inside it: a dialog is no wider than the window, a split lowers its panes'
//! minimums, and a line of text that does not fit ends with `…` inside its
//! box instead of running past it.
use glassmere_core::{
    Axis, Button, Context, DialogOptions, Label, Length, MonospaceMeasurer, SplitOptions, Style,
    TextOverflow, Ui,
};
use glassmere_scene::{Primitive, Rect, Size};

const SMALL: [Size; 2] = [Size::new(320.0, 240.0), Size::new(400.0, 300.0)];

const LONG: &str = "A focusable control inside the area, with a long name";

fn run(context: &mut Context, size: Size, view: impl Fn(&mut Ui<'_>)) {
    // A split takes its size from the declaration before, so run twice.
    for _ in 0..2 {
        context.run(size, &mut MonospaceMeasurer, &view);
    }
}

fn bounds(context: &Context, path: &[&str]) -> Rect {
    let id = context
        .find(path)
        .unwrap_or_else(|| panic!("no node at {path:?}"));
    context.node(id).unwrap().bounds
}

fn inside(inner: Rect, outer: Rect) -> bool {
    inner.x >= outer.x - 0.01
        && inner.y >= outer.y - 0.01
        && inner.x + inner.width <= outer.x + outer.width + 0.01
        && inner.y + inner.height <= outer.y + outer.height + 0.01
}

fn texts(context: &Context) -> Vec<String> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Text { text, .. } | Primitive::StyledText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn window(size: Size) -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        width: size.width,
        height: size.height,
    }
}

fn shrunk(rect: Rect, by: f32) -> Rect {
    Rect {
        x: rect.x + by,
        y: rect.y + by,
        width: rect.width - 2.0 * by,
        height: rect.height - 2.0 * by,
    }
}

#[test]
fn a_dialog_is_no_wider_than_the_window_and_its_title_ends_with_an_ellipsis() {
    for size in SMALL {
        let mut context = Context::new();
        run(&mut context, size, |ui| {
            ui.dialog(
                "confirm",
                true,
                DialogOptions::new("Delete the file called quarterly-report-final.pdf?"),
                |_| (),
                |ui| {
                    ui.keyed("body", |ui| {
                        ui.label("This file will be removed permanently.");
                    });
                },
            );
        });
        let panel = bounds(&context, &["$dialog:confirm", "$panel"]);
        assert!(panel.width < 420.0, "{size:?}: {panel:?}");
        assert!(
            inside(panel, shrunk(window(size), 12.0)),
            "{size:?}: {panel:?}"
        );
        let title = bounds(&context, &["$dialog:confirm", "$panel", "$title"]);
        assert!(inside(title, panel), "{size:?}: {title:?} in {panel:?}");
        let drawn = texts(&context);
        assert!(
            drawn
                .iter()
                .any(|text| text.starts_with("Delete the") && text.ends_with('\u{2026}')),
            "{size:?}: {drawn:?}"
        );
    }
}

#[test]
fn a_dialog_keeps_its_width_in_a_window_with_room_for_it() {
    let mut context = Context::new();
    run(&mut context, Size::new(800.0, 600.0), |ui| {
        ui.dialog(
            "confirm",
            true,
            DialogOptions::new("Delete?"),
            |_| (),
            |ui| {
                ui.label("It cannot be undone.");
            },
        );
    });
    assert_eq!(
        bounds(&context, &["$dialog:confirm", "$panel"]).width,
        420.0
    );
}

fn split(ui: &mut Ui<'_>, share: f32) {
    ui.keyed("split", |ui| {
        ui.split(
            share,
            Axis::Horizontal,
            SplitOptions {
                min_first: 320.0,
                min_second: 240.0,
                ..SplitOptions::default()
            },
            |_| (),
            |ui| ui.keyed("a", |ui| ui.label("First")),
            |ui| ui.keyed("b", |ui| ui.label("Second")),
        );
    });
}

#[test]
fn a_split_too_small_for_its_minimums_lowers_them_in_proportion() {
    for size in SMALL {
        let mut context = Context::new();
        run(&mut context, size, |ui| split(ui, 0.5));
        let first = bounds(&context, &["split", "$first"]);
        let second = bounds(&context, &["split", "$second"]);
        assert!(inside(second, window(size)), "{size:?}: {second:?}");
        // 320 to 240, less the 6 px divider.
        let room = size.width - 6.0;
        assert!(
            (first.width - room * 320.0 / 560.0).abs() < 0.5,
            "{size:?}: {first:?}"
        );
        assert!(
            (second.width - room * 240.0 / 560.0).abs() < 0.5,
            "{size:?}: {second:?}"
        );
    }
}

#[test]
fn a_share_that_leaves_the_second_pane_short_of_its_minimum_yields_to_it() {
    let size = Size::new(800.0, 300.0);
    let mut context = Context::new();
    run(&mut context, size, |ui| split(ui, 0.9));
    let first = bounds(&context, &["split", "$first"]);
    let second = bounds(&context, &["split", "$second"]);
    assert_eq!(second.width, 240.0, "{second:?}");
    assert_eq!(first.width, 800.0 - 6.0 - 240.0, "{first:?}");
}

#[test]
fn a_split_with_room_keeps_its_share() {
    let mut context = Context::new();
    run(&mut context, Size::new(1000.0, 300.0), |ui| split(ui, 0.4));
    assert_eq!(bounds(&context, &["split", "$first"]).width, 400.0);
    assert_eq!(bounds(&context, &["split", "$second"]).width, 594.0);
}

/// A button and a label with a text too long for the 216 px box they are in,
/// with the given `text_overflow` or, with none, as `Button::new` and
/// `Label::new` make them.
fn narrow(ui: &mut Ui<'_>, overflow: Option<TextOverflow>) {
    let area = Style::default().width(Length::Px(216.0)).padding(12.0);
    ui.keyed("area", |ui| {
        ui.container(area, |ui| {
            ui.keyed("button", |ui| {
                ui.button(match overflow {
                    Some(overflow) => {
                        Button::new(LONG).style(Style::button().text_overflow(overflow))
                    }
                    None => Button::new(LONG),
                });
            });
            ui.keyed("label", |ui| {
                ui.label(match overflow {
                    Some(overflow) => {
                        Label::new(LONG).style(Style::default().text_overflow(overflow))
                    }
                    None => Label::new(LONG),
                });
            });
        });
    });
}

#[test]
fn a_button_and_a_label_too_long_for_their_box_end_with_an_ellipsis_inside_it() {
    for size in SMALL {
        let mut context = Context::new();
        run(&mut context, size, |ui| {
            narrow(ui, None);
        });
        let area = shrunk(bounds(&context, &["area"]), 12.0);
        for path in [["area", "button"], ["area", "label"]] {
            let node = bounds(&context, &path);
            assert!(
                inside(node, area),
                "{size:?} {path:?}: {node:?} in {area:?}"
            );
        }
        let drawn = texts(&context);
        assert_eq!(
            drawn
                .iter()
                .filter(|text| text.starts_with("A focusable") && text.ends_with('\u{2026}'))
                .count(),
            2,
            "{size:?}: {drawn:?}"
        );
    }
}

#[test]
fn clip_keeps_the_whole_line_as_wide_as_its_text() {
    let mut context = Context::new();
    run(&mut context, SMALL[0], |ui| {
        narrow(ui, Some(TextOverflow::Clip));
    });
    let area = bounds(&context, &["area"]);
    assert!(bounds(&context, &["area", "label"]).width > area.width);
    assert!(texts(&context).iter().filter(|text| *text == LONG).count() == 2);
}

#[test]
fn a_label_that_fits_is_as_wide_as_its_text() {
    let mut context = Context::new();
    run(&mut context, SMALL[0], |ui| {
        ui.keyed("label", |ui| ui.label("Short"));
    });
    // Five characters of the monospace measurer, which is 0.6 of the font
    // size, 16 px by default, a character.
    let label = bounds(&context, &["label"]);
    assert_eq!(label.width, 5.0 * 0.6 * 16.0, "{label:?}");
    assert_eq!(texts(&context), ["Short"]);
}

#[test]
fn a_split_fits_the_window_on_its_first_frame() {
    for size in SMALL {
        let mut context = Context::new();
        context.run(size, &mut MonospaceMeasurer, |ui| split(ui, 0.5));
        let second = bounds(&context, &["split", "$second"]);
        assert!(inside(second, window(size)), "{size:?}: {second:?}");
    }
}

/// In a column without a size of its own, only the minimums give the split a
/// width: 566 px with the divider, or the window's when that is less.
#[test]
fn a_split_lowered_for_a_small_window_grows_with_it() {
    for memo in [false, true] {
        let page = |ui: &mut Ui<'_>| {
            ui.keyed("page", |ui| {
                if memo {
                    ui.memo(&(), Style::default(), |ui| split(ui, 0.5));
                } else {
                    ui.column(Style::default(), |ui| split(ui, 0.5));
                }
            });
        };
        let mut context = Context::new();
        // Not even the divider fits a window that has no size yet.
        run(&mut context, Size::new(0.0, 300.0), page);
        for (window, wide) in [(320.0, 320.0), (400.0, 400.0), (800.0, 566.0)] {
            run(&mut context, Size::new(window, 300.0), page);
            let split = bounds(&context, &["page", "split"]);
            assert_eq!(split.width, wide, "in a memo: {memo}");
        }
    }
}

/// As a host may give that takes a frame of its own off the window.
#[test]
fn a_split_settles_in_a_window_of_less_than_no_width() {
    let mut context = Context::new();
    for _ in 0..3 {
        run(&mut context, Size::new(-10.0, 100.0), |ui| split(ui, 0.5));
    }
    assert!(!context.animating());
}

#[test]
fn a_text_with_line_breaks_is_drawn_whole() {
    let text = format!("{LONG}\n{LONG}");
    let mut context = Context::new();
    run(&mut context, SMALL[0], |ui| {
        ui.keyed("label", |ui| ui.label(text.as_str()));
    });
    assert_eq!(texts(&context), [text]);
}

#[test]
fn a_lowered_split_keeps_both_panes_inside_its_padding() {
    for axis in [Axis::Horizontal, Axis::Vertical] {
        let mut context = Context::new();
        let size = Size::new(320.0, 240.0);
        for _ in 0..3 {
            context.run(size, &mut MonospaceMeasurer, |ui| {
                ui.keyed("split", |ui| {
                    let options = SplitOptions {
                        min_first: 320.0,
                        min_second: 240.0,
                        style: Style::default().padding(10.0).grow(1.0),
                        ..SplitOptions::default()
                    };
                    ui.split(0.5, axis, options, |_| (), |_| (), |_| ());
                });
            });
        }
        let second = bounds(&context, &["split", "$second"]);
        assert!(second.x + second.width <= size.width - 10.0, "{second:?}");
        assert!(second.y + second.height <= size.height - 10.0, "{second:?}");
    }
}
