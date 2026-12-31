//! What `CalendarLook` changes of a calendar, a range calendar and the popup
//! of a date field, and that the default is the look they have without one.
#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{
    Action, Date, DateRange, Direction, Event, Key, Modifiers, NodeId, Paint, Style, Ui,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Size};
use glassmere_widgets::{Calendar, CalendarLook, DatePicker, RangeCalendar, UiWidgets};
use support::{Driven, click, on};

const ROOT: Size = Size::new(800.0, 600.0);
const LIGHT: Color = Color::rgb(230, 231, 232);
const INK: Color = Color::rgb(20, 21, 22);
const GREY: Color = Color::rgb(70, 71, 72);
const MARK: Color = Color::rgb(200, 100, 50);

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a date that exists")
}

/// The small calendar of issue #510.
fn small() -> CalendarLook {
    CalendarLook::default()
        .day_size(34.0, 30.0)
        .gap(2.0)
        .day_radius(6.0)
}

fn center(rect: Rect) -> Point {
    Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    }
}

/// The days picked, in order.
type Picks = Vec<Date>;

fn pick() -> impl Fn(Date) -> Msg<Picks> + 'static {
    on(|picks: &mut Picks, day: Date| picks.push(day))
}

fn pick_range() -> impl Fn(DateRange) -> Msg<Picks> + 'static {
    on(|picks: &mut Picks, range: DateRange| picks.push(range.start()))
}

struct Shown(Driven<Picks>);

impl Shown {
    fn new(view: impl Fn(&mut Ui<'_, Msg<Picks>>) + 'static) -> Self {
        Self(Driven::new(ROOT, Picks::new(), move |_, ui| view(ui)))
    }

    /// A calendar on September 2026, with the 21st picked.
    fn calendar(calendar: Calendar) -> Self {
        Self::new(move |ui| {
            ui.keyed("calendar", |ui| {
                ui.calendar(calendar.clone(), Some(date(2026, 9, 21)), pick());
            });
        })
    }

    /// A range calendar with `from` to `to` picked.
    fn range(calendar: RangeCalendar, from: Date, to: Date) -> Self {
        Self::new(move |ui| {
            ui.keyed("calendar", |ui| {
                let range = DateRange::new(from, to);
                ui.range_calendar(calendar.clone(), Some(range), pick_range());
            });
        })
    }

    fn find(&self, path: &[&str]) -> NodeId {
        self.0
            .context
            .find(path)
            .unwrap_or_else(|| panic!("{path:?}"))
    }

    fn day(&self, row: usize, column: usize) -> NodeId {
        let (week, day) = (format!("w{row}"), format!("d{column}"));
        self.find(&["calendar", "$grid", &week, &day])
    }

    fn bounds(&self, id: NodeId) -> Rect {
        self.0.context.node(id).unwrap().bounds
    }

    fn style(&self, id: NodeId) -> Style {
        self.0.context.details(id).unwrap().style
    }

    /// The names of the days in the accessibility tree, and none of an empty
    /// cell.
    fn days(&self) -> Vec<String> {
        (0..6)
            .flat_map(|row| (0..7).map(move |column| (format!("w{row}"), format!("d{column}"))))
            .filter_map(|(week, day)| self.0.context.find(&["calendar", "$grid", &week, &day]))
            .map(|id| self.0.context.node(id).unwrap().semantics.label)
            .collect()
    }

    fn cursor(&self) -> String {
        let grid = self.find(&["calendar", "$grid"]);
        let id = self.0.context.node(grid).unwrap().active_descendant;
        let id = id.expect("the grid reports the day under the cursor");
        self.0.context.node(id).unwrap().semantics.label
    }

    fn quads(&self, wanted: Color) -> Vec<(Rect, f32)> {
        self.0
            .context
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                Primitive::Quad {
                    rect,
                    color,
                    radius,
                } if *color == wanted => Some((*rect, *radius)),
                _ => None,
            })
            .collect()
    }

    /// The boxes of the rings drawn in `wanted`.
    fn rings(&self, wanted: Color) -> Vec<Rect> {
        self.0
            .context
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                Primitive::Path {
                    path,
                    stroke: Some(stroke),
                    ..
                } if stroke.color == wanted => Some(path.bounds()),
                _ => None,
            })
            .collect()
    }

    fn text_color(&self, text: &str) -> Color {
        self.0
            .context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Text {
                    text: drawn, color, ..
                }
                | Primitive::StyledText {
                    text: drawn, color, ..
                } if drawn == text => Some(*color),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text {text}"))
    }

    /// The size and the weight `text` is drawn in.
    fn font(&self, text: &str) -> (f32, u16) {
        self.0
            .context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Text {
                    text: drawn,
                    font_size,
                    ..
                } if drawn == text => Some((*font_size, 400)),
                Primitive::StyledText {
                    text: drawn, style, ..
                } if drawn == text => Some((style.font_size, style.weight)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text {text}"))
    }

    fn hover(&mut self, at: Point) {
        self.0.context.event(Event::pointer_moved(at));
        self.0.frame();
    }

    fn press(&mut self, key: Key) {
        self.0.context.event(Event::KeyDown {
            key,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        self.0.frame();
    }

    fn focus_grid(&mut self) {
        let grid = self.find(&["calendar", "$grid"]);
        self.0.context.action(grid, Action::Focus);
        self.0.frame();
    }
}

#[test]
fn the_default_is_the_look_of_a_calendar_without_one() {
    let plain = Shown::calendar(Calendar::new("Day").today(date(2026, 9, 17)));
    let looked = Shown::calendar(
        Calendar::new("Day")
            .today(date(2026, 9, 17))
            .look(CalendarLook::default()),
    );
    assert_eq!(
        plain.0.context.scene().primitives,
        looked.0.context.scene().primitives
    );
    // The sizes and colours an application may have laid out around.
    let first = plain.bounds(plain.day(0, 0));
    assert_eq!((first.width, first.height), (40.0, 36.0));
    assert_eq!(plain.bounds(plain.day(0, 1)).x, first.x + 40.0);
    assert_eq!(plain.bounds(plain.day(1, 0)).y, first.y + 36.0);
    assert_eq!(plain.bounds(plain.find(&["calendar"])).width, 296.0);
    let selection = plain.0.context.theme().selection;
    let picked = plain.bounds(plain.day(3, 0));
    assert_eq!(plain.quads(selection), [(picked, 8.0)]);
    assert_eq!(plain.quads(plain.0.context.theme().accent).len(), 1);
    assert_eq!(plain.days().len(), 42);
    let name = plain.bounds(plain.find(&["calendar", "$grid", "$weekdays", "c0"]));
    assert_eq!(name.height, 28.0);
    assert_eq!(plain.font("Mo"), (13.0, 400));
    assert_eq!(plain.font("›").0, plain.font("September 2026").0);
    assert_eq!(plain.font("21").1, 700);
}

#[test]
fn the_weekday_names_take_their_size_and_the_height_of_their_row() {
    let look = small().weekday_font_size(11.0).weekday_height(16.0);
    let shown = Shown::calendar(Calendar::new("Day").look(look));
    let name = shown.bounds(shown.find(&["calendar", "$grid", "$weekdays", "c0"]));
    assert_eq!((name.width, name.height), (34.0, 16.0));
    assert_eq!(shown.bounds(shown.day(0, 0)).y, name.y + 16.0 + 2.0);
    assert_eq!(shown.font("Mo").0, 11.0);
}

#[test]
fn the_arrows_take_a_size_of_their_own_beside_the_title() {
    let look = CalendarLook::default().arrow_font_size(17.0);
    let style = Style::default().font_size(13.5);
    let shown = Shown::calendar(Calendar::new("Day").style(style).look(look));
    let sizes = ["‹", "September 2026", "›"].map(|text| shown.font(text).0);
    assert_eq!(sizes, [17.0, 13.5, 17.0]);
}

#[test]
fn the_picked_day_and_the_ends_of_a_range_take_the_weight() {
    let look = CalendarLook::default().selected_font_weight(600);
    let shown = Shown::calendar(Calendar::new("Day").look(look.clone()));
    assert_eq!(["21", "22"].map(|day| shown.font(day).1), [600, 400]);
    let calendar = RangeCalendar::new("Period").look(look);
    let shown = Shown::range(calendar, date(2026, 9, 14), date(2026, 9, 16));
    let weights = ["14", "15", "16"].map(|day| shown.font(day).1);
    assert_eq!(weights, [600, 400, 600]);
}

#[test]
fn the_days_take_the_size_the_gap_and_the_radius() {
    let shown = Shown::calendar(Calendar::new("Day").look(small()));
    let first = shown.bounds(shown.day(0, 0));
    assert_eq!((first.width, first.height), (34.0, 30.0));
    assert_eq!(shown.bounds(shown.day(0, 1)).x, first.x + 36.0);
    assert_eq!(shown.bounds(shown.day(1, 0)).y, first.y + 32.0);
    assert_eq!(shown.style(shown.day(0, 0)).radius, 6.0);
    // Seven days and six gaps, in the padding of 8 of the default style.
    let width = 7.0 * 34.0 + 6.0 * 2.0;
    assert_eq!(
        shown.bounds(shown.find(&["calendar"])).width,
        width + 2.0 * 8.0
    );
    // The names stand over their days, and the buttons over the outer ones.
    for column in 0..7 {
        let name = shown.find(&["calendar", "$grid", "$weekdays", &format!("c{column}")]);
        let (name, day) = (shown.bounds(name), shown.bounds(shown.day(0, column)));
        assert_eq!((name.x, name.width), (day.x, day.width));
    }
    let next = shown.bounds(shown.find(&["calendar", "$header", "$next"]));
    let last = shown.bounds(shown.day(0, 6));
    assert_eq!((next.x, next.width), (last.x, last.width));
}

#[test]
fn a_size_that_is_not_one_is_none() {
    let look = CalendarLook::default()
        .day_size(-4.0, f32::NAN)
        .gap(-1.0)
        .day_radius(f32::NAN)
        .weekday_font_size(f32::NAN)
        .weekday_height(-1.0)
        .arrow_font_size(f32::NAN);
    let expected = CalendarLook::default()
        .day_size(0.0, 0.0)
        .gap(0.0)
        .day_radius(0.0)
        .weekday_font_size(0.0)
        .weekday_height(0.0)
        .arrow_font_size(0.0);
    assert_eq!(look, expected);
}

#[test]
fn several_months_are_as_wide_as_their_days() {
    let calendar = RangeCalendar::new("Period").months(2).look(small());
    let shown = Shown::range(calendar, date(2026, 1, 20), date(2026, 2, 5));
    let month = 7.0 * 34.0 + 6.0 * 2.0;
    let of = |index: &str| shown.bounds(shown.find(&["calendar", "$grid", "$months", index]));
    assert_eq!(of("m0").width, month);
    assert_eq!(of("m1").x, of("m0").x + month + 16.0);
    let header = |index: &str| shown.bounds(shown.find(&["calendar", "$header", index]));
    assert_eq!(header("h1").x, of("m1").x);
}

#[test]
fn the_picked_day_takes_its_paint_and_keeps_it_under_the_pointer() {
    let picked = Paint {
        background: Some(LIGHT),
        foreground: Some(INK),
        radius: Some(15.0),
        ..Paint::default()
    };
    let calendar = Calendar::new("Day").look(CalendarLook::default().selected(picked));
    let mut shown = Shown::calendar(calendar.clone());
    let day = shown.day(3, 0);
    let bounds = shown.bounds(day);
    assert_eq!(shown.quads(LIGHT), [(bounds, 15.0)]);
    assert_eq!(shown.text_color("21"), INK);
    assert!(shown.quads(shown.0.context.theme().selection).is_empty());
    shown.hover(center(bounds));
    assert_eq!(shown.quads(LIGHT), [(bounds, 15.0)]);
    assert_eq!(shown.text_color("21"), INK);
    // Also when the application picked a day the user cannot.
    let shown = Shown::calendar(calendar.min(date(2026, 9, 22)));
    assert_eq!(shown.quads(LIGHT), [(bounds, 15.0)]);
    assert_eq!(shown.text_color("21"), INK);
}

#[test]
fn a_paint_that_leaves_the_fill_out_keeps_that_of_the_theme() {
    let look = CalendarLook::default().selected(Paint::foreground(INK));
    let shown = Shown::calendar(Calendar::new("Day").look(look));
    assert_eq!(shown.quads(shown.0.context.theme().selection).len(), 1);
    assert_eq!(shown.text_color("21"), INK);
}

#[test]
fn the_band_takes_its_colour_and_the_radius_of_the_days_across_the_gaps() {
    let look = small().selected(Paint::background(LIGHT)).between(GREY);
    let calendar = RangeCalendar::new("Period").look(look);
    // Monday the 7th to Thursday the 10th, in one week.
    let shown = Shown::range(calendar, date(2026, 9, 7), date(2026, 9, 10));
    let (first, last) = (shown.bounds(shown.day(1, 0)), shown.bounds(shown.day(1, 3)));
    let ends: Vec<Rect> = shown.quads(LIGHT).iter().map(|(rect, _)| *rect).collect();
    assert_eq!(ends, [first, last]);
    let band = shown.quads(GREY);
    assert_eq!(band.len(), 1, "one strip, over the gaps too");
    assert_eq!(band[0].0.x, first.x + first.width / 2.0);
    assert_eq!(band[0].0.x + band[0].0.width, last.x + last.width / 2.0);
    assert_eq!(band[0].1, 6.0);
}

/// `small`, with each day between the ends of a range filled on its own.
fn filled() -> CalendarLook {
    small()
        .selected(Paint::background(LIGHT))
        .between(GREY)
        .joined(false)
}

#[test]
fn days_that_are_not_joined_are_filled_as_the_ends_are() {
    let calendar = RangeCalendar::new("Period").look(filled());
    // Thursday the 10th to Tuesday the 15th, over two weeks.
    let mut shown = Shown::range(calendar, date(2026, 9, 10), date(2026, 9, 15));
    for direction in [Direction::Ltr, Direction::Rtl] {
        shown.0.context.set_direction(direction);
        shown.0.frame();
        let cells = |days: &[(usize, usize)]| -> Vec<(Rect, f32)> {
            days.iter()
                .map(|(row, column)| (shown.bounds(shown.day(*row, *column)), 6.0))
                .collect()
        };
        assert_eq!(shown.quads(LIGHT), cells(&[(1, 3), (2, 1)]));
        assert_eq!(
            shown.quads(GREY),
            cells(&[(1, 4), (1, 5), (1, 6), (2, 0)]),
            "{direction:?}"
        );
    }
}

#[test]
fn days_that_are_not_joined_follow_the_pointer_from_the_first_pick() {
    let calendar = RangeCalendar::new("Period")
        .today(date(2026, 9, 17))
        .look(filled());
    let mut shown = Shown::new(move |ui| {
        ui.keyed("calendar", |ui| {
            ui.range_calendar(calendar.clone(), None, pick_range());
        });
    });
    let first = shown.bounds(shown.day(1, 1));
    click(&mut shown.0.context, center(first));
    shown.0.frame();
    // It has the paint of a picked day, and the one under the pointer has not.
    for (row, column, between) in [(1, 1, 0), (1, 4, 3), (1, 2, 1), (0, 6, 2)] {
        shown.hover(center(shown.bounds(shown.day(row, column))));
        assert_eq!(shown.quads(GREY).len(), between, "{row} {column}");
        assert_eq!(shown.quads(LIGHT), [(first, 6.0)]);
    }
}

#[test]
fn the_preview_does_not_let_go_in_the_gap_between_two_days() {
    preview_over_the_gaps(1.0);
}

#[test]
fn nor_in_a_container_with_a_scale() {
    preview_over_the_gaps(0.5);
}

fn preview_over_the_gaps(scale: f32) {
    let calendar = RangeCalendar::new("Period").look(small().gap(8.0).between(GREY));
    let mut shown = Shown::new(move |ui| {
        ui.keyed("zoom", |ui| {
            ui.zoomed(Style::default(), scale, |ui| {
                ui.keyed("calendar", |ui| {
                    let calendar = calendar.clone().today(date(2026, 9, 17));
                    ui.range_calendar(calendar, None, pick_range());
                });
            });
        });
    });
    let day = |shown: &Shown, day: &str| {
        shown.bounds(shown.find(&["zoom", "calendar", "$grid", "w1", day]))
    };
    let first = day(&shown, "d0");
    click(&mut shown.0.context, center(first));
    shown.0.frame();
    let reached = day(&shown, "d3");
    shown.hover(center(reached));
    let near = shown.quads(GREY);
    assert_eq!(near.len(), 1);
    // Just past its right edge, then nearer to the next day.
    shown.hover(Point {
        x: reached.x + reached.width + scale,
        y: center(reached).y,
    });
    assert_eq!(shown.quads(GREY), near);
    // Below it, between the weeks.
    shown.hover(Point {
        x: center(reached).x,
        y: reached.y + reached.height + scale,
    });
    assert_eq!(shown.quads(GREY), near);
}

#[test]
fn the_days_of_the_months_beside_can_be_left_out() {
    let look = CalendarLook::default().outside_days(false);
    let (with, mut without) = (
        Shown::calendar(Calendar::new("Day")),
        Shown::calendar(Calendar::new("Day").look(look)),
    );
    let days = without.days();
    assert_eq!(days.len(), 30);
    assert_eq!(days.first().unwrap(), "2026-09-01");
    assert_eq!(days.last().unwrap(), "2026-09-30");
    // Six rows still, and every day where it was.
    let calendar = |shown: &Shown| shown.bounds(shown.find(&["calendar"]));
    assert_eq!(calendar(&with), calendar(&without));
    assert_eq!(
        with.bounds(with.day(4, 2)),
        without.bounds(without.day(4, 2))
    );
    // Nothing is picked where the 31st of August was.
    click(&mut without.0.context, center(with.bounds(with.day(0, 0))));
    without.0.frame();
    assert!(without.0.state().is_empty());
    // The keys go on into the next month.
    without.focus_grid();
    for _ in 0..9 {
        without.press(Key::ArrowRight);
    }
    assert_eq!(without.cursor(), "2026-09-30");
    without.press(Key::ArrowRight);
    assert_eq!(without.cursor(), "2026-10-01");
    assert_eq!(without.days().len(), 31);
}

#[test]
fn the_cursor_stays_on_a_day_that_is_shown_when_the_application_keeps_the_month() {
    let mut shown = Shown::new(|ui| {
        ui.keyed("calendar", |ui| {
            let look = CalendarLook::default().outside_days(false);
            let calendar = Calendar::new("Day").look(look);
            let month = date(2026, 9, 1);
            ui.calendar_month(calendar, Some(date(2026, 9, 30)), month, pick(), pick());
        });
    });
    shown.focus_grid();
    assert_eq!(shown.cursor(), "2026-09-30");
    shown.press(Key::ArrowRight);
    assert_eq!(shown.cursor(), "2026-09-01");
}

#[test]
fn a_range_ends_at_the_last_day_shown_without_the_days_beside() {
    let look = CalendarLook::default().outside_days(false).between(GREY);
    let calendar = RangeCalendar::new("Period").look(look);
    let shown = Shown::range(calendar, date(2026, 9, 28), date(2026, 10, 9));
    // Monday the 28th to Wednesday the 30th, and nothing in the empty cells.
    let last = shown.bounds(shown.day(4, 2));
    let band = shown.quads(GREY);
    assert_eq!(band.len(), 1);
    assert_eq!(band[0].0.x + band[0].0.width, last.x + last.width);
}

#[test]
fn today_is_marked_in_the_colour_of_the_look_or_else_the_accent_of_the_style() {
    let calendar = || Calendar::new("Day").today(date(2026, 9, 17));
    let dots = |shown: &Shown, color| {
        let day = shown.bounds(shown.day(2, 3));
        let dots = shown.quads(color);
        assert!(dots.iter().all(|(dot, _)| day.contains(center(*dot))));
        dots.len()
    };
    let shown = Shown::calendar(calendar().look(CalendarLook::default().today(MARK)));
    assert_eq!(dots(&shown, MARK), 1);
    assert!(shown.quads(shown.0.context.theme().accent).is_empty());
    let accented = Style::default().accent_color(MARK);
    let shown = Shown::calendar(calendar().style(accented.clone()));
    assert_eq!(dots(&shown, MARK), 1);
    let look = CalendarLook::default().today(LIGHT);
    let shown = Shown::calendar(calendar().style(accented).look(look));
    assert_eq!(dots(&shown, LIGHT), 1);
    assert!(shown.quads(MARK).is_empty());
}

#[test]
fn today_can_be_ringed_and_the_ring_of_the_keys_does_not_cover_it() {
    let look = CalendarLook::default().today(MARK).today_ring(true);
    let calendar = Calendar::new("Day").today(date(2026, 9, 17)).look(look);
    let mut shown = Shown::calendar(calendar);
    assert!(
        shown.quads(MARK).is_empty(),
        "the ring takes the dot's place"
    );
    let day = shown.bounds(shown.day(2, 3));
    let rings = shown.rings(MARK);
    assert_eq!(rings.len(), 1);
    assert!(day.contains(center(rings[0])) && rings[0].width > 36.0);
    // The keys come to it from the 21st.
    shown.focus_grid();
    for _ in 0..4 {
        shown.press(Key::ArrowLeft);
    }
    assert_eq!(shown.cursor(), "2026-09-17");
    let focus = shown.rings(shown.0.context.theme().focus);
    let today = shown.rings(MARK);
    assert_eq!((focus.len(), today.len()), (1, 1));
    // A stroke of 2 inside the edge, and the other inside that.
    assert!(today[0].x >= focus[0].x + 1.5, "{focus:?} {today:?}");
}

#[test]
fn the_popups_of_both_date_fields_take_the_look() {
    let look = small()
        .outside_days(false)
        .selected(Paint::background(LIGHT));
    for typed in [false, true] {
        let look = look.clone();
        let mut shown = Shown::new(move |ui| {
            let picker = DatePicker::new("Day").look(look.clone());
            let value = Some(date(2026, 9, 21));
            ui.keyed("field", |ui| {
                if typed {
                    ui.date_input(picker, value, on(|_: &mut Picks, _: Option<Date>| ()));
                } else {
                    ui.date_picker(picker, value, pick());
                }
            });
        });
        let field: &[&str] = if typed {
            &["field", "$calendar"]
        } else {
            &["field"]
        };
        let button = shown.bounds(shown.find(field));
        click(&mut shown.0.context, center(button));
        shown.0.frame();
        let popup = [field, &["$popup"]].concat();
        let width = 7.0 * 34.0 + 6.0 * 2.0 + 2.0 * 8.0;
        assert_eq!(shown.bounds(shown.find(&popup)).width, width);
        let day = shown.find(&[&popup[..], &["$grid", "w3", "d0"]].concat());
        assert_eq!(shown.quads(LIGHT), [(shown.bounds(day), 6.0)]);
        let outside = [&popup[..], &["$grid", "w0", "d0"]].concat();
        assert!(shown.0.context.find(&outside).is_none());
    }
}
