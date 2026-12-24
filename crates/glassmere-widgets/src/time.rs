//! Typed times and dates: a time field that offers the times of the day as
//! the user types, as GTK's and the web's time inputs and Outlook's time
//! boxes do, and a date field that takes a typed date beside the calendar of
//! [`UiWidgets::date_picker`](crate::UiWidgets::date_picker).

use crate::DatePicker;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use glassmere_core::kernel::{ControlUpdate, FieldExtra, FieldState, Handler, Kind, WidgetKey};
use glassmere_core::{
    Context, Date, DateStyle, Length, MenuItem, Response, Style, TextAlign, Time, Ui,
};

/// What a [`UiWidgets::time_input`](crate::UiWidgets::time_input) offers. `ui.time_input("Start", ..)` is the
/// short form of `TimeInput::new("Start")`.
///
/// # Examples
///
/// ```
/// use glassmere_core::Time;
/// use glassmere_widgets::{TimeInput, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let alarm = TimeInput::new("Alarm").seconds(true).step(15);
/// ui.time_input(alarm, Time::new(7, 30, 0), |_time| ());
/// # });
/// ```
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct TimeInput {
    pub(crate) label: String,
    pub(crate) seconds: bool,
    pub(crate) step: u16,
    pub(crate) placeholder: String,
    pub(crate) style: Option<Style>,
}

impl Default for TimeInput {
    fn default() -> Self {
        Self {
            label: String::new(),
            seconds: false,
            step: 30,
            placeholder: String::new(),
            style: None,
        }
    }
}

impl TimeInput {
    /// A field named `label` for assistive technology, of hours and
    /// minutes, that offers every half hour.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    /// Whether the field writes and takes seconds too.
    pub fn seconds(mut self, seconds: bool) -> Self {
        self.seconds = seconds;
        self
    }

    /// The minutes between the times the list offers, from 5 to 720 (a
    /// shorter step is 5); 0 offers none, which leaves the field to typing
    /// alone. The default is 30. A typed time need not be on a step.
    pub fn step(mut self, minutes: u16) -> Self {
        self.step = if minutes == 0 {
            0
        } else {
            minutes.clamp(5, 720)
        };
        self
    }

    /// What shows while there is no time.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Replaces the default style, which is `Style::button()` with a width of
    /// 160, a height of 44 and a padding of 10. Nothing is merged: start from
    /// `Style::button()` and repeat the padding and height to keep that look.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(TimeInput);

/// A typed time: `14:05`, `14.05`, `1405`, `14`, `2pm`, `2:05 p.m.`, and
/// with `seconds` also `14:05:30`. `None` for anything else, an hour past
/// 23 or a minute or second past 59, and for an hour past 12 or of 0 with am
/// or pm.
pub(crate) fn parse_time(text: &str, seconds: bool) -> Option<Time> {
    // Spaces (the narrow one a locale writes before AM included) and the
    // dots of `p.m.` go; a `.` between numbers is a separator, as `:` is.
    let lower = text.trim().to_lowercase();
    let mut compact = String::new();
    let mut chars = lower.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {}
            '.' if chars.peek().is_some_and(char::is_ascii_digit)
                && compact.ends_with(|c: char| c.is_ascii_digit()) =>
            {
                compact.push(':');
            }
            '.' => {}
            c => compact.push(c),
        }
    }
    let (clock, half) = if let Some(rest) = compact.strip_suffix("am") {
        (rest, Some(false))
    } else if let Some(rest) = compact.strip_suffix("pm") {
        (rest, Some(true))
    } else if let Some(rest) = compact.strip_suffix('a') {
        (rest, Some(false))
    } else if let Some(rest) = compact.strip_suffix('p') {
        (rest, Some(true))
    } else {
        (compact.as_str(), None)
    };
    if clock.is_empty() || !clock.chars().all(|c| c.is_ascii_digit() || c == ':') {
        return None;
    }
    let groups: Vec<&str> = if clock.contains(':') {
        clock.split(':').collect()
    } else {
        // `1405` is 14:05, `930` is 9:30 and `14` is 14:00. Only ASCII
        // digits are left, so the cuts fall between characters.
        match clock.len() {
            1 | 2 => alloc::vec![clock],
            3 => alloc::vec![&clock[..1], &clock[1..]],
            4 => alloc::vec![&clock[..2], &clock[2..]],
            6 => alloc::vec![&clock[..2], &clock[2..4], &clock[4..]],
            _ => return None,
        }
    };
    let most = if seconds { 3 } else { 2 };
    if groups.len() > most
        || groups
            .iter()
            .any(|group| group.is_empty() || group.len() > 2)
    {
        return None;
    }
    let number = |index: usize| {
        groups
            .get(index)
            .map_or(Some(0), |group| group.parse::<u8>().ok())
    };
    let (mut hour, minute, second) = (number(0)?, number(1)?, number(2)?);
    match half {
        Some(_) if hour == 0 || hour > 12 => return None,
        Some(false) if hour == 12 => hour = 0,
        Some(true) if hour < 12 => hour += 12,
        _ => {}
    }
    Time::new(hour, minute, second)
}

/// How a locale writes its short dates: the order of the year, month and
/// day, and whether the year has two digits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DateOrder {
    pub fields: [char; 3],
    pub short_year: bool,
}

impl DateOrder {
    /// Year, month and day, with the year in full: ISO 8601.
    pub(crate) const ISO: DateOrder = DateOrder {
        fields: ['y', 'm', 'd'],
        short_year: false,
    };
}

/// The order a locale writes its short dates in, found by writing one whose
/// numbers differ; ISO when the format writes no three ASCII numbers.
fn date_order(context: &Context) -> DateOrder {
    let probe = context.format_date(
        Date {
            year: 2033,
            month: 11,
            day: 22,
        },
        DateStyle::Short,
    );
    let mut fields = Vec::new();
    let mut short_year = false;
    for group in probe
        .split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty())
    {
        fields.push(match group {
            "2033" => 'y',
            "33" => {
                short_year = true;
                'y'
            }
            "11" => 'm',
            "22" => 'd',
            _ => return DateOrder::ISO,
        });
    }
    match fields.as_slice() {
        [a, b, c] if a != b && b != c && a != c => DateOrder {
            fields: [*a, *b, *c],
            short_year,
        },
        _ => DateOrder::ISO,
    }
}

/// A typed date: three numbers in the locale's `order`, or year, month and
/// day when the first has four digits (ISO 8601). Anything between the
/// numbers, letters included, separates them. The year has four digits, or
/// two where the locale writes two, which is then the year nearest `today`
/// (2000 to 2099 without one); a year of other lengths is still being typed.
/// Digits other than ASCII ones are not read.
pub(crate) fn parse_date(text: &str, order: DateOrder, today: Option<Date>) -> Option<Date> {
    // One would separate the numbers around it and cut a day or a year short.
    if text.chars().any(|c| c.is_numeric() && !c.is_ascii_digit()) {
        return None;
    }
    let groups: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|group| !group.is_empty())
        .collect();
    if groups.len() != 3 {
        return None;
    }
    let order = if groups[0].len() >= 3 {
        DateOrder::ISO
    } else {
        order
    };
    let (mut year, mut month, mut day) = (None, None, None);
    for (group, field) in groups.iter().zip(order.fields) {
        match field {
            'y' => year = Some((group.parse::<i32>().ok()?, group.len())),
            'm' => month = group.parse::<u8>().ok(),
            _ => day = group.parse::<u8>().ok(),
        }
    }
    let year = match year? {
        (year, 4) => year,
        (year, 2) if order.short_year => {
            // Wide, so a `today` at the end of the year range cannot overflow.
            let around = i64::from(today.map_or(2050, |today| today.year));
            // The year ending in these digits nearest `around`.
            let base = around - around.rem_euclid(100) + i64::from(year);
            let nearest = [base - 100, base, base + 100]
                .into_iter()
                .min_by_key(|candidate| (candidate - around).abs())
                .unwrap_or(base);
            i32::try_from(nearest).ok()?
        }
        _ => return None,
    };
    Date::new(year, month?, day?)
}

/// A field for a time of day showing `value`, written as the context's
/// locale writes times. While it has focus it lists the times of the day
/// a [`TimeInput::step`] apart, those that start with what is typed once
/// something is; a click or Enter on one takes it. What is typed waits for
/// Enter or for leaving the field, which send `on_change(Some(time))` when the
/// text reads as a time (`14:05`, `1405`, `2pm`, `2:05 pm`) and
/// `on_change(None)` when it is empty; the field then writes the time as the
/// locale does. Text that reads as no time sends nothing: the field keeps it,
/// outlined and described as invalid, while it has focus, and shows the time
/// it had when focus leaves.
#[track_caller]
pub(crate) fn time_input<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    input: impl Into<TimeInput>,
    value: Option<Time>,
    on_change: impl Fn(Option<Time>) -> M + 'static,
) -> Response<'a> {
    let input = input.into();
    let key = ui.next_key();
    let id = ui.node_under(&[(&key, Kind::TextInput)]);
    let state = id.and_then(|id| ui.field_state(id));
    let written = value.map(|time| ui.format_time(time, input.seconds));
    let refused = refused(state.as_ref(), written.as_deref(), |text| {
        parse_time(text, input.seconds).is_some()
    });
    let (text, drafting) = shown(state.as_ref(), refused, written.as_deref());
    let error = refused.map(|_| ui.tr("glassmere-time-invalid"));
    // The times of the day, those that start with what was typed.
    let mut labels = Vec::new();
    let mut times = Vec::new();
    if state.as_ref().is_some_and(|state| state.focused) && input.step > 0 {
        let typed = if drafting || refused.is_some() {
            loose(&text)
        } else {
            String::new()
        };
        let mut minutes = 0u16;
        while minutes < 24 * 60 {
            let time = Time {
                hour: (minutes / 60) as u8,
                minute: (minutes % 60) as u8,
                second: 0,
            };
            let label = ui.format_time(time, input.seconds);
            let label_loose = loose(&label);
            let starts = label_loose.starts_with(&typed)
                || label_loose.trim_start_matches('0').starts_with(&typed);
            if starts {
                labels.push(label);
                times.push(time);
            }
            minutes += input.step;
        }
    }
    let entries: Vec<MenuItem> = labels
        .iter()
        .map(|label| MenuItem::new(label.as_str()))
        .collect();
    let children = if entries.is_empty() {
        Vec::new()
    } else {
        // The time shown is the one highlighted when the list opens.
        let current = written
            .as_ref()
            .and_then(|written| labels.iter().position(|label| label == written))
            .unwrap_or(usize::MAX);
        ui.popup_children(
            &key,
            Kind::TextInput,
            &entries,
            current,
            false,
            Length::Percent(1.0),
        )
    };
    let style = input.style.unwrap_or_else(|| Style {
        width: Length::Px(160.0),
        ..Ui::<M>::field_style()
    });
    let response = ui.text_field(
        key,
        input.label,
        &text,
        &input.placeholder,
        style,
        FieldExtra {
            suggestions: Some(entries),
            children,
            draft: drafting,
            commit: true,
            error,
            ..FieldExtra::default()
        },
    );
    let seconds = input.seconds;
    ui.set_handler(Handler::Autocomplete {
        change: Box::new(move |update, out| {
            // A time of the list is taken as it is: what the locale writes
            // need not read back.
            let time = match update {
                ControlUpdate::Text(text) if text.trim().is_empty() => None,
                ControlUpdate::Text(text) => match parse_time(&text, seconds) {
                    Some(time) => Some(time),
                    None => return,
                },
                ControlUpdate::Choice(index) => match times.get(index) {
                    Some(time) => Some(*time),
                    None => return,
                },
                _ => return,
            };
            if time != value {
                out.push(on_change(time));
            }
        }),
        submit: None,
    });
    response
}

/// A field for a date that is typed or picked: a text field showing
/// `value` in the locale's short form, beside a button that opens the
/// calendar of [`date_picker`](crate::UiWidgets::date_picker) with the same
/// `DatePicker` settings. What is typed waits for Enter or for leaving the
/// field, which send `on_change(Some(date))` when the text reads as a date
/// that can be picked: three numbers in the order the locale writes its
/// short dates (`9/21/2026` in en-US, `21. 9. 2026` in cs-CZ), or year,
/// month and day when the first has four digits (`2026-09-21`). A year has
/// four digits, or two where the locale writes two, which is then the one
/// nearest [`DatePicker::today`]. Clearing the field sends
/// `on_change(None)` the same way, and a pick from the calendar sends the day
/// picked at once. Text that reads as no date sends nothing: the field keeps
/// it, outlined and described as invalid, while it has focus, and shows the
/// date it had when focus leaves; a date that is sent is written as the
/// locale does.
#[track_caller]
pub(crate) fn date_input<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    picker: impl Into<DatePicker>,
    value: Option<Date>,
    on_change: impl Fn(Option<Date>) -> M + 'static,
) -> Response<'a> {
    let picker = picker.into();
    let key = ui.next_key();
    let order = date_order(ui.context());
    let value = value.map(Date::normalized);
    let on: alloc::rc::Rc<dyn Fn(Option<Date>) -> M> = alloc::rc::Rc::new(on_change);
    let (row, field_style) = date_styles(picker.style.clone().unwrap_or_else(Ui::<M>::field_style));
    let mut response = Response::default();
    let context = ui.context();
    let (min, max, today) = (
        picker.min.map(Date::normalized),
        picker.max.map(Date::normalized),
        picker.today,
    );
    ui.group(key, Kind::Row, row, |ui| {
        let state = ui
            .node_under(&[(&WidgetKey::named("$field"), Kind::TextInput)])
            .and_then(|id| ui.field_state(id));
        let written = value.map(|date| ui.format_date(date, DateStyle::Short));
        let refused = refused(state.as_ref(), written.as_deref(), |text| {
            pick(text, order, today, (min, max)).is_some()
        });
        let (text, drafting) = shown(state.as_ref(), refused, written.as_deref());
        // A date that reads but lies outside `min` and `max` is another
        // mistake than text that reads as no date.
        let error = refused.map(|text| {
            ui.tr(if parse_date(text, order, today).is_some() {
                "glassmere-date-out-of-range"
            } else {
                "glassmere-date-invalid"
            })
        });
        response = ui
            .text_field(
                WidgetKey::named("$field"),
                picker.label.clone(),
                &text,
                &picker.placeholder,
                field_style,
                FieldExtra {
                    draft: drafting,
                    commit: true,
                    error,
                    ..FieldExtra::default()
                },
            )
            .rebind(context);
        let typed = on.clone();
        ui.set_handler(Handler::Field {
            change: Some(Box::new(move |update| {
                let ControlUpdate::Text(text) = update else {
                    return None;
                };
                if text.trim().is_empty() {
                    return value.is_some().then(|| typed(None));
                }
                let date = pick(&text, order, today, (min, max))?;
                (Some(date) != value).then(|| typed(Some(date)))
            })),
            submit: None,
        });
        let name = ui.tr("glassmere-date-calendar");
        let button = DatePicker {
            label: if picker.label.is_empty() {
                name
            } else {
                format!("{}, {name}", picker.label)
            },
            style: Some(Style {
                width: Length::Px(44.0),
                height: Length::Px(44.0),
                padding: 10.0,
                text_align: Some(TextAlign::Center),
                ..Style::button()
            }),
            placeholder: String::new(),
            ..picker
        };
        let picked = on.clone();
        ui.keyed("$calendar", |ui| {
            crate::calendar::date_picker_shown(ui, button, value, "▾", move |date| {
                picked(Some(date))
            });
        });
    });
    response
}

/// A date field's style for the row of the field and its calendar button,
/// which is placed and animated as one and draws nothing, and for the field,
/// which takes the look. What the button inherits stays on both.
fn date_styles(style: Style) -> (Style, Style) {
    let plain = Style::default();
    let mut row = Style {
        height: plain.height,
        aspect_ratio: None,
        padding: 0.0,
        padding_sides: None,
        border: 0.0,
        border_color: None,
        border_sides: None,
        radius: 0.0,
        radius_corners: None,
        background: None,
        gradient: None,
        shadow: None,
        background_image: None,
        states: None,
        focusable: plain.focusable,
        gap: 4.0,
        row_gap: None,
        column_gap: None,
        ..style.clone()
    };
    let mut field = Style {
        width: plain.width,
        min_width: plain.min_width,
        max_width: plain.max_width,
        margin: plain.margin,
        margin_auto: plain.margin_auto,
        grow: 1.0,
        shrink: plain.shrink,
        basis: plain.basis,
        align_self: None,
        justify_self: None,
        area: None,
        area_name: None,
        hidden: false,
        opacity: plain.opacity,
        transform: plain.transform,
        offset: None,
        offset_end: None,
        z_index: 0,
        enter: None,
        exit: None,
        layout_transition: None,
        ..style
    };
    // An animation moves and fades the two together, and colours the field.
    if let Some(animation) = &mut row.animation {
        for stop in &mut animation.keyframes {
            (stop.background, stop.foreground) = (None, None);
        }
    }
    if let Some(animation) = &mut field.animation {
        for stop in &mut animation.keyframes {
            (stop.opacity, stop.transform) = (None, None);
        }
    }
    (row, field)
}

/// A typed date that can be picked: one that reads as a date within `min`
/// and `max`. One outside them is no date yet, as one half typed is.
fn pick(
    text: &str,
    order: DateOrder,
    today: Option<Date>,
    (min, max): (Option<Date>, Option<Date>),
) -> Option<Date> {
    parse_date(text, order, today)
        .filter(|date| min.is_none_or(|min| *date >= min) && max.is_none_or(|max| *date <= max))
}

/// The text a field kept after it was committed and `reads` it as nothing: the
/// field has focus, did not change since, and does not hold what it wrote
/// itself (`written`) or nothing. A field that is left shows `written` again,
/// and typing on makes the text a draft, which is not committed yet.
fn refused<'s>(
    state: Option<&'s FieldState>,
    written: Option<&str>,
    reads: impl Fn(&str) -> bool,
) -> Option<&'s str> {
    let state = state?;
    let text = state.text.as_str();
    (state.focused
        && !state.draft
        && !text.trim().is_empty()
        && Some(text) != written
        && !reads(text))
    .then_some(text)
}

/// What a typed field shows, and whether that is still being typed: what was
/// typed while the field has focus and is not committed, and the text it kept
/// (`refused`), else what the field wrote itself (`written`).
fn shown(
    state: Option<&FieldState>,
    refused: Option<&str>,
    written: Option<&str>,
) -> (String, bool) {
    match state {
        Some(state) if state.focused && state.draft => (state.text.clone(), true),
        _ => (String::from(refused.or(written).unwrap_or_default()), false),
    }
}

/// Text folded for comparing typing with what a locale writes: lower case,
/// with no spaces of any kind.
fn loose(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: DateOrder = DateOrder {
        fields: ['m', 'd', 'y'],
        short_year: true,
    };
    const CZ: DateOrder = DateOrder {
        fields: ['d', 'm', 'y'],
        short_year: false,
    };

    #[test]
    fn dates_read_in_the_locale_order() {
        let today = Date::new(2026, 12, 6);
        assert_eq!(parse_date("9/21/2026", US, today), Date::new(2026, 9, 21));
        assert_eq!(parse_date("9/21/26", US, today), Date::new(2026, 9, 21));
        assert_eq!(parse_date("9/21/99", US, today), Date::new(1999, 9, 21));
        assert_eq!(parse_date("21. 9. 2026", CZ, today), Date::new(2026, 9, 21));
        // A locale that writes four digits reads no two-digit year.
        assert_eq!(parse_date("21. 9. 26", CZ, today), None);
        // Years still being typed.
        assert_eq!(parse_date("9/21/2", US, today), None);
        assert_eq!(parse_date("9/21/202", US, today), None);
        // ISO whatever the locale; letters a locale writes separate.
        assert_eq!(parse_date("2026-09-21", US, today), Date::new(2026, 9, 21));
        assert_eq!(
            parse_date("21.9.2026 г.", CZ, today),
            Date::new(2026, 9, 21)
        );
    }

    #[test]
    fn a_two_digit_year_next_to_the_ends_of_the_year_range_does_not_overflow() {
        let around = |year| {
            Some(Date {
                year,
                month: 1,
                day: 1,
            })
        };
        assert_eq!(
            parse_date("1/1/99", US, around(i32::MAX)),
            Date::new(i32::MAX - 48, 1, 1)
        );
        assert_eq!(
            parse_date("1/1/00", US, around(i32::MIN)),
            Date::new(i32::MIN + 48, 1, 1)
        );
        // The nearest year is past the end: no date.
        assert_eq!(parse_date("1/1/48", US, around(i32::MAX)), None);
    }

    #[test]
    fn times_read_with_seconds_only_when_asked() {
        assert_eq!(parse_time("14:05:30", true), Time::new(14, 5, 30));
        assert_eq!(parse_time("140530", true), Time::new(14, 5, 30));
        assert_eq!(parse_time("14:05:30", false), None);
        assert_eq!(parse_time("2:05\u{202f}PM", false), Time::new(14, 5, 0));
        assert_eq!(parse_time("14:", false), None);
    }
}
