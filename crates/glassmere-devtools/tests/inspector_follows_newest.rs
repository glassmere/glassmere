//! Pins that the Events and Frames lists of the inspector follow the newest record after the user
//! has scrolled away from it, also once the recorder is full and its count no longer changes.
mod support;

use glassmere_core::{Context, Event, MonospaceMeasurer, Style};
use glassmere_devtools::{Inspector, InspectorModel, Recorder, Tab};
use glassmere_scene::{Point, Size};
use std::time::Duration;
use support::Shown;

const TARGET: Size = Size::new(400.0, 300.0);
/// More rows than the list shows at once.
const CAPACITY: usize = 40;

fn declare(context: &mut Context, recorder: &mut Recorder) {
    let stats = context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| ui.label("Hello"));
        });
    });
    recorder.frame(
        stats,
        Duration::from_micros(500),
        Duration::from_micros(900),
    );
}

fn model(context: &Context, recorder: &Recorder) -> InspectorModel {
    let mut model = InspectorModel::capture(context, "Target", TARGET, recorder);
    model.viewport = support::VIEWPORT;
    model
}

/// Two frames: the list is revealed once its node exists, which is the second.
fn settle(shown: &mut Shown) {
    shown.frame();
    shown.frame();
}

/// The path of a list and of what is in it: the Frames list is in the body of its tab.
fn path<'a>(list: &'a str, item: Option<&'a str>) -> Vec<&'a str> {
    let mut path = vec!["inspector", "tabs", "$panel"];
    if list == "frames" {
        path.push("frames-tab");
    }
    path.push(list);
    path.extend(item);
    path
}

fn scroll_to_the_start(shown: &mut Shown, list: &str) {
    let list = shown.context.find(&path(list, None)).unwrap();
    let bounds = shown.context.node(list).unwrap().bounds;
    shown.context.event(Event::pointer_moved(Point {
        x: bounds.x + 20.0,
        y: bounds.y + 20.0,
    }));
    shown.context.event(Event::scroll(0.0, -100_000.0));
    shown.frame();
}

fn shows(shown: &Shown, list: &str, number: u64) -> bool {
    let item = format!("item-{number}");
    shown.context.find(&path(list, Some(&item))).is_some()
}

/// A recorder that holds `CAPACITY` events keeps holding that many while it is given more, and the
/// list is revealed at the newest again.
#[test]
fn the_events_list_follows_the_newest_event_of_a_full_recorder() {
    let mut context = Context::new();
    let mut recorder = Recorder::new(CAPACITY);
    declare(&mut context, &mut recorder);
    for number in 0..CAPACITY + 20 {
        recorder.event(1, format!("Event {number}"), true);
    }
    let first = model(&context, &recorder);
    assert_eq!(first.events.len(), CAPACITY);
    let newest = first.events.last().unwrap().sequence;
    let mut shown = Shown::new(Inspector::showing(Tab::Events), first);
    settle(&mut shown);
    assert!(shows(&shown, "events", newest));

    scroll_to_the_start(&mut shown, "events");
    assert!(
        !shows(&shown, "events", newest),
        "scrolled away from the newest"
    );

    for number in 0..5 {
        recorder.event(1, format!("Later {number}"), true);
    }
    let later = model(&context, &recorder);
    assert_eq!(later.events.len(), CAPACITY, "the count did not change");
    let newest = later.events.last().unwrap().sequence;
    shown.host.model = later;
    settle(&mut shown);
    assert!(shows(&shown, "events", newest), "revealed at the newest");
}

/// With room in the recorder, as before, each new event reveals the list at the newest.
#[test]
fn the_events_list_follows_the_newest_event_of_a_recorder_with_room() {
    let mut context = Context::new();
    let mut recorder = Recorder::new(200);
    declare(&mut context, &mut recorder);
    for number in 0..100 {
        recorder.event(1, format!("Event {number}"), true);
    }
    let mut shown = Shown::new(Inspector::showing(Tab::Events), model(&context, &recorder));
    settle(&mut shown);
    scroll_to_the_start(&mut shown, "events");
    recorder.event(1, "Later".into(), true);
    let later = model(&context, &recorder);
    let newest = later.events.last().unwrap().sequence;
    shown.host.model = later;
    settle(&mut shown);
    assert!(shows(&shown, "events", newest));
}

/// The Frames list is keyed on the number of the newest frame, which changes with every frame
/// whatever the count in the recorder is.
#[test]
fn the_frames_list_follows_the_newest_frame_of_a_full_recorder() {
    let mut context = Context::new();
    let mut recorder = Recorder::new(CAPACITY);
    for _ in 0..CAPACITY + 20 {
        declare(&mut context, &mut recorder);
    }
    let first = model(&context, &recorder);
    assert_eq!(first.frames.len(), CAPACITY);
    let newest = first.frames.last().unwrap().stats.frame;
    let mut shown = Shown::new(Inspector::showing(Tab::Frames), first);
    settle(&mut shown);
    assert!(shows(&shown, "frames", newest));

    scroll_to_the_start(&mut shown, "frames");
    assert!(
        !shows(&shown, "frames", newest),
        "scrolled away from the newest"
    );

    for _ in 0..5 {
        declare(&mut context, &mut recorder);
    }
    let later = model(&context, &recorder);
    assert_eq!(later.frames.len(), CAPACITY, "the count did not change");
    let newest = later.frames.last().unwrap().stats.frame;
    shown.host.model = later;
    settle(&mut shown);
    assert!(shows(&shown, "frames", newest), "revealed at the newest");
}
