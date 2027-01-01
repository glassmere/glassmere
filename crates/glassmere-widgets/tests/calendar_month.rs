#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{Action, Date, Event, Key, Modifiers, NodeId, Style, Ui};
use glassmere_scene::Size;
use glassmere_widgets::{Calendar, UiWidgets};
use support::{Driven, center, click, on};

const ROOT: Size = Size::new(700.0, 500.0);

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a date that exists")
}

#[derive(Default)]
struct Pages {
    selected: Option<Date>,
    /// The month the application shows, any day of it.
    month: Option<Date>,
    /// What the calendar asked for, in order.
    asked: Vec<Date>,
    picks: Vec<Date>,
    /// A second calendar of the same month.
    twin: bool,
}

fn view(state: &Pages, ui: &mut Ui<'_, Msg<Pages>>) {
    let calendar = |ui: &mut Ui<'_, Msg<Pages>>, key: &str| {
        let month = state.month.expect("the month the application shows");
        ui.keyed(key, |ui| {
            ui.calendar_month(
                Calendar::new("Departure"),
                state.selected,
                month,
                on(|s: &mut Pages, day: Date| {
                    s.selected = Some(day);
                    s.picks.push(day);
                }),
                on(|s: &mut Pages, month: Date| {
                    s.asked.push(month);
                    // Follows, as an application that keeps the month does.
                    if s.twin {
                        s.month = Some(month);
                    }
                }),
            );
        });
    };
    calendar(ui, "calendar");
    if state.twin {
        calendar(ui, "other");
    }
}

fn app(state: Pages) -> Driven<Pages> {
    Driven::new(ROOT, state, view)
}

fn controlled(month: Date) -> Pages {
    Pages {
        month: Some(month),
        selected: Some(date(2026, 9, 21)),
        ..Pages::default()
    }
}

fn title(app: &Driven<Pages>, calendar: &str) -> String {
    let id = app.context.find(&[calendar, "$header", "$title"]).unwrap();
    app.context.node(id).unwrap().semantics.label
}

fn grid(app: &Driven<Pages>) -> NodeId {
    app.context.find(&["calendar", "$grid"]).unwrap()
}

fn cursor(app: &Driven<Pages>) -> String {
    let id = app.context.node(grid(app)).unwrap().active_descendant;
    app.context
        .node(id.expect("the grid reports the day under the cursor"))
        .unwrap()
        .semantics
        .label
}

fn press(app: &mut Driven<Pages>, keys: &[Key]) {
    for key in keys {
        app.context.event(Event::KeyDown {
            key: *key,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        app.frame();
    }
}

fn step(app: &mut Driven<Pages>, calendar: &str, button: &str) {
    let point = center(&app.context, &[calendar, "$header", button]);
    click(&mut app.context, point);
    app.frame();
}

#[test]
fn it_shows_the_month_it_is_given_whatever_the_selection_is() {
    let app = app(controlled(date(2027, 3, 17)));
    assert_eq!(title(&app, "calendar"), "March 2027");
    // The selection is in September 2026, a day of which is still marked
    // where it shows, and the cursor is on the same day of the month shown.
    let mut app = app;
    let id = grid(&app);
    assert!(app.context.action(id, Action::Focus));
    app.frame();
    assert_eq!(cursor(&app), "2027-03-21");
    // The month it is given later is the month shown.
    app.state_mut().month = Some(date(2026, 12, 1));
    app.frame();
    assert_eq!(title(&app, "calendar"), "December 2026");
}

#[test]
fn the_buttons_ask_for_a_month_and_the_calendar_waits_for_the_answer() {
    let mut app = app(controlled(date(2027, 3, 1)));
    step(&mut app, "calendar", "$next");
    assert_eq!(app.state().asked, [date(2027, 4, 1)]);
    assert_eq!(title(&app, "calendar"), "March 2027", "it is not turned");
    step(&mut app, "calendar", "$previous");
    assert_eq!(app.state().asked.last(), Some(&date(2027, 2, 1)));
    // An application that follows it shows the month.
    app.state_mut().month = Some(date(2027, 2, 1));
    app.frame();
    assert_eq!(title(&app, "calendar"), "February 2027");
    assert!(
        app.state().picks.is_empty(),
        "turning the page picks nothing"
    );
}

#[test]
fn the_keys_ask_when_the_cursor_goes_out_of_the_month_shown() {
    let mut app = app(controlled(date(2027, 3, 1)));
    let id = grid(&app);
    assert!(app.context.action(id, Action::Focus));
    app.frame();
    press(&mut app, &[Key::PageDown]);
    assert_eq!(app.state().asked, [date(2027, 4, 1)]);
    assert_eq!(title(&app, "calendar"), "March 2027");
    // The cursor is still in sight, on the same day of the month shown.
    assert_eq!(cursor(&app), "2027-03-21");
    press(&mut app, &[Key::PageUp]);
    assert_eq!(app.state().asked.last(), Some(&date(2027, 2, 1)));
    // The cursor asks when it is in a day of the next month that the grid
    // shows dimmed, and not before: 31 March, then 1 April.
    app.state_mut().asked.clear();
    press(&mut app, &[Key::ArrowRight; 10]);
    assert_eq!(cursor(&app), "2027-03-31");
    assert!(app.state().asked.is_empty());
    press(&mut app, &[Key::ArrowRight]);
    assert_eq!(cursor(&app), "2027-04-01");
    assert_eq!(app.state().asked, [date(2027, 4, 1)]);
    // The application follows, and the month holds the cursor.
    app.state_mut().month = Some(date(2027, 4, 15));
    app.frame();
    assert_eq!(title(&app, "calendar"), "April 2027");
    assert_eq!(cursor(&app), "2027-04-01");
}

#[test]
fn a_pick_sends_the_day_and_leaves_the_month_to_the_application() {
    let mut app = app(controlled(date(2027, 3, 1)));
    // 1 April is the dimmed day at the end of the last row of March.
    let point = center(&app.context, &["calendar", "$grid", "w4", "d3"]);
    click(&mut app.context, point);
    app.frame();
    assert_eq!(app.state().picks, [date(2027, 4, 1)]);
    assert!(app.state().asked.is_empty());
    assert_eq!(title(&app, "calendar"), "March 2027");
}

/// An application that does not follow it, also when what it shows is kept in a
/// memo that nothing changes.
#[test]
fn a_calendar_that_is_not_turned_asks_for_the_same_month_again() {
    for kept in [false, true] {
        let mut app = Driven::new(ROOT, controlled(date(2027, 3, 1)), move |state, ui| {
            if kept {
                ui.keyed("memo", |ui| {
                    ui.memo(&(), Style::default(), |ui| view(state, ui));
                });
            } else {
                view(state, ui);
            }
        });
        let path: &[&str] = if kept { &["memo"] } else { &[] };
        let next = center(
            &app.context,
            &[path, &["calendar", "$header", "$next"]].concat(),
        );
        for _ in 0..2 {
            click(&mut app.context, next);
            app.frame();
        }
        assert_eq!(app.state().asked, [date(2027, 4, 1); 2], "{kept}");
        // A key within the same frame is for the month that stays on show.
        click(&mut app.context, next);
        app.context.event(Event::KeyDown {
            key: Key::Enter,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        for _ in 0..3 {
            app.frame();
        }
        assert_eq!(app.state().picks, [date(2027, 3, 21)], "{kept}");
    }
}

#[test]
fn calendars_of_one_month_stay_in_step() {
    let mut app = app(Pages {
        twin: true,
        ..controlled(date(2027, 3, 1))
    });
    step(&mut app, "other", "$next");
    assert_eq!(title(&app, "calendar"), "April 2027");
    assert_eq!(title(&app, "other"), "April 2027");
    step(&mut app, "calendar", "$previous");
    step(&mut app, "calendar", "$previous");
    assert_eq!(title(&app, "calendar"), "February 2027");
    assert_eq!(title(&app, "other"), "February 2027");
}
