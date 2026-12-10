//! A check box: a box with a tick while it is checked, and its label beside
//! it. The control itself is the kernel's, which the text area's find bar
//! also declares.

use alloc::string::String;
use glassmere_core::kernel::Handler;
use glassmere_core::{Response, Style, Ui};

/// A check box. `ui.checkbox("Notify me", on, Msg::Notify)` is the short form
/// of [`UiWidgets::checkbox_with`](crate::UiWidgets::checkbox_with) with
/// `Checkbox::new("Notify me")`; the label is written beside the box and is
/// its accessible name.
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
/// ui.checkbox_with(checkbox, true, |_on| ());
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Checkbox {
    label: String,
    style: Option<Style>,
}

impl Checkbox {
    /// A check box. The label is written beside the box and is its accessible
    /// name.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, `Style::toggle()`: a padding of 4 and a
    /// height of at least 44, so a box with a short label is as tall as a
    /// finger needs. Give it a smaller `min_height` to sit in a toolbar or a
    /// table row.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(Checkbox);

#[track_caller]
pub(crate) fn checkbox<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    label: impl Into<String>,
    checked: bool,
    on_toggle: impl Fn(bool) -> M,
) -> Response<'a> {
    let response = ui.checkbox_labelled(label.into(), checked, None);
    ui.set_handler(Handler::Message(on_toggle(!checked)));
    response
}

#[track_caller]
pub(crate) fn checkbox_with<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    checkbox: impl Into<Checkbox>,
    checked: bool,
    on_toggle: impl Fn(bool) -> M,
) -> Response<'a> {
    let Checkbox { label, style } = checkbox.into();
    let response = ui.checkbox_labelled(label, checked, style);
    ui.set_handler(Handler::Message(on_toggle(!checked)));
    response
}
