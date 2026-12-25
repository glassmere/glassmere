//! CLDR formatting through ICU4X as a `glassmere_core::LocaleFormat`.
//!
//! ```
//! use glassmere_core::{Context, Date, DateStyle, MonospaceMeasurer};
//! use glassmere_icu::IcuFormat;
//! use glassmere_scene::Size;
//!
//! let mut context = Context::new();
//! // An application does this with `effects.set_format(..)` in `update`.
//! context.set_format(IcuFormat::new("cs-CZ").ok().map(|format| Box::new(format) as _));
//! context.run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
//!     ui.label(ui.format_number(1234567.5, 2));                 // 1 234 567,50
//!     ui.label(ui.format_date(Date { year: 2026, month: 9, day: 21 }, DateStyle::Long));
//! });
//! ```
//!
//! The CLDR data is compiled in, through the `icu` crate's `compiled_data`
//! feature, so no data file is read at run time. It came to about one megabyte
//! in the localization example; `glassmere`'s `icu` feature is off by default.
#![warn(missing_docs)]

use glassmere_core::{Date, DateStyle, LocaleFormat, Time};
use icu::datetime::fieldsets::{T, YMD};
use icu::datetime::input::{Date as IcuDate, Time as IcuTime};
use icu::datetime::{DateTimeFormatter, NoCalendarFormatter};
use icu::decimal::DecimalFormatter;
use icu::decimal::input::Decimal;
use icu::locale::Locale;
use std::error::Error;
use std::fmt;

/// Why [`IcuFormat::new`] could not make a format.
#[derive(Debug)]
#[non_exhaustive]
pub enum IcuError {
    /// The text is not a locale tag.
    Locale {
        /// The text as it was given.
        locale: String,
        /// Why it does not parse.
        source: Box<dyn Error + Send + Sync>,
    },
    /// The data cannot build a formatter for the locale.
    Format {
        /// Which formatter: "no number format", "no date format" or "no time
        /// format".
        what: &'static str,
        /// The locale tag, with `-` for `_`.
        locale: String,
        /// Why it cannot be built.
        source: Box<dyn Error + Send + Sync>,
    },
}

impl fmt::Display for IcuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locale { locale, source } => write!(f, "`{locale}` is not a locale: {source}"),
            Self::Format {
                what,
                locale,
                source,
            } => write!(f, "{what} for {locale}: {source}"),
        }
    }
}

impl Error for IcuError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        let (Self::Locale { source, .. } | Self::Format { source, .. }) = self;
        Some(source.as_ref())
    }
}

/// Number, date and time formatting for one locale, from CLDR data compiled in. Install it with `Effects::set_format`.
pub struct IcuFormat {
    locale: String,
    decimal: DecimalFormatter,
    dates: [DateTimeFormatter<YMD>; 3],
    times: [NoCalendarFormatter<T>; 2],
    /// What this locale puts between whole and fraction, and between groups,
    /// learned from its own output so that parsing accepts what it prints.
    decimal_separator: String,
    grouping_separator: String,
}

impl IcuFormat {
    /// `locale` is a BCP 47 tag such as `cs-CZ`, also with extensions such as
    /// `th-u-nu-thai`; `_` is accepted for `-`. Text that is not a locale tag
    /// is an error. A language the data does not have is not: its formats are
    /// those of the root locale.
    ///
    /// # Errors
    ///
    /// Returns [`IcuError::Locale`] when `locale` is not a locale tag, and
    /// [`IcuError::Format`] when a formatter cannot be built for it.
    pub fn new(locale: &str) -> Result<Self, IcuError> {
        let tag = locale.replace('_', "-");
        let parsed: Locale = tag.parse().map_err(|error| IcuError::Locale {
            locale: locale.to_owned(),
            source: Box::new(error),
        })?;
        let failed = |what: &'static str, error: Box<dyn Error + Send + Sync>| IcuError::Format {
            what,
            locale: tag.clone(),
            source: error,
        };
        let decimal = DecimalFormatter::try_new(
            parsed.clone().into(),
            icu::decimal::options::DecimalFormatterOptions::default(),
        )
        .map_err(|error| failed("no number format", Box::new(error)))?;
        let date = |set: YMD| {
            DateTimeFormatter::try_new(parsed.clone().into(), set)
                .map_err(|error| failed("no date format", Box::new(error)))
        };
        let time = |set: T| {
            NoCalendarFormatter::try_new(parsed.clone().into(), set)
                .map_err(|error| failed("no time format", Box::new(error)))
        };
        let mut format = Self {
            locale: tag.clone(),
            dates: [
                date(YMD::short())?,
                date(YMD::medium())?,
                date(YMD::long())?,
            ],
            times: [time(T::hm())?, time(T::hms())?],
            decimal,
            decimal_separator: String::new(),
            grouping_separator: String::new(),
        };
        // 1.5 shows the decimal separator; 1234567 shows the grouping one.
        let between = |text: String| -> String {
            text.chars()
                .filter(|character| !is_digit(*character))
                .collect()
        };
        format.decimal_separator = between(format.number(1.5, 1));
        let grouped = between(format.number(1_234_567.0, 0));
        format.grouping_separator = grouped.chars().next().map(String::from).unwrap_or_default();
        Ok(format)
    }

    /// The locale tag this format was made for: the text given to
    /// [`IcuFormat::new`] with each `_` replaced by `-`.
    #[must_use]
    pub fn locale(&self) -> &str {
        &self.locale
    }
}

/// ASCII digits and the digits of other scripts that ICU may print.
fn digit_value(character: char) -> Option<u32> {
    character.to_digit(10).or_else(|| {
        // Every Unicode decimal digit block is ten consecutive code points;
        // these are the zeros of those a `-u-nu-` numbering system may name.
        const ZEROS: [u32; 61] = [
            0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6,
            0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0,
            0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0,
            0xAA50, 0xABF0, 0xFF10, 0x104A0, 0x10D30, 0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0,
            0x11450, 0x114D0, 0x11650, 0x116C0, 0x11730, 0x118E0, 0x11950, 0x11C50, 0x11D50,
            0x11DA0, 0x11F50, 0x16A60, 0x16AC0, 0x16B50, 0x1E140, 0x1E2F0, 0x1E4F0, 0x1E950,
        ];
        let code = character as u32;
        ZEROS
            .iter()
            .find(|zero| (**zero..**zero + 10).contains(&code))
            .map(|zero| code - zero)
            // Those of `hanidec` are no block: they are ideographs.
            .or_else(|| {
                (0..)
                    .zip("〇一二三四五六七八九".chars())
                    .find_map(|(digit, han)| (han == character).then_some(digit))
            })
    })
}

fn is_digit(character: char) -> bool {
    digit_value(character).is_some()
}

impl LocaleFormat for IcuFormat {
    fn number(&self, value: f64, decimals: usize) -> String {
        if !value.is_finite() {
            return value.to_string();
        }
        let decimals = decimals.min(15);
        let scaled = (value * 10f64.powi(decimals as i32)).round();
        let decimal = if scaled.abs() < 9.0e18 {
            let mut decimal = Decimal::from(scaled as i64);
            decimal.multiply_pow10(-(decimals as i16));
            decimal
        } else {
            // Beyond what an i64 holds, by way of the digits.
            match Decimal::try_from_str(&format!("{value:.decimals$}")) {
                Ok(decimal) => decimal,
                Err(_) => return format!("{value:.decimals$}"),
            }
        };
        self.decimal.format(&decimal).to_string()
    }

    fn parse_number(&self, text: &str) -> Option<f64> {
        let mut plain = String::with_capacity(text.len());
        let mut rest = text.trim();
        while let Some(character) = rest.chars().next() {
            let width = character.len_utf8();
            if let Some(digit) = digit_value(character) {
                plain.push(char::from_digit(digit, 10)?);
            } else if !self.decimal_separator.is_empty()
                && rest.starts_with(self.decimal_separator.as_str())
            {
                plain.push('.');
                rest = &rest[self.decimal_separator.len()..];
                continue;
            } else if !(rest.starts_with(self.grouping_separator.as_str())
                && !self.grouping_separator.is_empty()
                // People type an ordinary space, or none, where the locale
                // prints a no-break one.
                || character.is_whitespace()
                || character == '\u{2019}'
                // Invisible direction marks that right-to-left locales print.
                || matches!(character, '\u{61c}' | '\u{200e}' | '\u{200f}')
                || character == '+' && plain.is_empty())
            {
                if matches!(character, '-' | '\u{2212}') && plain.is_empty() {
                    plain.push('-');
                } else if matches!(character, 'e' | 'E') && !plain.is_empty() {
                    plain.push('e');
                } else if matches!(character, '-' | '\u{2212}') && plain.ends_with('e') {
                    plain.push('-');
                } else if character == '+' && plain.ends_with('e') {
                } else {
                    return None;
                }
            }
            rest = &rest[width..];
        }
        plain
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
    }

    fn date(&self, date: Date, style: DateStyle) -> String {
        let Ok(date) = IcuDate::try_new_iso(date.year, date.month, date.day) else {
            return format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
        };
        let formatter = &self.dates[match style {
            DateStyle::Short => 0,
            DateStyle::Medium => 1,
            DateStyle::Long => 2,
            _ => 1,
        }];
        formatter.format(&date).to_string()
    }

    fn time(&self, time: Time, seconds: bool) -> String {
        let Ok(time) = IcuTime::try_new(time.hour, time.minute, time.second, 0) else {
            return format!("{:02}:{:02}", time.hour, time.minute);
        };
        self.times[usize::from(seconds)].format(&time).to_string()
    }
}
