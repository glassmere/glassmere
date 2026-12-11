//! The error of the calls in this crate that refuse an input with a message.

use alloc::string::String;
use core::fmt;

/// Why a call refused its input. Every variant holds the sentence to show,
/// and that sentence is also its [`Display`](fmt::Display) text.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoreError {
    /// [`Style::set_property`](crate::Style::set_property): the name is not a
    /// property, or the value does not fit it.
    Property(String),
    /// `TextDocument::find_all_regex`: the pattern is not a regular expression,
    /// or the `regex` feature is off.
    Pattern(String),
    /// [`GridModel::set_cell`](crate::GridModel::set_cell): the model rejected
    /// the edited value.
    Cell(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Property(message) | Self::Pattern(message) | Self::Cell(message)) = self;
        f.write_str(message)
    }
}

impl core::error::Error for CoreError {}
