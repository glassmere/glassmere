//! Pins what `docs/text.md` says about the calendars of `IcuFormat`: a `Date` is Gregorian, and
//! the text is written in the calendar the locale uses.
use glassmere_core::{Date, DateStyle, LocaleFormat};
use glassmere_icu::IcuFormat;

const DAY: Date = Date {
    year: 2026,
    month: 9,
    day: 21,
};

#[test]
fn a_gregorian_date_is_written_in_the_calendar_of_the_locale() {
    let long = |tag: &str| IcuFormat::new(tag).unwrap().date(DAY, DateStyle::Long);
    assert_eq!(long("en-US"), "September 21, 2026");
    assert_eq!(long("th"), "21 กันยายน 2569", "the Buddhist year");
    assert_eq!(long("fa-IR"), "۳۰ شهریور ۱۴۰۵", "the Persian calendar");
    assert_eq!(
        long("en-US-u-ca-buddhist"),
        "September 21, 2569 BE",
        "an extension picks the calendar"
    );
}
