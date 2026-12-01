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
