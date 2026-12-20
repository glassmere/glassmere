//! A radius for each corner: `Style::radius_corners` and how the kernel paints it.
use glassmere_core::{
    Button, Context, Corners, Event, Gradient, Length, MonospaceMeasurer, Paint, Shadow, Style,
    StyleSheet,
};
use glassmere_scene::{Brush, Color, Point, Primitive, Rect, Size};

const CARD: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 80.0,
    height: 40.0,
};

fn card() -> Style {
    Style::default()
        .width(Length::Px(CARD.width))
        .height(Length::Px(CARD.height))
}

fn scene(style: Style) -> Vec<Primitive> {
    let mut context = Context::new();
    context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("card", |ui| ui.container(style.clone(), |_| {}));
    });
    context.scene().primitives.clone()
}

fn corners_of(primitives: &[Primitive], color: Color) -> Result<Corners, f32> {
    primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::RoundedQuad {
                color: found,
                corners,
                ..
            } if *found == color => Some(Ok(*corners)),
            Primitive::Quad {
                color: found,
                radius,
                ..
            } if *found == color => Some(Err(*radius)),
            _ => None,
        })
        .expect("the fill")
}

#[test]
fn corners_that_differ_are_a_rounded_quad_and_equal_ones_a_plain_quad() {
    let fill = Color::rgb(10, 20, 30);
    let top = scene(card().background(fill).radius_corners(Corners::top(8.0)));
    assert_eq!(corners_of(&top, fill), Ok(Corners::top(8.0)));
    let same = scene(card().background(fill).radius_corners(Corners::all(5.0)));
    assert_eq!(
        corners_of(&same, fill),
        Err(5.0),
        "an old renderer is enough"
    );
    let plain = scene(card().background(fill).radius(5.0));
    assert_eq!(corners_of(&plain, fill), Err(5.0));
}

#[test]
fn radius_corners_replace_radius() {
    let fill = Color::rgb(10, 20, 30);
    let style = card()
        .background(fill)
        .radius(3.0)
        .radius_corners(Corners::bottom(6.0));
    assert_eq!(corners_of(&scene(style), fill), Ok(Corners::bottom(6.0)));
}

#[test]
fn a_border_follows_the_corners_and_a_square_box_stays_four_bars() {
    let border = Color::rgb(200, 0, 0);
    let strokes = |style: Style| {
        scene(style.border(2.0).border_color(border))
            .into_iter()
            .filter(|primitive| {
                matches!(
                    primitive,
                    Primitive::Path {
                        stroke: Some(_),
                        ..
                    }
                )
            })
            .count()
    };
    assert_eq!(strokes(card().radius_corners(Corners::top(8.0))), 1);
    assert_eq!(strokes(card().radius_corners(Corners::ZERO)), 0);
    assert_eq!(strokes(card()), 0);
}

#[test]
fn a_gradient_is_a_filled_path_where_the_corners_differ() {
    let (red, blue) = (Color::rgb(255, 0, 0), Color::rgb(0, 0, 255));
    let gradient = Gradient::down(red, blue);
    let uniform = scene(
        card()
            .radius_corners(Corners::all(4.0))
            .gradient(gradient.clone()),
    );
    assert!(uniform.iter().any(
        |primitive| matches!(primitive, Primitive::Gradient { radius, .. } if *radius == 4.0)
    ));
    let top = scene(card().radius_corners(Corners::top(4.0)).gradient(gradient));
    assert!(!top.iter().any(|p| matches!(p, Primitive::Gradient { .. })));
    let path = top
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Path {
                path,
                fill: Some(fill),
                ..
            } => Some((path, fill)),
            _ => None,
        })
        .expect("the gradient as a path");
    assert_eq!(path.0.bounds(), CARD);
    let Brush::Linear { from, to, stops } = &path.1.brush else {
        panic!("a linear ramp");
    };
    assert_eq!(
        (*from, *to),
        (Point { x: 0.0, y: 0.0 }, Point { x: 0.0, y: 1.0 })
    );
    assert_eq!(stops.len(), 2);
}

#[test]
fn a_shadow_is_rounded_by_the_smallest_corner() {
    let shadow = Shadow::lift(Color(0, 0, 0, 128), 8.0, 4.0);
    let radius_of = |corners: Corners| {
        let primitives = scene(card().radius_corners(corners).shadow(shadow));
        primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Shadow { radius, .. } => Some(*radius),
                _ => None,
            })
            .expect("the shadow")
    };
    assert_eq!(radius_of(Corners::top(8.0)), 0.0);
    assert_eq!(radius_of(Corners::new(9.0, 6.0, 8.0, 7.0)), 6.0);
    assert_eq!(radius_of(Corners::all(8.0)), 8.0);
}

#[test]
fn a_state_radius_replaces_all_four_corners() {
    let fill = Color::rgb(10, 20, 30);
    let style = Style::button()
        .background(fill)
        .radius_corners(Corners::top(8.0))
        .on_hover(Paint {
            // A button's own fill is shaded under the pointer: keep it to find it.
            background: Some(fill),
            radius: Some(3.0),
            ..Paint::default()
        });
    let mut context = Context::new();
    let frame = |context: &mut Context| {
        context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("go", |ui| {
                ui.button(Button::new("Go").style(style.clone()));
            });
        });
        context.scene().primitives.clone()
    };
    assert_eq!(
        corners_of(&frame(&mut context), fill),
        Ok(Corners::top(8.0))
    );
    let bounds = context.node(context.find(&["go"]).unwrap()).unwrap().bounds;
    context.event(Event::pointer_moved(Point {
        x: bounds.x + 3.0,
        y: bounds.y + 3.0,
    }));
    assert_eq!(corners_of(&frame(&mut context), fill), Err(3.0));
}

#[test]
fn a_stylesheet_reads_one_to_four_radii_and_one_corner_at_a_time() {
    let read = |value: &str| {
        let mut style = Style::default();
        style.set_property("radius", value).map(|()| style)
    };
    let corners = |value: &str| read(value).unwrap().radius_corners.map(|boxed| *boxed);
    assert_eq!(read("4").unwrap().radius, 4.0);
    assert_eq!(corners("4"), None, "one number is the plain radius");
    assert_eq!(corners("8 0"), Some(Corners::new(8.0, 0.0, 8.0, 0.0)));
    assert_eq!(corners("8 4 0"), Some(Corners::new(8.0, 4.0, 0.0, 4.0)));
    assert_eq!(corners("8 8 0 0"), Some(Corners::top(8.0)));
    for name in [
        "radius",
        "radius-top-left",
        "radius-top-right",
        "radius-bottom-right",
        "radius-bottom-left",
    ] {
        assert!(Style::is_property(name), "{name}");
    }
    assert!(!Style::is_property("radius-top"));
    assert!(read("1 2 3 4 5").is_err());
    assert!(read("1 x").is_err());

    let mut style = Style::default().radius(5.0);
    style.set_property("radius-bottom-right", "0").unwrap();
    assert_eq!(
        style.radius_corners.as_deref().copied(),
        Some(Corners::new(5.0, 5.0, 0.0, 5.0)),
        "the other corners keep the radius"
    );
    // A plain radius after them sets all four again.
    style.set_property("radius", "2").unwrap();
    assert_eq!((style.radius, style.radius_corners), (2.0, None));

    let sheet = StyleSheet::parse("class header {\n  radius: 10 10 0 0\n}").unwrap();
    let header = sheet.class("header").unwrap();
    assert_eq!(header.radius_corners.as_deref(), Some(&Corners::top(10.0)));
}
