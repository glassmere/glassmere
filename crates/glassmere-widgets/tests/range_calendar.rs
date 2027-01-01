#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::MonospaceMeasurer;
use glassmere_core::app::Action as Msg;
use glassmere_core::{
    Action, Context, Date, DateRange, DialogOptions, Direction, Event, Key, Modifiers, NodeId,
    Role, Theme, Ui, Weekday,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Segment, Size};
use glassmere_widgets::{RangeCalendar, RangePick, UiWidgets};
use support::{Driven, center, click, on};

const ROOT: Size = Size::new(700.0, 500.0);

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a date that exists")
}

fn range(from: Date, to: Date) -> DateRange {
    DateRange::new(from, to)
}

#[derive(Default)]
struct Periods {
    range: Option<DateRange>,
    picks: Vec<DateRange>,
    /// Declare with `range_calendar_with`, which fills `told`.
    with: bool,
    told: Vec<RangePick>,
    /// Declare with `range_calendar_month` on this month, which fills `told`
    /// and `asked`.
    month: Option<Date>,
    asked: Vec<Date>,
    /// Whether the application shows the month it is asked for.
    follows: bool,
    months: usize,
    min: Option<Date>,
    max: Option<Date>,
    first: Option<Weekday>,
    today: Option<Date>,
    /// A dialog around the calendar, open.
    dialog: bool,
    closed: usize,
}

fn calendar(state: &Periods) -> RangeCalendar {
    let mut calendar = RangeCalendar::new("Period").months(state.months);
    if let Some(today) = state.today {
        calendar = calendar.today(today);
    }
    if let Some(min) = state.min {
        calendar = calendar.min(min);
    }
    if let Some(max) = state.max {
        calendar = calendar.max(max);
    }
    if let Some(first) = state.first {
        calendar = calendar.first_weekday(first);
    }
    calendar
}

fn pick() -> impl Fn(DateRange) -> Msg<Periods> + 'static {
    on(|s: &mut Periods, range: DateRange| {
        s.range = Some(range);
        s.picks.push(range);
    })
}

fn view(state: &Periods, ui: &mut Ui<'_, Msg<Periods>>) {
    if state.dialog {
        ui.dialog(
            "picker",
            true,
            DialogOptions::new("Period"),
            on(|s: &mut Periods, open: bool| {
                s.dialog = open;
                s.closed += 1;
            }),
            |ui| {
                ui.keyed("calendar", |ui| {
                    ui.range_calendar(calendar(state), state.range, pick());
                });
            },
        );
        return;
    }
    ui.keyed("calendar", |ui| {
        let told = on(|s: &mut Periods, pick: RangePick| s.told.push(pick));
        if let Some(month) = state.month {
            let asked = on(|s: &mut Periods, month: Date| {
                s.asked.push(month);
                if s.follows {
                    s.month = Some(month);
                }
            });
            ui.range_calendar_month(calendar(state), state.range, month, told, asked);
        } else if state.with {
            ui.range_calendar_with(calendar(state), state.range, told);
        } else {
            ui.range_calendar(calendar(state), state.range, pick());
        }
    });
}

fn app(state: Periods) -> Driven<Periods> {
    Driven::new(ROOT, state, view)
}

/// Two months, starting at January 2026.
fn two() -> Periods {
    Periods {
        months: 2,
        today: Some(date(2026, 1, 15)),
        ..Periods::default()
    }
}

/// The node at `path` from the calendar's key, which a dialog puts one level
/// down.
fn find(app: &Driven<Periods>, path: &[&str]) -> Option<NodeId> {
    if app.state().dialog {
        let mut dialog = vec!["$dialog:picker", "$panel"];
        dialog.extend_from_slice(path);
        app.context.find(&dialog)
    } else {
        app.context.find(path)
    }
}

fn grid(app: &Driven<Periods>) -> NodeId {
    find(app, &["calendar", "$grid"]).unwrap()
}

/// The day in this row and column of the month `month` of a calendar of
/// several, or of the one month of a single calendar.
fn day(app: &Driven<Periods>, month: usize, row: usize, column: usize) -> NodeId {
    let (block, week, day) = (format!("m{month}"), format!("w{row}"), format!("d{column}"));
    let path: Vec<&str> = if app.state().months <= 1 {
        vec!["calendar", "$grid", &week, &day]
    } else {
        vec!["calendar", "$grid", "$months", &block, &week, &day]
    };
    find(app, &path).unwrap()
}

/// Every cell as its month, row, column and node.
fn cells(app: &Driven<Periods>) -> Vec<(usize, usize, usize, NodeId)> {
    let months = app.state().months.max(1);
    (0..months)
        .flat_map(|month| {
            (0..6).flat_map(move |row| (0..7).map(move |column| (month, row, column)))
        })
        .map(|(month, row, column)| (month, row, column, day(app, month, row, column)))
        .collect()
}

fn label(app: &Driven<Periods>, id: NodeId) -> String {
    app.context.node(id).unwrap().semantics.label
}

/// The cell of `date` in its own month, not as a dimmed day of the next.
fn cell(app: &Driven<Periods>, date: Date) -> NodeId {
    let muted = app.context.theme().text_muted;
    let iso = format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
    let (.., id) = cells(app)
        .into_iter()
        .find(|(_, _, _, id)| {
            label(app, *id).starts_with(&iso)
                && app.context.details(*id).unwrap().style.foreground != Some(muted)
        })
        .unwrap_or_else(|| panic!("{iso} is not on show"));
    id
}

fn centre(app: &Driven<Periods>, id: NodeId) -> Point {
    let bounds = app.context.node(id).unwrap().bounds;
    Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    }
}

/// A click on `id`, without the frame after it.
fn tap(app: &mut Driven<Periods>, id: NodeId) {
    let point = centre(app, id);
    click(&mut app.context, point);
}

fn click_day(app: &mut Driven<Periods>, date: Date) {
    let point = centre(app, cell(app, date));
    click(&mut app.context, point);
    app.frame();
}

fn hover_day(app: &mut Driven<Periods>, date: Date) {
    let point = centre(app, cell(app, date));
    app.context.event(Event::pointer_moved(point));
    app.frame();
}

fn press(app: &mut Driven<Periods>, keys: &[Key]) {
    for key in keys {
        app.context.event(Event::KeyDown {
            key: *key,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        app.frame();
    }
}

fn focused(state: Periods) -> Driven<Periods> {
    let mut app = app(state);
    let grid = grid(&app);
    assert!(app.context.action(grid, Action::Focus));
    app.frame();
    app
}

/// The name of the day the keys are on.
fn cursor(app: &Driven<Periods>) -> String {
    let id = app.context.node(grid(app)).unwrap().active_descendant;
    label(app, id.expect("the grid reports the day under the cursor"))
}

fn title(app: &Driven<Periods>, month: usize) -> String {
    let (head, title) = (format!("h{month}"), "$title");
    let path = if app.state().months <= 1 {
        vec!["calendar", "$header", title]
    } else {
        vec!["calendar", "$header", &head, title]
    };
    label(app, find(app, &path).unwrap())
}

/// The days named by what they say of the range, as dates.
fn named(app: &Driven<Periods>, suffix: &str) -> Vec<String> {
    let mut found: Vec<String> = cells(app)
        .into_iter()
        .map(|(_, _, _, id)| label(app, id))
        .filter(|name| name.ends_with(suffix))
        .map(|name| name[..10].to_string())
        .collect();
    found.sort();
    found
}

/// The rectangles of the band under the days: quads of the selection colour
/// that are not opaque, which the ends' own fill is.
fn band(app: &Driven<Periods>) -> Vec<Rect> {
    let selection = app.context.theme().selection;
    app.context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, color, .. }
                if color.3 < 255
                    && (color.0, color.1, color.2) == (selection.0, selection.1, selection.2) =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_range_over_two_months_is_sent_when_its_second_end_is_picked() {
    let mut app = app(two());
    assert_eq!(title(&app, 0), "January 2026");
    assert_eq!(title(&app, 1), "February 2026");
    click_day(&mut app, date(2026, 1, 20));
    assert!(app.state().picks.is_empty(), "one end is not a range");
    click_day(&mut app, date(2026, 2, 10));
    assert_eq!(
        app.state().picks,
        [range(date(2026, 1, 20), date(2026, 2, 10))]
    );
    // Both ends are marked as a selected day is, and the days between say so.
    assert_eq!(named(&app, "range start"), ["2026-01-20"]);
    assert_eq!(named(&app, "range end"), ["2026-02-10"]);
    let between = named(&app, "in range");
    assert!(between.contains(&"2026-01-21".into()));
    assert!(between.contains(&"2026-02-09".into()));
    assert!(!between.contains(&"2026-01-19".into()));
    assert!(!between.contains(&"2026-02-11".into()));
}

#[test]
fn the_earlier_day_picked_second_still_gives_an_ordered_range() {
    let mut app = app(two());
    click_day(&mut app, date(2026, 2, 10));
    click_day(&mut app, date(2026, 1, 20));
    assert_eq!(
        app.state().picks,
        [range(date(2026, 1, 20), date(2026, 2, 10))]
    );
}

#[test]
fn the_same_day_twice_is_a_range_of_one_day() {
    let mut app = app(two());
    click_day(&mut app, date(2026, 1, 20));
    click_day(&mut app, date(2026, 1, 20));
    assert_eq!(
        app.state().picks,
        [range(date(2026, 1, 20), date(2026, 1, 20))]
    );
    assert_eq!(named(&app, "range start and end"), ["2026-01-20"]);
    assert!(band(&app).is_empty(), "one day has nothing to join");
}

#[test]
fn a_new_range_starts_over_the_old_one_which_is_hidden_until_it_is_finished() {
    let mut app = app(Periods {
        range: Some(range(date(2026, 1, 20), date(2026, 2, 10))),
        ..two()
    });
    assert_eq!(named(&app, "range start"), ["2026-01-20"]);
    click_day(&mut app, date(2026, 1, 5));
    // Only the first end of the new range is marked.
    assert_eq!(named(&app, "range start"), ["2026-01-05"]);
    assert!(named(&app, "range end").is_empty());
    assert!(named(&app, "in range").is_empty());
    click_day(&mut app, date(2026, 1, 8));
    assert_eq!(
        app.state().picks,
        [range(date(2026, 1, 5), date(2026, 1, 8))]
    );
    assert_eq!(named(&app, "range end"), ["2026-01-08"]);
}

#[test]
fn the_unfinished_range_is_announced_and_the_finished_one_is_the_value() {
    let mut app = app(two());
    let value = |app: &Driven<Periods>| app.context.node(grid(app)).unwrap().value;
    assert_eq!(value(&app), None);
    click_day(&mut app, date(2026, 1, 20));
    assert_eq!(
        value(&app).as_deref(),
        Some("Range from 2026-01-20, pick the last day")
    );
    click_day(&mut app, date(2026, 2, 10));
    assert_eq!(value(&app).as_deref(), Some("2026-01-20 to 2026-02-10"));
    let snapshot = app.context.node(grid(&app)).unwrap();
    assert_eq!(snapshot.semantics.label, "Period");
    assert_eq!(snapshot.semantics.role, Role::Group);
    // Each month is a grid of its own, named by its title, with its weeks.
    let month = find(&app, &["calendar", "$grid", "$months", "m1"]).unwrap();
    let month = app.context.node(month).unwrap();
    assert_eq!(month.semantics.role, Role::Grid);
    assert_eq!(month.semantics.label, "February 2026");
    assert_eq!(month.collection.unwrap().columns, Some(7));
    // The days are cells that are selected when they are in the range.
    let selected: Vec<_> = cells(&app)
        .into_iter()
        .filter(|(_, _, _, id)| app.context.node(*id).unwrap().selected == Some(true))
        .collect();
    assert!(selected.len() > 20);
    for (_, _, _, id) in selected {
        assert_eq!(app.context.node(id).unwrap().semantics.role, Role::Cell);
    }
}

#[test]
fn escape_drops_an_unfinished_end_and_leaves_the_dialog_around_it_open() {
    let mut app = focused(Periods {
        dialog: true,
        ..two()
    });
    click_day(&mut app, date(2026, 1, 20));
    assert_eq!(named(&app, "range start"), ["2026-01-20"]);
    press(&mut app, &[Key::Escape]);
    assert!(app.state().dialog, "Escape went to the calendar");
    assert_eq!(app.state().closed, 0);
    assert!(named(&app, "range start").is_empty(), "the end is dropped");
    // The next pick is a first one again, not a second.
    click_day(&mut app, date(2026, 1, 22));
    assert!(app.state().picks.is_empty());
    assert_eq!(named(&app, "range start"), ["2026-01-22"]);
    press(&mut app, &[Key::Escape]);
    assert!(app.state().dialog);
    // With nothing to drop, Escape closes the dialog as it does without one.
    press(&mut app, &[Key::Escape]);
    assert!(!app.state().dialog);
    assert_eq!(app.state().closed, 1);
}

#[test]
fn the_days_up_to_the_cursor_preview_the_range_and_the_band_is_rebuilt_with_it() {
    let mut app = focused(two());
    assert!(band(&app).is_empty());
    press(&mut app, &[Key::Home]);
    assert_eq!(cursor(&app), "2026-01-12");
    press(&mut app, &[Key::Enter]);
    assert!(band(&app).is_empty(), "the cursor is on the first day");
    press(
        &mut app,
        &[Key::ArrowRight, Key::ArrowRight, Key::ArrowRight],
    );
    let strips = band(&app);
    assert_eq!(strips.len(), 1);
    // From the middle of the first day to the middle of the last.
    let first = app
        .context
        .node(cell(&app, date(2026, 1, 12)))
        .unwrap()
        .bounds;
    let last = app
        .context
        .node(cell(&app, date(2026, 1, 15)))
        .unwrap()
        .bounds;
    assert_eq!(strips[0].x, first.x + first.width / 2.0);
    assert_eq!(strips[0].x + strips[0].width, last.x + last.width / 2.0);
    // Going back past the first day previews the range the other way round.
    press(&mut app, &[Key::ArrowLeft; 6]);
    assert_eq!(cursor(&app), "2026-01-09");
    assert!(!band(&app).is_empty());
    // Enter finishes it, in order.
    press(&mut app, &[Key::Enter]);
    assert_eq!(
        app.state().picks,
        [range(date(2026, 1, 9), date(2026, 1, 12))]
    );
}

#[test]
fn the_days_up_to_the_pointer_preview_the_range_and_follow_it() {
    let mut app = app(two());
    click_day(&mut app, date(2026, 1, 20));
    hover_day(&mut app, date(2026, 1, 21));
    let near = band(&app);
    assert_eq!(near.len(), 1);
    // The pointer goes down a week, and the band follows it.
    hover_day(&mut app, date(2026, 1, 26));
    let down = band(&app);
    assert_eq!(down.len(), 2, "a strip for each week");
    // And on into the next month, with no message sent.
    hover_day(&mut app, date(2026, 2, 10));
    assert!(band(&app).len() > down.len());
    assert!(app.state().picks.is_empty());
    // A day before the first one reverses the range.
    hover_day(&mut app, date(2026, 1, 19));
    assert_eq!(band(&app).len(), 1);
    // The keys take the preview from a pointer that rests.
    app.context.action(grid(&app), Action::Focus);
    app.frame();
    press(&mut app, &[Key::ArrowRight]);
    assert_eq!(cursor(&app), "2026-01-21");
    let strips = band(&app);
    let first = app
        .context
        .node(cell(&app, date(2026, 1, 20)))
        .unwrap()
        .bounds;
    let last = app
        .context
        .node(cell(&app, date(2026, 1, 21)))
        .unwrap()
        .bounds;
    assert_eq!(strips.len(), 1);
    assert_eq!(strips[0].x + strips[0].width, last.x + last.width / 2.0);
    assert_eq!(strips[0].x, first.x + first.width / 2.0);
}

/// The days a band now reaches are damaged when the pointer moves, though
/// only the days under it changed state: a renderer repaints no more.
#[test]
fn moving_the_pointer_damages_the_days_the_preview_now_reaches() {
    let view = |ui: &mut Ui<'_, ()>| {
        ui.keyed("calendar", |ui| {
            let calendar = RangeCalendar::new("Period").months(2);
            ui.range_calendar(calendar.today(date(2026, 1, 15)), None, |_| ());
        });
        ui.keyed("other", |ui| {
            ui.button("Other");
        });
    };
    let mut context = Context::new();
    let run = |context: &mut Context| context.run(ROOT, &mut MonospaceMeasurer, view);
    run(&mut context);
    let day = |context: &Context, month: usize, row: usize, column: usize| {
        let path = ["calendar", "$grid", "$months", &format!("m{month}")]
            .map(String::from)
            .into_iter()
            .chain([format!("w{row}"), format!("d{column}")])
            .collect::<Vec<_>>();
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let bounds = context.node(context.find(&path).unwrap()).unwrap().bounds;
        Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        }
    };
    // 20 January is in the fourth week of January's grid, on a Tuesday.
    let start = day(&context, 0, 3, 1);
    click(&mut context, start);
    run(&mut context);
    // The keys are elsewhere, so the calendar is not damaged for having them.
    support::key(&mut context, Key::Tab);
    run(&mut context);
    assert_ne!(context.focused(), context.find(&["calendar", "$grid"]));
    context.event(Event::pointer_moved(day(&context, 0, 3, 2)));
    run(&mut context);
    // To the Monday after, and 24 January is in neither day's own box.
    context.event(Event::pointer_moved(day(&context, 0, 4, 0)));
    run(&mut context);
    let reached = day(&context, 0, 3, 5);
    assert!(
        context
            .damage_regions()
            .iter()
            .any(|rect| rect.contains(reached)),
        "{reached:?} is not in {:?}",
        context.damage_regions()
    );
}

#[test]
fn the_band_goes_through_the_months_that_are_not_shown() {
    // The range ends in March, which two months from January do not show,
    // but the dimmed days after February's last are in it.
    let app = app(Periods {
        range: Some(range(date(2026, 1, 20), date(2026, 3, 10))),
        ..two()
    });
    let between = named(&app, "in range");
    assert!(between.contains(&"2026-03-01".into()), "{between:?}");
    assert!(
        named(&app, "range end").is_empty(),
        "the end is not on show"
    );
    assert_eq!(named(&app, "range start"), ["2026-01-20"]);
    // The band runs to the right edge of the last week it reaches.
    let february = find(&app, &["calendar", "$grid", "$months", "m1"]).unwrap();
    let edge = app.context.node(february).unwrap().bounds;
    assert!(
        band(&app)
            .iter()
            .any(|strip| { (strip.x + strip.width - (edge.x + edge.width)).abs() < 0.5 })
    );
}

#[test]
fn a_day_of_the_month_beside_is_not_marked_twice() {
    // 5 February is a dimmed day of January's grid as well as a day of
    // February's own.
    let app = app(Periods {
        range: Some(range(date(2026, 1, 20), date(2026, 2, 5))),
        ..two()
    });
    assert_eq!(named(&app, "range end"), ["2026-02-05"]);
    let selected: Vec<_> = cells(&app)
        .into_iter()
        .filter(|(_, _, _, id)| app.context.node(*id).unwrap().selected == Some(true))
        .map(|(_, _, _, id)| label(&app, id))
        .collect();
    let mut once = selected.clone();
    once.sort();
    once.dedup();
    assert_eq!(selected.len(), once.len(), "{selected:?}");
    // The dimmed copy of 1 February in January's grid is plain.
    let january_tail = day(&app, 0, 4, 6);
    assert_eq!(label(&app, january_tail), "2026-02-01");
    assert_eq!(
        app.context.node(january_tail).unwrap().selected,
        Some(false)
    );
    // Without the second month it is a day of the range there.
    let mut single = Periods {
        months: 1,
        ..Periods::default()
    };
    single.range = Some(range(date(2026, 1, 20), date(2026, 2, 5)));
    let single = self::app(single);
    let tail = day(&single, 0, 4, 6);
    assert_eq!(label(&single, tail), "2026-02-01, in range");
    assert_eq!(single.context.node(tail).unwrap().selected, Some(true));
}

#[test]
fn one_pair_of_buttons_turns_every_month_by_one() {
    let mut app = app(two());
    let buttons = |app: &Driven<Periods>, path: &[&str]| app.context.find(path);
    assert!(buttons(&app, &["calendar", "$header", "h0", "$previous"]).is_some());
    assert!(buttons(&app, &["calendar", "$header", "h1", "$next"]).is_some());
    // Nothing between the months to turn them separately.
    assert!(buttons(&app, &["calendar", "$header", "h0", "$next"]).is_none());
    assert!(buttons(&app, &["calendar", "$header", "h1", "$previous"]).is_none());
    let next = find(&app, &["calendar", "$header", "h1", "$next"]).unwrap();
    tap(&mut app, next);
    app.frame();
    assert_eq!(
        (title(&app, 0), title(&app, 1)),
        ("February 2026".into(), "March 2026".into())
    );
    let previous = find(&app, &["calendar", "$header", "h0", "$previous"]).unwrap();
    tap(&mut app, previous);
    tap(&mut app, previous);
    app.frame();
    assert_eq!(
        (title(&app, 0), title(&app, 1)),
        ("December 2025".into(), "January 2026".into())
    );
    assert!(app.state().picks.is_empty());
    // The first end stays while the months are turned, so a range can start
    // in one month and end in another that was not on show.
    click_day(&mut app, date(2025, 12, 20));
    let next = find(&app, &["calendar", "$header", "h1", "$next"]).unwrap();
    for _ in 0..3 {
        tap(&mut app, next);
        app.frame();
    }
    assert_eq!(title(&app, 0), "March 2026");
    click_day(&mut app, date(2026, 4, 2));
    assert_eq!(
        app.state().picks,
        [range(date(2025, 12, 20), date(2026, 4, 2))]
    );
}

#[test]
fn the_keys_go_on_into_the_next_month_on_show_and_turn_the_page_at_the_last() {
    let mut app = focused(Periods {
        range: Some(range(date(2026, 1, 30), date(2026, 1, 31))),
        ..two()
    });
    assert_eq!(cursor(&app), "2026-01-30, range start");
    press(&mut app, &[Key::ArrowRight, Key::ArrowRight]);
    assert_eq!(cursor(&app), "2026-02-01");
    assert_eq!(
        (title(&app, 0), title(&app, 1)),
        ("January 2026".into(), "February 2026".into())
    );
    press(&mut app, &[Key::PageDown]);
    assert_eq!(cursor(&app), "2026-03-01");
    assert_eq!(
        (title(&app, 0), title(&app, 1)),
        ("February 2026".into(), "March 2026".into())
    );
    press(&mut app, &[Key::PageUp, Key::PageUp]);
    assert_eq!(cursor(&app), "2026-01-01");
    assert_eq!(title(&app, 0), "January 2026");
    // Down a week past the last day of the last month turns the page by one.
    press(&mut app, &[Key::PageDown]);
    press(&mut app, &[Key::ArrowDown; 4]);
    assert_eq!(cursor(&app), "2026-03-01");
    assert_eq!(
        (title(&app, 0), title(&app, 1)),
        ("February 2026".into(), "March 2026".into())
    );
    assert!(app.state().picks.is_empty(), "moving picks nothing");
}

#[test]
fn the_cursor_ring_is_drawn_in_the_month_that_holds_it() {
    let mut app = focused(two());
    press(&mut app, &[Key::PageDown]);
    assert_eq!(cursor(&app), "2026-02-15");
    let id = app
        .context
        .node(grid(&app))
        .unwrap()
        .active_descendant
        .unwrap();
    assert_eq!(id, cell(&app, date(2026, 2, 15)));
    let focus = app.context.theme().focus;
    let cell = app.context.node(id).unwrap().bounds;
    let inside = |point: Point| cell.contains(point);
    let ringed = app.context.scene().primitives.iter().any(|primitive| {
        matches!(primitive, Primitive::Path { path, stroke: Some(stroke), .. }
        if stroke.color == focus
            && path.segments().iter().all(|segment| match *segment {
                Segment::Move(to)
                | Segment::Line(to)
                | Segment::Quad(_, to)
                | Segment::Cubic(_, _, to) => inside(to),
                _ => true,
            }))
    });
    assert!(ringed, "no ring around {cell:?}");
    assert!(cell.x > 300.0, "February is the second month: {cell:?}");
}

#[test]
fn it_takes_the_options_of_a_calendar() {
    let mut app = app(Periods {
        first: Some(Weekday::Sunday),
        min: Some(date(2026, 1, 10)),
        max: Some(date(2026, 2, 20)),
        ..two()
    });
    // 1 January 2026 is a Thursday: the first row starts on Sunday 28 December.
    assert_eq!(label(&app, day(&app, 0, 0, 0)), "2025-12-28");
    let disabled = |app: &Driven<Periods>, date| {
        app.context
            .node(cell(app, date))
            .unwrap()
            .semantics
            .disabled
    };
    assert!(disabled(&app, date(2026, 1, 9)));
    assert!(!disabled(&app, date(2026, 1, 10)));
    assert!(!disabled(&app, date(2026, 2, 20)));
    assert!(disabled(&app, date(2026, 2, 21)));
    // A day that cannot be picked is not an end.
    let before = cell(&app, date(2026, 1, 9));
    assert!(!app.context.action(before, Action::Activate));
    click_day(&mut app, date(2026, 1, 10));
    click_day(&mut app, date(2026, 2, 20));
    assert_eq!(
        app.state().picks,
        [range(date(2026, 1, 10), date(2026, 2, 20))]
    );
    // The one pair of buttons stops where no day can be picked.
    let next = find(&app, &["calendar", "$header", "h1", "$next"]).unwrap();
    assert!(app.context.node(next).unwrap().semantics.disabled);
    // Today has its dot, in the month it is in.
    let accent = app.context.theme().accent;
    let dot =
        app.context.scene().primitives.iter().any(
            |primitive| matches!(primitive, Primitive::Quad { color, .. } if *color == accent),
        );
    assert!(dot);
}

/// A range the application gives is drawn in full, whatever `min` and `max`
/// are: the two only disable days, and the user cannot pick a range from or
/// to one of those, so a range between two days that can be picked never has
/// a disabled one in it.
#[test]
fn a_range_the_application_gives_is_drawn_in_full_over_disabled_days() {
    let app = app(Periods {
        range: Some(range(date(2026, 1, 5), date(2026, 2, 5))),
        min: Some(date(2026, 1, 10)),
        max: Some(date(2026, 1, 25)),
        ..two()
    });
    let jan_7 = cell(&app, date(2026, 1, 7));
    assert!(app.context.node(jan_7).unwrap().semantics.disabled);
    assert_eq!(label(&app, jan_7), "2026-01-07, in range");
    assert_eq!(named(&app, "range start"), ["2026-01-05"]);
}

/// The strip under the days of one week, for a range inside it.
fn week_strip(app: &Driven<Periods>, from: Date, to: Date) -> (Rect, Rect, Rect) {
    let strips = band(app);
    assert_eq!(strips.len(), 1, "{strips:?}");
    let bounds = |date| app.context.node(cell(app, date)).unwrap().bounds;
    (strips[0], bounds(from), bounds(to))
}

#[test]
fn the_band_runs_from_the_middle_of_one_end_to_the_middle_of_the_other_mirrored_in_rtl() {
    let mut app = app(Periods {
        range: Some(range(date(2026, 1, 20), date(2026, 1, 23))),
        ..two()
    });
    let (strip, start, end) = week_strip(&app, date(2026, 1, 20), date(2026, 1, 23));
    assert_eq!(strip.x, start.x + start.width / 2.0);
    assert_eq!(strip.x + strip.width, end.x + end.width / 2.0);
    app.context.set_direction(Direction::Rtl);
    app.frame();
    let (strip, start, end) = week_strip(&app, date(2026, 1, 20), date(2026, 1, 23));
    assert!(start.x > end.x, "the start is toward the right");
    assert_eq!(strip.x, end.x + end.width / 2.0);
    assert_eq!(strip.x + strip.width, start.x + start.width / 2.0);
    // A range that wraps to the next week is a strip for each week.
    app.state_mut().range = Some(range(date(2026, 1, 22), date(2026, 1, 27)));
    app.frame();
    assert_eq!(band(&app).len(), 2);
}

/// Blends `top` over `under` the way the renderers do, in linear light.
fn over(top: Color, under: Color) -> Color {
    let (top, under) = (top.linear(), under.linear());
    let mix = |t: f32, u: f32| {
        let light = t * top[3] + u * (1.0 - top[3]);
        let encoded = if light <= 0.003_130_8 {
            light * 12.92
        } else {
            1.055 * light.powf(1.0 / 2.4) - 0.055
        };
        (encoded * 255.0).round() as u8
    };
    Color::rgb(
        mix(top[0], under[0]),
        mix(top[1], under[1]),
        mix(top[2], under[2]),
    )
}

#[test]
fn the_text_on_the_band_meets_4_5_to_1_in_every_built_in_theme() {
    for (name, theme) in [
        ("dark", Theme::dark()),
        ("light", Theme::light()),
        ("high contrast", Theme::high_contrast()),
        ("high contrast light", Theme::high_contrast_light()),
    ] {
        let mut context = Context::new();
        context.set_theme(theme.clone());
        let mut app = Driven::in_context(context, ROOT, two(), view);
        app.state_mut().range = Some(range(date(2026, 1, 20), date(2026, 1, 23)));
        app.frame();
        let strip = band(&app)[0];
        // The colour the renderer puts down is that of the strip itself.
        let color = app
            .context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Quad { rect, color, .. } if *rect == strip => Some(*color),
                _ => None,
            })
            .unwrap();
        for (behind, under) in [
            ("window", theme.window),
            ("surface", theme.surface),
            ("popup", theme.popup),
        ] {
            let blended = over(color, under);
            for (what, text) in [("text", theme.text), ("text muted", theme.text_muted)] {
                let ratio = text.contrast_ratio(blended);
                assert!(
                    ratio >= 4.5,
                    "{what} on the band over the {behind} in {name}: {ratio}"
                );
            }
        }
    }
}

#[test]
fn it_keeps_what_calendar_does_for_one_month() {
    // A calendar of one month has the structure of `Calendar`, so a range can
    // be picked from the same paths.
    let mut app = app(Periods {
        months: 1,
        today: Some(date(2026, 1, 15)),
        ..Periods::default()
    });
    let first = find(&app, &["calendar", "$grid", "w3", "d0"]).unwrap();
    assert_eq!(label(&app, first), "2026-01-19");
    tap(&mut app, first);
    app.frame();
    click_day(&mut app, date(2026, 1, 25));
    assert_eq!(
        app.state().picks,
        [range(date(2026, 1, 19), date(2026, 1, 25))]
    );
    assert_eq!(
        app.context.node(grid(&app)).unwrap().semantics.role,
        Role::Grid
    );
    let next = find(&app, &["calendar", "$header", "$next"]).unwrap();
    tap(&mut app, next);
    app.frame();
    assert_eq!(title(&app, 0), "February 2026");
}

#[test]
fn a_range_the_application_gives_replaces_an_unfinished_one() {
    let mut app = app(two());
    click_day(&mut app, date(2026, 1, 20));
    app.state_mut().range = Some(range(date(2026, 1, 12), date(2026, 1, 23)));
    app.frame();
    let start = cell(&app, date(2026, 1, 12));
    assert_eq!(app.context.node(start).unwrap().selected, Some(true));
}

#[test]
fn a_first_end_the_limits_have_since_disabled_is_dropped() {
    let mut app = app(two());
    click_day(&mut app, date(2026, 1, 5));
    app.state_mut().min = Some(date(2026, 1, 10));
    app.frame();
    click_day(&mut app, date(2026, 1, 20));
    assert!(app.state().picks.is_empty(), "{:?}", app.state().picks);
    click_day(&mut app, date(2026, 1, 22));
    assert_eq!(
        app.state().picks,
        [range(date(2026, 1, 20), date(2026, 1, 22))]
    );
}

/// Two months from January 2026, declared with `range_calendar_with`.
fn told() -> Periods {
    Periods {
        with: true,
        ..two()
    }
}

#[test]
fn each_pick_is_told_as_it_happens_and_so_is_escape_dropping_the_first() {
    let mut app = focused(told());
    let (from, to) = (date(2026, 1, 20), date(2026, 2, 10));
    click_day(&mut app, from);
    assert_eq!(app.state().told, [RangePick::Start(from)]);
    click_day(&mut app, to);
    assert_eq!(app.state().told[1..], [RangePick::Range(range(from, to))]);
    // With nothing to drop, Escape says nothing.
    press(&mut app, &[Key::Escape]);
    assert_eq!(app.state().told.len(), 2);
    click_day(&mut app, from);
    press(&mut app, &[Key::Escape]);
    assert_eq!(
        app.state().told[2..],
        [RangePick::Start(from), RangePick::Cleared]
    );
    app.frame();
    assert_eq!(app.state().told.len(), 4, "told once");
}

#[test]
fn another_range_from_the_application_drops_the_first_pick_and_says_so() {
    let mut app = app(told());
    let from = date(2026, 1, 20);
    click_day(&mut app, from);
    app.state_mut().range = Some(range(date(2026, 2, 1), date(2026, 2, 3)));
    app.frame();
    app.frame();
    app.frame();
    assert_eq!(
        app.state().told,
        [RangePick::Start(from), RangePick::Cleared]
    );
}

#[test]
fn limits_that_disable_the_first_pick_drop_it_and_say_so() {
    let mut app = app(told());
    let from = date(2026, 1, 20);
    click_day(&mut app, from);
    app.state_mut().min = Some(date(2026, 1, 25));
    app.frame();
    app.frame();
    app.frame();
    assert_eq!(
        app.state().told,
        [RangePick::Start(from), RangePick::Cleared]
    );
}

/// `months` months from December 2026 with the whole of that year picked, in
/// an application that shows the month it is asked for.
fn turned(months: usize) -> Periods {
    Periods {
        months,
        range: Some(range(date(2026, 1, 1), date(2026, 12, 31))),
        month: Some(date(2026, 12, 17)),
        follows: true,
        ..Periods::default()
    }
}

/// A click on `$previous` or `$next`, without the frame after it.
fn turn(app: &mut Driven<Periods>, button: &str) {
    let months = app.state().months;
    let outer = if button == "$next" { months - 1 } else { 0 };
    let outer = format!("h{outer}");
    let path = if months == 1 {
        vec!["calendar", "$header", button]
    } else {
        vec!["calendar", "$header", &outer, button]
    };
    let button = find(app, &path).unwrap();
    tap(app, button);
}

#[test]
fn it_shows_the_month_it_is_given_whatever_the_range_is() {
    for months in [1, 2] {
        let mut app = focused(turned(months));
        assert_eq!(title(&app, 0), "December 2026");
        assert_eq!(cursor(&app), "2026-12-01, in range");
        // As a preset does: another range, and a month that it does not begin in.
        let state = app.state_mut();
        state.range = Some(range(date(2026, 4, 1), date(2026, 6, 30)));
        state.month = Some(date(2026, 5, 1));
        app.frame();
        assert_eq!(title(&app, 0), "May 2026");
        assert_eq!(cursor(&app), "2026-05-01, in range");
        assert!(app.state().told.is_empty());
        assert!(app.state().asked.is_empty());
    }
}

#[test]
fn its_buttons_and_keys_ask_for_a_month_and_wait_for_it() {
    let mut app = focused(Periods {
        follows: false,
        ..turned(2)
    });
    turn(&mut app, "$next");
    app.frame();
    assert_eq!(app.state().asked, [date(2027, 1, 1)]);
    assert_eq!(title(&app, 0), "December 2026", "it is not turned");
    // The second month is on show, and the one after it is not.
    press(&mut app, &[Key::PageDown]);
    assert_eq!(cursor(&app), "2027-01-01");
    assert_eq!(app.state().asked.len(), 1);
    press(&mut app, &[Key::PageDown]);
    assert_eq!(app.state().asked[1..], [date(2027, 1, 1)]);
    assert_eq!(title(&app, 0), "December 2026");
    app.state_mut().follows = true;
    turn(&mut app, "$previous");
    app.frame();
    assert_eq!(app.state().asked[2..], [date(2026, 11, 1)]);
    assert_eq!(title(&app, 0), "November 2026");
}

#[test]
fn a_pick_sends_only_the_pick_and_leaves_the_month_to_the_application() {
    let mut app = app(turned(1));
    // 1 January is a dimmed day of the last week but one.
    let dimmed = day(&app, 0, 4, 4);
    tap(&mut app, dimmed);
    app.frame();
    assert_eq!(app.state().told, [RangePick::Start(date(2027, 1, 1))]);
    assert!(app.state().asked.is_empty());
    assert_eq!(title(&app, 0), "December 2026");
}

#[test]
fn a_first_pick_stays_while_the_application_turns_the_months() {
    for months in [1, 2] {
        let mut app = app(turned(months));
        let (from, to) = (date(2026, 12, 16), date(2027, 2, 3));
        click_day(&mut app, from);
        for _ in 0..2 {
            turn(&mut app, "$next");
            app.frame();
        }
        assert_eq!(title(&app, 0), "February 2027");
        click_day(&mut app, to);
        let state = app.state();
        assert_eq!(
            state.told,
            [RangePick::Start(from), RangePick::Range(range(from, to))]
        );
        assert_eq!(state.asked, [date(2027, 1, 1), date(2027, 2, 1)]);
    }
}

#[test]
fn picks_and_turns_within_a_frame_all_count() {
    let mut app = app(turned(2));
    let (from, to) = (date(2026, 12, 16), date(2027, 1, 20));
    let first = cell(&app, from);
    tap(&mut app, first);
    turn(&mut app, "$next");
    app.frame();
    let second = cell(&app, to);
    tap(&mut app, second);
    turn(&mut app, "$next");
    turn(&mut app, "$next");
    for _ in 0..3 {
        app.frame();
    }
    let state = app.state();
    assert_eq!(
        state.told,
        [RangePick::Start(from), RangePick::Range(range(from, to))]
    );
    // Of two turns in a frame it asks for the month they lead to.
    assert_eq!(state.asked, [date(2027, 1, 1), date(2027, 3, 1)]);
    assert_eq!(title(&app, 0), "March 2027");
}

#[test]
fn a_preset_drops_a_first_pick_and_shows_its_month() {
    let mut app = app(turned(1));
    let from = date(2026, 12, 16);
    click_day(&mut app, from);
    let state = app.state_mut();
    state.range = Some(range(date(2026, 1, 1), date(2026, 6, 30)));
    state.month = Some(date(2026, 6, 1));
    for _ in 0..3 {
        app.frame();
    }
    assert_eq!(
        app.state().told,
        [RangePick::Start(from), RangePick::Cleared]
    );
    assert_eq!(title(&app, 0), "June 2026");
    assert_eq!(named(&app, "range end"), ["2026-06-30"]);
}

/// The same range is no news to the calendar, which another key starts over.
#[test]
fn a_preset_of_the_range_it_has_is_shown_under_another_key() {
    let year = range(date(2026, 1, 1), date(2026, 12, 31));
    let mut app = Driven::new(ROOT, "one", move |key: &&str, ui| {
        ui.keyed(*key, |ui| {
            let (told, asked) = (on(|_, _: RangePick| ()), on(|_, _: Date| ()));
            ui.range_calendar_month("Period", Some(year), date(2026, 12, 1), told, asked);
        });
    });
    let value = |app: &Driven<&str>| {
        let grid = app.context.find(&[*app.state(), "$grid"]).unwrap();
        app.context.node(grid).unwrap().value.unwrap()
    };
    let day = center(&app.context, &["one", "$grid", "w2", "d2"]);
    click(&mut app.context, day);
    app.frame();
    assert_eq!(value(&app), "Range from 2026-12-16, pick the last day");
    *app.state_mut() = "another";
    app.frame();
    assert_eq!(value(&app), "2026-01-01 to 2026-12-31");
}
