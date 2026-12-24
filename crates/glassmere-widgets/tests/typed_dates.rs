//! Typed times and dates: what reads as a time or a date is sent when the
//! field commits it (Enter, leaving the field or a pick from the list),
//! typing stays while the field has focus, clearing sends none, the time list
//! follows the typing and the date field's calendar still picks.
#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{
    Action, Date, DateStyle, Edges, Event, Key, Length, LocaleFormat, Modifiers, Role, Style,
    TextEdit, Time, Ui,
};
use glassmere_core::{Animation, Direction, Effect, Keyframe, Transition};
use glassmere_scene::{Color, Size};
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

/// Types `text` one character at a time with a frame after each, as a person
/// does, into the field at `path` after selecting what it holds.
fn type_slowly(app: &mut Driven<State>, path: &[&str], text: &str) {
    let point = center(&app.context, path);
    click(&mut app.context, point);
    app.frame();
    app.context.event(Event::Text(TextEdit::SelectAll));
    for c in text.chars() {
        app.context
            .event(Event::Text(TextEdit::Insert(c.to_string())));
        app.frame();
    }
}

fn press(app: &mut Driven<State>, key: Key) {
    app.context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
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
        // Nothing is sent until the typing is committed.
        assert_eq!(app.state().time, None, "{typed}");
        press(&mut app, Key::Enter);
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
        // Committing text that is no time sends nothing. The field keeps it,
        // flagged, while it has focus and shows the time it had after.
        press(&mut app, Key::Enter);
        assert_eq!(app.state().time, None, "{typed}");
        assert_eq!(
            node(&app, &["time"]).value.as_deref(),
            Some(typed),
            "{typed}"
        );
        assert!(node(&app, &["time"]).invalid, "{typed}");
        press(&mut app, Key::Tab);
        assert_eq!(node(&app, &["time"]).value.as_deref(), Some(""), "{typed}");
        assert!(!node(&app, &["time"]).invalid, "{typed}");
    }
}

#[test]
fn a_time_typed_key_by_key_that_is_no_time_does_not_leave_a_prefix_behind() {
    // `25:99` starts with `2`, which is a time, and `13:75` with `13:7`.
    for typed in ["25:99", "13:75", "2599"] {
        let mut app = Driven::new(
            ROOT,
            State {
                time: time(9, 5),
                date: None,
            },
            view,
        );
        type_slowly(&mut app, &["time"], typed);
        assert_eq!(app.state().time, time(9, 5), "{typed} while typing");
        assert_eq!(node(&app, &["time"]).value.as_deref(), Some(typed));
        press(&mut app, Key::Tab);
        assert_eq!(app.state().time, time(9, 5), "{typed} after leaving");
        assert_eq!(
            node(&app, &["time"]).value.as_deref(),
            Some("09:05"),
            "{typed}"
        );
    }
}

#[test]
fn a_typed_time_is_sent_on_enter_and_written_in_the_locale_form() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: time(9, 5),
            date: None,
        },
        view,
    );
    type_slowly(&mut app, &["time"], "7:30");
    assert_eq!(app.state().time, time(9, 5));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("7:30"));
    press(&mut app, Key::Enter);
    assert_eq!(app.state().time, time(7, 30));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("07:30"));
    // Still the field with focus.
    assert!(node(&app, &["time"]).focused);
}

#[test]
fn a_typed_time_is_sent_when_the_field_is_left() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: time(9, 5),
            date: None,
        },
        view,
    );
    type_slowly(&mut app, &["time"], "7:30");
    press(&mut app, Key::Tab);
    assert_eq!(app.state().time, time(7, 30));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("07:30"));
    // Leaving a field that was not typed in sends nothing.
    let mut app = Driven::new(
        ROOT,
        State {
            time: None,
            date: None,
        },
        view,
    );
    let point = center(&app.context, &["time"]);
    click(&mut app.context, point);
    app.frame();
    press(&mut app, Key::Tab);
    assert_eq!(app.state().time, None);
}

/// Writes times on a twelve-hour clock, as en-US does.
struct Twelve;

impl LocaleFormat for Twelve {
    fn number(&self, value: f64, decimals: usize) -> String {
        format!("{value:.decimals$}")
    }

    fn parse_number(&self, text: &str) -> Option<f64> {
        text.parse().ok()
    }

    fn date(&self, date: Date, _style: DateStyle) -> String {
        format!("{}/{}/{}", date.month, date.day, date.year)
    }

    fn time(&self, time: Time, _seconds: bool) -> String {
        let hour = match time.hour % 12 {
            0 => 12,
            hour => hour,
        };
        let half = if time.hour < 12 { "AM" } else { "PM" };
        format!("{hour}:{:02} {half}", time.minute)
    }
}

#[test]
fn a_time_typed_as_7_30_is_written_as_7_30_am_after_enter_in_a_twelve_hour_locale() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: time(9, 5),
            date: None,
        },
        view,
    );
    app.context.set_format(Some(Box::new(Twelve)));
    app.frame();
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("9:05 AM"));
    type_slowly(&mut app, &["time"], "7:30");
    press(&mut app, Key::Enter);
    assert_eq!(app.state().time, time(7, 30));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("7:30 AM"));
    assert!(!node(&app, &["time"]).invalid);
}

#[test]
fn a_typed_date_that_cannot_be_picked_is_flagged_invalid_until_the_field_is_left() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: None,
            date: Date::new(2026, 9, 21),
        },
        view,
    );
    let field = ["date", "$field"];
    assert!(!node(&app, &field).invalid);
    assert_eq!(node(&app, &field).description, None);
    // Typing is not an error yet.
    type_slowly(&mut app, &field, "2025-12-31");
    assert!(!node(&app, &field).invalid);
    // Before `min`: a date, but not one that can be picked.
    press(&mut app, Key::Enter);
    let flagged = node(&app, &field);
    assert!(flagged.invalid);
    assert_eq!(flagged.value.as_deref(), Some("2025-12-31"));
    assert_eq!(
        flagged.description.as_deref(),
        Some("Enter a date within the allowed range.")
    );
    assert!(flagged.focused);
    assert_eq!(app.state().date, Date::new(2026, 9, 21));
    // Typing on takes the flag away, until the next Enter.
    type_slowly(&mut app, &field, "no date");
    assert!(!node(&app, &field).invalid);
    press(&mut app, Key::Enter);
    let flagged = node(&app, &field);
    assert!(flagged.invalid);
    assert_eq!(flagged.description.as_deref(), Some("Enter a valid date."));
    // Leaving shows the date again, and the field is no longer flagged.
    press(&mut app, Key::Tab);
    let left = node(&app, &field);
    assert!(!left.invalid);
    assert_eq!(left.description, None);
    assert_eq!(left.value.as_deref(), Some("2026-09-21"));
    // Coming back, the field starts from the date.
    let point = center(&app.context, &field);
    click(&mut app.context, point);
    app.frame();
    assert_eq!(node(&app, &field).value.as_deref(), Some("2026-09-21"));
    assert!(!node(&app, &field).invalid);
    // A date that can be picked is taken and not flagged.
    type_slowly(&mut app, &field, "2026-12-24");
    press(&mut app, Key::Enter);
    assert_eq!(app.state().date, Date::new(2026, 12, 24));
    assert!(!node(&app, &field).invalid);
}

#[test]
fn a_typed_time_that_reads_as_no_time_is_flagged_invalid_until_the_field_is_left() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: time(9, 5),
            date: None,
        },
        view,
    );
    type_slowly(&mut app, &["time"], "25:00");
    assert!(!node(&app, &["time"]).invalid);
    press(&mut app, Key::Enter);
    let flagged = node(&app, &["time"]);
    assert!(flagged.invalid);
    assert_eq!(flagged.value.as_deref(), Some("25:00"));
    assert_eq!(flagged.description.as_deref(), Some("Enter a valid time."));
    press(&mut app, Key::Tab);
    let left = node(&app, &["time"]);
    assert!(!left.invalid);
    assert_eq!(left.value.as_deref(), Some("09:05"));
    assert_eq!(app.state().time, time(9, 5));
}

/// What they show goes by whether they have the keyboard.
#[test]
fn a_typed_field_in_a_memo_is_declared_again_when_the_focus_comes_and_goes() {
    let memo = |state: &State, ui: &mut Ui<'_, Msg<State>>| {
        ui.keyed("memo", |ui| {
            ui.memo(&0, Style::default(), |ui| view(state, ui));
        });
    };
    let mut app = Driven::new(ROOT, State::default(), memo);
    press(&mut app, Key::Tab);
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::Enter);
    assert_eq!(app.state().time, time(0, 0));
    for path in [&["memo", "time"][..], &["memo", "date", "$field"]] {
        let mut app = Driven::new(ROOT, State::default(), memo);
        type_into(&mut app, path, "99:99");
        press(&mut app, Key::Enter);
        assert!(node(&app, path).invalid);
        press(&mut app, Key::Tab);
        assert_eq!(node(&app, path).value.as_deref(), Some(""));
    }
}

#[test]
fn assistive_technology_setting_the_text_of_a_time_field_commits_it() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: time(9, 5),
            date: None,
        },
        view,
    );
    let id = app.context.find(&["time"]).unwrap();
    assert!(app.context.action(id, Action::SetText("7:30".into())));
    app.frame();
    assert_eq!(app.state().time, time(7, 30));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("07:30"));
}

#[test]
fn clearing_a_time_field_is_sent_when_it_commits() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: time(9, 5),
            date: None,
        },
        view,
    );
    type_into(&mut app, &["time"], "");
    assert_eq!(app.state().time, time(9, 5));
    press(&mut app, Key::Enter);
    assert_eq!(app.state().time, None);
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some(""));
}

#[test]
fn picking_a_time_from_the_list_sends_it_at_once() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: time(9, 5),
            date: None,
        },
        view,
    );
    type_slowly(&mut app, &["time"], "1");
    let option = app
        .context
        .snapshots()
        .into_iter()
        .find(|node| node.semantics.role == Role::Option && node.semantics.label == "13:00")
        .expect("the list offers 13:00");
    let point = glassmere_scene::Point {
        x: option.bounds.x + option.bounds.width / 2.0,
        y: option.bounds.y + option.bounds.height / 2.0,
    };
    click(&mut app.context, point);
    app.frame();
    assert_eq!(app.state().time, time(13, 0));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("13:00"));
    // The keyboard picks too: Down highlights the first of the list.
    type_slowly(&mut app, &["time"], "2");
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::Enter);
    assert_eq!(app.state().time, time(2, 0));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("02:00"));
}

/// No time of the list starts with it, so the list has nothing to show until
/// the field has sent what was typed.
#[test]
fn enter_after_a_time_the_list_does_not_have_leaves_the_list_closed() {
    let mut app = Driven::new(ROOT, State::default(), view);
    type_slowly(&mut app, &["time"], "14:05");
    press(&mut app, Key::Enter);
    assert_eq!(app.state().time, time(14, 5));
    app.frame();
    assert_eq!(node(&app, &["time"]).expanded, Some(false));
    assert_eq!(app.context.find(&["time", "$popup"]), None);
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
    press(&mut app, Key::Enter);
    assert_eq!(app.state().time, None);
}

#[test]
fn typed_dates_read_in_iso_order_without_a_locale_and_respect_min() {
    let mut app = Driven::new(ROOT, State::default(), view);
    type_into(&mut app, &["date", "$field"], "2026-09-21");
    press(&mut app, Key::Enter);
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
        // Committing it sends nothing. The field keeps it, flagged, while it
        // has focus and shows the date again after.
        press(&mut app, Key::Enter);
        assert_eq!(app.state().date, Date::new(2026, 9, 21), "{typed}");
        assert_eq!(
            node(&app, &["date", "$field"]).value.as_deref(),
            Some(typed)
        );
        assert!(node(&app, &["date", "$field"]).invalid, "{typed}");
        press(&mut app, Key::Tab);
        assert_eq!(
            node(&app, &["date", "$field"]).value.as_deref(),
            Some("2026-09-21")
        );
        assert!(!node(&app, &["date", "$field"]).invalid, "{typed}");
    }
    type_into(&mut app, &["date", "$field"], "");
    press(&mut app, Key::Enter);
    assert_eq!(app.state().date, None);
}

/// Writes dates the way `shape` says in every style, as a locale does, and
/// reads nothing else of use.
struct Dates(fn(Date) -> String);

impl LocaleFormat for Dates {
    fn number(&self, value: f64, decimals: usize) -> String {
        format!("{value:.decimals$}")
    }

    fn parse_number(&self, text: &str) -> Option<f64> {
        text.parse().ok()
    }

    fn date(&self, date: Date, _style: DateStyle) -> String {
        (self.0)(date)
    }

    fn time(&self, time: Time, _seconds: bool) -> String {
        format!("{}:{:02}", time.hour, time.minute)
    }
}

fn month_first(date: Date) -> String {
    format!("{}/{}/{}", date.month, date.day, date.year)
}

fn month_first_short_year(date: Date) -> String {
    format!("{}/{}/{:02}", date.month, date.day, date.year % 100)
}

fn day_first(date: Date) -> String {
    format!("{}. {}. {}", date.day, date.month, date.year)
}

/// Two numbers around a month's name: no order to read three numbers in.
fn month_named(date: Date) -> String {
    format!("Sep {}, {}", date.day, date.year)
}

fn date_view(today: Option<Date>) -> impl Fn(&State, &mut Ui<'_, Msg<State>>) {
    move |state, ui| {
        ui.keyed("date", |ui| {
            let picker = DatePicker::new("Due");
            let picker = match today {
                Some(today) => picker.today(today),
                None => picker,
            };
            ui.date_input(picker, state.date, on(|s: &mut State, date| s.date = date))
        });
    }
}

/// The date the field sends for `typed` when `shape` is how the locale writes
/// dates, and what the field then shows.
fn typed_in(
    shape: fn(Date) -> String,
    today: Option<Date>,
    typed: &str,
) -> (Option<Date>, Option<String>) {
    let mut app = Driven::new(ROOT, State::default(), date_view(today));
    app.context.set_format(Some(Box::new(Dates(shape))));
    app.frame();
    type_into(&mut app, &["date", "$field"], typed);
    press(&mut app, Key::Enter);
    let shown = node(&app, &["date", "$field"]).value;
    (app.state().date, shown)
}

#[test]
fn typed_dates_read_in_the_order_the_locale_writes_them() {
    let today = Date::new(2026, 12, 6);
    let sept = Date::new(2026, 9, 21);
    for (shape, typed, expected, shown) in [
        (
            month_first as fn(Date) -> String,
            "9/21/2026",
            sept,
            "9/21/2026",
        ),
        (month_first, "09/21/2026", sept, "9/21/2026"),
        (month_first, "9 21 2026", sept, "9/21/2026"),
        // The day first is no month: nothing is sent, and the typing stays.
        (month_first, "21/9/2026", None, "21/9/2026"),
        (day_first, "21. 9. 2026", sept, "21. 9. 2026"),
        (day_first, "21.9.2026", sept, "21. 9. 2026"),
        (day_first, "9. 21. 2026", None, "9. 21. 2026"),
        // A locale that writes two digits of the year reads two.
        (month_first_short_year, "9/21/26", sept, "9/21/26"),
        (month_first_short_year, "9/21/2026", sept, "9/21/26"),
        // Year first, with four digits, is read whatever the locale writes.
        (month_first, "2026-09-21", sept, "9/21/2026"),
        (day_first, "2026-09-21", sept, "21. 9. 2026"),
        (month_first_short_year, "2026-09-21", sept, "9/21/26"),
        // A locale that writes no three numbers is read as ISO.
        (month_named, "2026-09-21", sept, "Sep 21, 2026"),
        (month_named, "9/21/2026", None, "9/21/2026"),
        (month_named, "21/9/2026", None, "21/9/2026"),
    ] {
        let (date, field) = typed_in(shape, today, typed);
        assert_eq!(date, expected, "{typed} as {}", shape(sept.unwrap()));
        // What is sent is written as the locale writes it, and what is not
        // stays as it was typed.
        assert_eq!(field.as_deref(), Some(shown), "{typed}");
    }
}

#[test]
fn a_two_digit_year_is_the_one_nearest_today_and_nearest_2050_without_one() {
    let today = Date::new(2026, 12, 6);
    for (typed, expected) in [
        ("9/21/26", Date::new(2026, 9, 21)),
        ("9/21/99", Date::new(1999, 9, 21)),
        ("9/21/50", Date::new(2050, 9, 21)),
        ("9/21/01", Date::new(2001, 9, 21)),
    ] {
        let (date, _) = typed_in(month_first_short_year, today, typed);
        assert_eq!(date, expected, "{typed} near 2026");
    }
    for (typed, expected) in [
        ("9/21/26", Date::new(2026, 9, 21)),
        ("9/21/99", Date::new(2099, 9, 21)),
        ("9/21/75", Date::new(2075, 9, 21)),
        ("9/21/01", Date::new(2001, 9, 21)),
    ] {
        let (date, _) = typed_in(month_first_short_year, None, typed);
        assert_eq!(date, expected, "{typed} without today");
    }
}

#[test]
fn a_date_typed_key_by_key_that_is_no_date_does_not_leave_a_prefix_behind() {
    // `2026-02-3` is the third of February and `2026-01-3` the third of
    // January, until the last digit makes them no date.
    for typed in ["2026-02-30", "2026-01-35"] {
        let mut app = Driven::new(
            ROOT,
            State {
                time: None,
                date: Date::new(2026, 9, 21),
            },
            view,
        );
        type_slowly(&mut app, &["date", "$field"], typed);
        assert_eq!(app.state().date, Date::new(2026, 9, 21), "{typed}");
        press(&mut app, Key::Tab);
        assert_eq!(app.state().date, Date::new(2026, 9, 21), "{typed}");
        assert_eq!(
            node(&app, &["date", "$field"]).value.as_deref(),
            Some("2026-09-21")
        );
    }
}

#[test]
fn a_typed_date_is_sent_on_enter_and_when_the_field_is_left() {
    let mut app = Driven::new(
        ROOT,
        State {
            time: None,
            date: Date::new(2026, 9, 21),
        },
        view,
    );
    type_slowly(&mut app, &["date", "$field"], "2026-1-2");
    assert_eq!(app.state().date, Date::new(2026, 9, 21));
    press(&mut app, Key::Enter);
    assert_eq!(app.state().date, Date::new(2026, 1, 2));
    // Written again the way the field writes dates.
    assert_eq!(
        node(&app, &["date", "$field"]).value.as_deref(),
        Some("2026-01-02")
    );
    type_slowly(&mut app, &["date", "$field"], "2026-03-04");
    press(&mut app, Key::Tab);
    assert_eq!(app.state().date, Date::new(2026, 3, 4));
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
    press(&mut app, Key::Enter);
    assert_eq!(app.state().time, time(17, 0));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("17:00"));
    // A pick from the list is answered the same way.
    type_slowly(&mut app, &["time"], "20");
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::Enter);
    assert_eq!(app.state().time, time(17, 0));
    assert_eq!(node(&app, &["time"]).value.as_deref(), Some("17:00"));
}

/// Writes times as a locale with its own words for the halves of the day does.
struct Halves;

impl LocaleFormat for Halves {
    fn number(&self, value: f64, decimals: usize) -> String {
        format!("{value:.decimals$}")
    }

    fn parse_number(&self, text: &str) -> Option<f64> {
        text.parse().ok()
    }

    fn date(&self, date: Date, _style: DateStyle) -> String {
        format!("{}-{:02}-{:02}", date.year, date.month, date.day)
    }

    fn time(&self, time: Time, _seconds: bool) -> String {
        let half = if time.hour < 12 { "오전" } else { "오후" };
        let hour = (time.hour + 11) % 12 + 1;
        format!("{half} {hour}:{:02}", time.minute)
    }
}

#[test]
fn a_time_picked_from_the_list_is_sent_whatever_the_locale_writes() {
    let mut app = Driven::new(ROOT, State::default(), view);
    app.context.set_format(Some(Box::new(Halves)));
    app.frame();
    let point = center(&app.context, &["time"]);
    click(&mut app.context, point);
    app.frame();
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::Enter);
    // The second of the hours.
    assert_eq!(app.state().time, time(1, 0));
}

#[test]
fn a_date_with_digits_the_field_does_not_read_is_no_date() {
    let mut app = Driven::new(ROOT, State::default(), view);
    type_into(&mut app, &["date", "$field"], "2026-09-2\u{ff11}");
    press(&mut app, Key::Enter);
    assert_eq!(app.state().date, None);
}

#[test]
fn a_styled_date_field_takes_its_margin_and_border_once() {
    let app = Driven::new(ROOT, State::default(), |_: &State, ui| {
        let style = Style {
            margin: Edges::all(20.0),
            border: 2.0,
            border_color: Some(Color::rgb(255, 0, 0)),
            ..Style::default().width(Length::Px(300.0))
        };
        ui.keyed("date", |ui| {
            ui.date_input(
                DatePicker::new("Due").style(style),
                None,
                on(|s: &mut State, date| s.date = date),
            )
        });
    });
    let (row, field) = (node(&app, &["date"]), node(&app, &["date", "$field"]));
    assert_eq!(
        (field.bounds.x, field.bounds.y),
        (row.bounds.x, row.bounds.y)
    );
    let id = app.context.find(&["date"]).unwrap();
    assert_eq!(app.context.details(id).unwrap().style.border, 0.0);
}

fn styled(style: Style) -> Driven<State> {
    Driven::new(ROOT, State::default(), move |_: &State, ui| {
        let style = style.clone();
        ui.keyed("date", |ui| {
            ui.date_input(
                DatePicker::new("Due").style(style),
                None,
                on(|s: &mut State, date| s.date = date),
            )
        });
    })
}

#[test]
fn a_right_to_left_date_field_has_its_button_on_the_left() {
    let app = styled(Style {
        direction: Some(Direction::Rtl),
        ..Style::default().width(Length::Px(300.0))
    });
    let field = node(&app, &["date", "$field"]).bounds;
    let button = node(&app, &["date", "$calendar"]).bounds;
    assert!(button.x < field.x, "{button:?} {field:?}");
}

#[test]
fn a_date_field_and_its_button_move_and_fade_as_one() {
    let app = styled(Style {
        opacity: 0.5,
        foreground: Some(Color::rgb(1, 2, 3)),
        enter: Some(Box::new(Effect::fade(200))),
        exit: Some(Box::new(Effect::fade(200))),
        layout_transition: Some(Box::new(Transition::new(200))),
        transition: Some(Box::new(Transition::new(200))),
        animation: Some(Box::new(Animation::new(
            vec![
                Keyframe::at(0.0).opacity(0.0),
                Keyframe::at(1.0).background(Color::rgb(9, 9, 9)),
            ],
            200,
        ))),
        ..Style::default()
    });
    let style = |path: &[&str]| {
        let id = app.context.find(path).unwrap();
        app.context.details(id).unwrap().style.clone()
    };
    let (row, field) = (style(&["date"]), style(&["date", "$field"]));
    assert!(row.enter.is_some() && row.exit.is_some() && row.layout_transition.is_some());
    assert!(field.enter.is_none() && field.exit.is_none() && field.layout_transition.is_none());
    assert!(row.transition.is_some() && field.transition.is_some());
    let stops = |style: &Style| style.animation.as_ref().unwrap().keyframes.clone();
    assert!(stops(&row).iter().all(|stop| stop.background.is_none()));
    assert!(stops(&field).iter().all(|stop| stop.opacity.is_none()));
    // The button's glyph takes the colour of the field's text.
    assert_eq!(row.foreground, field.foreground);
}
