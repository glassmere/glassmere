//! Pins what the doc comments of `locale_format.rs` say about dates, times and
//! the formatting a `Context` falls back to without an installed format.

use glassmere_core::{Context, Date, DateStyle, LocaleFormat, Time, Weekday};

fn date(year: i32, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

#[test]
fn dates_follow_the_proleptic_gregorian_calendar_with_a_year_zero() {
    assert!(Date::new(2024, 2, 29).is_some());
    assert!(Date::new(2023, 2, 29).is_none());
    assert!(Date::new(2026, 2, 30).is_none());
    assert!(Date::new(1900, 2, 29).is_none());
    assert!(Date::new(2000, 2, 29).is_some());
    assert!(Date::new(0, 2, 29).is_some());
    assert!(Date::new(-4, 2, 29).is_some());
    assert!(Date::new(2026, 13, 1).is_none() && Date::new(2026, 0, 1).is_none());
    assert!(Date::new(2026, 4, 31).is_none() && Date::new(2026, 4, 0).is_none());
    for (day, weekday) in [
        (date(1970, 1, 1), Weekday::Thursday),
        (date(2000, 1, 1), Weekday::Saturday),
        (date(1900, 1, 1), Weekday::Monday),
        (date(2026, 9, 21), Weekday::Monday),
        (date(0, 1, 1), Weekday::Saturday),
        (date(-1, 12, 31), Weekday::Friday),
    ] {
        assert_eq!(day.weekday(), weekday, "{day:?}");
    }
    // Year 0 follows year -1 with no gap, and has 366 days.
    let order = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];
    let next =
        |weekday: Weekday| order[(order.iter().position(|w| *w == weekday).unwrap() + 1) % 7];
    assert_eq!(date(-1, 12, 31).weekday(), Weekday::Friday);
    assert_eq!(next(date(-1, 12, 31).weekday()), date(0, 1, 1).weekday());
    assert_eq!(next(date(0, 12, 31).weekday()), date(1, 1, 1).weekday());
    assert_eq!(date(0, 12, 31).weekday(), Weekday::Sunday);
    assert_eq!(date(1, 1, 1).weekday(), Weekday::Monday);
    assert!(date(-1, 5, 5) < date(0, 1, 1));
}

#[test]
fn a_date_that_does_not_exist_is_read_as_the_nearest_one_and_written_as_it_is() {
    assert_eq!(date(2026, 13, 40).weekday(), date(2026, 12, 31).weekday());
    assert_eq!(date(2026, 0, 0).weekday(), date(2026, 1, 1).weekday());
    assert_eq!(date(2026, 2, 31).weekday(), date(2026, 2, 28).weekday());
    assert_eq!(date(2024, 2, 31).weekday(), date(2024, 2, 29).weekday());
    let context = Context::new();
    assert_eq!(
        context.format_date(date(2026, 13, 40), DateStyle::Short),
        "2026-13-40"
    );
    let time = Time {
        hour: 25,
        minute: 61,
        second: 62,
    };
    assert_eq!(context.format_time(time, true), "25:61:62");
}

#[test]
fn without_a_format_numbers_are_plain_dates_are_iso_and_times_are_24_hour() {
    let context = Context::new();
    assert_eq!(context.format_number(1234.5, 2), "1234.50");
    assert_eq!(context.format_number(-0.0, 1), "0.0");
    assert_eq!(context.format_number(2.0, 0), "2");
    assert_eq!(context.format_number(0.125, 1), "0.1");
    assert_eq!(context.parse_number("1,5"), Some(1.5));
    assert_eq!(context.parse_number("\u{2212}3.25"), Some(-3.25));
    assert_eq!(context.parse_number(" 12 "), Some(12.0));
    assert_eq!(context.parse_number("1.234,5"), None);
    assert_eq!(context.parse_number("12 kg"), None);
    for style in [DateStyle::Short, DateStyle::Medium, DateStyle::Long] {
        assert_eq!(context.format_date(date(2026, 9, 21), style), "2026-09-21");
    }
    assert_eq!(DateStyle::default(), DateStyle::Medium);
    let time = Time {
        hour: 14,
        minute: 5,
        second: 9,
    };
    assert_eq!(context.format_time(time, false), "14:05");
    assert_eq!(context.format_time(time, true), "14:05:09");
}

struct Marked;

impl LocaleFormat for Marked {
    fn number(&self, value: f64, decimals: usize) -> String {
        format!("n{value}/{decimals}")
    }
    fn parse_number(&self, text: &str) -> Option<f64> {
        text.strip_prefix('n')?.parse().ok()
    }
    fn date(&self, date: Date, style: DateStyle) -> String {
        format!("d{}{style:?}", date.year)
    }
    fn time(&self, time: Time, seconds: bool) -> String {
        format!("t{}{seconds}", time.hour)
    }
}

#[test]
fn an_installed_format_replaces_the_plain_one_and_none_brings_it_back() {
    let mut context = Context::new();
    context.set_format(Some(Box::new(Marked)));
    assert_eq!(context.format_number(1.5, 3), "n1.5/3");
    assert_eq!(context.parse_number("n4"), Some(4.0));
    assert_eq!(
        context.format_date(date(2026, 9, 21), DateStyle::Long),
        "d2026Long"
    );
    let time = Time {
        hour: 9,
        minute: 0,
        second: 0,
    };
    assert_eq!(context.format_time(time, true), "t9true");
    context.set_format(None);
    assert_eq!(context.format_number(1.5, 3), "1.500");
}

#[test]
fn a_number_that_rounds_to_zero_has_no_minus_sign() {
    let context = Context::new();
    assert_eq!(context.format_number(-0.001, 2), "0.00");
    assert_eq!(context.format_number(-0.4, 0), "0");
    assert_eq!(context.format_number(-0.006, 2), "-0.01");
}

#[test]
fn any_number_of_decimals_is_written() {
    let written = Context::new().format_number(1.0, 100_000);
    assert!(written.starts_with("1.000"), "{}", &written[..8]);
}
