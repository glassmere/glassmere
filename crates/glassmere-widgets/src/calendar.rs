//! A month grid to pick a day from.

mod kinds;
mod model;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use glassmere_core::kernel::{ControlUpdate, Element, Handler, Kind, WidgetKey};
use glassmere_core::{
    Align, Date, DateStyle, Direction, Justify, Length, MessageArg, Paint, Response, StateStyles,
    Style, Tooltip, Ui, Weekday,
};
use glassmere_scene::Color;
use model::{Month, WEEKS};

/// The keys of a date picker's popup and of the grid of days, which `kinds`
/// finds the grid by.
const POPUP: &str = "$popup";
const GRID: &str = "$grid";

/// A month to pick a day from. `ui.calendar("Departure", selected, Msg::Pick)`
/// is the short form of `Calendar::new("Departure")`.
///
/// # Examples
///
/// ```
/// use glassmere_core::{Date, Weekday};
/// use glassmere_widgets::{Calendar, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let calendar = Calendar::new("Departure")
///     .min(Date::new(2026, 9, 1).unwrap())
///     .max(Date::new(2026, 12, 31).unwrap())
///     .first_weekday(Weekday::Sunday);
/// ui.calendar(calendar, None, |_day| ());
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Calendar {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
    pub(crate) min: Option<Date>,
    pub(crate) max: Option<Date>,
    pub(crate) first_weekday: Option<Weekday>,
    pub(crate) today: Option<Date>,
}

impl Calendar {
    /// The label is what a screen reader announces, not what is drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    /// Replaces the default style, which pads the calendar by 8 pixels.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// The earliest day that can be picked; earlier days are disabled.
    pub fn min(mut self, min: Date) -> Self {
        self.min = Some(min);
        self
    }

    /// The latest day that can be picked; later days are disabled.
    pub fn max(mut self, max: Date) -> Self {
        self.max = Some(max);
        self
    }

    /// The weekday each row starts with; Monday by default.
    pub fn first_weekday(mut self, weekday: Weekday) -> Self {
        self.first_weekday = Some(weekday);
        self
    }

    /// Today, which the application tells because the framework has no
    /// clock. Its day is marked with a dot, and a calendar with no selection
    /// shows its month first.
    pub fn today(mut self, today: Date) -> Self {
        self.today = Some(today);
        self
    }
}

/// A field that shows a date and opens a calendar to pick another.
/// `ui.date_picker("Departure", value, Msg::Departure)` is the short form of
/// `DatePicker::new("Departure")`.
///
/// # Examples
///
/// ```
/// use glassmere_core::DateStyle;
/// use glassmere_widgets::{DatePicker, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let picker = DatePicker::new("Departure")
///     .date_style(DateStyle::Long)
///     .placeholder("Pick a day");
/// ui.date_picker(picker, None, |_day| ());
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct DatePicker {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
    pub(crate) min: Option<Date>,
    pub(crate) max: Option<Date>,
    pub(crate) first_weekday: Option<Weekday>,
    pub(crate) today: Option<Date>,
    pub(crate) date_style: DateStyle,
    pub(crate) placeholder: String,
}

impl DatePicker {
    /// The label is what a screen reader announces, not what is drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    /// Replaces the default style, which is `Style::button()` with a width of
    /// 280, a height of 44 and a padding of 10. Nothing is merged: start from
    /// `Style::button()` and repeat the padding and height to keep that look.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// The earliest day that can be picked; earlier days are disabled.
    pub fn min(mut self, min: Date) -> Self {
        self.min = Some(min);
        self
    }

    /// The latest day that can be picked; later days are disabled.
    pub fn max(mut self, max: Date) -> Self {
        self.max = Some(max);
        self
    }

    /// The weekday each row of the calendar starts with; Monday by default.
    pub fn first_weekday(mut self, weekday: Weekday) -> Self {
        self.first_weekday = Some(weekday);
        self
    }

    /// Today, which the application tells because the framework has no
    /// clock. Its day is marked in the calendar with a dot, and a calendar
    /// opened with no date shows its month first.
    pub fn today(mut self, today: Date) -> Self {
        self.today = Some(today);
        self
    }

    /// How the field writes its date; `Medium` by default.
    pub fn date_style(mut self, style: DateStyle) -> Self {
        self.date_style = style;
        self
    }

    /// Greyed text shown while there is no date.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }
}

from_text!(Calendar);
from_text!(DatePicker);

const CELL_WIDTH: f32 = 40.0;
const CELL_HEIGHT: f32 = 36.0;
const WEEKDAY_HEIGHT: f32 = 28.0;
const PADDING: f32 = 8.0;
/// The width of the weekday names, the days and the header over them.
const GRID_WIDTH: f32 = 7.0 * CELL_WIDTH;

/// A month to pick a day from, with the days of the months beside it
/// dimmed. `selected` is marked, and a pick sends `on_pick(day)`.
/// [`Calendar::new`] carries the label, a style and the days that can be
/// picked.
///
/// The month on show is the calendar's own to keep: it starts at the
/// selection, or at today when there is none, or else at the earliest day
/// that can be picked, and moves with the buttons beside its name and
/// with the keys. The keys are the arrows by day and week, Page Up and
/// Page Down by month, Home and End to the ends of the week, and Enter or
/// Space to pick. Today is marked only when [`Calendar::today`] tells
/// it, because the framework has no clock.
#[track_caller]
pub(crate) fn calendar<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    calendar: impl Into<Calendar>,
    selected: Option<Date>,
    on_pick: impl Fn(Date) -> M + 'static,
) -> Response<'a> {
    let calendar = calendar.into();
    let key = ui.next_key();
    let month = calendar_month(ui, &[(&key, Kind::Column)], &calendar, selected);
    let style = calendar.style.unwrap_or_else(|| Style {
        padding: PADDING,
        gap: 4.0,
        width: Length::Px(GRID_WIDTH + 2.0 * PADDING),
        ..Style::default()
    });
    let element = Element {
        style,
        ..Element::new(key, Kind::Column)
    };
    ui.declare_with(element, |ui| {
        calendar_body(ui, &calendar.label, &month, Some(Box::new(on_pick)));
    })
}

/// A field showing `value`, which opens a calendar in a popup on a click,
/// Enter, Space or Alt+Down. Picking a day sends `on_change(day)` and
/// closes the popup, and Escape closes it without. [`DatePicker::new`]
/// carries the label, a style, the days that can be picked, how the date
/// is written and what shows while there is none.
///
/// The date is not typed. The calendar in the popup starts at `value`, or
/// at [`DatePicker::today`] when there is none, and its keys are those of
/// [`UiWidgets::calendar`](crate::UiWidgets::calendar), which the field forwards while the popup is open, so
/// the keyboard stays with the field.
#[track_caller]
pub(crate) fn date_picker<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    picker: impl Into<DatePicker>,
    value: Option<Date>,
    on_change: impl Fn(Date) -> M + 'static,
) -> Response<'a> {
    date_picker_shown(ui, picker.into(), value, "", on_change)
}

/// [`date_picker`] showing `shown` in place of the
/// date, when it is not empty: the calendar button of a typed date
/// field shows only its mark.
#[track_caller]
pub(crate) fn date_picker_shown<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    picker: DatePicker,
    value: Option<Date>,
    shown: &str,
    on_change: impl Fn(Date) -> M + 'static,
) -> Response<'a> {
    let key = ui.next_key();
    // A date that does not exist is the nearest that does, so that a
    // locale's formatting never sees one.
    let value = value.map(Date::normalized);
    let written = value.map(|date| ui.format_date(date, picker.date_style));
    let month = date_popup_month(ui, &key, &picker, value);
    let style = picker.style.unwrap_or_else(Ui::<M>::field_style);
    let text = match &written {
        Some(text) => text.as_str(),
        None if picker.placeholder.is_empty() => "—",
        None => picker.placeholder.as_str(),
    };
    let popup_label = picker.label.clone();
    let element = Element {
        text: if shown.is_empty() {
            format!("{text}  ▾")
        } else {
            String::from(shown)
        },
        style,
        enabled: ui.enabled,
        control: kinds::date_picker(picker.label, written),
        ..Element::new(key, Kind::ComboBox)
    };
    let response = ui.declare_with(element, |ui| {
        let Some(month) = month else {
            return;
        };
        ui.group(
            WidgetKey::named(POPUP),
            Kind::Popup,
            Style {
                width: Length::Px(GRID_WIDTH + 2.0 * PADDING),
                padding: PADDING,
                gap: 4.0,
                ..Style::default()
            },
            |ui| calendar_body(ui, &popup_label, &month, None),
        );
        ui.set_control(kinds::popup(popup_label.clone()));
    });
    ui.set_handler(Handler::Map(Box::new(move |update| match update {
        ControlUpdate::Date(date) => Some(on_change(date)),
        _ => None,
    })));
    response
}

/// The month the popup of the date picker `key` shows while it is open:
/// a calendar that leaves a pick to the field. None while it is closed.
fn date_popup_month<M: 'static>(
    ui: &mut Ui<'_, M>,
    key: &WidgetKey,
    picker: &DatePicker,
    value: Option<Date>,
) -> Option<Month> {
    let open = ui
        .node_under(&[(key, Kind::ComboBox)])
        .is_some_and(|owner| ui.popup_open(owner));
    if !ui.enabled || !open {
        return None;
    }
    let calendar = Calendar {
        label: picker.label.clone(),
        style: None,
        min: picker.min,
        max: picker.max,
        first_weekday: picker.first_weekday,
        today: picker.today,
    };
    let popup = WidgetKey::named(POPUP);
    Some(calendar_month(
        ui,
        &[(key, Kind::ComboBox), (&popup, Kind::Popup)],
        &calendar,
        value,
    ))
}

/// The month a calendar shows, from what it kept in the container that
/// `container` leads to.
fn calendar_month<M: 'static>(
    ui: &Ui<'_, M>,
    container: &[(&WidgetKey, Kind)],
    calendar: &Calendar,
    selected: Option<Date>,
) -> Month {
    let grid_key = WidgetKey::named(GRID);
    let mut path = container.to_vec();
    path.push((&grid_key, Kind::Widget));
    let grid = ui
        .node_under(&path)
        .and_then(|grid| ui.node_ref(grid))
        .and_then(kinds::view);
    Month::new(
        grid,
        selected.map(Date::normalized),
        calendar.today.map(Date::normalized),
        calendar.min.map(Date::normalized),
        calendar.max.map(Date::normalized),
        calendar.first_weekday.unwrap_or(Weekday::Monday),
    )
}

/// The header and the days of `month`, as children of the container this
/// is the scope of. `on_pick` is what a pick sends; a calendar without
/// one is in the popup of a date picker, which is told of a pick instead.
#[track_caller]
fn calendar_body<M: 'static>(
    ui: &mut Ui<'_, M>,
    label: &str,
    month: &Month,
    on_pick: Option<Box<dyn Fn(Date) -> M>>,
) {
    let shown = month.shown();
    calendar_header(ui, month);
    let element = Element {
        style: Style {
            width: Length::Px(GRID_WIDTH),
            gap: 0.0,
            ..Style::default()
        },
        control: kinds::grid(label.into(), month.clone(), on_pick.is_none()),
        ..Element::new(WidgetKey::named(GRID), Kind::Widget)
    };
    ui.declare_with(element, |grid| {
        calendar_weekdays(grid, month);
        grid.set_control(kinds::row(0));
        for row in 0..WEEKS {
            calendar_week(grid, month, shown, row);
            grid.set_control(kinds::row(row + 1));
        }
    });
    if let Some(on_pick) = on_pick {
        ui.set_handler(Handler::Map(Box::new(move |update| match update {
            ControlUpdate::Date(date) => Some(on_pick(date)),
            _ => None,
        })));
    }
}

/// A cell of the calendar, `height` tall.
fn cell(height: f32) -> Style {
    Style {
        width: Length::Px(CELL_WIDTH),
        height: Length::Px(height),
        align_items: Align::Center,
        justify_content: Justify::Center,
        ..Style::default()
    }
}

/// The header: the month's title between the buttons that step to the
/// months beside it.
fn calendar_header<M: 'static>(ui: &mut Ui<'_, M>, month: &Month) {
    let context = ui.context();
    let rtl = context.direction() == Direction::Rtl;
    let shown = month.shown();
    let title = context.tr(
        "glassmere-calendar-title",
        &[
            (
                "month",
                MessageArg::Text(context.tr(&format!("glassmere-month-{}", shown.month), &[])),
            ),
            // Text, so that the year is not grouped as a number.
            ("year", MessageArg::Text(shown.year.to_string())),
        ],
    );
    ui.group(
        WidgetKey::named("$header"),
        Kind::Row,
        Style {
            width: Length::Px(GRID_WIDTH),
            gap: 0.0,
            align_items: Align::Center,
            ..Style::default()
        },
        |ui| {
            // The previous month is toward the start, which is on the
            // right in a right-to-left calendar.
            let (previous, next) = if rtl { ("›", "‹") } else { ("‹", "›") };
            for (key, arrow, months, name) in [
                ("$previous", previous, -1, "glassmere-calendar-previous"),
                ("$next", next, 1, "glassmere-calendar-next"),
            ] {
                if months == 1 {
                    ui.push(Element {
                        text: title.clone(),
                        style: Style {
                            grow: 1.0,
                            height: Length::Px(CELL_HEIGHT),
                            align_items: Align::Center,
                            justify_content: Justify::Center,
                            font_weight: Some(600),
                            ..Style::default()
                        },
                        ..Element::new(WidgetKey::named("$title"), Kind::Label)
                    });
                }
                ui.push(Element {
                    text: arrow.into(),
                    style: Style {
                        radius: 8.0,
                        ..cell(CELL_HEIGHT)
                    },
                    enabled: month.can_step(months),
                    tooltip: Some(Box::new(Tooltip::new(context.tr(name, &[])))),
                    control: kinds::step(months),
                    ..Element::new(WidgetKey::named(key), Kind::Button)
                });
            }
        },
    );
}

/// The row of the short names of the weekdays.
fn calendar_weekdays<M: 'static>(grid: &mut Ui<'_, M>, month: &Month) {
    let context = grid.context();
    let theme = context.theme();
    grid.group(
        WidgetKey::named("$weekdays"),
        Kind::Row,
        Style {
            gap: 0.0,
            ..Style::default()
        },
        |ui| {
            for column in 0..7 {
                let weekday = (month.first.index() + column) % 7 + 1;
                ui.push(Element {
                    text: context.tr(&format!("glassmere-weekday-short-{weekday}"), &[]),
                    style: Style {
                        foreground: Some(theme.text_muted),
                        font_size: Some(13.0),
                        ..cell(WEEKDAY_HEIGHT)
                    },
                    control: kinds::weekday(
                        context.tr(&format!("glassmere-weekday-{weekday}"), &[]),
                        column,
                    ),
                    ..Element::new(WidgetKey::named(format!("c{column}")), Kind::Label)
                });
            }
        },
    );
}

/// The row of the days of week `row`; `shown` is the month the grid is of.
fn calendar_week<M: 'static>(grid: &mut Ui<'_, M>, month: &Month, shown: Date, row: usize) {
    let context = grid.context();
    let theme = context.theme();
    let selection = theme.selection;
    grid.group(
        WidgetKey::named(format!("w{row}")),
        Kind::Row,
        Style {
            gap: 0.0,
            ..Style::default()
        },
        |ui| {
            for column in 0..7 {
                let date = month.date(row, column);
                let selected = month.selected == Some(date);
                let held = selected.then_some(Paint::background(selection));
                ui.push(Element {
                    text: date.day.to_string(),
                    style: Style {
                        radius: 8.0,
                        background: Some(if selected {
                            selection
                        } else {
                            Color::TRANSPARENT
                        }),
                        // The days of the months beside it are dimmed.
                        foreground: (date.month != shown.month).then_some(theme.text_muted),
                        font_weight: selected.then_some(700),
                        // A pointer over the selection leaves it as it is,
                        // and a day that cannot be picked is dimmed, not boxed.
                        states: Some(Box::new(match held {
                            Some(held) => StateStyles {
                                hover: held,
                                pressed: held,
                                disabled: held,
                                ..StateStyles::default()
                            },
                            None => StateStyles {
                                disabled: Paint::background(Color::TRANSPARENT),
                                ..StateStyles::default()
                            },
                        })),
                        ..cell(CELL_HEIGHT)
                    },
                    enabled: month.enabled(date),
                    control: kinds::day(
                        date,
                        context.format_date(date, DateStyle::Long),
                        row,
                        column,
                        selected,
                    ),
                    ..Element::new(WidgetKey::named(format!("d{column}")), Kind::Button)
                });
            }
        },
    );
}
