# glassmere-icu

[![crates.io](https://img.shields.io/crates/v/glassmere-icu)](https://crates.io/crates/glassmere-icu) [![docs.rs](https://img.shields.io/docsrs/glassmere-icu)](https://docs.rs/glassmere-icu) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

CLDR number, date and time formatting for Glassmere through ICU4X: grouping and native digits, short, medium and long dates, and the locale's 12 or 24 hour clock. Compiled-in data for every locale adds about a megabyte, so it is opt-in.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere = { version = "0.2", features = ["icu"] }
```

```rust,ignore
use glassmere::icu::IcuFormat;
use glassmere::{Date, DateStyle, LocaleFormat};

// In `update`: from now on number fields, the data grid's number editors, the date picker and
// `Ui::format_number`, `format_date` and `format_time` follow it.
effects.set_format(
    IcuFormat::new("cs-CZ")
        .ok()
        .map(|format| Box::new(format) as Box<dyn LocaleFormat>),
);

// In `view`:
ui.label(ui.format_number(1234567.5, 2));                                        // 1 234 567,50
ui.label(ui.format_date(Date { year: 2026, month: 9, day: 21 }, DateStyle::Long));
```

A date is given as a year, month and day of the Gregorian calendar and written in the locale's own calendar (`th-TH` gives Buddhist-era years, `fa-IR` the Persian calendar). Relative times, lists, currencies, units and time zones are not covered.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-icu)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
