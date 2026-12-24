use glassmere_core::{
    App, Context, Date, DateStyle, Effects, LocaleFormat, MonospaceMeasurer, NumberOptions, Time,
    Ui,
};
use glassmere_icu::IcuFormat;
use glassmere_scene::Size;

const DAY: Date = Date {
    year: 2026,
    month: 9,
    day: 21,
};
const AFTERNOON: Time = Time {
    hour: 14,
    minute: 5,
    second: 9,
};

#[test]
fn numbers_dates_and_times_follow_the_locale() {
    let english = IcuFormat::new("en-US").unwrap();
    assert_eq!(english.number(1_234_567.5, 2), "1,234,567.50");
    assert_eq!(english.date(DAY, DateStyle::Short), "9/21/26");
    assert_eq!(english.date(DAY, DateStyle::Long), "September 21, 2026");
    assert_eq!(english.time(AFTERNOON, false), "2:05\u{202f}PM");

    let czech = IcuFormat::new("cs_CZ").unwrap();
    assert_eq!(czech.locale(), "cs-CZ");
    assert_eq!(czech.number(1_234_567.5, 2), "1\u{a0}234\u{a0}567,50");
    assert_eq!(czech.number(-0.5, 1), "-0,5");
    assert_eq!(czech.date(DAY, DateStyle::Medium), "21. 9. 2026");
    assert_eq!(czech.date(DAY, DateStyle::Long), "21. září 2026");
    assert_eq!(czech.time(AFTERNOON, true), "14:05:09");

    let swiss = IcuFormat::new("de-CH").unwrap();
    assert_eq!(swiss.number(1_234_567.5, 2), "1'234'567.50");
    assert_eq!(swiss.date(DAY, DateStyle::Long), "21. September 2026");

    assert!(IcuFormat::new("not a locale").is_err());
    // Out of range values do not panic.
    assert_eq!(czech.number(f64::NAN, 2), "NaN");
    assert_eq!(
        czech.date(
            Date {
                year: 2026,
                month: 13,
                day: 40
            },
            DateStyle::Short
        ),
        "2026-13-40"
    );
}

#[test]
fn parsing_accepts_what_the_locale_prints_and_what_people_type() {
    for locale in [
        "en-US", "cs-CZ", "de-CH", "de-DE", "fr-FR", "ar-EG", "hi-IN",
    ] {
        let format = IcuFormat::new(locale).unwrap();
        for value in [0.0, 12.5, -0.5, 1_234_567.25, -98_765.0] {
            let text = format.number(value, 2);
            assert_eq!(
                format.parse_number(&text),
                Some(value),
                "{locale}: {text:?}"
            );
        }
    }
    let czech = IcuFormat::new("cs-CZ").unwrap();
    // An ordinary space, no grouping at all, a typographic minus, an exponent.
    assert_eq!(czech.parse_number("1 234,5"), Some(1234.5));
    assert_eq!(czech.parse_number("1234,5"), Some(1234.5));
    assert_eq!(czech.parse_number(" \u{2212}3,25 "), Some(-3.25));
    assert_eq!(czech.parse_number("1,5e3"), Some(1500.0));
    assert_eq!(czech.parse_number("12 kg"), None);
    assert_eq!(czech.parse_number(""), None);
    // In English a comma groups; it is not a decimal separator.
    let english = IcuFormat::new("en-US").unwrap();
    assert_eq!(english.parse_number("1,234.5"), Some(1234.5));
    assert_eq!(english.parse_number("1,5"), Some(15.0));
}

/// The price, which the number input sends each time the user commits it.
struct Price(f64);

impl App for Price {
    type Message = f64;

    fn update(&mut self, price: f64, _effects: &mut Effects<'_, f64>) {
        self.0 = price;
    }

    fn view(&self, ui: &mut Ui<'_, f64>) {
        let options = NumberOptions::default().step(0.25).suffix(" Kč");
        ui.keyed("price", |ui| {
            ui.number_input("Cena", self.0, options, |price| price)
        });
    }
}

#[test]
fn the_number_input_shows_and_reads_numbers_in_the_installed_locale() {
    use glassmere_core::{Action, AppDriver, Event, Key, Modifiers, TextEdit};
    let mut context = Context::new();
    context.set_format(Some(Box::new(IcuFormat::new("cs-CZ").unwrap())));
    let mut app = Price(1234.5);
    let mut driver = AppDriver::new(|| true);
    driver.frame(
        &mut app,
        &mut context,
        Size::new(400.0, 300.0),
        &mut MonospaceMeasurer,
    );
    let field = context.find(&["price", "$field"]).unwrap();
    let shown = |context: &Context| context.node(field).unwrap().value.unwrap();
    assert_eq!(shown(&context), "1\u{a0}234,50 Kč");
    // Typed the Czech way, with an ordinary space and without the unit.
    context.action(field, Action::Focus);
    context.event(Event::Text(TextEdit::SelectAll));
    context.event(Event::Text(TextEdit::Insert("2 500,75".into())));
    context.event(Event::KeyDown {
        key: Key::Enter,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    driver.frame(
        &mut app,
        &mut context,
        Size::new(400.0, 300.0),
        &mut MonospaceMeasurer,
    );
    driver.frame(
        &mut app,
        &mut context,
        Size::new(400.0, 300.0),
        &mut MonospaceMeasurer,
    );
    assert_eq!(app.0, 2500.75);
    assert_eq!(shown(&context), "2\u{a0}500,75 Kč");

    // Without an installed format everything stays plain, as before.
    // A format change the application made outside `update` needs a declaration.
    context.set_format(None);
    driver.invalidate();
    driver.frame(
        &mut app,
        &mut context,
        Size::new(400.0, 300.0),
        &mut MonospaceMeasurer,
    );
    assert_eq!(shown(&context), "2500.75 Kč");
    assert_eq!(context.format_date(DAY, DateStyle::Long), "2026-09-21");
    assert_eq!(context.format_time(AFTERNOON, false), "14:05");
}

fn is_send_sync<T: Send + Sync + 'static>() {}

#[test]
fn an_icu_error_names_the_text_and_keeps_the_cause() {
    use glassmere_icu::IcuError;
    use std::error::Error as _;

    is_send_sync::<IcuError>();
    let error = IcuFormat::new("not a locale").err().unwrap();
    assert!(matches!(error, IcuError::Locale { .. }));
    assert!(
        error
            .to_string()
            .starts_with("`not a locale` is not a locale: ")
    );
    assert!(error.source().is_some());

    let failed = IcuError::Format {
        what: "no date format",
        locale: "xx".into(),
        source: "no data".into(),
    };
    assert_eq!(failed.to_string(), "no date format for xx: no data");
    assert_eq!(failed.source().unwrap().to_string(), "no data");
}

#[test]
fn the_digits_of_any_numbering_system_are_read_back() {
    for system in [
        "arab", "arabext", "beng", "cakm", "deva", "fullwide", "hanidec", "java", "khmr", "laoo",
        "mtei", "mymr", "nkoo", "olck", "orya", "sund", "tamldec", "thai", "tibt", "vaii",
    ] {
        let format = IcuFormat::new(&format!("en-u-nu-{system}")).unwrap();
        let text = format.number(1_234_567.25, 2);
        assert_eq!(
            format.parse_number(&text),
            Some(1_234_567.25),
            "{system}: {text:?}"
        );
    }
}

#[test]
fn many_decimals_keep_the_locale_and_the_fraction() {
    let czech = IcuFormat::new("cs-CZ").unwrap();
    assert_eq!(czech.number(12345.5, 15), "12\u{a0}345,500000000000000");
    assert_eq!(
        czech.number(-1e19, 1),
        "-10\u{a0}000\u{a0}000\u{a0}000\u{a0}000\u{a0}000\u{a0}000,0"
    );
}

#[test]
fn an_exponent_may_carry_its_sign() {
    let english = IcuFormat::new("en-US").unwrap();
    assert_eq!(english.parse_number("1.5e+3"), Some(1500.0));
    assert_eq!(english.parse_number("1.5E\u{2212}1"), Some(0.15));
}
