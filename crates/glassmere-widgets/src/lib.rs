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

mod collapsible;
mod progress;
mod radio;
mod spinner;
mod switch;

pub use collapsible::Collapsible;
pub use progress::Progress;
pub use radio::Radio;
pub use spinner::Spinner;
pub use switch::Switch;

use alloc::string::String;
use glassmere_core::{Response, Ui};

/// The built-in widgets, as methods on [`Ui`]. Bring it into scope with
/// `use glassmere::UiWidgets;` to call `ui.switch(..)`, `ui.progress(..)`
/// and the rest.
pub trait UiWidgets<'a, M> {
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
