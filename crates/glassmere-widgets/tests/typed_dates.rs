//! Typed times and dates: what reads as a time or a date sends it, typing
//! stays while the field has focus, clearing sends none, the time list
//! follows the typing and the date field's calendar still picks.
#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{Date, Event, Modifiers, Role, TextEdit, Time, Ui};
use glassmere_scene::Size;
use glassmere_widgets::{DatePicker, TimeInput, UiWidgets};
use support::{Driven, center, click, on};

const ROOT: Size = Size::new(600.0, 700.0);

#[derive(Default)]
struct State {
    time: Option<Time>,
    date: Option<Date>,
}

fn view(state: &State, ui: &mut Ui<'_, Msg<State>>) {
    ui.keyed("time", |ui| {
        ui.time_input(
            TimeInput::new("Start").step(60),
            state.time,
            on(|s: &mut State, time| s.time = time),
        )
    });
    ui.keyed("date", |ui| {
        ui.date_input(
            DatePicker::new("Due")
                .today(Date::new(2026, 12, 6).unwrap())
                .min(Date::new(2026, 1, 1).unwrap()),
            state.date,
            on(|s: &mut State, date| s.date = date),
        )
    });
}

fn node(app: &Driven<State>, path: &[&str]) -> glassmere_core::NodeSnapshot {
    let id = app.context.find(path).unwrap();
    app.context.node(id).unwrap()
}

fn type_into(app: &mut Driven<State>, path: &[&str], text: &str) {
    let point = center(&app.context, path);
    click(&mut app.context, point);
    app.frame();
    app.context.event(Event::Text(TextEdit::SelectAll));
    if text.is_empty() {
        app.context
            .event(Event::Text(TextEdit::Backspace { word: false }));
    } else {
        app.context
            .event(Event::Text(TextEdit::Insert(text.into())));
    }
    app.frame();
}

fn time(hour: u8, minute: u8) -> Option<Time> {
    Time::new(hour, minute, 0)
}

#[test]
fn typed_times_in_many_forms_read_as_times() {
    for (typed, expected) in [
        ("14:05", time(14, 5)),
        ("1405", time(14, 5)),
        ("930", time(9, 30)),
        ("9", time(9, 0)),
        ("2pm", time(14, 0)),
        ("2:05 p.m.", time(14, 5)),
        ("12am", time(0, 0)),
        ("12 PM", time(12, 0)),
        ("14.05", time(14, 5)),
    ] {
        let mut app = Driven::new(ROOT, State::default(), view);
        type_into(&mut app, &["time"], typed);
        assert_eq!(app.state().time, expected, "{typed}");
    }
    for typed in [
        "25:00", "14:61", "13pm", "0am", "noon", "1:2:3:4", "14:05:30", "14:05xyz", "é1", "1€",
    ] {
        let mut app = Driven::new(ROOT, State::default(), view);
        type_into(&mut app, &["time"], typed);
        assert_eq!(app.state().time, None, "{typed}");
        // What was typed stays while the field has focus.
        assert_eq!(node(&app, &["time"]).value.as_deref(), Some(typed));
    }
}

#[test]
fn a_time_field_shows_its_time_lists_the_day_and_clears() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: time(9, 0),
            date: None,
        },
        view,
    );
    let field = node(&app, &["time"]);
    assert_eq!(field.value.as_deref(), Some("09:00"));
    assert_eq!(field.semantics.label, "Start");
    let point = center(&app.context, &["time"]);
    click(&mut app.context, point);
    app.frame();
    // Down lists every hour of the day while nothing is typed.
    app.context.event(Event::KeyDown {
        key: glassmere_core::Key::ArrowDown,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.frame();
    let options = |app: &Driven<State>| {
        app.context
            .snapshots()
            .into_iter()
            .filter(|node| node.semantics.role == Role::Option)
            .map(|node| node.semantics.label)
            .collect::<Vec<_>>()
    };
    assert_eq!(options(&app).len(), 24);
    app.context.event(Event::Text(TextEdit::SelectAll));
    app.context.event(Event::Text(TextEdit::Insert("1".into())));
    app.frame();
    assert_eq!(
        options(&app),
        [
            "01:00", "10:00", "11:00", "12:00", "13:00", "14:00", "15:00", "16:00", "17:00",
            "18:00", "19:00"
        ]
    );
    type_into(&mut app, &["time"], "");
    assert_eq!(app.state().time, None);
}

#[test]
fn typed_dates_read_in_iso_order_without_a_locale_and_respect_min() {
    let mut app = Driven::new(ROOT, State::default(), view);
    type_into(&mut app, &["date", "$field"], "2026-09-21");
    assert_eq!(app.state().date, Date::new(2026, 9, 21));
    // Before `min`, impossible, not three numbers, or a year still being
    // typed (ISO years have four digits): nothing is sent, and the typing
    // stays.
    for typed in [
        "2025-12-31",
        "2026-02-30",
        "2026-09",
        "Sep 21 2026",
        "202-1-1",
        "27/3/4",
    ] {
        type_into(&mut app, &["date", "$field"], typed);
        assert_eq!(app.state().date, Date::new(2026, 9, 21), "{typed}");
        assert_eq!(
            node(&app, &["date", "$field"]).value.as_deref(),
            Some(typed)
        );
    }
    type_into(&mut app, &["date", "$field"], "");
    assert_eq!(app.state().date, None);
}

#[test]
fn leaving_a_date_field_shows_the_date_again() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: None,
            date: Date::new(2026, 9, 21),
        },
        view,
    );
    assert_eq!(
        node(&app, &["date", "$field"]).value.as_deref(),
        Some("2026-09-21")
    );
    type_into(&mut app, &["date", "$field"], "2026-1");
    assert_eq!(
        node(&app, &["date", "$field"]).value.as_deref(),
        Some("2026-1")
    );
    // Focus moves on to the calendar button.
    app.context.event(Event::KeyDown {
        key: glassmere_core::Key::Tab,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.frame();
    assert_eq!(
        node(&app, &["date", "$field"]).value.as_deref(),
        Some("2026-09-21")
    );
    let button = node(&app, &["date", "$calendar"]);
    assert!(button.focused);
    assert_eq!(button.semantics.label, "Due, Calendar");
}

#[test]
fn the_calendar_button_picks_a_day() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: None,
            date: Date::new(2026, 9, 21),
        },
        view,
    );
    let point = center(&app.context, &["date", "$calendar"]);
    click(&mut app.context, point);
    app.frame();
    let day = app
        .context
        .snapshots()
        .into_iter()
        .find(|node| {
            node.semantics.role == Role::Cell && node.semantics.label.contains("2026-09-23")
        })
        .expect("the calendar is open on September");
    let point = glassmere_scene::Point {
        x: day.bounds.x + day.bounds.width / 2.0,
        y: day.bounds.y + day.bounds.height / 2.0,
    };
    click(&mut app.context, point);
    app.frame();
    assert_eq!(app.state().date, Date::new(2026, 9, 23));
    assert_eq!(
        node(&app, &["date", "$field"]).value.as_deref(),
        Some("2026-09-23")
    );
}

#[test]
fn an_answer_of_another_time_replaces_the_typing() {
    // The application keeps times within office hours.
    let view = |state: &State, ui: &mut Ui<'_, Msg<State>>| {
        ui.keyed("time", |ui| {
            ui.time_input(
                "Start",
                state.time,
                on(|s: &mut State, time: Option<Time>| {
                    s.time = time.map(|time| time.min(Time::new(17, 0, 0).unwrap()));
                }),
            )
        });
    };
    let mut app = Driven::new(ROOT, State::default(), view);
    type_into(&mut app, &["time"], "8pm");
    assert_eq!(app.state().time, time(17, 0));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("17:00"));
}
