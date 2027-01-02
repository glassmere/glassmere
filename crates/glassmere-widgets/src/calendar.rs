//! A month grid to pick a day from.

mod kinds;
mod look;
mod model;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use glassmere_core::kernel::{ControlUpdate, Element, Handler, Kind, WidgetKey};
use glassmere_core::{
    Align, Date, DateRange, DateStyle, Direction, FocusRing, Justify, Length, MessageArg, NodeId,
    Paint, Response, StateStyles, Style, Tooltip, Ui, Weekday,
};
use glassmere_scene::Color;
pub use look::CalendarLook;
use model::{Mark, Month, View, WEEKS};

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
    pub(crate) look: CalendarLook,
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

    /// How the days look: their size and colours, the mark of today and
    /// whether the days of the months beside are shown.
    pub fn look(mut self, look: CalendarLook) -> Self {
        self.look = look;
        self
    }
}

/// Months to pick a range of days from, side by side.
/// `ui.range_calendar(RangeCalendar::new("Period").months(2), range, Msg::Period)`.
/// It takes the options of [`Calendar`] and one more, how many months are on
/// show; a plain label is the short form of `RangeCalendar::new(label)`, with
/// one month.
///
/// A range may include any day between two days that can be picked, so
/// [`min`](Self::min) and [`max`](Self::max), the only way a day is disabled,
/// never leave a disabled day inside a range the user picks. A range the
/// application gives that reaches outside them is drawn in full.
///
/// # Examples
///
/// ```
/// use glassmere_core::{Date, DateRange};
/// use glassmere_widgets::{RangeCalendar, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(640.0, 360.0), &mut MonospaceMeasurer, |ui| {
/// let calendar = RangeCalendar::new("Period").months(2);
/// let range = DateRange::new(Date::new(2026, 1, 20).unwrap(), Date::new(2026, 2, 10).unwrap());
/// ui.range_calendar(calendar, Some(range), |_range| ());
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct RangeCalendar {
    pub(crate) calendar: Calendar,
    pub(crate) months: usize,
}

impl RangeCalendar {
    /// The label is what a screen reader announces, not what is drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            calendar: Calendar::new(label),
            months: 1,
        }
    }

    /// How many adjacent months are on show, one by default. At least one.
    /// One pair of buttons turns them all by a month, and a range reaching
    /// from one month to another is drawn through all of them.
    pub fn months(mut self, months: usize) -> Self {
        self.months = months.max(1);
        self
    }

    /// Replaces the default style, which pads the calendar by 8 pixels and
    /// is as wide as the months and the gaps between them.
    pub fn style(mut self, style: Style) -> Self {
        self.calendar = self.calendar.style(style);
        self
    }

    /// The earliest day that can be picked; earlier days are disabled.
    pub fn min(mut self, min: Date) -> Self {
        self.calendar = self.calendar.min(min);
        self
    }

    /// The latest day that can be picked; later days are disabled.
    pub fn max(mut self, max: Date) -> Self {
        self.calendar = self.calendar.max(max);
        self
    }

    /// The weekday each row starts with; Monday by default.
    pub fn first_weekday(mut self, weekday: Weekday) -> Self {
        self.calendar = self.calendar.first_weekday(weekday);
        self
    }

    /// Today, which the application tells because the framework has no
    /// clock. Its day is marked with a dot, and a calendar with no range
    /// shows its month first.
    pub fn today(mut self, today: Date) -> Self {
        self.calendar = self.calendar.today(today);
        self
    }

    /// How the days look: their size and colours, the mark of today and
    /// whether the days of the months beside are shown.
    pub fn look(mut self, look: CalendarLook) -> Self {
        self.calendar = self.calendar.look(look);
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
    pub(crate) look: CalendarLook,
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

    /// How the days of the calendar look: their size and colours, the
    /// mark of today and whether the days of the months beside are shown.
    pub fn look(mut self, look: CalendarLook) -> Self {
        self.look = look;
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
from_text!(RangeCalendar);

const PADDING: f32 = 8.0;
/// The room between two months side by side.
const MONTH_GAP: f32 = 16.0;

/// What a calendar sends for what its grid reports.
type Updates<M> = Box<dyn Fn(ControlUpdate) -> Option<M>>;

/// The width of the months of `month` side by side.
fn months_width(month: &Month) -> f32 {
    month.look.grid_width() * month.count as f32 + MONTH_GAP * (month.count - 1) as f32
}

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
/// Space to pick. Today is marked, and is the value of its day for assistive
/// technology, only when [`Calendar::today`] tells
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
    let month = declared(&calendar, selected.map(|day| DateRange::new(day, day)))
        .placed(grid_view(ui, &[(&key, Kind::Column)]));
    let updates: Updates<M> = Box::new(move |update| match update {
        ControlUpdate::Date(date) => Some(on_pick(date)),
        _ => None,
    });
    declare_calendar(ui, key, calendar, month, updates)
}

/// [`calendar`] showing `month` and sending `on_month(first of the month)`
/// when the user turns to another, with the buttons or the keys, instead of
/// turning by itself. The calendar then shows the month the application
/// gives, whatever it was turned to before; an application that does not
/// follow `on_month` keeps the month it gives. The month is any day in it.
///
/// A key that moves the cursor out of the month on show asks for the
/// month it reaches; the cursor is left where it was until the application
/// gives that month, and a month that does not hold the cursor leaves it on
/// the same day of the month in the one shown.
#[track_caller]
pub(crate) fn calendar_in<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    calendar: impl Into<Calendar>,
    selected: Option<Date>,
    month: Date,
    on_pick: impl Fn(Date) -> M + 'static,
    on_month: impl Fn(Date) -> M + 'static,
) -> Response<'a> {
    let calendar = calendar.into();
    let key = ui.next_key();
    let month = declared(&calendar, selected.map(|day| DateRange::new(day, day)))
        .chosen(Some(month))
        .placed(grid_view(ui, &[(&key, Kind::Column)]));
    let updates: Updates<M> = Box::new(move |update| match update {
        ControlUpdate::Date(date) => Some(on_pick(date)),
        _ => None,
    });
    let response = declare_calendar(ui, key, calendar, month, updates);
    send_months(ui, on_month);
    response
}

/// Sends `on_month` for each month that the calendar declared last asks for.
fn send_months<M: 'static>(ui: &mut Ui<'_, M>, on_month: impl Fn(Date) -> M + 'static) {
    ui.set_handler(Handler::Map(Box::new(move |update| match update {
        ControlUpdate::Month(month) => Some(on_month(month)),
        _ => None,
    })));
}

/// What [`UiWidgets::range_calendar_with`](crate::UiWidgets::range_calendar_with)
/// and [`range_calendar_month`](crate::UiWidgets::range_calendar_month) tell
/// of the picking of a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RangePick {
    /// The first end was picked, and the second is awaited.
    Start(Date),
    /// Both ends are picked.
    Range(DateRange),
    /// The first pick was dropped before there was a second.
    Cleared,
}

/// Months to pick a range of days from: the two days of a range are picked
/// one after the other, and the range between them is shown joined through
/// all the months. `range` is marked, and the second pick sends
/// `on_pick(range)`, the days in order whichever was picked first.
/// [`RangeCalendar::new`] carries the label, a style, the days that can be
/// picked and how many months are on show.
///
/// The first pick is kept by the calendar, and the days up to the one the
/// pointer is over, or the cursor of the keys, preview the range. Escape
/// drops it, and closes nothing around the calendar while there is one to
/// drop. The same day twice is a range of one day. The keys are those of
/// [`calendar`], and one that takes the cursor past the edge of a month goes
/// on into the next month on show, or turns the page by a month at the last.
#[track_caller]
pub(crate) fn range_calendar<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    calendar: impl Into<RangeCalendar>,
    range: Option<DateRange>,
    on_pick: impl Fn(DateRange) -> M + 'static,
) -> Response<'a> {
    range_calendar_with(ui, calendar, range, None, move |pick| match pick {
        RangePick::Range(range) => Some(on_pick(range)),
        _ => None,
    })
}

/// [`range_calendar`], telling `on_change` of every [`RangePick`], which may
/// answer with no message. `month` is the first on show when the application
/// keeps it, as [`range_calendar_in`] has it.
#[track_caller]
pub(crate) fn range_calendar_with<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    calendar: impl Into<RangeCalendar>,
    range: Option<DateRange>,
    month: Option<Date>,
    on_change: impl Fn(RangePick) -> Option<M> + 'static,
) -> Response<'a> {
    let RangeCalendar { calendar, months } = calendar.into();
    let key = ui.next_key();
    let path = [(&key, Kind::Column)];
    let view = grid_view(ui, &path);
    let month = declared(&calendar, range)
        .months(months)
        .ranged()
        .chosen(month)
        .placed(view);
    // Another range or new limits drop a first pick here, where no input is.
    if view.is_some_and(|view| view.anchor.is_some())
        && month.anchor.is_none()
        && let Some(grid) = grid_node(ui, &path)
    {
        ui.context()
            .queue_declared_update(grid, ControlUpdate::Dismiss);
    }
    let updates: Updates<M> = Box::new(move |update| {
        on_change(match update {
            ControlUpdate::Date(date) => RangePick::Start(date),
            ControlUpdate::Range(range) => RangePick::Range(range),
            ControlUpdate::Dismiss => RangePick::Cleared,
            _ => return None,
        })
    });
    declare_calendar(ui, key, calendar, month, updates)
}

/// [`range_calendar_with`] showing `month` first and sending `on_month`, as
/// [`calendar_in`] does.
#[track_caller]
pub(crate) fn range_calendar_in<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    calendar: impl Into<RangeCalendar>,
    range: Option<DateRange>,
    month: Date,
    on_change: impl Fn(RangePick) -> M + 'static,
    on_month: impl Fn(Date) -> M + 'static,
) -> Response<'a> {
    let on_change = move |pick| Some(on_change(pick));
    let response = range_calendar_with(ui, calendar, range, Some(month), on_change);
    send_months(ui, on_month);
    response
}

/// The container of a calendar, `key` by which `grid_view` found `month`.
#[track_caller]
fn declare_calendar<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    key: WidgetKey,
    calendar: Calendar,
    month: Month,
    updates: Updates<M>,
) -> Response<'a> {
    let style = calendar.style.unwrap_or_else(|| Style {
        padding: PADDING,
        gap: 4.0,
        width: Length::Px(months_width(&month) + 2.0 * PADDING),
        ..Style::default()
    });
    let element = Element {
        style,
        ..Element::new(key, Kind::Column)
    };
    ui.declare_with(element, |ui| {
        calendar_body(ui, &calendar.label, &month, Some(updates));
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
                width: Length::Px(months_width(&month) + 2.0 * PADDING),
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
        look: picker.look.clone(),
    };
    let popup = WidgetKey::named(POPUP);
    Some(
        declared(&calendar, value.map(|day| DateRange::new(day, day))).placed(grid_view(
            ui,
            &[(key, Kind::ComboBox), (&popup, Kind::Popup)],
        )),
    )
}

/// What the calendar in the container that `container` leads to kept of the
/// months it shows.
fn grid_view<M: 'static>(ui: &Ui<'_, M>, container: &[(&WidgetKey, Kind)]) -> Option<View> {
    grid_node(ui, container)
        .and_then(|grid| ui.node_ref(grid))
        .and_then(kinds::view)
}

/// The grid of days in the container that `container` leads to.
fn grid_node<M: 'static>(ui: &Ui<'_, M>, container: &[(&WidgetKey, Kind)]) -> Option<NodeId> {
    let grid_key = WidgetKey::named(GRID);
    let mut path = container.to_vec();
    path.push((&grid_key, Kind::Widget));
    ui.node_under(&path)
}

/// One month of `calendar` with `selected` picked, not yet placed.
fn declared(calendar: &Calendar, selected: Option<DateRange>) -> Month {
    let mut look = calendar.look.clone();
    if look.today.is_none() {
        look.today = calendar.style.as_ref().and_then(|style| style.accent_color);
    }
    Month::declared(
        selected,
        calendar.today.map(Date::normalized),
        calendar.min.map(Date::normalized),
        calendar.max.map(Date::normalized),
        calendar.first_weekday.unwrap_or(Weekday::Monday),
        look,
    )
}

/// The header and the days of `month`, as children of the container this
/// is the scope of. `updates` is what the grid's reports send; a calendar
/// without any is in the popup of a date picker, which is told of a pick
/// instead.
#[track_caller]
fn calendar_body<M: 'static>(
    ui: &mut Ui<'_, M>,
    label: &str,
    month: &Month,
    updates: Option<Updates<M>>,
) {
    calendar_header(ui, month);
    let element = Element {
        style: Style {
            width: Length::Px(months_width(month)),
            gap: month.look.gap,
            // The ring is around the day the keys act on.
            focus_ring: Some(FocusRing::NONE),
            ..Style::default()
        },
        control: kinds::grid(
            label.into(),
            month.clone(),
            updates.is_none(),
            range_value(ui, month),
        ),
        ..Element::new(WidgetKey::named(GRID), Kind::Widget)
    };
    ui.declare_with(element, |grid| {
        if month.count == 1 {
            calendar_weeks(grid, month, 0);
            return;
        }
        // Each month is a grid of its own, side by side.
        grid.group(
            WidgetKey::named("$months"),
            Kind::Row,
            Style {
                gap: MONTH_GAP,
                ..Style::default()
            },
            |row| {
                for index in 0..month.count {
                    let element = Element {
                        style: Style {
                            width: Length::Px(month.look.grid_width()),
                            gap: month.look.gap,
                            ..Style::default()
                        },
                        control: kinds::month(month_title(row.context(), month, index)),
                        ..Element::new(WidgetKey::named(format!("m{index}")), Kind::Widget)
                    };
                    row.declare_with(element, |block| calendar_weeks(block, month, index));
                }
            },
        );
    });
    if let Some(updates) = updates {
        ui.set_handler(Handler::Map(updates));
    }
}

/// The weekday names and the weeks of the month `index` of `month`, in the
/// scope of the grid that shows it.
fn calendar_weeks<M: 'static>(grid: &mut Ui<'_, M>, month: &Month, index: usize) {
    calendar_weekdays(grid, month);
    grid.set_control(kinds::row(0));
    for row in 0..WEEKS {
        calendar_week(grid, month, index, row);
        grid.set_control(kinds::row(row + 1));
    }
}

/// What a range grid holds for assistive technology: where an unfinished
/// range begins, or the range picked.
fn range_value<M: 'static>(ui: &Ui<'_, M>, month: &Month) -> Option<String> {
    if !month.ranged {
        return None;
    }
    let context = ui.context();
    let long = |date: Date| MessageArg::Text(context.format_date(date, DateStyle::Long));
    match (month.anchor, month.selected) {
        (Some(anchor), _) => Some(context.tr(
            "glassmere-calendar-range-pending",
            &[("date", long(anchor))],
        )),
        (None, Some(range)) => Some(context.tr(
            "glassmere-calendar-range-value",
            &[("start", long(range.start())), ("end", long(range.end()))],
        )),
        (None, None) => None,
    }
}

/// A cell of the calendar, as wide as a day and `height` tall.
fn cell(look: &CalendarLook, height: f32) -> Style {
    Style {
        width: Length::Px(look.day_width),
        height: Length::Px(height),
        align_items: Align::Center,
        justify_content: Justify::Center,
        ..Style::default()
    }
}

/// The name of the month `index` of `month`, with its year.
fn month_title(context: &glassmere_core::Context, month: &Month, index: usize) -> String {
    let shown = month.month_of(index);
    context.tr(
        "glassmere-calendar-title",
        &[
            (
                "month",
                MessageArg::Text(context.tr(&format!("glassmere-month-{}", shown.month), &[])),
            ),
            // Text, so that the year is not grouped as a number.
            ("year", MessageArg::Text(shown.year.to_string())),
        ],
    )
}

/// The header: the title of each month, the first with the button that steps
/// to the month before and the last with the one that steps to the month
/// after.
fn calendar_header<M: 'static>(ui: &mut Ui<'_, M>, month: &Month) {
    let width = months_width(month);
    ui.group(
        WidgetKey::named("$header"),
        Kind::Row,
        Style {
            width: Length::Px(width),
            gap: if month.count == 1 { 0.0 } else { MONTH_GAP },
            align_items: Align::Center,
            ..Style::default()
        },
        |ui| {
            if month.count == 1 {
                calendar_title(ui, month, 0);
                return;
            }
            for index in 0..month.count {
                ui.group(
                    WidgetKey::named(format!("h{index}")),
                    Kind::Row,
                    Style {
                        width: Length::Px(month.look.grid_width()),
                        gap: 0.0,
                        align_items: Align::Center,
                        ..Style::default()
                    },
                    |ui| calendar_title(ui, month, index),
                );
            }
        },
    );
}

/// The title of the month `index` between the buttons that step to the
/// months beside it. A button is only at the outer side of the first and the
/// last month: one pair steps them all.
fn calendar_title<M: 'static>(ui: &mut Ui<'_, M>, month: &Month, index: usize) {
    let context = ui.context();
    let look = &month.look;
    let rtl = context.direction() == Direction::Rtl;
    let title = month_title(context, month, index);
    // The previous month is toward the start, which is on the right in a
    // right-to-left calendar.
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
                    height: Length::Px(look.day_height),
                    align_items: Align::Center,
                    justify_content: Justify::Center,
                    font_weight: Some(600),
                    ..Style::default()
                },
                ..Element::new(WidgetKey::named("$title"), Kind::Label)
            });
        }
        if (months < 0 && index > 0) || (months > 0 && index + 1 < month.count) {
            ui.spacer(cell(look, look.day_height));
            continue;
        }
        ui.push(Element {
            text: arrow.into(),
            style: Style {
                radius: look.day_radius,
                font_size: look.arrow_font_size,
                ..cell(look, look.day_height)
            },
            enabled: month.can_step(months),
            tooltip: Some(Box::new(Tooltip::new(context.tr(name, &[])))),
            control: kinds::step(months),
            ..Element::new(WidgetKey::named(key), Kind::Button)
        });
    }
}

/// The row of the short names of the weekdays.
fn calendar_weekdays<M: 'static>(grid: &mut Ui<'_, M>, month: &Month) {
    let context = grid.context();
    let theme = context.theme();
    grid.group(
        WidgetKey::named("$weekdays"),
        Kind::Row,
        Style {
            gap: month.look.gap,
            ..Style::default()
        },
        |ui| {
            for column in 0..7 {
                let weekday = (month.first.index() + column) % 7 + 1;
                ui.push(Element {
                    text: context.tr(&format!("glassmere-weekday-short-{weekday}"), &[]),
                    style: Style {
                        foreground: Some(theme.text_muted),
                        font_size: Some(month.look.weekday_font_size),
                        ..cell(&month.look, month.look.weekday_height)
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

/// The row of the days of week `row` of the month `index`.
fn calendar_week<M: 'static>(grid: &mut Ui<'_, M>, month: &Month, index: usize, row: usize) {
    let context = grid.context();
    let theme = context.theme();
    let look = &month.look;
    // The picked day, which a pointer over it and a limit that disables it
    // leave as it is.
    let picked = Paint {
        background: Some(look.selected.background.unwrap_or(theme.selection)),
        ..look.selected
    };
    let shown = month.month_of(index);
    grid.group(
        WidgetKey::named(format!("w{row}")),
        Kind::Row,
        Style {
            gap: look.gap,
            ..Style::default()
        },
        |ui| {
            for column in 0..7 {
                let date = month.date(index, row, column);
                let outside = date.month != shown.month;
                if outside && !look.outside_days {
                    ui.spacer(cell(look, look.day_height));
                    continue;
                }
                // A day of the month beside it that its own grid shows too
                // is not marked twice.
                let mark = if month.shows(index, date) {
                    month.mark(date)
                } else {
                    Mark::None
                };
                // The ends of a range are drawn as a selected day, and the
                // days between show the band under them.
                let selected = !matches!(mark, Mark::None | Mark::Between);
                let paint = if selected { picked } else { Paint::default() };
                ui.push(Element {
                    text: date.day.to_string(),
                    style: Style {
                        radius: paint.radius.unwrap_or(look.day_radius),
                        background: Some(paint.background.unwrap_or(Color::TRANSPARENT)),
                        // The days of the months beside it are dimmed.
                        foreground: paint.foreground.or(outside.then_some(theme.text_muted)),
                        opacity: paint.opacity.unwrap_or(1.0),
                        transform: paint.transform.unwrap_or_default(),
                        font_weight: selected.then_some(look.selected_font_weight),
                        // A pointer over the selection leaves it as it is,
                        // and a day that cannot be picked is dimmed, not boxed.
                        states: Some(Box::new(if selected {
                            StateStyles {
                                hover: picked,
                                pressed: picked,
                                disabled: picked,
                                ..StateStyles::default()
                            }
                        } else {
                            StateStyles {
                                disabled: Paint::background(Color::TRANSPARENT),
                                ..StateStyles::default()
                            }
                        })),
                        ..cell(look, look.day_height)
                    },
                    enabled: month.enabled(date),
                    control: kinds::day(
                        date,
                        day_name(context, month, date, mark),
                        (month.today == Some(date))
                            .then(|| context.tr("glassmere-calendar-today", &[])),
                        row,
                        column,
                        mark != Mark::None,
                    ),
                    ..Element::new(WidgetKey::named(format!("d{column}")), Kind::Button)
                });
            }
        },
    );
}

/// What names `date` for assistive technology: the date in full, and in a
/// range calendar whether it begins or ends the range or is in it.
fn day_name(context: &glassmere_core::Context, month: &Month, date: Date, mark: Mark) -> String {
    let long = context.format_date(date, DateStyle::Long);
    let key = match mark {
        _ if !month.ranged => return long,
        Mark::None => return long,
        Mark::Start => "glassmere-calendar-range-start",
        Mark::End => "glassmere-calendar-range-end",
        Mark::Only => "glassmere-calendar-range-day",
        Mark::Between => "glassmere-calendar-range-between",
    };
    context.tr(key, &[("date", MessageArg::Text(long))])
}
