//! The built-in widgets of glassmere, declared as methods on [`Ui`].
//!
//! The methods come from the [`UiWidgets`] trait, which `glassmere`
//! re-exports: `use glassmere::UiWidgets;` (or `use glassmere::*;`) brings
//! them into scope. Each widget keeps its builder, its declaration and how it
//! paints in one module, and talks to the kernel only through
//! `glassmere_core::kernel`.
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
extern crate alloc;

/// `impl From<&str>`, `From<String>`, `From<&String>` and `From<Cow<str>>`
/// for a builder whose first field is its text, so `ui.switch("Wi-Fi", ..)`
/// and `ui.switch(Switch::new("Wi-Fi"), ..)` are the same call.
macro_rules! from_text {
    ($type:ident) => {
        impl From<&str> for $type {
            fn from(text: &str) -> Self {
                Self::new(text)
            }
        }

        impl From<alloc::string::String> for $type {
            fn from(text: alloc::string::String) -> Self {
                Self::new(text)
            }
        }

        impl From<&alloc::string::String> for $type {
            fn from(text: &alloc::string::String) -> Self {
                Self::new(text.as_str())
            }
        }

        impl From<alloc::borrow::Cow<'_, str>> for $type {
            fn from(text: alloc::borrow::Cow<'_, str>) -> Self {
                Self::new(text.into_owned())
            }
        }
    };
}

#[cfg(not(feature = "std"))]
mod float;

mod calendar;
mod checkbox;
mod collapsible;
mod color;
mod key_cap;
mod progress;
mod radio;
mod slider;
mod spinner;
mod switch;
mod time;

pub use calendar::{Calendar, CalendarLook, DatePicker, RangeCalendar, RangePick};
pub use checkbox::Checkbox;
pub use collapsible::Collapsible;
pub use color::{ColorPicker, DEFAULT_SWATCHES};
pub use key_cap::KeyCap;
pub use progress::Progress;
pub use radio::Radio;
pub use slider::{RangeSlider, Slider};
pub use spinner::Spinner;
pub use switch::Switch;
pub use time::TimeInput;

use alloc::string::String;
use core::ops::RangeInclusive;
use glassmere_core::{Date, DateRange, Response, Time, Ui};
use glassmere_scene::Color;

/// The built-in widgets, as methods on [`Ui`]. Bring it into scope with
/// `use glassmere::UiWidgets;` to call `ui.switch(..)`, `ui.progress(..)`
/// and the rest.
pub trait UiWidgets<'a, M> {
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
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::Date;
    /// use glassmere_widgets::{Calendar, UiWidgets};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// let today = Date::new(2026, 9, 21).unwrap();
    /// ui.calendar(Calendar::new("Departure").today(today), Some(today), |_day| ());
    /// # });
    /// ```
    #[track_caller]
    fn calendar(
        &mut self,
        calendar: impl Into<Calendar>,
        selected: Option<Date>,
        on_pick: impl Fn(Date) -> M + 'static,
    ) -> Response<'a>;

    /// [`calendar`](Self::calendar) with the month on show kept by the
    /// application instead of the calendar: it shows `month` (any day in it),
    /// and the buttons and the keys that turn the page send
    /// `on_month(first day of the month)` instead of turning it. A month that
    /// the application does not follow stays as it is, so it can keep two
    /// calendars on the same month, or pin one.
    ///
    /// The cursor of the keys stays where it was until the application
    /// follows; a month that does not hold it puts it on the same day of the
    /// month shown. `calendar` itself is unchanged, and keeps its own month.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::Date;
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// let month = Date::new(2026, 9, 1).unwrap();
    /// ui.calendar_month("Departure", None, month, |_day| (), |_month| ());
    /// # });
    /// ```
    #[track_caller]
    fn calendar_month(
        &mut self,
        calendar: impl Into<Calendar>,
        selected: Option<Date>,
        month: Date,
        on_pick: impl Fn(Date) -> M + 'static,
        on_month: impl Fn(Date) -> M + 'static,
    ) -> Response<'a>
    where
        Self: core::borrow::BorrowMut<Ui<'a, M>>,
        M: 'static,
    {
        calendar::calendar_in(
            core::borrow::BorrowMut::<Ui<'a, M>>::borrow_mut(self),
            calendar,
            selected,
            month,
            on_pick,
            on_month,
        )
    }

    /// Months to pick a range of days from, side by side: the first pick
    /// sets one end, the second finishes the range and sends
    /// `on_pick(range)` with the days in order, whichever was picked first.
    /// `range` is marked, both ends as a selected day of
    /// [`calendar`](Self::calendar) is and the days between by a band that
    /// goes through all the months, those not on show included.
    /// [`RangeCalendar::new`] carries the label, a style, the days that can
    /// be picked and how many months are on show.
    ///
    /// The first pick is kept by the calendar, as it keeps its month. The
    /// days up to the one the pointer is over, or the keys' cursor, preview
    /// the range. Escape drops the first pick, and while there is none it is
    /// left to what is around the calendar, so a dialog still closes. The
    /// same day picked twice is a range of one day. The buttons beside the
    /// first and the last month turn all the months by one.
    ///
    /// The keys are those of [`calendar`](Self::calendar); an arrow that
    /// leaves a month goes on into the next one on show, or turns the page at
    /// the last. A range may go over any day between two that can be picked,
    /// as only [`RangeCalendar::min`] and [`RangeCalendar::max`] disable a
    /// day.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::{Date, DateRange};
    /// use glassmere_widgets::{RangeCalendar, UiWidgets};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(640.0, 360.0), &mut MonospaceMeasurer, |ui| {
    /// let start = Date::new(2026, 1, 20).unwrap();
    /// let end = Date::new(2026, 2, 10).unwrap();
    /// ui.range_calendar(
    ///     RangeCalendar::new("Period").months(2),
    ///     Some(DateRange::new(start, end)),
    ///     |_range| (),
    /// );
    /// # });
    /// ```
    #[track_caller]
    fn range_calendar(
        &mut self,
        calendar: impl Into<RangeCalendar>,
        range: Option<DateRange>,
        on_pick: impl Fn(DateRange) -> M + 'static,
    ) -> Response<'a>
    where
        Self: core::borrow::BorrowMut<Ui<'a, M>>,
        M: 'static,
    {
        calendar::range_calendar(
            core::borrow::BorrowMut::<Ui<'a, M>>::borrow_mut(self),
            calendar,
            range,
            on_pick,
        )
    }

    /// [`range_calendar`](Self::range_calendar) that also tells of the first
    /// pick, so that an application with an Apply button can disable it
    /// while the range it holds is not what the calendar shows.
    ///
    /// `on_change` is sent [`RangePick::Start`] when the first end is picked,
    /// [`RangePick::Range`] when the second is, and [`RangePick::Cleared`]
    /// when the first pick is dropped without a second: by Escape, by another
    /// `range` given to the calendar, or by limits that now disable its day.
    /// A calendar that stops being declared, as when its dialog closes, has
    /// nobody left to tell; the application that closed it knows.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_widgets::{RangeCalendar, RangePick, UiWidgets};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(640.0, 360.0), &mut MonospaceMeasurer, |ui| {
    /// ui.range_calendar_with(RangeCalendar::new("Period"), None, |pick| {
    ///     // An application keeps this to enable its Apply button.
    ///     let _complete = matches!(pick, RangePick::Range(_));
    /// });
    /// # });
    /// ```
    #[track_caller]
    fn range_calendar_with(
        &mut self,
        calendar: impl Into<RangeCalendar>,
        range: Option<DateRange>,
        on_change: impl Fn(RangePick) -> M + 'static,
    ) -> Response<'a>
    where
        Self: core::borrow::BorrowMut<Ui<'a, M>>,
        M: 'static,
    {
        calendar::range_calendar_with(
            core::borrow::BorrowMut::<Ui<'a, M>>::borrow_mut(self),
            calendar,
            range,
            None,
            move |pick| Some(on_change(pick)),
        )
    }

    /// [`range_calendar_with`](Self::range_calendar_with) with the month on
    /// show kept by the application, as [`calendar_month`](Self::calendar_month)
    /// is [`calendar`](Self::calendar): the first month on show is `month` (any
    /// day in it) wherever the range begins, so that a range of a whole year
    /// can open on the month of today. The buttons and the keys that turn the
    /// page send `on_month(first day of the month)`, and a pick only the pick.
    ///
    /// A first pick stays while the months are turned. Another `range`, such
    /// as that of a preset, drops it and sends [`RangePick::Cleared`]. The
    /// range that the calendar has already changes nothing, so the first pick
    /// stays: where a preset may be that range, declare the calendar under a
    /// [key](Ui::keyed) that changes with each preset, and it starts over.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::{Date, DateRange};
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(640.0, 360.0), &mut MonospaceMeasurer, |ui| {
    /// let day = |month, day| Date::new(2026, month, day).unwrap();
    /// let year = DateRange::new(day(1, 1), day(12, 31));
    /// let today = day(9, 21);
    /// ui.range_calendar_month("Period", Some(year), today, |_pick| (), |_month| ());
    /// # });
    /// ```
    #[track_caller]
    fn range_calendar_month(
        &mut self,
        calendar: impl Into<RangeCalendar>,
        range: Option<DateRange>,
        month: Date,
        on_change: impl Fn(RangePick) -> M + 'static,
        on_month: impl Fn(Date) -> M + 'static,
    ) -> Response<'a>
    where
        Self: core::borrow::BorrowMut<Ui<'a, M>>,
        M: 'static,
    {
        calendar::range_calendar_in(
            core::borrow::BorrowMut::<Ui<'a, M>>::borrow_mut(self),
            calendar,
            range,
            month,
            on_change,
            on_month,
        )
    }

    /// A checkbox showing `checked`; a click sends `on_toggle(!checked)`.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.checkbox("Notify me", true, |_on| ());
    /// # });
    /// ```
    #[track_caller]
    fn checkbox(
        &mut self,
        label: impl Into<String>,
        checked: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a>;

    /// [`checkbox`](Self::checkbox) with a style of its own, for a box that
    /// is not as tall as the default: `Checkbox::new("Notify").style(..)`.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::Style;
    /// use glassmere_widgets::{Checkbox, UiWidgets};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// let checkbox = Checkbox::new("Notify me").style(Style::default().padding(4.0));
    /// ui.checkbox_with(checkbox, false, |_on| ());
    /// # });
    /// ```
    #[track_caller]
    fn checkbox_with(
        &mut self,
        checkbox: impl Into<crate::Checkbox>,
        checked: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a>;

    /// A section whose header, a chevron and the label, opens and closes it:
    /// a click, Enter, Space, or Right to open and Left to close, send
    /// `on_toggle` of the state they ask for. `content` is declared only
    /// while `open`, so the application owns the state as it does for
    /// [`Ui::tabs`]. The header is a button that reports whether it is
    /// expanded.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.collapsible("Advanced", true, |_open| (), |ui| {
    ///     ui.label("Shown while the section is open");
    /// });
    /// # });
    /// ```
    #[track_caller]
    fn collapsible(
        &mut self,
        section: impl Into<Collapsible>,
        open: bool,
        on_toggle: impl Fn(bool) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>),
    );

    /// A swatch of `color` that opens a [`color_picker`](Self::color_picker)
    /// in a popover below it while `open`. A click on the swatch sends
    /// `on_open(!open)`, and Escape or a press outside sends
    /// `on_open(false)`, as [`popover`](Ui::popover) does. Its accessible
    /// name is the picker's label and the colour's hex code, which is also
    /// its tooltip.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_scene::Color;
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.color_button("Accent", Color::rgb(37, 99, 235), false, |_open| (), |_color| ());
    /// # });
    /// ```
    #[track_caller]
    fn color_button(
        &mut self,
        picker: impl Into<ColorPicker>,
        color: Color,
        open: bool,
        on_open: impl Fn(bool) -> M + 'static,
        on_change: impl Fn(Color) -> M + 'static,
    ) -> Response<'a>;

    /// A colour chooser showing `color`: a row of swatches, sliders for hue,
    /// saturation and brightness (and opacity, with
    /// [`ColorPicker::alpha`]), and a hex field beside a preview. Every
    /// change sends `on_change` with the new colour; the hex field keeps
    /// what is typed as typed while it has focus, and reads it on Enter or
    /// when the field is left: text that reads as a colour is sent and
    /// written in full, text that does not sends nothing and reverts to the
    /// colour shown before. Each part is a control of its own, reached with
    /// Tab and named for assistive technology.
    ///
    /// The hue and saturation a grey or black colour has no trace of are
    /// kept by the picker, so dragging brightness to 0 and back returns to
    /// the colour it left.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_scene::Color;
    /// use glassmere_widgets::{ColorPicker, UiWidgets};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.color_picker(ColorPicker::new("Accent").alpha(true), Color::rgb(37, 99, 235), |_color| ());
    /// # });
    /// ```
    #[track_caller]
    fn color_picker(
        &mut self,
        picker: impl Into<ColorPicker>,
        color: Color,
        on_change: impl Fn(Color) -> M + 'static,
    );

    /// A field for a date that is typed or picked: a text field showing
    /// `value` in the locale's short form, beside a button that opens the
    /// calendar of [`date_picker`](Self::date_picker) with the same
    /// `DatePicker` settings. What is typed waits for Enter or for leaving
    /// the field, which send `on_change(Some(date))` when the text reads as a
    /// date that can be picked: three numbers in the order the locale writes
    /// its short dates (`9/21/2026` in en-US, `21. 9. 2026` in cs-CZ), or
    /// year, month and day when the first has four digits (`2026-09-21`). A
    /// year has four digits, or two where the locale writes two, which is
    /// then the one nearest [`DatePicker::today`]. Clearing the field sends
    /// `on_change(None)` the same way, and a pick from the calendar sends the
    /// day picked at once. Text that reads as no date sends nothing: the
    /// field keeps it while it has focus, outlined and reported as invalid
    /// with an error description, and shows the date it had when focus
    /// leaves; a date that is sent is written as the locale does.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::Date;
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.date_input("Departure", Date::new(2026, 9, 21), |_date| ());
    /// # });
    /// ```
    #[track_caller]
    fn date_input(
        &mut self,
        picker: impl Into<DatePicker>,
        value: Option<Date>,
        on_change: impl Fn(Option<Date>) -> M + 'static,
    ) -> Response<'a>;

    /// A field showing `value`, which opens a calendar in a popup on a click,
    /// Enter, Space or Alt+Down. Picking a day sends `on_change(day)` and
    /// closes the popup, and Escape closes it without. [`DatePicker::new`]
    /// carries the label, a style, the days that can be picked, how the date
    /// is written and what shows while there is none.
    ///
    /// The date is not typed. The calendar in the popup starts at `value`, or
    /// at [`DatePicker::today`] when there is none, and its keys are those of
    /// [`calendar`](Self::calendar), which the field forwards while the popup is open, so
    /// the keyboard stays with the field.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::Date;
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.date_picker("Departure", Date::new(2026, 9, 21), |_date| ());
    /// # });
    /// ```
    #[track_caller]
    fn date_picker(
        &mut self,
        picker: impl Into<DatePicker>,
        value: Option<Date>,
        on_change: impl Fn(Date) -> M + 'static,
    ) -> Response<'a>;

    /// A progress bar: `Some(fraction)` fills that share of it, clamped to
    /// `0.0..=1.0`, and `None` shows a segment that keeps moving, for work
    /// that cannot say how far it is. It is read as a progress bar with a
    /// percentage in the first case and without a value in the second.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.progress("Upload", Some(0.4));
    /// ui.progress("Indexing", None);
    /// # });
    /// ```
    #[track_caller]
    fn progress(&mut self, progress: impl Into<Progress>, value: Option<f64>);

    /// One of a set of choices, selected while `selected == option`; a click
    /// sends `on_select(option)`.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// for (option, label) in ["Quiet", "Loud"].into_iter().enumerate() {
    ///     ui.radio(label, 0, option, |_selected| ());
    /// }
    /// # });
    /// ```
    #[track_caller]
    fn radio(
        &mut self,
        label: impl Into<String>,
        selected: usize,
        option: usize,
        on_select: impl Fn(usize) -> M,
    ) -> Response<'a>;

    /// [`radio`](Self::radio) with a style of its own: `Radio::new("Quiet").style(..)`.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::Style;
    /// use glassmere_widgets::{Radio, UiWidgets};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// let quiet = Radio::new("Quiet").style(Style::default().padding(4.0));
    /// ui.radio_with(quiet, 0, 0, |_selected| ());
    /// # });
    /// ```
    #[track_caller]
    fn radio_with(
        &mut self,
        radio: impl Into<crate::Radio>,
        selected: usize,
        option: usize,
        on_select: impl Fn(usize) -> M,
    ) -> Response<'a>;

    /// A slider with two thumbs for the ends of `value` over `range`: a drag
    /// or a key on either sends `on_change` of the whole range it reaches,
    /// snapped to `step`. The thumbs never cross, and each is read as a
    /// slider of its own, named "minimum" or "maximum" after the label. A
    /// `value` outside `range` or in the wrong order is shown clamped and
    /// ordered.
    ///
    /// # Panics
    ///
    /// In a debug build, if `range` is empty, reversed or not finite, or
    /// `step` is not finite and above zero. A release build leaves the slider
    /// out and reports a [`DiagnosticKind::Misuse`](glassmere_core::DiagnosticKind::Misuse)
    /// diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.range_slider("Price", 20.0..=60.0, 0.0..=100.0, 5.0, |_range| ());
    /// # });
    /// ```
    #[track_caller]
    fn range_slider(
        &mut self,
        slider: impl Into<RangeSlider>,
        value: RangeInclusive<f64>,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl Fn(RangeInclusive<f64>) -> M + 'static,
    ) -> Response<'a>;

    /// A slider showing `value` over `range`: a drag sends `on_change` of
    /// the value it reaches, snapped to `step`.
    ///
    /// # Panics
    ///
    /// In a debug build, if `range` is empty, reversed or not finite, or
    /// `step` is not finite and above zero. A release build leaves the slider
    /// out and reports a [`DiagnosticKind::Misuse`](glassmere_core::DiagnosticKind::Misuse)
    /// diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.slider("Volume", 40.0, 0.0..=100.0, 1.0, |_value| ());
    /// # });
    /// ```
    #[track_caller]
    fn slider(
        &mut self,
        label: impl Into<String>,
        value: f64,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl Fn(f64) -> M + 'static,
    ) -> Response<'a>;

    /// [`slider`](Self::slider) with a style of your own, for a track that is
    /// not 280 by 64 pixels: `Slider::new("Volume").style(..)`.
    #[track_caller]
    fn slider_with(
        &mut self,
        slider: impl Into<Slider>,
        value: f64,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl Fn(f64) -> M + 'static,
    ) -> Response<'a>;

    /// A busy indicator: dots that turn while the work goes on, still when
    /// motion is reduced. It is read as a progress bar without a value.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.spinner("Loading");
    /// # });
    /// ```
    #[track_caller]
    fn spinner(&mut self, spinner: impl Into<Spinner>);

    /// A keyboard shortcut written in a small bordered box, to put beside
    /// the label in a button made with [`Ui::button_with`]: `ui.key_cap("F2")`,
    /// or `ui.key_cap(&shortcut)`. It is drawn in the ink of the button, so it
    /// reads like the label in every state of it.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::Button;
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.button_with(Button::new("Search"), |ui| {
    ///     ui.label("Search");
    ///     ui.key_cap("Ctrl K");
    /// });
    /// # });
    /// ```
    #[track_caller]
    fn key_cap(&mut self, cap: impl Into<KeyCap>)
    where
        Self: core::borrow::BorrowMut<Ui<'a, M>>,
        M: 'static,
    {
        key_cap::key_cap(core::borrow::BorrowMut::<Ui<'a, M>>::borrow_mut(self), cap);
    }

    /// An on/off switch showing `on`: a click, Space or Enter sends
    /// `on_toggle(!on)`. The label is written beside it and names it.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.switch("Wi-Fi", true, |_on| ());
    /// # });
    /// ```
    #[track_caller]
    fn switch(
        &mut self,
        switch: impl Into<Switch>,
        on: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a>;

    /// A field for a time of day showing `value`, written as the context's
    /// locale writes times. While it has focus it lists the times of the day
    /// a [`TimeInput::step`] apart, those that start with what is typed once
    /// something is; a click or Enter on one takes it. What is typed waits
    /// for Enter or for leaving the field, which send
    /// `on_change(Some(time))` when the text reads as a time (`14:05`,
    /// `1405`, `2pm`, `2:05 pm`) and `on_change(None)` when it is empty; the
    /// field then writes the time as the locale does. Text that reads as no
    /// time sends nothing: the field keeps it while it has focus, outlined and
    /// reported as invalid with an error description, and shows the time it
    /// had when focus leaves.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::Time;
    /// use glassmere_widgets::UiWidgets;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.time_input("Alarm", Time::new(7, 30, 0), |_time| ());
    /// # });
    /// ```
    #[track_caller]
    fn time_input(
        &mut self,
        input: impl Into<TimeInput>,
        value: Option<Time>,
        on_change: impl Fn(Option<Time>) -> M + 'static,
    ) -> Response<'a>;
}

impl<'a, M: 'static> UiWidgets<'a, M> for Ui<'a, M> {
    #[track_caller]
    fn calendar(
        &mut self,
        calendar: impl Into<Calendar>,
        selected: Option<Date>,
        on_pick: impl Fn(Date) -> M + 'static,
    ) -> Response<'a> {
        calendar::calendar(self, calendar, selected, on_pick)
    }

    #[track_caller]
    fn checkbox(
        &mut self,
        label: impl Into<String>,
        checked: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a> {
        checkbox::checkbox(self, label, checked, on_toggle)
    }

    #[track_caller]
    fn checkbox_with(
        &mut self,
        checkbox: impl Into<crate::Checkbox>,
        checked: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a> {
        checkbox::checkbox_with(self, checkbox, checked, on_toggle)
    }

    #[track_caller]
    fn collapsible(
        &mut self,
        section: impl Into<Collapsible>,
        open: bool,
        on_toggle: impl Fn(bool) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        collapsible::collapsible(self, section, open, on_toggle, content);
    }

    #[track_caller]
    fn color_button(
        &mut self,
        picker: impl Into<ColorPicker>,
        color: Color,
        open: bool,
        on_open: impl Fn(bool) -> M + 'static,
        on_change: impl Fn(Color) -> M + 'static,
    ) -> Response<'a> {
        color::color_button(self, picker, color, open, on_open, on_change)
    }

    #[track_caller]
    fn color_picker(
        &mut self,
        picker: impl Into<ColorPicker>,
        color: Color,
        on_change: impl Fn(Color) -> M + 'static,
    ) {
        color::color_picker(self, picker, color, on_change);
    }

    #[track_caller]
    fn date_input(
        &mut self,
        picker: impl Into<DatePicker>,
        value: Option<Date>,
        on_change: impl Fn(Option<Date>) -> M + 'static,
    ) -> Response<'a> {
        time::date_input(self, picker, value, on_change)
    }

    #[track_caller]
    fn date_picker(
        &mut self,
        picker: impl Into<DatePicker>,
        value: Option<Date>,
        on_change: impl Fn(Date) -> M + 'static,
    ) -> Response<'a> {
        calendar::date_picker(self, picker, value, on_change)
    }

    #[track_caller]
    fn progress(&mut self, progress: impl Into<Progress>, value: Option<f64>) {
        progress::progress(self, progress, value);
    }

    #[track_caller]
    fn radio(
        &mut self,
        label: impl Into<String>,
        selected: usize,
        option: usize,
        on_select: impl Fn(usize) -> M,
    ) -> Response<'a> {
        radio::radio(self, label, selected, option, on_select)
    }

    #[track_caller]
    fn radio_with(
        &mut self,
        radio: impl Into<crate::Radio>,
        selected: usize,
        option: usize,
        on_select: impl Fn(usize) -> M,
    ) -> Response<'a> {
        radio::radio_with(self, radio, selected, option, on_select)
    }

    #[track_caller]
    fn range_slider(
        &mut self,
        slider: impl Into<RangeSlider>,
        value: RangeInclusive<f64>,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl Fn(RangeInclusive<f64>) -> M + 'static,
    ) -> Response<'a> {
        slider::range_slider(self, slider, value, range, step, on_change)
    }

    #[track_caller]
    fn slider(
        &mut self,
        label: impl Into<String>,
        value: f64,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl Fn(f64) -> M + 'static,
    ) -> Response<'a> {
        slider::slider(self, label, value, range, step, on_change)
    }

    #[track_caller]
    fn slider_with(
        &mut self,
        slider: impl Into<Slider>,
        value: f64,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl Fn(f64) -> M + 'static,
    ) -> Response<'a> {
        slider::slider_with(self, slider, value, range, step, on_change)
    }

    #[track_caller]
    fn spinner(&mut self, spinner: impl Into<Spinner>) {
        spinner::spinner(self, spinner);
    }

    #[track_caller]
    fn switch(
        &mut self,
        switch: impl Into<Switch>,
        on: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a> {
        switch::switch(self, switch, on, on_toggle)
    }

    #[track_caller]
    fn time_input(
        &mut self,
        input: impl Into<TimeInput>,
        value: Option<Time>,
        on_change: impl Fn(Option<Time>) -> M + 'static,
    ) -> Response<'a> {
        time::time_input(self, input, value, on_change)
    }
}
