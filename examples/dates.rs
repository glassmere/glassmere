//! Dates: a calendar, date pickers and a two-month period picker over a range
//! of days with presets, with the names of months and weekdays following the
//! language. It starts in English; run it with `--features icu` and the dates
//! follow the language as well, and with `--rtl` to mirror it. A typed return
//! date that cannot be picked stays in its field, outlined, until focus leaves
//! it.
use glassmere::UiWidgets;
use glassmere::fluent::FluentMessages;
use glassmere::{
    App, AppOptions, Button, Calendar, CalendarLook, Date, DatePicker, DateRange, DateStyle,
    DirectionChoice, Effects, Label, Length, Paint, RangeCalendar, RangePick, Size, Style,
    TextWrap, Theme, Time, TimeInput, Ui, Weekday, run,
};

/// The first and the last day that can be picked in every control.
const FIRST: Date = Date {
    year: 2026,
    month: 9,
    day: 7,
};
const LAST: Date = Date {
    year: 2026,
    month: 12,
    day: 18,
};

/// What the application says today is. The framework has no clock, and a
/// fixed day keeps the example the same whenever it runs; a real application
/// reads the date from the system.
const TODAY: Date = Date {
    year: 2026,
    month: 9,
    day: 17,
};

/// The buttons under the period picker: the days each one picks, and the month
/// the picker then shows first, which for all of them is that of today.
fn presets() -> [(&'static str, DateRange, Date); 3] {
    let day = |month, day| Date {
        month,
        day,
        ..TODAY
    };
    let (october, november) = (day(10, 1), day(11, 1));
    [
        ("October", DateRange::new(october, day(10, 31)), october),
        ("November", DateRange::new(november, day(11, 30)), november),
        ("All days", DateRange::new(FIRST, LAST), TODAY),
    ]
}

#[derive(Clone)]
enum Msg {
    Locale(&'static str),
    Light(bool),
    Appointment(Date),
    Departure(Date),
    Return(Option<Date>),
    Leaves(Option<Time>),
    Period(RangePick),
    Preset(DateRange, Date),
    /// The month the period picker is turned to.
    Month(Date),
    Apply,
}

struct Dates {
    locale: &'static str,
    appointment: Option<Date>,
    departure: Option<Date>,
    back: Option<Date>,
    leaves: Option<Time>,
    /// The period that was applied.
    period: Option<DateRange>,
    /// The period in the calendar, which Apply takes over.
    draft: Option<DateRange>,
    /// Whether a first day is picked and the last is not.
    picking: bool,
    /// The first month in that calendar.
    month: Date,
    /// How many times a preset was picked.
    presets: usize,
}

/// Switches the messages, and with `--features icu` the date format.
fn set_locale(effects: &mut Effects<'_, Msg>, locale: &str) {
    effects.set_messages(
        FluentMessages::new(locale, "en")
            .ok()
            .map(|messages| Box::new(messages) as Box<dyn glassmere::Messages>),
    );
    #[cfg(feature = "icu")]
    effects.set_format(
        glassmere::icu::IcuFormat::new(locale)
            .ok()
            .map(|format| Box::new(format) as Box<dyn glassmere::LocaleFormat>),
    );
}

/// A row that starts a new line when the window is too narrow for the next child.
fn wrapping(gap: f32) -> Style {
    Style::default()
        .width(Length::Percent(1.0))
        .gap(gap)
        .wrap_items(true)
}

/// The default date field, which a window narrower than its 280 px may shrink.
fn field() -> Style {
    Style {
        width: Length::Px(280.0),
        height: Length::Px(44.0),
        padding: 10.0,
        max_width: Length::Percent(1.0),
        ..Style::button()
    }
}

/// A smaller calendar for the popup of a field: the picked day stands out in
/// the text colour, today has a ring, and the cells of other months are empty.
fn compact(theme: &Theme) -> CalendarLook {
    CalendarLook::default()
        .day_size(34.0, 30.0)
        .gap(2.0)
        .day_radius(6.0)
        .selected(Paint {
            background: Some(theme.text),
            foreground: Some(theme.window),
            ..Paint::default()
        })
        .today_ring(true)
        .outside_days(false)
}

impl Dates {
    /// Two months side by side where the window has room, with one pair of
    /// buttons for both: the first click sets one end, the second sends the
    /// range, in order. Escape drops a first click.
    fn period(&self, ui: &mut Ui<'_, Msg>) {
        let column = Style::default().gap(8.0).max_width(Length::Percent(1.0));
        ui.column(column, |ui| {
            ui.label("Period");
            let months = if ui.window_size().width < 720.0 { 1 } else { 2 };
            // Each preset starts the calendar over: the days it already has
            // would change nothing in it, and a first click would stay.
            ui.keyed(format!("period-{}", self.presets), |ui| {
                ui.range_calendar_month(
                    RangeCalendar::new("Accounting period")
                        .months(months)
                        .min(FIRST)
                        .max(LAST)
                        .today(TODAY),
                    self.draft,
                    self.month,
                    Msg::Period,
                    Msg::Month,
                );
            });
            // Not while the calendar shows one end of a new period.
            let changed = !self.picking && self.draft != self.period;
            ui.row(wrapping(8.0), |ui| {
                for (label, range, month) in presets() {
                    let button = Button::new(label).on_click(Msg::Preset(range, month));
                    ui.keyed(label, |ui| ui.button(button));
                }
                ui.spacer(Style::default().grow(1.0));
                ui.enabled(changed, |ui| {
                    ui.button(Button::new("Apply").on_click(Msg::Apply));
                });
            });
            ui.label(match self.period {
                Some(period) => format!(
                    "{} to {}",
                    ui.format_date(period.start(), DateStyle::Medium),
                    ui.format_date(period.end(), DateStyle::Medium)
                ),
                None => "Pick the first and the last day.".into(),
            });
        });
    }
}

impl App for Dates {
    type Message = Msg;

    // Without a locale the messages are the framework's English and dates are
    // written as `2026-09-21`; starting in English makes the first frame
    // read as the English button does.
    fn init(&mut self, effects: &mut Effects<'_, Msg>) {
        set_locale(effects, self.locale);
    }

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Locale(locale) => {
                self.locale = locale;
                set_locale(effects, locale);
            }
            Msg::Light(light) => {
                effects.set_theme(if light { Theme::light() } else { Theme::dark() });
            }
            Msg::Appointment(date) => self.appointment = Some(date),
            Msg::Departure(date) => {
                self.departure = Some(date);
                // Coming back before leaving is not a trip.
                if self.back.is_some_and(|back| back < date) {
                    self.back = None;
                }
            }
            Msg::Return(date) => self.back = date,
            Msg::Leaves(time) => self.leaves = time,
            Msg::Period(pick) => {
                self.picking = matches!(pick, RangePick::Start(_));
                if let RangePick::Range(range) = pick {
                    self.draft = Some(range);
                }
            }
            Msg::Preset(range, month) => {
                self.draft = Some(range);
                self.month = month;
                self.picking = false;
                self.presets += 1;
            }
            Msg::Month(month) => self.month = month,
            Msg::Apply => self.period = self.draft,
        }
    }

    #[allow(clippy::too_many_lines, reason = "the page, top to bottom")]
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        // The calendar is 296 px wide, more than a phone-sized window has
        // left after the usual margins, so there the margins are slimmer.
        let padding = if ui.window_size().width < 400.0 {
            12.0
        } else {
            28.0
        };
        let page = Style {
            padding,
            gap: 16.0,
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Style::default()
        };
        let heading = Style {
            font_size: Some(26.0),
            ..Style::default()
        };
        // A scroll view, so that a window smaller than the page can reach all of it.
        ui.scroll(page, |ui| {
            ui.label(Label::new("Dates").style(heading));
            ui.label(
                Label::new(
                    "Days before the 7th of September and after the 18th of December \
                     are disabled, and a mark shows today, the 17th of September, which \
                     the application tells each control. Arrows, Page Up, Page Down, \
                     Home, End and Enter work in the calendar, and in the popup of a \
                     picker. The period \
                     picker takes two clicks, and Escape drops the first.",
                )
                .style(
                    Style::default()
                        .width(Length::Percent(1.0))
                        .max_width(Length::Px(640.0))
                        .wrap(TextWrap::Word),
                ),
            );
            ui.row(wrapping(8.0), |ui| {
                for (locale, label) in [("en", "English"), ("cs-CZ", "Čeština"), ("de", "Deutsch")]
                {
                    let button = Button::new(label).selected(locale == self.locale);
                    ui.keyed(locale, |ui| ui.button(button.on_click(Msg::Locale(locale))));
                }
                let is_light = !ui.theme().is_dark();
                for (label, light) in [("Dark", false), ("Light", true)] {
                    let button = Button::new(label).selected(light == is_light);
                    ui.keyed(label, |ui| ui.button(button.on_click(Msg::Light(light))));
                }
            });
            ui.row(wrapping(40.0).row_gap(16.0), |ui| {
                ui.column(Style::default().gap(8.0), |ui| {
                    ui.label("Appointment");
                    ui.calendar(
                        Calendar::new("Appointment day")
                            .min(FIRST)
                            .max(LAST)
                            .today(TODAY),
                        self.appointment,
                        Msg::Appointment,
                    );
                });
                ui.column(Style::default().gap(8.0), |ui| {
                    ui.label("Departure");
                    ui.date_picker(
                        DatePicker::new("Departure date")
                            .style(field())
                            .min(FIRST)
                            .max(LAST)
                            .first_weekday(Weekday::Sunday)
                            .today(TODAY)
                            .date_style(DateStyle::Long)
                            .look(compact(ui.theme())),
                        self.departure,
                        Msg::Departure,
                    );
                    // Typed, or picked from the list of the day's hours.
                    ui.label("Leaves at");
                    ui.time_input(
                        TimeInput::new("Departure time").placeholder("14:30"),
                        self.leaves,
                        Msg::Leaves,
                    );
                    // Typed in the locale's short form, or picked from the calendar.
                    ui.label("Return");
                    ui.date_input(
                        DatePicker::new("Return date")
                            .style(field())
                            .min(self.departure.unwrap_or(FIRST))
                            .max(LAST)
                            .today(TODAY)
                            .placeholder("Choose a date"),
                        self.back,
                        Msg::Return,
                    );
                    ui.label(match (self.departure, self.back) {
                        (Some(from), Some(to)) => format!(
                            "{} to {}",
                            ui.format_date(from, DateStyle::Medium),
                            ui.format_date(to, DateStyle::Medium)
                        ),
                        _ => "Pick the day you come back.".into(),
                    });
                });
                self.period(ui);
            });
        });
    }
}

/// The window the example opens in.
const SIZE: Size = Size::new(1320.0, 720.0);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let period = Date::new(2026, 9, 21)
        .zip(Date::new(2026, 10, 5))
        .map(|(from, to)| DateRange::new(from, to));
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    // `--rtl` mirrors the window as a right-to-left locale would.
    let direction = if std::env::args().any(|arg| arg == "--rtl") {
        DirectionChoice::Rtl
    } else {
        DirectionChoice::Auto
    };
    run(
        AppOptions {
            title: "Glassmere / Dates".into(),
            size: SIZE,
            frame_limit: smoke.then_some(3),
            direction,
            ..AppOptions::default()
        },
        Dates {
            locale: "en",
            appointment: Date::new(2026, 9, 21),
            departure: Date::new(2026, 9, 21),
            back: None,
            leaves: None,
            period,
            draft: period,
            picking: false,
            month: TODAY,
            presets: 0,
        },
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "support/small_window.rs"]
mod small_window;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_window::{SMALL, assert_page_reachable, page_scroll};
    use glassmere::{Key, NodeId};
    use glassmere_testing::Harness;

    fn dates(size: Size) -> Harness<Dates> {
        Harness::app(
            size,
            Dates {
                locale: "en",
                appointment: Date::new(2026, 9, 21),
                departure: Date::new(2026, 9, 21),
                back: None,
                leaves: None,
                period: None,
                draft: None,
                picking: false,
                month: TODAY,
                presets: 0,
            },
        )
    }

    /// A day of the period picker's month `month`: the weeks are the rows
    /// after the weekday names.
    fn period_day(harness: &Harness<Dates>, month: usize, row: usize, column: usize) -> NodeId {
        let context = harness.context();
        let child = |id: NodeId, index: usize| context.node(id).unwrap().children[index];
        let months = child(harness.by_label("Accounting period"), 0);
        child(child(child(months, month), row + 1), column)
    }

    fn departure(harness: &Harness<Dates>) -> String {
        let id = harness.by_label("Departure date");
        harness
            .context()
            .node(id)
            .and_then(|node| node.value)
            .unwrap()
    }

    /// The departure as the first frame writes it: the long form of the
    /// English locale with `icu`, and the ISO date without.
    #[cfg(feature = "icu")]
    const ENGLISH: &str = "September 21, 2026";
    #[cfg(not(feature = "icu"))]
    const ENGLISH: &str = "2026-09-21";

    #[test]
    fn it_starts_in_english_in_the_date_format_of_the_build() {
        assert!(departure(&dates(SIZE)).contains(ENGLISH));
    }

    #[test]
    fn choosing_english_at_the_start_changes_nothing() {
        let mut harness = dates(SIZE);
        let at_start = departure(&harness);
        let button = harness.by_label("English");
        harness.click(button);
        assert_eq!(departure(&harness), at_start);
    }

    #[test]
    fn the_buttons_say_which_language_and_theme_are_chosen() {
        let mut harness = dates(SIZE);
        let chosen = |harness: &Harness<Dates>| {
            ["English", "Čeština", "Deutsch", "Dark", "Light"].map(|label| {
                let button = harness.by_label(label);
                harness.context().node(button).unwrap().selected.unwrap()
            })
        };
        assert_eq!(chosen(&harness), [true, false, false, true, false]);
        for label in ["Deutsch", "Light"] {
            let button = harness.by_label(label);
            harness.click(button);
        }
        assert_eq!(chosen(&harness), [false, false, true, false, true]);
    }

    /// The dates follow the language only where `icu` is built in; without it
    /// they stay as the ISO date, whatever the language.
    #[test]
    fn choosing_german_writes_the_date_the_german_way_only_with_icu() {
        let mut harness = dates(SIZE);
        let button = harness.by_label("Deutsch");
        harness.click(button);
        let german = departure(&harness);
        if cfg!(feature = "icu") {
            assert!(german.contains("21. September 2026"), "{german}");
        } else {
            assert_eq!(german, ENGLISH);
        }
    }

    #[test]
    fn a_return_date_before_the_departure_stays_flagged_until_focus_leaves() {
        let mut harness = dates(SIZE);
        let field = harness.by_label("Return date");
        harness.focus(field);
        // Before the departure, which is the 21st.
        harness.type_text("2026-09-10");
        harness.press(Key::Enter);
        let node = harness.context().node(field).unwrap();
        assert!(node.invalid);
        assert_eq!(node.value.as_deref(), Some("2026-09-10"));
        assert_eq!(harness.state().back, None);
        harness.press(Key::Tab);
        let node = harness.context().node(field).unwrap();
        assert!(!node.invalid);
        assert_eq!(node.value.as_deref(), Some(""));
    }

    #[test]
    fn two_clicks_in_different_months_pick_a_period_over_the_new_month() {
        let mut harness = dates(SIZE);
        // 2026-09-29 is the Tuesday of the fifth week of September's grid,
        // and 2026-10-14 the Wednesday of the third week of October's.
        let from = period_day(&harness, 0, 4, 1);
        harness.click(from);
        let apply = harness.by_label("Apply");
        assert!(harness.context().node(apply).unwrap().semantics.disabled);
        let to = period_day(&harness, 1, 2, 2);
        harness.click(to);
        assert_eq!(harness.state().period, None, "not before Apply");
        let apply = harness.by_label("Apply");
        harness.click(apply);
        assert_eq!(
            harness.state().draft,
            Date::new(2026, 9, 29)
                .zip(Date::new(2026, 10, 14))
                .map(|(from, to)| DateRange::new(from, to))
        );
        // The earlier day second gives the same order.
        let (from, to) = (period_day(&harness, 1, 2, 2), period_day(&harness, 0, 4, 1));
        harness.click(from);
        harness.click(to);
        assert_eq!(
            harness.state().draft,
            Date::new(2026, 9, 29)
                .zip(Date::new(2026, 10, 14))
                .map(|(from, to)| DateRange::new(from, to))
        );
    }

    #[test]
    fn a_preset_shows_its_month_and_drops_a_first_click() {
        let mut harness = dates(SIZE);
        // The second time it is the period that the calendar already has.
        for _ in 0..2 {
            let day = period_day(&harness, 0, 2, 2);
            harness.click(day);
            assert!(harness.state().picking);
            let november = harness.by_label("November");
            harness.click(november);
            assert!(!harness.state().picking);
            // The 1st is the Sunday of the first week of November's grid.
            let first = harness.context().node(period_day(&harness, 0, 0, 6));
            assert_eq!(first.unwrap().selected, Some(true));
        }
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        assert_eq!(page_scroll(&dates(SIZE)).maximum, 0.0);
    }

    #[test]
    fn a_small_window_scrolls_to_the_form() {
        assert_page_reachable(&mut dates(SMALL), SMALL);
    }
}
