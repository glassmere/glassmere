//! A check box: a box with a tick while it is checked, and its label beside
//! it.

use crate::Style;
use crate::app::Handler;
use crate::controls::Control;
use crate::ui::{Kind, Response, Ui, from_text};
use crate::widget_kind::{PaintCx, WidgetKind};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::String;
use glassmere_scene::Scene;

/// A check box. `ui.checkbox("Notify me", on, Msg::Notify)` is the short form
/// of [`Ui::checkbox_with`](crate::Ui::checkbox_with) with `Checkbox::new("Notify me")`; the label is
/// written beside the box and is its accessible name.
#[derive(Clone, Debug, Default)]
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

    /// Replaces the default style, which is a button's padding: 12 on every
    /// side, so a box with a short label is tall. Give it less to sit in a
    /// toolbar or a table row.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(Checkbox);

impl<'a, M: 'static> Ui<'a, M> {
    /// A checkbox showing `checked`; a click sends `on_toggle(!checked)`.
    #[track_caller]
    pub fn checkbox(
        &mut self,
        label: impl Into<String>,
        checked: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a> {
        let label = label.into();
        let shown = label.clone();
        let response = self.checkbox_shown(label, &shown, checked, None);
        self.set_handler(Handler::Message(on_toggle(!checked)));
        response
    }

    /// [`checkbox`](Self::checkbox) with a style of its own, for a box that
    /// is not as tall as the default: `Checkbox::new("Notify").style(..)`.
    #[track_caller]
    pub fn checkbox_with(
        &mut self,
        checkbox: impl Into<crate::Checkbox>,
        checked: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a> {
        let checkbox = checkbox.into();
        let shown = checkbox.label.clone();
        let response = self.checkbox_shown(checkbox.label, &shown, checked, checkbox.style);
        self.set_handler(Handler::Message(on_toggle(!checked)));
        response
    }

    /// A checkbox whose visible text differs from its accessible label, for
    /// layouts that show the name elsewhere.
    #[track_caller]
    pub(crate) fn checkbox_shown(
        &mut self,
        label: impl Into<String>,
        shown: &str,
        checked: bool,
        style: Option<Style>,
    ) -> Response<'a> {
        let key = self.next_key();
        let label = label.into();
        self.control(
            key,
            Kind::Checkbox,
            shown.to_owned(),
            style.unwrap_or_else(Style::button),
            control(label, checked),
        )
    }
}

/// The control of a check box declared with `label` as its name.
pub(crate) fn control(label: String, checked: bool) -> Control {
    Control::Widget(Box::new(CheckboxWidget { label, checked }))
}

/// What a declared check box holds between declarations.
#[derive(Clone, Debug, PartialEq)]
struct CheckboxWidget {
    label: String,
    checked: bool,
}

impl WidgetKind for CheckboxWidget {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn checked(&self) -> Option<bool> {
        Some(self.checked)
    }

    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        super::mark::paint_mark(cx, false, self.checked, scene);
    }
}
