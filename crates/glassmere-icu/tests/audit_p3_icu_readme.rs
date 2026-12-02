//! Pins what the crate README says: dates given in the Gregorian calendar are
//! written in the locale's own calendar, numbers use the locale's digits, and
//! the clock is the locale's 12 or 24 hour one.
use glassmere_core::{Date, DateStyle, LocaleFormat, Time};
use glassmere_icu::IcuFormat;

const DAY: Date = Date {
    year: 2026,
    month: 9,
    day: 21,
};
const AFTERNOON: Time = Time {
    hour: 15,
    minute: 5,
    second: 9,
};

/// 21 September 2026 is year 2569 in the Buddhist era and 30 Shahrivar 1405
/// in the Persian calendar, which is what those locales write.
#[test]
fn a_date_is_written_in_the_calendar_of_the_locale() {
    let thai = IcuFormat::new("th-TH").unwrap();
    assert_eq!(thai.date(DAY, DateStyle::Short), "21/9/2569");
    let persian = IcuFormat::new("fa-IR").unwrap();
    assert_eq!(persian.date(DAY, DateStyle::Short), "۱۴۰۵/۶/۳۰");
}

/// Digits come from the locale, or from a `-u-nu-` extension of the tag.
#[test]
fn numbers_are_written_with_the_digits_of_the_locale() {
    let thai = IcuFormat::new("th-u-nu-thai").unwrap();
    assert_eq!(thai.number(1_234_567.5, 2), "๑,๒๓๔,๕๖๗.๕๐");
    let arabic = IcuFormat::new("ar-EG").unwrap();
    assert_eq!(arabic.number(1_234_567.5, 2), "١٬٢٣٤٬٥٦٧٫٥٠");
}

/// English asks for a 12 hour clock and Czech for a 24 hour one.
#[test]
fn the_clock_is_the_one_of_the_locale() {
    let english = IcuFormat::new("en-US").unwrap();
    assert_eq!(english.time(AFTERNOON, false), "3:05\u{202f}PM");
    let czech = IcuFormat::new("cs-CZ").unwrap();
    assert_eq!(czech.time(AFTERNOON, false), "15:05");
    assert_eq!(czech.time(AFTERNOON, true), "15:05:09");
}
