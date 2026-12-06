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

mod checkbox;
mod collapsible;
mod color;
mod progress;
mod radio;
mod slider;
mod spinner;
mod switch;

pub use checkbox::Checkbox;
pub use collapsible::Collapsible;
pub use color::{ColorPicker, DEFAULT_SWATCHES};
pub use progress::Progress;
pub use radio::Radio;
pub use slider::RangeSlider;
pub use spinner::Spinner;
pub use switch::Switch;

use alloc::string::String;
use core::ops::RangeInclusive;
use glassmere_core::{Response, Ui};
use glassmere_scene::Color;

/// The built-in widgets, as methods on [`Ui`]. Bring it into scope with
/// `use glassmere::UiWidgets;` to call `ui.switch(..)`, `ui.progress(..)`
/// and the rest.
pub trait UiWidgets<'a, M> {
    /// A checkbox showing `checked`; a click sends `on_toggle(!checked)`.
    #[track_caller]
    fn checkbox(
        &mut self,
        label: impl Into<String>,
        checked: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a>;

    /// [`checkbox`](Self::checkbox) with a style of its own, for a box that
    /// is not as tall as the default: `Checkbox::new("Notify").style(..)`.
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
    /// change sends `on_change` with the new colour; the hex field sends
    /// only text that reads as a colour, and keeps what is typed as typed
    /// while it has focus. Each part is a control of its own, reached with Tab and named
    /// for assistive technology.
    ///
    /// The hue and saturation a grey or black colour has no trace of are
    /// kept by the picker, so dragging brightness to 0 and back returns to
    /// the colour it left.
    #[track_caller]
    fn color_picker(
        &mut self,
        picker: impl Into<ColorPicker>,
        color: Color,
        on_change: impl Fn(Color) -> M + 'static,
    );

    /// A progress bar: `Some(fraction)` fills that share of it, clamped to
    /// `0.0..=1.0`, and `None` shows a segment that keeps moving, for work
    /// that cannot say how far it is. It is read as a progress bar with a
    /// percentage in the first case and without a value in the second.
    #[track_caller]
    fn progress(&mut self, progress: impl Into<Progress>, value: Option<f64>);

    /// One of a set of choices, selected while `selected == option`; a click
    /// sends `on_select(option)`.
    #[track_caller]
    fn radio(
        &mut self,
        label: impl Into<String>,
        selected: usize,
        option: usize,
        on_select: impl Fn(usize) -> M,
    ) -> Response<'a>;

    /// [`radio`](Self::radio) with a style of its own: `Radio::new("Quiet").style(..)`.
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
    #[track_caller]
    fn slider(
        &mut self,
        label: impl Into<String>,
        value: f64,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl Fn(f64) -> M + 'static,
    ) -> Response<'a>;

    /// A busy indicator: dots that turn while the work goes on, still when
    /// motion is reduced. It is read as a progress bar without a value.
    #[track_caller]
    fn spinner(&mut self, spinner: impl Into<Spinner>);

    /// An on/off switch showing `on`: a click, Space or Enter sends
    /// `on_toggle(!on)`. The label is written beside it and names it.
    #[track_caller]
    fn switch(
        &mut self,
        switch: impl Into<Switch>,
        on: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a>;
}

impl<'a, M: 'static> UiWidgets<'a, M> for Ui<'a, M> {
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
        collapsible::collapsible(self, section, open, on_toggle, content)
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
        color::color_picker(self, picker, color, on_change)
    }

    #[track_caller]
    fn progress(&mut self, progress: impl Into<Progress>, value: Option<f64>) {
        progress::progress(self, progress, value)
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
    fn spinner(&mut self, spinner: impl Into<Spinner>) {
        spinner::spinner(self, spinner)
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
}
