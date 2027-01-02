//! What a container scrolls fades at the edges that hide more of it.
use glassmere_core::{
    Action, Button, Context, Corners, Direction, Event, Key, Length, Modifiers, MonospaceMeasurer,
    NodeId, ScrollFade, ScrollState, Style, StyleSheet, Ui,
};
use glassmere_scene::{Color, GradientStop, Point, Primitive, Rect, Size};

const ROOM: Size = Size::new(200.0, 100.0);
const PAPER: Color = Color::rgb(20, 40, 60);

fn faded() -> Style {
    Style {
        width: Length::Px(ROOM.width),
        height: Length::Px(ROOM.height),
        padding: 0.0,
        gap: 0.0,
        ..Style::default()
    }
    .scroll_fade(ScrollFade::new(PAPER, 20.0))
}

/// `count` pieces under one another, or beside one another in a `row`.
fn run(context: &mut Context, view: Style, (count, piece): (usize, Size), row: bool) {
    context.run(
        Size::new(300.0, 200.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_, ()>| {
            ui.keyed("view", |ui| {
                ui.scroll(view, |ui| {
                    let all = Style::default().gap(0.0);
                    let pieces = |ui: &mut Ui<'_, ()>| {
                        for index in 0..count {
                            let style = Style::button()
                                .width(Length::Px(piece.width))
                                .height(Length::Px(piece.height));
                            ui.keyed(index.to_string(), |ui| {
                                ui.button(Button::new("piece").style(style));
                            });
                        }
                    };
                    if row {
                        ui.row(all, pieces);
                    } else {
                        ui.column(all, pieces);
                    }
                });
            });
        },
    );
}

/// Ten pieces of 40 in 100: up to 300 are hidden.
const TALL: (usize, Size) = (10, Size::new(200.0, 40.0));

fn tall(view: Style) -> Context {
    let mut context = Context::new();
    run(&mut context, view, TALL, false);
    context
}

fn scroll_to(context: &mut Context, style: &Style, offset: f32) {
    let id = view(context);
    assert!(context.action(id, Action::ScrollTo(offset)));
    run(context, style.clone(), TALL, false);
}

fn view(context: &Context) -> NodeId {
    context.find(&["view"]).unwrap()
}

fn scroll(context: &Context) -> ScrollState {
    context.node(view(context)).unwrap().scroll.unwrap()
}

type Ramp = (Rect, f32, Point, Point, Vec<GradientStop>);

fn ramps(context: &Context) -> Vec<Ramp> {
    let scene = context.scene();
    let ramps = scene.primitives.iter().filter_map(|primitive| {
        let Primitive::Gradient {
            rect,
            radius,
            from,
            to,
            stops,
            radial: false,
        } = primitive
        else {
            return None;
        };
        Some((*rect, *radius, *from, *to, stops.clone()))
    });
    ramps.collect()
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

#[test]
fn only_an_edge_that_hides_more_fades() {
    let mut context = tall(faded());
    let bottom = (at(0.0, 0.8), at(0.0, 1.0));
    let top = (at(0.0, 1.0 - 0.8), at(0.0, 0.0));
    let ends = |context: &Context| -> Vec<(Point, Point)> {
        let ramps = ramps(context).into_iter();
        ramps.map(|(_, _, from, to, _)| (from, to)).collect()
    };
    assert_eq!(scroll(&context).maximum, 300.0);
    assert_eq!(ends(&context), [bottom]);
    scroll_to(&mut context, &faded(), 150.0);
    assert_eq!(ends(&context), [top, bottom]);
    scroll_to(&mut context, &faded(), 300.0);
    assert_eq!(ends(&context), [top]);
}

#[test]
fn it_lies_over_the_content_in_the_colour_and_under_the_scrollbar() {
    let context = tall(faded());
    let (rect, _, _, _, stops) = ramps(&context).remove(0);
    assert_eq!((rect.width, rect.height), (ROOM.width, ROOM.height));
    let Color(red, green, blue, _) = PAPER;
    let inks = stops.iter().map(|stop| stop.color);
    assert!(
        inks.clone()
            .all(|ink| (ink.0, ink.1, ink.2) == (red, green, blue))
    );
    let strength: Vec<u8> = inks.map(|ink| ink.3).collect();
    assert_eq!((strength[0], strength[strength.len() - 1]), (0, 255));
    assert!(strength.is_sorted(), "{strength:?}");
    let scene = context.scene();
    let ramp = |p: &Primitive| matches!(p, Primitive::Gradient { .. });
    let ramp = scene.primitives.iter().position(ramp).unwrap();
    let words = |p: &Primitive| matches!(p, Primitive::Text { .. } | Primitive::StyledText { .. });
    assert!(scene.primitives.iter().rposition(words).unwrap() < ramp);
    let bar = context.theme().scrollbar;
    let bar = |p: &Primitive| matches!(p, Primitive::Quad { color, .. } if *color == bar);
    assert!(scene.primitives.iter().rposition(bar).unwrap() > ramp);
}

#[test]
fn it_goes_with_the_last_pixels_instead_of_at_once() {
    let mut context = tall(faded());
    let mut before = 256;
    for left in [20.0, 10.0, 6.0, 3.0, 1.0] {
        scroll_to(&mut context, &faded(), 300.0 - left);
        let strongest = |ramp: &Ramp| ramp.4.iter().map(|stop| stop.color.3).max().unwrap();
        let bottom = ramps(&context).pop().unwrap();
        let strength = i32::from(strongest(&bottom));
        // Whole while half of its length is still hidden.
        assert_eq!(strength == 255, left >= 10.0, "{left} left: {strength}");
        assert!(strength < before || left >= 10.0, "{left} left: {strength}");
        before = strength;
    }
}

#[test]
fn nothing_fades_where_nothing_is_hidden_or_asked_for() {
    let mut context = Context::new();
    run(&mut context, faded(), (2, TALL.1), false);
    assert_eq!(scroll(&context).maximum, 0.0);
    assert!(ramps(&context).is_empty());
    for length in [0.0, -5.0, f32::NAN] {
        let style = faded().scroll_fade(ScrollFade::new(PAPER, length));
        assert!(ramps(&tall(style)).is_empty(), "{length}");
    }
    let plain = Style {
        scroll_fade: None,
        ..faded()
    };
    assert!(ramps(&tall(plain)).is_empty());
}

#[test]
fn it_is_at_most_half_of_the_view() {
    let style = faded().scroll_fade(ScrollFade::new(PAPER, 400.0));
    let mut context = tall(style.clone());
    scroll_to(&mut context, &style, 150.0);
    let ends: Vec<(Point, Point)> = ramps(&context).iter().map(|r| (r.2, r.3)).collect();
    assert_eq!(
        ends,
        [(at(0.0, 0.5), at(0.0, 0.0)), (at(0.0, 0.5), at(0.0, 1.0))]
    );
}

#[test]
fn sideways_it_follows_the_direction() {
    let sideways = |direction| {
        let mut context = Context::new();
        let style = faded().direction(direction);
        run(&mut context, style, (10, Size::new(60.0, 40.0)), true);
        assert!(scroll(&context).maximum_x > 0.0);
        ramps(&context)
    };
    // At the start the end is hidden: on the right, and the left the other
    // way round.
    for (direction, edge) in [(Direction::Ltr, 1.0), (Direction::Rtl, 0.0)] {
        let ramps = sideways(direction);
        assert_eq!(ramps.len(), 1, "{direction:?}");
        assert_eq!(ramps[0].3, at(edge, 0.0), "{direction:?}");
    }
}

#[test]
fn the_corners_hold_it_in() {
    let context = tall(faded().radius(12.0).border(2.0));
    let (rect, radius, ..) = ramps(&context).remove(0);
    assert_eq!((rect.width, rect.height), (196.0, 96.0));
    assert_eq!(radius, 10.0);
    // Corners that differ need a path.
    let context = tall(faded().radius_corners(Corners::bottom(12.0)));
    assert!(ramps(&context).is_empty());
    let paths = context.scene().primitives.iter();
    assert_eq!(
        paths
            .filter(|p| matches!(p, Primitive::Path { .. }))
            .count(),
        1
    );
}

#[test]
fn a_click_goes_through_it() {
    let mut context = tall(faded());
    let under = Point { x: 20.0, y: 95.0 };
    let hit = context.hit_test(under).unwrap();
    assert_ne!(hit, view(&context), "the piece under the fade is hit");
    context.event(Event::pointer_moved(under));
    assert_eq!(context.hovered(), Some(hit));
}

#[test]
fn what_gets_the_focus_stops_clear_of_it() {
    let mut context = tall(faded());
    for index in 0..10 {
        context.event(Event::KeyDown {
            key: Key::Tab,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        run(&mut context, faded(), TALL, false);
        let id = context.focused().unwrap();
        let (view, bounds) = (view(&context), context.node(id).unwrap().bounds);
        if id == view {
            continue;
        }
        let around = context.node(view).unwrap().bounds;
        let scroll = scroll(&context);
        let (above, below) = (
            bounds.y - around.y,
            around.y + around.height - bounds.y - bounds.height,
        );
        assert!(above >= 20.0 || scroll.offset == 0.0, "{index}: {above}");
        assert!(
            below >= 20.0 || scroll.offset == scroll.maximum,
            "{index}: {below}"
        );
    }
    assert!(scroll(&context).offset > 0.0);
}

#[test]
fn scroll_fade_is_a_field_a_setter_and_a_stylesheet_property() {
    assert!(Style::default().scroll_fade.is_none());
    let fade = ScrollFade::new(PAPER, 24.0);
    let set = Style::default().scroll_fade(fade);
    let mut style = Style::default();
    style.set_property("scroll-fade", "24 #14283c").unwrap();
    assert_eq!(style.scroll_fade, set.scroll_fade);
    assert!(Style::is_property("scroll-fade"));
    for wrong in ["24", "#14283c", "24 paper", "24 #14283c 3"] {
        assert!(style.set_property("scroll-fade", wrong).is_err(), "{wrong}");
    }
    style.set_property("scroll-fade", "none").unwrap();
    assert!(style.scroll_fade.is_none());
    let sheet = StyleSheet::parse("class list { scroll-fade: 24 #14283c }").unwrap();
    assert_eq!(sheet.class("list").unwrap().scroll_fade, set.scroll_fade);
}
