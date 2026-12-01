use glassmere_core::{Date, DateStyle, LocaleFormat};
use glassmere_icu::IcuFormat;

#[test]
fn calendars() {
    let day = Date {
        year: 2026,
        month: 9,
        day: 21,
    };
    for tag in ["th-TH", "th", "ar-SA", "fa-IR", "ja-JP", "en-US-u-ca-buddhist", "he-IL", "hi-IN"] {
        let format = IcuFormat::new(tag).unwrap();
        println!(
            "{tag}: {} | {} | {}",
            format.date(day, DateStyle::Short),
            format.date(day, DateStyle::Medium),
            format.date(day, DateStyle::Long)
        );
    }
}
