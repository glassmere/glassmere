#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::Style;
use glassmere_core::app::Action as Msg;
use glassmere_core::kernel::{Control, Element, Kind, WidgetKey, WidgetKind};
use glassmere_core::{
    Action, Context, Date, Direction, Event, Key, MessageArg, Messages, Modifiers,
    MonospaceMeasurer, NodeId, Role, Ui, Weekday,
};
use glassmere_scene::{Point, Primitive, Rect, Segment, Size};
use glassmere_widgets::{Calendar, UiWidgets};
use support::{Driven, center, click, on};

const ROOT: Size = Size::new(500.0, 500.0);

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a date that exists")
}

#[derive(Default)]
struct Dates {
    selected: Option<Date>,
    picks: Vec<Date>,
    min: Option<Date>,
    max: Option<Date>,
    first: Option<Weekday>,
    today: Option<Date>,
}

fn view(state: &Dates, ui: &mut Ui<'_, Msg<Dates>>) {
    let mut calendar = Calendar::new("Departure");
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
    ui.keyed("calendar", |ui| {
        ui.calendar(
            calendar,
            state.selected,
            on(|s: &mut Dates, date: Date| {
                s.selected = Some(date);
                s.picks.push(date);
            }),
        )
    });
}

fn app(state: Dates) -> Driven<Dates> {
    Driven::new(ROOT, state, view)
}

fn selected(date: Date) -> Dates {
    Dates {
        selected: Some(date),
        ..Dates::default()
    }
}

fn key(context: &mut Context, key: Key) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

fn grid(app: &Driven<Dates>) -> NodeId {
    app.context.find(&["calendar", "$grid"]).unwrap()
}

/// The day in this row and column of the grid.
fn day(app: &Driven<Dates>, row: usize, column: usize) -> NodeId {
    let (week, day) = (format!("w{row}"), format!("d{column}"));
    app.context
        .find(&["calendar", "$grid", &week, &day])
        .unwrap()
}

fn name(app: &Driven<Dates>, id: NodeId) -> String {
    app.context.node(id).unwrap().semantics.label
}

fn title(app: &Driven<Dates>) -> String {
    let id = app
        .context
        .find(&["calendar", "$header", "$title"])
        .unwrap();
    name(app, id)
}

/// The name of the day the keys are on.
fn cursor(app: &Driven<Dates>) -> String {
    let id = app.context.node(grid(app)).unwrap().active_descendant;
    name(app, id.expect("the grid reports the day under the cursor"))
}

/// The name of the day that is marked selected.
fn marked(app: &Driven<Dates>) -> String {
    let id = (0..6)
        .flat_map(|row| (0..7).map(move |column| (row, column)))
        .map(|(row, column)| day(app, row, column))
        .find(|id| app.context.node(*id).unwrap().selected == Some(true))
        .expect("a day is selected");
    name(app, id)
}

fn disabled(app: &Driven<Dates>, id: NodeId) -> bool {
    app.context.node(id).unwrap().semantics.disabled
}

/// The names of the days the scene marks as today: those with an accent dot
/// drawn inside them.
fn today_marks(app: &Driven<Dates>) -> Vec<String> {
    let accent = app.context.theme().accent;
    let dots: Vec<Rect> = app
        .context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, color, .. } if *color == accent => Some(*rect),
            _ => None,
        })
        .collect();
    (0..6)
        .flat_map(|row| (0..7).map(move |column| (row, column)))
        .map(|(row, column)| day(app, row, column))
        .filter(|id| {
            let cell = app.context.node(*id).unwrap().bounds;
            dots.iter().any(|dot| {
                dot.x >= cell.x
                    && dot.y >= cell.y
                    && dot.x + dot.width <= cell.x + cell.width
                    && dot.y + dot.height <= cell.y + cell.height
            })
        })
        .map(|id| name(app, id))
        .collect()
}

fn focused(state: Dates) -> Driven<Dates> {
    let mut app = app(state);
    let grid = grid(&app);
    assert!(app.context.action(grid, Action::Focus));
    app.frame();
    assert_eq!(app.context.focused(), Some(grid));
    app
}

fn press(app: &mut Driven<Dates>, keys: &[Key]) {
    for pressed in keys {
        key(&mut app.context, *pressed);
        app.frame();
    }
}

#[test]
fn it_starts_at_the_selection_then_the_minimum_then_a_fixed_month() {
    assert_eq!(title(&app(selected(date(2026, 9, 21)))), "September 2026");
    let from_min = Dates {
        min: Some(date(2031, 3, 10)),
        ..Dates::default()
    };
    assert_eq!(title(&app(from_min)), "March 2031");
    assert_eq!(title(&app(Dates::default())), "January 2000");
    // Whatever it starts from is kept to the days that can be picked.
    let capped = Dates {
        max: Some(date(1999, 6, 15)),
        ..Dates::default()
    };
    assert_eq!(title(&app(capped)), "June 1999");
}

#[test]
fn it_starts_at_today_after_the_selection_and_before_the_minimum() {
    let today = date(2026, 11, 15);
    let only_today = Dates {
        today: Some(today),
        ..Dates::default()
    };
    assert_eq!(title(&app(only_today)), "November 2026");
    let with_min = Dates {
        today: Some(today),
        min: Some(date(2026, 3, 10)),
        ..Dates::default()
    };
    assert_eq!(title(&app(with_min)), "November 2026");
    let with_selection = Dates {
        today: Some(today),
        selected: Some(date(2026, 9, 21)),
        min: Some(date(2026, 3, 10)),
        ..Dates::default()
    };
    assert_eq!(title(&app(with_selection)), "September 2026");
    // The days that can be picked still decide: today is out of them.
    let capped = Dates {
        today: Some(today),
        max: Some(date(2026, 10, 20)),
        ..Dates::default()
    };
    assert_eq!(title(&app(capped)), "October 2026");
    // The keys start from the month on show.
    let mut app = focused(Dates {
        today: Some(today),
        ..Dates::default()
    });
    assert_eq!(cursor(&app), "2026-11-15");
    press(&mut app, &[Key::Enter]);
    assert_eq!(app.state().picks, [today]);
}

#[test]
fn today_is_marked_with_a_dot_whatever_else_the_day_is() {
    let marks = |state: Dates| today_marks(&app(state));
    assert!(marks(selected(date(2026, 9, 21))).is_empty(), "no today");
    let on_show = |today| Dates {
        today: Some(today),
        selected: Some(date(2026, 9, 21)),
        ..Dates::default()
    };
    // A day of its own, away from the selection.
    let app_today = app(on_show(date(2026, 9, 17)));
    assert_eq!(today_marks(&app_today), ["2026-09-17"]);
    assert_eq!(marked(&app_today), "2026-09-21");
    // The selection's fill does not hide it, and the cursor's ring is on
    // top of it.
    assert_eq!(marks(on_show(date(2026, 9, 21))), ["2026-09-21"]);
    let keys = focused(on_show(date(2026, 9, 21)));
    assert_eq!(cursor(&keys), "2026-09-21");
    assert_eq!(today_marks(&keys), ["2026-09-21"]);
    // A day of the next month that is on show, dimmed.
    assert_eq!(marks(on_show(date(2026, 10, 2))), ["2026-10-02"]);
    // A day that cannot be picked.
    let before = Dates {
        min: Some(date(2026, 9, 20)),
        ..on_show(date(2026, 9, 17))
    };
    let app_before = app(before);
    assert!(disabled(&app_before, day(&app_before, 2, 3)));
    assert_eq!(today_marks(&app_before), ["2026-09-17"]);
}

/// The ring around the day the keys act on is the rounded rectangle of the
/// other focus rings, with arcs for corners, half its stroke inside the cell.
#[test]
fn the_cursor_ring_is_a_rounded_rectangle_inside_its_cell() {
    let app = focused(selected(date(2026, 9, 21)));
    let id = app.context.node(grid(&app)).unwrap().active_descendant;
    let cell = app.context.node(id.unwrap()).unwrap().bounds;
    let ring = app
        .context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Path { path, .. } => {
                let mut ends = path.segments().iter().filter_map(|segment| match *segment {
                    Segment::Move(to)
                    | Segment::Line(to)
                    | Segment::Quad(_, to)
                    | Segment::Cubic(_, _, to) => Some(to),
                    _ => None,
                });
                let inside = |point: Point| {
                    point.x >= cell.x
                        && point.x <= cell.x + cell.width
                        && point.y >= cell.y
                        && point.y <= cell.y + cell.height
                };
                ends.all(inside).then_some(path)
            }
            _ => None,
        })
        .expect("a ring inside the cursor's day");
    let segments = ring.segments();
    assert!(segments.iter().any(|s| matches!(s, Segment::Cubic(..))));
    assert!(!segments.iter().any(|s| matches!(s, Segment::Quad(..))));
}

/// The boxes of what is drawn in the colour of the focus rings.
fn rings(app: &Driven<Dates>) -> Vec<Rect> {
    let focus = app.context.theme().focus;
    let drawn = app.context.scene().primitives.iter();
    drawn
        .filter_map(|primitive| match primitive {
            Primitive::Path {
                path,
                stroke: Some(stroke),
                ..
            } if stroke.color == focus => Some(path.bounds()),
            Primitive::Quad { rect, color, .. } if *color == focus => Some(*rect),
            _ => None,
        })
        .collect()
}

#[test]
fn the_only_ring_is_the_cursors_and_it_shows_after_a_key_and_not_after_a_click() {
    let mut app = app(selected(date(2026, 9, 21)));
    let wednesday = center(&app.context, &["calendar", "$grid", "w2", "d2"]);
    click(&mut app.context, wednesday);
    app.frame();
    assert_eq!(app.context.focused(), Some(grid(&app)));
    assert_eq!(cursor(&app), "2026-09-16");
    assert!(rings(&app).is_empty(), "on the day that was clicked");
    let next = center(&app.context, &["calendar", "$header", "$next"]);
    click(&mut app.context, next);
    app.frame();
    assert_eq!(cursor(&app), "2026-10-16");
    assert!(rings(&app).is_empty(), "on a day that nobody picked");
    // The grid has no ring of its own around that of the day.
    key(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(cursor(&app), "2026-10-17");
    let cell = app.context.node(day(&app, 2, 5)).unwrap().bounds;
    let drawn = rings(&app);
    assert_eq!(drawn.len(), 1);
    let ring = drawn[0];
    assert!(ring.x >= cell.x && ring.x + ring.width <= cell.x + cell.width);
    click(&mut app.context, next);
    app.frame();
    assert!(rings(&app).is_empty(), "the pointer is used again");
}

#[test]
fn the_mark_follows_the_month_on_show_and_moves_with_the_application() {
    let mut app = app(Dates {
        today: Some(date(2026, 9, 17)),
        selected: Some(date(2026, 9, 21)),
        ..Dates::default()
    });
    assert_eq!(today_marks(&app), ["2026-09-17"]);
    let next = center(&app.context, &["calendar", "$header", "$next"]);
    click(&mut app.context, next);
    app.frame();
    assert_eq!(title(&app), "October 2026");
    assert!(today_marks(&app).is_empty(), "today is not on show");
    let previous = center(&app.context, &["calendar", "$header", "$previous"]);
    click(&mut app.context, previous);
    app.frame();
    assert_eq!(today_marks(&app), ["2026-09-17"]);
    // A new day, as when the application's clock passes midnight.
    app.state_mut().today = Some(date(2026, 9, 18));
    app.frame();
    assert_eq!(today_marks(&app), ["2026-09-18"]);
    // The semantics are the same with and without it.
    let cell = app.context.node(day(&app, 2, 4)).unwrap();
    assert_eq!(cell.semantics.role, Role::Cell);
    assert_eq!(cell.semantics.label, "2026-09-18");
    assert_eq!(cell.selected, Some(false));
}

#[test]
fn it_lays_out_six_weeks_from_the_first_weekday_with_the_neighbours_dimmed() {
    let mut app = app(selected(date(2026, 9, 21)));
    // 1 September 2026 is a Tuesday.
    assert_eq!(name(&app, day(&app, 0, 0)), "2026-08-31");
    assert_eq!(name(&app, day(&app, 0, 1)), "2026-09-01");
    assert_eq!(name(&app, day(&app, 5, 6)), "2026-10-11");
    let muted = app.context.theme().text_muted;
    let colour = |app: &Driven<Dates>, row, column| {
        app.context
            .details(day(app, row, column))
            .unwrap()
            .style
            .foreground
    };
    assert_eq!(colour(&app, 0, 0), Some(muted));
    assert_eq!(colour(&app, 0, 1), None);
    assert_eq!(colour(&app, 5, 6), Some(muted));
    // Weeks that start on Sunday move every day one column over.
    app.state_mut().first = Some(Weekday::Sunday);
    app.frame();
    assert_eq!(name(&app, day(&app, 0, 0)), "2026-08-30");
    assert_eq!(name(&app, day(&app, 0, 2)), "2026-09-01");
    let names: Vec<_> = (0..7)
        .map(|column| {
            let column = format!("c{column}");
            let id = app
                .context
                .find(&["calendar", "$grid", "$weekdays", &column])
                .unwrap();
            let snapshot = app.context.node(id).unwrap();
            assert_eq!(snapshot.semantics.role, Role::ColumnHeader);
            snapshot.semantics.label
        })
        .collect();
    assert_eq!(
        names,
        [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday"
        ]
    );
}

#[test]
fn the_buttons_show_other_months_across_the_new_year() {
    let mut app = app(selected(date(2026, 12, 15)));
    let next = center(&app.context, &["calendar", "$header", "$next"]);
    click(&mut app.context, next);
    app.frame();
    assert_eq!(title(&app), "January 2027");
    assert!(
        app.state().picks.is_empty(),
        "showing a month picks nothing"
    );
    let previous = center(&app.context, &["calendar", "$header", "$previous"]);
    click(&mut app.context, previous);
    app.frame();
    click(&mut app.context, previous);
    app.frame();
    assert_eq!(title(&app), "November 2026");
    // The calendar has the keyboard after the presses, and its cursor is on
    // the same day of the month on show.
    assert_eq!(app.context.focused(), Some(grid(&app)));
    assert_eq!(cursor(&app), "2026-11-15");
}

#[test]
fn the_month_on_show_stays_until_the_application_selects_another_day() {
    let mut app = app(selected(date(2026, 9, 21)));
    let next = center(&app.context, &["calendar", "$header", "$next"]);
    click(&mut app.context, next);
    app.frame();
    // The same selection again is not news.
    app.state_mut().selected = Some(date(2026, 9, 21));
    app.frame();
    assert_eq!(title(&app), "October 2026");
    app.state_mut().selected = Some(date(2027, 2, 3));
    app.frame();
    assert_eq!(title(&app), "February 2027");
    assert_eq!(marked(&app), "2027-02-03");
}

#[test]
fn the_grid_keeps_its_node_while_the_month_changes() {
    let mut app = app(selected(date(2026, 9, 21)));
    let node = grid(&app);
    let next = center(&app.context, &["calendar", "$header", "$next"]);
    click(&mut app.context, next);
    app.frame();
    assert_eq!(title(&app), "October 2026");
    assert_eq!(grid(&app), node);
}

/// Two kinds of widget, to put under the key of a calendar's grid.
#[derive(Clone, Debug, PartialEq)]
struct Grid;

#[derive(Clone, Debug, PartialEq)]
struct Stranger;

impl WidgetKind for Grid {}
impl WidgetKind for Stranger {}

/// Declares `control` as a `Kind::Widget` under the grid's key, and gives
/// the node `Ui::node_under` found for that key and `asked` before the
/// declaration.
fn under_the_grid_key(context: &mut Context, asked: Kind, control: Control) -> Option<NodeId> {
    let mut found = None;
    context.run(ROOT, &mut MonospaceMeasurer, |ui| {
        let key = WidgetKey::named("$grid");
        found = ui.node_under(&[(&key, asked)]);
        ui.push(Element {
            control,
            ..Element::new(key, Kind::Widget)
        });
    });
    found
}

#[test]
fn node_under_finds_the_grid_by_its_kind_and_not_its_type() {
    let mut context = Context::new();
    let widget = Kind::Widget;
    assert_eq!(
        under_the_grid_key(&mut context, widget, Control::Widget(Box::new(Grid))),
        None
    );
    let node = context.find(&["$grid"]).unwrap();
    // What stands under the key is a widget, so a column is not found there.
    assert_eq!(
        under_the_grid_key(&mut context, Kind::Column, Control::Widget(Box::new(Grid))),
        None
    );
    assert_eq!(
        under_the_grid_key(&mut context, widget, Control::Widget(Box::new(Grid))),
        Some(node)
    );
    // Another type is handed over too, for the frame that replaces it. The
    // calendar reads no month from a node that did not keep one.
    assert_eq!(
        under_the_grid_key(&mut context, widget, Control::Widget(Box::new(Stranger))),
        Some(node)
    );
    assert_ne!(context.find(&["$grid"]), Some(node));
}

#[test]
fn the_arrows_move_by_day_and_week_and_cross_months() {
    let mut app = focused(selected(date(2026, 9, 29)));
    assert_eq!(cursor(&app), "2026-09-29");
    press(&mut app, &[Key::ArrowRight]);
    assert_eq!(cursor(&app), "2026-09-30");
    press(&mut app, &[Key::ArrowRight]);
    assert_eq!(cursor(&app), "2026-10-01");
    assert_eq!(title(&app), "October 2026");
    press(&mut app, &[Key::ArrowLeft, Key::ArrowLeft]);
    assert_eq!(cursor(&app), "2026-09-29");
    assert_eq!(title(&app), "September 2026");
    press(&mut app, &[Key::ArrowDown]);
    assert_eq!(cursor(&app), "2026-10-06");
    press(&mut app, &[Key::ArrowUp, Key::ArrowUp]);
    assert_eq!(cursor(&app), "2026-09-22");
    assert!(app.state().picks.is_empty(), "moving picks nothing");
}

#[test]
fn the_page_keys_move_by_month_keeping_the_day_where_it_exists() {
    let mut app = focused(selected(date(2027, 1, 31)));
    press(&mut app, &[Key::PageDown]);
    assert_eq!(cursor(&app), "2027-02-28");
    assert_eq!(title(&app), "February 2027");
    press(&mut app, &[Key::PageDown]);
    assert_eq!(cursor(&app), "2027-03-28");
    press(&mut app, &[Key::PageUp, Key::PageUp, Key::PageUp]);
    assert_eq!(cursor(&app), "2026-12-28");
    assert_eq!(title(&app), "December 2026");
}

#[test]
fn home_and_end_go_to_the_ends_of_the_week() {
    // 23 September 2026 is a Wednesday.
    let mut app = focused(selected(date(2026, 9, 23)));
    press(&mut app, &[Key::Home]);
    assert_eq!(cursor(&app), "2026-09-21");
    press(&mut app, &[Key::End]);
    assert_eq!(cursor(&app), "2026-09-27");
    // A week that starts on Sunday ends on Saturday.
    app.state_mut().first = Some(Weekday::Sunday);
    app.frame();
    press(&mut app, &[Key::Home]);
    assert_eq!(cursor(&app), "2026-09-27");
    press(&mut app, &[Key::End]);
    assert_eq!(cursor(&app), "2026-10-03");
    assert_eq!(title(&app), "October 2026");
}

#[test]
fn enter_and_space_pick_the_day_under_the_cursor() {
    let mut app = focused(selected(date(2026, 9, 21)));
    press(&mut app, &[Key::ArrowRight, Key::Enter]);
    assert_eq!(app.state().picks, [date(2026, 9, 22)]);
    assert_eq!(marked(&app), "2026-09-22");
    press(&mut app, &[Key::ArrowDown, Key::Space]);
    assert_eq!(app.state().picks, [date(2026, 9, 22), date(2026, 9, 29)]);
    // Without a selection the cursor still has a day to pick.
    let mut app = focused(Dates {
        min: Some(date(2026, 4, 9)),
        ..Dates::default()
    });
    press(&mut app, &[Key::Enter]);
    assert_eq!(app.state().picks, [date(2026, 4, 9)]);
}

#[test]
fn a_day_is_picked_by_pointer_and_the_month_follows_a_dimmed_one() {
    let mut app = app(selected(date(2026, 9, 21)));
    let point = center(&app.context, &["calendar", "$grid", "w2", "d2"]);
    click(&mut app.context, point);
    app.frame();
    assert_eq!(app.state().picks, [date(2026, 9, 16)]);
    assert_eq!(app.context.focused(), Some(grid(&app)));
    assert_eq!(marked(&app), "2026-09-16");
    assert_eq!(cursor(&app), "2026-09-16");
    // A day of the month before, which is dimmed, is a day like the others.
    let point = center(&app.context, &["calendar", "$grid", "w0", "d0"]);
    click(&mut app.context, point);
    app.frame();
    assert_eq!(app.state().picks.last(), Some(&date(2026, 8, 31)));
    assert_eq!(title(&app), "August 2026");
    // A screen reader activates a day the way a click does.
    let id = day(&app, 1, 3);
    assert!(app.context.action(id, Action::Activate));
    app.frame();
    assert_eq!(app.state().picks.last(), Some(&date(2026, 8, 6)));
}

#[test]
fn days_outside_the_range_are_disabled_and_the_cursor_stops_at_its_ends() {
    let mut app = focused(Dates {
        selected: Some(date(2026, 9, 21)),
        min: Some(date(2026, 9, 10)),
        max: Some(date(2026, 9, 25)),
        ..Dates::default()
    });
    // Sunday 6 September is before the range, Thursday 10 in it, 26 after.
    assert!(disabled(&app, day(&app, 0, 6)));
    assert!(!disabled(&app, day(&app, 1, 3)));
    assert!(!disabled(&app, day(&app, 3, 4)));
    assert!(disabled(&app, day(&app, 3, 5)));
    let before = day(&app, 0, 6);
    assert!(!app.context.action(before, Action::Activate));
    // No other month has a day to pick.
    for button in ["$previous", "$next"] {
        let id = app.context.find(&["calendar", "$header", button]).unwrap();
        assert!(disabled(&app, id), "{button}");
    }
    press(&mut app, &[Key::ArrowUp, Key::ArrowUp, Key::ArrowUp]);
    assert_eq!(cursor(&app), "2026-09-10");
    press(&mut app, &[Key::PageUp, Key::Home]);
    assert_eq!(cursor(&app), "2026-09-10");
    press(&mut app, &[Key::ArrowDown, Key::ArrowDown, Key::ArrowDown]);
    assert_eq!(cursor(&app), "2026-09-25");
    press(&mut app, &[Key::PageDown, Key::End]);
    assert_eq!(cursor(&app), "2026-09-25");
    assert_eq!(title(&app), "September 2026");
    assert!(app.state().picks.is_empty());
    press(&mut app, &[Key::Enter]);
    assert_eq!(app.state().picks, [date(2026, 9, 25)]);
}

#[test]
fn a_month_with_days_in_range_can_be_stepped_to() {
    let mut app = app(Dates {
        selected: Some(date(2026, 9, 21)),
        min: Some(date(2026, 8, 31)),
        max: Some(date(2026, 10, 1)),
        ..Dates::default()
    });
    for button in ["$previous", "$next"] {
        let id = app.context.find(&["calendar", "$header", button]).unwrap();
        assert!(!disabled(&app, id), "{button}");
    }
    let previous = center(&app.context, &["calendar", "$header", "$previous"]);
    click(&mut app.context, previous);
    app.frame();
    assert_eq!(title(&app), "August 2026");
    // Only 31 August of it can be picked, so that is where the cursor lands.
    assert_eq!(cursor(&app), "2026-08-31");
    let id = app
        .context
        .find(&["calendar", "$header", "$previous"])
        .unwrap();
    assert!(disabled(&app, id));
}

#[test]
fn left_and_right_follow_the_reading_direction() {
    let mut app = focused(selected(date(2026, 9, 21)));
    app.context.set_direction(Direction::Rtl);
    app.frame();
    // The first day of the week is at the right.
    let first = app.context.node(day(&app, 1, 0)).unwrap().bounds;
    let last = app.context.node(day(&app, 1, 6)).unwrap().bounds;
    assert!(first.x > last.x);
    // The previous month is toward the start, and points that way.
    let previous = app
        .context
        .find(&["calendar", "$header", "$previous"])
        .unwrap();
    let next = app.context.find(&["calendar", "$header", "$next"]).unwrap();
    assert_eq!(app.context.details(previous).unwrap().text, "›");
    assert_eq!(app.context.details(next).unwrap().text, "‹");
    let (previous, next) = (
        app.context.node(previous).unwrap().bounds,
        app.context.node(next).unwrap().bounds,
    );
    assert!(previous.x > next.x);
    assert_eq!(previous.x, first.x);
    press(&mut app, &[Key::ArrowLeft]);
    assert_eq!(cursor(&app), "2026-09-22");
    press(&mut app, &[Key::ArrowRight, Key::ArrowRight]);
    assert_eq!(cursor(&app), "2026-09-20");
    app.context.set_direction(Direction::Ltr);
    app.frame();
    press(&mut app, &[Key::ArrowLeft]);
    assert_eq!(cursor(&app), "2026-09-19");
}

#[test]
fn assistive_technology_sees_a_grid_of_named_cells_with_the_selection_marked() {
    let app = app(selected(date(2026, 9, 21)));
    let snapshot = app.context.node(grid(&app)).unwrap();
    assert_eq!(snapshot.semantics.role, Role::Grid);
    assert_eq!(snapshot.semantics.label, "Departure");
    assert!(snapshot.semantics.focusable);
    // The selection is told by its cell; only a range has a value of its own.
    assert_eq!(snapshot.value, None);
    assert_eq!(snapshot.collection.unwrap().columns, Some(7));
    // The weekday names and six weeks.
    assert_eq!(snapshot.children.len(), 7);
    let mut selected = Vec::new();
    for row in 0..6 {
        let week = app.context.node(snapshot.children[row + 1]).unwrap();
        assert_eq!(week.semantics.role, Role::Row);
        for column in 0..7 {
            let cell = app.context.node(day(&app, row, column)).unwrap();
            assert_eq!(cell.semantics.role, Role::Cell);
            assert!(!cell.semantics.focusable, "the grid has the keyboard");
            assert_eq!(cell.collection.unwrap().column, Some(column));
            if cell.selected == Some(true) {
                selected.push(cell.semantics.label.clone());
            } else {
                assert_eq!(cell.selected, Some(false));
            }
        }
    }
    assert_eq!(selected, ["2026-09-21"]);
    // Nothing is selected, but the cursor has a day.
    let app = focused(Dates::default());
    assert_eq!(cursor(&app), "2000-01-01");
}

struct Czech;

impl Messages for Czech {
    fn locale(&self) -> &str {
        "cs"
    }

    fn text(&self, key: &str, args: &[(&str, MessageArg)]) -> Option<String> {
        let arg = |name: &str| match args.iter().find(|(known, _)| *known == name) {
            Some((_, MessageArg::Text(text))) => text.clone(),
            _ => String::new(),
        };
        Some(match key {
            "glassmere-calendar-title" => format!("{} {}", arg("month"), arg("year")),
            "glassmere-month-9" => "září".into(),
            "glassmere-weekday-1" => "pondělí".into(),
            "glassmere-weekday-short-1" => "po".into(),
            "glassmere-calendar-next" => "Další měsíc".into(),
            _ => return None,
        })
    }
}

#[test]
fn month_and_weekday_names_come_from_the_message_catalog() {
    let mut app = app(selected(date(2026, 9, 21)));
    app.context.set_messages(Some(Box::new(Czech)));
    app.frame();
    assert_eq!(title(&app), "září 2026");
    let monday = app
        .context
        .find(&["calendar", "$grid", "$weekdays", "c0"])
        .unwrap();
    assert_eq!(name(&app, monday), "pondělí");
    assert_eq!(app.context.details(monday).unwrap().text, "po");
    // A name the catalog does not have is the built-in English.
    let tuesday = app
        .context
        .find(&["calendar", "$grid", "$weekdays", "c1"])
        .unwrap();
    assert_eq!(name(&app, tuesday), "Tuesday");
    // The arrow is a symbol, so the tooltip is what names the button.
    let next = app.context.find(&["calendar", "$header", "$next"]).unwrap();
    assert_eq!(app.context.details(next).unwrap().text, "›");
    assert_eq!(name(&app, next), "Další měsíc");
}

#[test]
fn a_date_that_does_not_exist_is_read_as_the_nearest_that_does() {
    let mut app = app(Dates {
        selected: Some(Date {
            year: 2026,
            month: 2,
            day: 31,
        }),
        min: Some(Date {
            year: 2026,
            month: 0,
            day: 0,
        }),
        max: Some(Date {
            year: 2026,
            month: 13,
            day: 99,
        }),
        ..Dates::default()
    });
    assert_eq!(title(&app), "February 2026");
    assert_eq!(marked(&app), "2026-02-28");
    // The range is the whole of the year.
    for _ in 0..3 {
        let next = center(&app.context, &["calendar", "$header", "$next"]);
        click(&mut app.context, next);
        app.frame();
    }
    assert_eq!(title(&app), "May 2026");
    assert!(!disabled(&app, day(&app, 2, 2)));
}

#[test]
fn a_cleared_selection_leaves_the_month_on_show() {
    let mut app = app(selected(date(2026, 9, 21)));
    let next = center(&app.context, &["calendar", "$header", "$next"]);
    click(&mut app.context, next);
    app.frame();
    let october = day(&app, 1, 3);
    let point = app.context.node(october).unwrap().bounds;
    click(
        &mut app.context,
        Point {
            x: point.x + point.width / 2.0,
            y: point.y + point.height / 2.0,
        },
    );
    app.frame();
    assert_eq!(title(&app), "October 2026");
    app.state_mut().selected = None;
    app.frame();
    assert_eq!(title(&app), "October 2026");
}

#[test]
fn an_untouched_calendar_keeps_the_month_when_its_selection_is_cleared() {
    let mut app = app(selected(date(2026, 9, 21)));
    app.state_mut().selected = None;
    app.frame();
    assert_eq!(title(&app), "September 2026");
}

#[test]
fn a_selection_given_back_brings_its_month_back() {
    let mut app = app(selected(date(2026, 9, 21)));
    for (month, shown) in [(11, "November 2026"), (9, "September 2026")] {
        app.state_mut().selected = Some(date(2026, month, 21));
        app.frame();
        assert_eq!(title(&app), shown);
    }
    // After input, too.
    let next = center(&app.context, &["calendar", "$header", "$next"]);
    click(&mut app.context, next);
    app.frame();
    for (month, shown) in [(12, "December 2026"), (9, "September 2026")] {
        app.state_mut().selected = Some(date(2026, month, 21));
        app.frame();
        assert_eq!(title(&app), shown);
    }
}

#[test]
fn an_untouched_calendar_goes_to_a_today_that_arrives_later() {
    let mut app = app(Dates::default());
    app.state_mut().today = Some(date(2026, 9, 21));
    app.frame();
    assert_eq!(title(&app), "September 2026");
}

#[test]
fn today_is_told_to_assistive_technology() {
    let app = app(Dates {
        selected: Some(date(2026, 9, 21)),
        today: Some(date(2026, 9, 23)),
        ..Dates::default()
    });
    let told: Vec<(String, String)> = (0..6)
        .flat_map(|row| (0..7).map(move |column| (row, column)))
        .filter_map(|(row, column)| {
            let id = day(&app, row, column);
            let value = app.context.node(id).unwrap().value.clone()?;
            Some((name(&app, id), value))
        })
        .collect();
    // Beside the name and not in it, which stays what finds the day.
    assert_eq!(told, [("2026-09-23".into(), "Today".into())]);
}

#[test]
fn the_arrows_turn_a_calendar_that_is_under_a_memo() {
    let mut app = Driven::new(ROOT, selected(date(2026, 9, 21)), |state: &Dates, ui| {
        ui.memo(&state.picks.len(), Style::default(), |ui| view(state, ui));
    });
    let memo = app.context.node(app.context.root()).unwrap().children[0];
    let calendar = app.context.node(memo).unwrap().children[0];
    let header = app.context.node(calendar).unwrap().children[0];
    let next = *app.context.node(header).unwrap().children.last().unwrap();
    let at = app.context.node(next).unwrap().bounds;
    click(
        &mut app.context,
        Point {
            x: at.x + 2.0,
            y: at.y + 2.0,
        },
    );
    app.frame();
    let title = app.context.node(header).unwrap().children[1];
    assert_eq!(name(&app, title), "October 2026");
}
