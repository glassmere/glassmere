//! Pins what the `glassmere-icu` documentation says about `IcuFormat::new`:
//! `_` is accepted for `-`, `locale` returns the tag with that change, text
//! that is not a tag is an error, and a language without data formats like the
//! root locale.
use glassmere_core::LocaleFormat;
use glassmere_icu::IcuFormat;

#[test]
fn tags_are_normalised_by_underscore_only_and_unknown_languages_use_the_root() {
    assert_eq!(IcuFormat::new("cs_CZ").unwrap().locale(), "cs-CZ");
    assert_eq!(
        IcuFormat::new("th-u-nu-thai").unwrap().locale(),
        "th-u-nu-thai"
    );
    let thai = IcuFormat::new("th-u-nu-thai").unwrap();
    assert_eq!(thai.number(12.0, 0), "๑๒");
    for text in ["", "en US"] {
        assert!(IcuFormat::new(text).is_err(), "{text:?}");
    }
    let root = IcuFormat::new("und").unwrap().number(1_234_567.5, 2);
    for unknown in ["xx", "tlh", "zz-ZZ"] {
        let format = IcuFormat::new(unknown).unwrap();
        assert_eq!(format.locale(), unknown);
        assert_eq!(format.number(1_234_567.5, 2), root, "{unknown}");
    }
}

/// The crate documentation's example: install the format from `update`, then
/// format through `Ui`.
struct Shop {
    shown: std::cell::RefCell<Vec<String>>,
}

impl glassmere_core::App for Shop {
    type Message = ();

    fn init(&mut self, effects: &mut glassmere_core::Effects<'_, ()>) {
        effects.set_format(
            IcuFormat::new("cs-CZ")
                .ok()
                .map(|format| Box::new(format) as _),
        );
    }

    fn update(&mut self, _: (), _: &mut glassmere_core::Effects<'_, ()>) {}

    fn view(&self, ui: &mut glassmere_core::Ui<'_, ()>) {
        let number = ui.format_number(1234567.5, 2);
        let date = ui.format_date(
            glassmere_core::Date {
                year: 2026,
                month: 9,
                day: 21,
            },
            glassmere_core::DateStyle::Long,
        );
        self.shown.borrow_mut().extend([number, date]);
    }
}

#[test]
fn the_crate_example_installs_the_format_and_formats_through_the_ui() {
    let mut harness = glassmere_testing_free::run(Shop {
        shown: Default::default(),
    });
    let shown = harness.shown.get_mut().clone();
    assert_eq!(shown.last().unwrap(), "21. září 2026");
    assert_eq!(shown[shown.len() - 2], "1\u{a0}234\u{a0}567,50");
}

/// A frame of an app, without the testing crate (which this crate does not
/// depend on).
mod glassmere_testing_free {
    use glassmere_core::{App, AppDriver, Context, MonospaceMeasurer};
    use glassmere_scene::Size;

    pub fn run<A: App>(mut app: A) -> A {
        let mut context = Context::new();
        let mut driver = AppDriver::new(|| true);
        driver.frame(
            &mut app,
            &mut context,
            Size::new(100.0, 100.0),
            &mut MonospaceMeasurer,
        );
        // The format arrives with the batch; declare once more with it.
        driver.invalidate();
        driver.frame(
            &mut app,
            &mut context,
            Size::new(100.0, 100.0),
            &mut MonospaceMeasurer,
        );
        app
    }
}
