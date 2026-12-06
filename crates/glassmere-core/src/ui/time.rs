//! Typed times and dates: a time field that offers the times of the day as
//! the user types, as GTK's and the web's time inputs and Outlook's time
//! boxes do, and a date field that takes a typed date beside the calendar of
//! [`Ui::date_picker`].

use super::controls::FieldExtra;
use super::*;
use crate::app::Handler;
use crate::{Date, DatePicker, DateStyle, Length, MenuItem, Time};
use alloc::format;
use alloc::vec::Vec;

/// What a [`Ui::time_input`] offers. `ui.time_input("Start", ..)` is the
/// short form of `TimeInput::new("Start")`.
#[derive(Clone, Debug, PartialEq)]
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

    /// The minutes between the times the list offers, from 1 to 720; 0
    /// offers none, which leaves the field to typing alone. The default is
    /// 30. A typed time need not be on a step.
    pub fn step(mut self, minutes: u16) -> Self {
        self.step = minutes.min(720);
        self
    }

    /// What shows while there is no time.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Replaces the default style, which is that of a text field.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(TimeInput);

/// A typed time: `14:05`, `14.05`, `1405`, `14`, `2pm`, `2:05 p.m.`, with
/// seconds as `14:05:30`. `None` for anything else, an hour past 23 or a
/// minute or second past 59, and for an hour past 12 or of 0 with am or pm.
pub(crate) fn parse_time(text: &str) -> Option<Time> {
    let lower = text.trim().to_lowercase();
    let compact: String = lower
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '.')
        .collect();
    let (digits, half) = if let Some(rest) = compact.strip_suffix("am") {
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
    // `.` separates in some locales (14.05); it was dropped above, so the
    // groups come from the original text.
    let groups: Vec<&str> = if lower.contains(':') || lower.contains('.') {
        let cut = lower
            .find(|c: char| c.is_alphabetic())
            .map_or(lower.as_str(), |end| &lower[..end]);
        cut.split([':', '.'])
            .map(str::trim)
            .filter(|group| !group.is_empty())
            .collect()
    } else {
        // `1405` is 14:05, `930` is 9:30 and `14` is 14:00.
        match digits.len() {
            1 | 2 => alloc::vec![digits],
            3 => alloc::vec![&digits[..1], &digits[1..]],
            4 => alloc::vec![&digits[..2], &digits[2..]],
            6 => alloc::vec![&digits[..2], &digits[2..4], &digits[4..]],
            _ => return None,
        }
    };
    if groups.is_empty()
        || groups.len() > 3
        || groups
            .iter()
            .any(|group| group.len() > 2 || !group.chars().all(|c| c.is_ascii_digit()))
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

/// The order a locale writes the year, month and day in its short dates,
/// found by writing one whose numbers differ; year, month, day when the
/// format writes no three numbers.
fn date_order(context: &crate::Context) -> [char; 3] {
    let probe = context.format_date(
        Date {
            year: 2033,
            month: 11,
            day: 22,
        },
        DateStyle::Short,
    );
    let mut order = Vec::new();
    for group in probe
        .split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty())
    {
        order.push(match group {
            "2033" | "33" => 'y',
            "11" => 'm',
            "22" => 'd',
            _ => return ['y', 'm', 'd'],
        });
    }
    match order.as_slice() {
        [a, b, c] if a != b && b != c && a != c => [*a, *b, *c],
        _ => ['y', 'm', 'd'],
    }
}

/// A typed date, its numbers in the locale's `order`. A first number of
/// three or more digits is a year, which reads the rest as month and day
/// (ISO 8601). A year of one or two digits is in the century that puts it
/// nearest `today`, or in 2000 to 2099 without one.
pub(crate) fn parse_date(text: &str, order: [char; 3], today: Option<Date>) -> Option<Date> {
    let groups: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|group| !group.is_empty())
        .collect();
    if groups.len() != 3 || text.chars().any(char::is_alphabetic) {
        return None;
    }
    let order = if groups[0].len() >= 3 {
        ['y', 'm', 'd']
    } else {
        order
    };
    let (mut year, mut month, mut day) = (None, None, None);
    for (group, field) in groups.iter().zip(order) {
        match field {
            'y' => year = Some((group.parse::<i32>().ok()?, group.len())),
            'm' => month = group.parse::<u8>().ok(),
            _ => day = group.parse::<u8>().ok(),
        }
    }
    let (year, digits) = year?;
    let year = if digits <= 2 {
        let around = today.map_or(2050, |today| today.year);
        // The year ending in these digits nearest `around`.
        let base = around - around.rem_euclid(100) + year;
        [base - 100, base, base + 100]
            .into_iter()
            .min_by_key(|candidate| (candidate - around).abs())
            .unwrap_or(base)
    } else {
        year
    };
    Date::new(year, month?, day?)
}

impl<'a, M: 'static> Ui<'a, M> {
    /// A field for a time of day showing `value`, written as the context's
    /// locale writes times. While it has focus it lists the times of the day
    /// a [`TimeInput::step`] apart, those that start with what is typed once
    /// something is; a click or Enter on one takes it. Typing sends
    /// `on_change(Some(time))` as soon as the text reads as a time
    /// (`14:05`, `1405`, `2pm`, `2:05 pm`), and clearing the field sends
    /// `on_change(None)`. What was typed stays while the field has focus;
    /// leaving the field shows the time again, so text that never read as a
    /// time reverts.
    #[track_caller]
    pub fn time_input(
        &mut self,
        input: impl Into<TimeInput>,
        value: Option<Time>,
        on_change: impl Fn(Option<Time>) -> M + 'static,
    ) -> Response<'a> {
        let input = input.into();
        let key = self.next_key();
        let id = self.context.child(self.parent, &key, Kind::TextInput);
        let state = id.and_then(|id| self.context.field_state(id));
        let written = value.map(|time| self.context.format_time(time, input.seconds));
        let (text, drafting) = match &state {
            Some(state) if state.focused && state.draft => (state.text.clone(), true),
            _ => (written.clone().unwrap_or_default(), false),
        };
        // The times of the day, those that start with what was typed.
        let mut labels = Vec::new();
        if state.as_ref().is_some_and(|state| state.focused) && input.step > 0 {
            let typed = if drafting {
                text.trim().to_lowercase()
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
                let label = self.context.format_time(time, input.seconds);
                let starts = label.to_lowercase().starts_with(&typed)
                    || label
                        .trim_start_matches('0')
                        .to_lowercase()
                        .starts_with(&typed);
                if starts {
                    labels.push(label);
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
            self.popup_children(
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
            ..Self::field_style()
        });
        let response = self.text_field(
            key,
            input.label,
            &text,
            &input.placeholder,
            style,
            FieldExtra {
                suggestions: Some(entries),
                children,
                draft: drafting,
                ..FieldExtra::default()
            },
        );
        self.set_handler(Handler::Autocomplete {
            change: Box::new(move |update, out| {
                let text = match update {
                    ControlUpdate::Text(text) => text,
                    ControlUpdate::Choice(index) => match labels.get(index) {
                        Some(label) => label.clone(),
                        None => return,
                    },
                    _ => return,
                };
                if text.trim().is_empty() {
                    if value.is_some() {
                        out.push(on_change(None));
                    }
                } else if let Some(time) = parse_time(&text)
                    && Some(time) != value
                {
                    out.push(on_change(Some(time)));
                }
            }),
            submit: None,
        });
        response
    }

    /// A field for a date that is typed or picked: a text field showing
    /// `value` in the locale's short form, beside a button that opens the
    /// calendar of [`date_picker`](Self::date_picker) with the same
    /// `DatePicker` settings. Typing sends `on_change(Some(date))` as soon
    /// as the text reads as a date that can be picked: three numbers in the
    /// order the locale writes its short dates (`9/21/2026` in en-US,
    /// `21. 9. 2026` in cs-CZ), or year, month and day when the first has
    /// three or more digits (`2026-09-21`). A year of two digits is the one
    /// nearest [`DatePicker::today`]. Clearing the field sends
    /// `on_change(None)`, and a pick from the calendar sends the day picked.
    /// What was typed stays while the field has focus; leaving the field
    /// shows the date again.
    #[track_caller]
    pub fn date_input(
        &mut self,
        picker: impl Into<DatePicker>,
        value: Option<Date>,
        on_change: impl Fn(Option<Date>) -> M + 'static,
    ) {
        let picker = picker.into();
        let key = self.next_key();
        let order = date_order(self.context);
        let value = value.map(Date::normalized);
        let on: alloc::rc::Rc<dyn Fn(Option<Date>) -> M> = alloc::rc::Rc::new(on_change);
        let mut row = picker.style.clone().unwrap_or_else(Self::field_style);
        row.height = Length::Auto;
        row.padding = 0.0;
        row.gap = 4.0;
        row.background = None;
        row.radius = 0.0;
        let field_style = Style {
            width: Length::Auto,
            grow: 1.0,
            ..picker.style.clone().unwrap_or_else(Self::field_style)
        };
        self.group(key, Kind::Row, row, |ui| {
            let state = ui
                .context
                .child(ui.parent, &WidgetKey::named("$field"), Kind::TextInput)
                .and_then(|id| ui.context.field_state(id));
            let written = value.map(|date| ui.context.format_date(date, DateStyle::Short));
            let (text, drafting) = match state {
                Some(state) if state.focused && state.draft => (state.text, true),
                _ => (written.unwrap_or_default(), false),
            };
            ui.text_field(
                WidgetKey::named("$field"),
                picker.label.clone(),
                &text,
                &picker.placeholder,
                field_style,
                FieldExtra {
                    draft: drafting,
                    ..FieldExtra::default()
                },
            );
            let (min, max, today) = (picker.min, picker.max, picker.today);
            let typed = on.clone();
            ui.set_handler(Handler::Field {
                change: Some(Box::new(move |update| {
                    let ControlUpdate::Text(text) = update else {
                        return None;
                    };
                    if text.trim().is_empty() {
                        return value.is_some().then(|| typed(None));
                    }
                    let date = parse_date(&text, order, today)?;
                    let allowed =
                        min.is_none_or(|min| date >= min) && max.is_none_or(|max| date <= max);
                    (allowed && Some(date) != value).then(|| typed(Some(date)))
                })),
                submit: None,
            });
            let name = ui.context.tr("glassmere-date-calendar", &[]);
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
                    text_align: Some(crate::TextAlign::Center),
                    ..Style::button()
                }),
                placeholder: String::new(),
                ..picker
            };
            let picked = on.clone();
            ui.at("$calendar")
                .date_picker_shown(button, value, "▾", move |date| picked(Some(date)));
        });
    }
}
