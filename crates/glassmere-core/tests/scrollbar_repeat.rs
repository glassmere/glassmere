mod support;

use glassmere_core::{Button, DialogOptions, Event, Label, Length, Style, Ui};
use glassmere_scene::{Point, Size};
use glassmere_widgets::UiWidgets;
use std::time::Duration;
use support::{Driven, act, center, on};

const ROOT: Size = Size::new(600.0, 400.0);

fn sized(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

/// A 300 by 200 view over content 1000 px tall and 900 px wide.
fn view(_: &(), ui: &mut Ui<'_, glassmere_core::app::Action<()>>) {
    ui.keyed("view", |ui| {
        ui.scroll(sized(300.0, 200.0), |ui| {
            ui.keyed("content", |ui| {
                ui.label(Label::new("").style(sized(900.0, 1000.0)));
            });
        });
    });
}

fn driven() -> Driven<()> {
    Driven::new(ROOT, (), view)
}

fn offsets(driven: &Driven<()>) -> (f32, f32) {
    let id = driven.context.find(&["view"]).unwrap();
    let scroll = driven.context.node(id).unwrap().scroll.unwrap();
    (scroll.offset_x, scroll.offset)
}

fn at(driven: &mut Driven<()>, milliseconds: u64) {
    driven.context.set_now(Duration::from_millis(milliseconds));
    driven.frame();
}

fn press<S>(driven: &mut Driven<S>, point: Point) {
    driven.context.event(Event::pointer_moved(point));
    driven.context.event(Event::pointer_down());
    driven.frame();
}

/// On the vertical track below the 40 px thumb.
const BELOW: Point = Point { x: 297.0, y: 190.0 };
/// On the horizontal track after the 100 px thumb.
const BESIDE: Point = Point { x: 250.0, y: 198.0 };

#[test]
fn a_press_on_a_track_pages_once_and_repeats_after_the_delay() {
    let mut driven = driven();
    at(&mut driven, 1000);
    press(&mut driven, BELOW);
    assert_eq!(offsets(&driven), (0.0, 200.0), "paged once on the press");
    assert_eq!(
        driven.context.next_wake(),
        Some(Duration::from_millis(1400))
    );

    at(&mut driven, 1399);
    assert_eq!(offsets(&driven).1, 200.0, "nothing before the delay");
    at(&mut driven, 1400);
    assert_eq!(offsets(&driven).1, 400.0);
    assert_eq!(
        driven.context.next_wake(),
        Some(Duration::from_millis(1450))
    );
    at(&mut driven, 1449);
    assert_eq!(offsets(&driven).1, 400.0);
    at(&mut driven, 1450);
    assert_eq!(offsets(&driven).1, 600.0, "then at a steady interval");
}

#[test]
fn a_repeating_track_press_stops_when_the_thumb_reaches_the_pointer() {
    let mut driven = driven();
    at(&mut driven, 0);
    press(&mut driven, BELOW);
    for step in 0..10 {
        at(&mut driven, 400 + step * 50);
    }
    // At 800 the thumb covers the pointer; no page goes past it.
    assert_eq!(offsets(&driven).1, 800.0);
    assert_eq!(driven.context.next_wake(), None);
}

#[test]
fn a_repeating_track_press_stops_at_the_thumb_before_the_end_of_the_content() {
    // The press is half way down the track, where the thumb gets before the
    // content has run out: two pages put it over the pointer, of the four
    // there are.
    let mut driven = driven();
    at(&mut driven, 0);
    press(&mut driven, Point { x: 297.0, y: 100.0 });
    assert_eq!(offsets(&driven).1, 200.0);
    at(&mut driven, 400);
    assert_eq!(offsets(&driven).1, 400.0, "the second page");
    at(&mut driven, 450);
    at(&mut driven, 5000);
    assert_eq!(offsets(&driven).1, 400.0, "the thumb has the pointer");
    assert_eq!(driven.context.next_wake(), None);

    // The same sideways, where one page puts the thumb over the pointer.
    let mut driven = self::driven();
    at(&mut driven, 0);
    press(&mut driven, Point { x: 140.0, y: 198.0 });
    assert_eq!(offsets(&driven).0, 300.0);
    at(&mut driven, 400);
    at(&mut driven, 5000);
    assert_eq!(offsets(&driven).0, 300.0, "the thumb has the pointer");
    assert_eq!(driven.context.next_wake(), None);
}
#[test]
fn a_repeating_track_press_stops_on_release_and_when_the_pointer_leaves() {
    let mut driven = driven();
    at(&mut driven, 0);
    press(&mut driven, BELOW);
    driven.context.event(Event::pointer_up());
    assert_eq!(driven.context.next_wake(), None);
    at(&mut driven, 5000);
    assert_eq!(offsets(&driven).1, 200.0);

    let mut driven = self::driven();
    at(&mut driven, 0);
    press(&mut driven, BELOW);
    driven
        .context
        .event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
    assert_eq!(driven.context.next_wake(), None);
    at(&mut driven, 5000);
    assert_eq!(offsets(&driven).1, 200.0);
}

#[test]
fn a_sideways_track_press_repeats_too() {
    let mut driven = driven();
    at(&mut driven, 0);
    press(&mut driven, BESIDE);
    assert_eq!(offsets(&driven), (300.0, 0.0));
    at(&mut driven, 400);
    // The thumb, 100 px long at 100, now covers the pointer at 250.
    assert_eq!(offsets(&driven), (600.0, 0.0), "the second page");
    assert_eq!(driven.context.next_wake(), Some(Duration::from_millis(450)));
    at(&mut driven, 450);
    assert_eq!(offsets(&driven).0, 600.0, "and the thumb has the pointer");
}

#[test]
fn dragging_the_thumb_does_not_repeat() {
    let mut driven = driven();
    at(&mut driven, 0);
    press(&mut driven, Point { x: 297.0, y: 10.0 });
    assert_eq!(driven.context.next_wake(), None);
    driven
        .context
        .event(Event::pointer_moved(Point { x: 297.0, y: 50.0 }));
    driven.frame();
    let dragged = offsets(&driven);
    assert!(dragged.1 > 0.0);
    at(&mut driven, 5000);
    assert_eq!(offsets(&driven), dragged);
}

/// The thumb went on following the pointer, and the track went on paging.
#[test]
fn a_modal_dialog_that_opens_lets_go_of_a_scrollbar_beneath_it() {
    for (on, point) in [
        ("thumb", Point { x: 297.0, y: 10.0 }),
        ("track", Point { x: 297.0, y: 190.0 }),
    ] {
        let mut driven = Driven::new(ROOT, false, |open: &bool, ui| {
            ui.keyed("view", |ui| {
                ui.scroll(sized(300.0, 200.0), |ui| {
                    ui.label(Label::new("").style(sized(280.0, 1000.0)));
                });
            });
            ui.dialog(
                "ask",
                *open,
                DialogOptions::default(),
                |_| act(|_| {}),
                |ui| ui.label("Really?"),
            );
        });
        driven.context.event(Event::pointer_moved(point));
        driven.context.event(Event::pointer_down());
        driven.frame();
        *driven.state_mut() = true;
        driven.frame();
        let id = driven.context.find(&["view"]).unwrap();
        let offset =
            |driven: &Driven<bool>| driven.context.node(id).unwrap().scroll.unwrap().offset;
        let before = offset(&driven);
        driven.context.set_now(Duration::from_millis(400));
        driven.frame();
        let down = Point { y: 195.0, ..point };
        driven.context.event(Event::pointer_moved(down));
        driven.frame();
        assert_eq!(offset(&driven), before, "the {on}");
    }
}

#[test]
fn a_thumb_over_long_content_stays_long_enough_to_take_and_drags_end_to_end() {
    // 200 px of 100 000: in proportion the thumb would be under a pixel.
    let mut driven = Driven::new(ROOT, (), |_: &(), ui| {
        ui.keyed("view", |ui| {
            ui.scroll(sized(300.0, 200.0), |ui| {
                ui.label(Label::new("").style(sized(280.0, 100_000.0)));
            });
        });
    });
    at(&mut driven, 0);
    // 30 px down the track is still on the thumb: a press takes it.
    press(&mut driven, Point { x: 297.0, y: 30.0 });
    assert_eq!(offsets(&driven).1, 0.0, "taken, not paged");
    assert_eq!(driven.context.next_wake(), None);
    // Half way along the room the thumb has is half way down the content.
    let id = driven.context.find(&["view"]).unwrap();
    let maximum = driven.context.node(id).unwrap().scroll.unwrap().maximum;
    let room = 196.0 - 32.0;
    driven.context.event(Event::pointer_moved(Point {
        x: 297.0,
        y: 30.0 + room / 2.0,
    }));
    driven.frame();
    assert!((offsets(&driven).1 - maximum / 2.0).abs() < 1.0);
    driven
        .context
        .event(Event::pointer_moved(Point { x: 297.0, y: 400.0 }));
    driven.frame();
    assert_eq!(
        offsets(&driven).1,
        maximum,
        "the end of the track is the end"
    );
}

/// The release may go to another window, as to one that takes the pointer.
#[test]
fn a_click_is_a_click_after_a_thumb_whose_release_never_came() {
    let mut driven = Driven::new(ROOT, 0, |_: &u32, ui| {
        ui.keyed("view", |ui| {
            ui.scroll(sized(300.0, 200.0), |ui| {
                ui.label(Label::new("").style(sized(900.0, 1000.0)));
            });
        });
        ui.keyed("save", |ui| {
            ui.button(Button::new("Save").on_click(act(|clicks: &mut u32| *clicks += 1)));
        });
    });
    // On the thumb, which is at the top.
    press(&mut driven, Point { x: 297.0, y: 5.0 });
    let save = center(&driven.context, &["save"]);
    press(&mut driven, save);
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert_eq!(*driven.state(), 1);
    assert_eq!(driven.context.captured(), None);
}

#[test]
fn a_slider_whose_release_never_came_is_let_go_of_by_a_click_on_a_scrollbar() {
    let mut driven = Driven::new(ROOT, 50.0, |volume: &f64, ui| {
        ui.keyed("view", |ui| {
            ui.scroll(sized(300.0, 200.0), |ui| {
                ui.label(Label::new("").style(sized(200.0, 1000.0)));
            });
        });
        ui.keyed("volume", |ui| {
            let set = on(|volume: &mut f64, value| *volume = value);
            ui.slider("Volume", *volume, 0.0..=100.0, 1.0, set);
        });
    });
    let middle = center(&driven.context, &["volume"]);
    press(&mut driven, middle);
    // The thumb is at the top. Until this press the slider followed.
    press(&mut driven, Point { x: 297.0, y: 5.0 });
    let left = *driven.state();
    driven.context.event(Event::pointer_up());
    driven.context.event(Event::pointer_moved(Point {
        x: middle.x + 20.0,
        ..middle
    }));
    driven.frame();
    assert_eq!(*driven.state(), left);
    assert_eq!(driven.context.captured(), None);
}
