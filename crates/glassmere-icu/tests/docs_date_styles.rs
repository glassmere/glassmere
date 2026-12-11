//! Pins the examples the `DateStyle` documentation gives for en-US and cs-CZ.

use glassmere_core::{Date, DateStyle, LocaleFormat};
use glassmere_icu::IcuFormat;

#[test]
fn the_three_date_styles_look_like_the_documented_examples() {
    let day = Date {
        year: 2026,
        month: 9,
        day: 21,
    };
    let styles = [DateStyle::Short, DateStyle::Medium, DateStyle::Long];
    for (locale, expected) in [
        ("en-US", ["9/21/26", "Sep 21, 2026", "September 21, 2026"]),
        ("cs-CZ", ["21. 09. 26", "21. 9. 2026", "21. září 2026"]),
    ] {
        let format = IcuFormat::new(locale).unwrap();
        for (style, expected) in styles.into_iter().zip(expected) {
            assert_eq!(format.date(day, style), expected, "{locale} {style:?}");
        }
    }
}
