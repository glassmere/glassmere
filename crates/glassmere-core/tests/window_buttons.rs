//! The caption buttons of a window the application draws the frame of, at the
//! system's size and at one of its own.
mod support;

use glassmere_core::{
    Context, Event, Length, MonospaceMeasurer, Paint, Role, Style, Ui, WindowButtons, WindowInfo,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Size};
use support::labelled;

fn buttons(sized: Option<WindowButtons>) -> Context {
    let mut context = Context::new();
    declare(&mut context, sized);
    context
}

fn declare(context: &mut Context, sized: Option<WindowButtons>) {
    context.run(
        Size::new(500.0, 200.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_, ()>| {
            ui.keyed("bar", |ui| {
                ui.title_bar(
                    Style::default()
                        .width(Length::Percent(1.0))
                        .height(Length::Px(44.0))
                        .gap(0.0),
                    |ui| match &sized {
                        Some(sized) => ui.window_buttons_with(*sized, |_| ()),
                        None => ui.window_buttons(|_| ()),
                    },
                );
            });
        },
    );
}

fn button(context: &Context, label: &str) -> Rect {
    labelled(context, Role::Button, label)
}

#[test]
fn the_buttons_are_the_systems_size_unless_told_otherwise() {
    let context = buttons(None);
    for label in ["Minimize", "Maximize", "Close"] {
        let rect = button(&context, label);
        assert_eq!((rect.width, rect.height), (46.0, 30.0), "{label}");
    }
}

#[test]
fn a_button_can_fill_the_title_bar_and_be_as_wide_as_asked() {
    let context = buttons(Some(
        WindowButtons::new()
            .width(52.0)
            .height(Length::Percent(1.0)),
    ));
    let bar = context
        .node(context.find(&["bar"]).unwrap())
        .unwrap()
        .bounds;
    for label in ["Minimize", "Maximize", "Close"] {
        let rect = button(&context, label);
        assert_eq!((rect.width, rect.height), (52.0, 44.0), "{label}");
        assert_eq!(rect.y, bar.y, "{label} reaches the top of the bar");
    }
    // Side by side, nothing between them, the close button last.
    let (minimize, maximize, close) = (
        button(&context, "Minimize"),
        button(&context, "Maximize"),
        button(&context, "Close"),
    );
    assert_eq!(maximize.x, minimize.x + minimize.width);
    assert_eq!(close.x, maximize.x + maximize.width);
}

#[test]
fn a_taller_fixed_height_is_taken_as_it_is() {
    let context = buttons(Some(WindowButtons::new().height(Length::Px(38.0))));
    assert_eq!(button(&context, "Close").height, 38.0);
    assert_eq!(button(&context, "Close").width, 46.0);
}

/// The glyphs of the buttons that are drawn inside `rect`: how many paths, and
/// the box they cover together.
fn glyph_in(context: &Context, rect: Rect) -> (usize, Rect) {
    let mut count = 0;
    let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for primitive in &context.scene().primitives {
        if let Primitive::Path { path, .. } = primitive {
            let bounds = path.bounds();
            if bounds.x >= rect.x
                && bounds.y >= rect.y
                && bounds.x + bounds.width <= rect.x + rect.width
                && bounds.y + bounds.height <= rect.y + rect.height
            {
                count += 1;
                left = left.min(bounds.x);
                top = top.min(bounds.y);
                right = right.max(bounds.x + bounds.width);
                bottom = bottom.max(bounds.y + bounds.height);
            }
        }
    }
    (
        count,
        Rect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        },
    )
}

#[test]
fn the_glyphs_are_drawn_as_paths_in_the_middle_of_each_button_and_never_typed() {
    let mut context = buttons(None);
    let no_text = |context: &Context| {
        !context.scene().primitives.iter().any(|primitive| {
            matches!(
                primitive,
                Primitive::Text { .. } | Primitive::StyledText { .. }
            )
        })
    };
    assert!(no_text(&context), "no font is asked for a glyph");
    for (label, paths) in [("Minimize", 1), ("Maximize", 1), ("Close", 2)] {
        let rect = button(&context, label);
        let (count, glyph) = glyph_in(&context, rect);
        assert_eq!(count, paths, "{label}");
        // The paths run along the middle of a one pixel line.
        assert!((9.0..=10.0).contains(&glyph.width), "{label} is 10 wide");
        let (dx, dy) = (
            glyph.x + glyph.width / 2.0 - (rect.x + rect.width / 2.0),
            glyph.y + glyph.height / 2.0 - (rect.y + rect.height / 2.0),
        );
        assert!(dx.abs() <= 1.0 && dy.abs() <= 1.0, "{label} is centred");
    }
    // The middle one is two squares once the window is maximized.
    context.set_window_info(WindowInfo {
        maximized: true,
        focused: true,
    });
    context.run(
        Size::new(500.0, 200.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_, ()>| {
            ui.title_bar(Style::default().width(Length::Percent(1.0)), |ui| {
                ui.window_buttons(|_| ());
            });
        },
    );
    assert!(no_text(&context));
    let (count, glyph) = glyph_in(&context, button(&context, "Restore"));
    assert_eq!(count, 2);
    assert!((9.0..=10.0).contains(&glyph.width));
}

/// The fill of the button at `rect` and the colour of its glyph, in the scene.
fn colours(context: &Context, rect: Rect) -> (Option<Color>, Color) {
    let fill = context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Quad {
                rect: quad, color, ..
            } if *quad == rect => Some(*color),
            _ => None,
        });
    let glyph = context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Path {
                path,
                stroke: Some(stroke),
                ..
            } if path.bounds().x >= rect.x && path.bounds().x < rect.x + rect.width => {
                Some(stroke.color)
            }
            _ => None,
        });
    (fill, glyph.expect("a glyph"))
}

/// The colours of the button `label` at rest, under the pointer and held.
fn states(sized: WindowButtons, label: &str) -> [(Option<Color>, Color); 3] {
    let mut context = buttons(Some(sized));
    let rect = button(&context, label);
    let centre = Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    };
    let rest = colours(&context, rect);
    // The host reports the system's caption hover as a pointer move too.
    let mut after = |event| {
        context.event(event);
        declare(&mut context, Some(sized));
        colours(&context, rect)
    };
    let hover = after(Event::pointer_moved(centre));
    let held = after(Event::pointer_down());
    [rest, hover, held]
}

const BLUE: Color = Color::rgb(0, 0, 200);
const GREEN: Color = Color::rgb(0, 200, 0);
const GOLD: Color = Color::rgb(200, 160, 0);

#[test]
fn paints_colour_the_buttons_and_leave_the_rest_as_it_was() {
    let plain = states(WindowButtons::new(), "Minimize");
    let plain_close = states(WindowButtons::new(), "Close");
    let painted = WindowButtons::new()
        .normal(Paint::foreground(GOLD))
        .hover(Paint::background(BLUE))
        .pressed(Paint::background(GREEN))
        .close_hover(Paint::background(GREEN))
        .close_pressed(Paint::foreground(BLUE));
    for label in ["Minimize", "Maximize"] {
        let [rest, hover, held] = states(painted, label);
        assert_eq!(rest, (None, GOLD), "{label}");
        assert_eq!(hover, (Some(BLUE), GOLD), "{label}");
        assert_eq!(held, (Some(GREEN), GOLD), "{label}");
    }
    let [rest, hover, held] = states(painted, "Close");
    assert_eq!(rest, (None, GOLD));
    assert_eq!(hover, (Some(GREEN), Color::WHITE), "white stays");
    assert_eq!(held, (plain_close[2].0, BLUE), "the red stays");
    // What no paint names is as before.
    let [_, hover, held] = states(
        WindowButtons::new().normal(Paint::background(GOLD)),
        "Minimize",
    );
    assert_eq!((hover, held), (plain[1], plain[2]));
}
