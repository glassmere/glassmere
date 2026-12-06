//! A radio button: one of a set of choices, a ring with a dot while it is
//! the chosen one. The buttons of a set are the radios declared side by side
//! in one parent; Tab stops only at the chosen one, or at the first while
//! none is chosen, and a press moves the choice.

use crate::Style;
use crate::app::Handler;
use crate::controls::Control;
use crate::ui::{Kind, Response, Ui, WidgetKey, from_text};
use crate::widget_kind::{PaintCx, WidgetKind};
use alloc::boxed::Box;
use alloc::string::String;
use glassmere_scene::Scene;

/// One of a set of choices. `ui.radio("Quiet", mode, 0, Msg::Mode)` is the
/// short form of [`Ui::radio_with`](crate::Ui::radio_with) with `Radio::new("Quiet")`.
#[derive(Clone, Debug, Default)]
pub struct Radio {
    label: String,
    style: Option<Style>,
}

impl Radio {
    /// A radio button. The label is written beside it and is its accessible
    /// name.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is a button's padding.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(Radio);

impl<'a, M: 'static> Ui<'a, M> {
    /// One of a set of choices, selected while `selected == option`; a click
    /// sends `on_select(option)`.
    #[track_caller]
    pub fn radio(
        &mut self,
        label: impl Into<String>,
        selected: usize,
        option: usize,
        on_select: impl Fn(usize) -> M,
    ) -> Response<'a> {
        let key = self.next_key();
        let response = self.radio_shown(key, label.into(), selected == option, None);
        // Choosing what is already chosen changes nothing, so it sends
        // nothing, as a web page's `change` and a Qt `toggled` do not either.
        if selected != option {
            self.set_handler(Handler::Message(on_select(option)));
        }
        response
    }

    /// [`radio`](Self::radio) with a style of its own: `Radio::new("Quiet").style(..)`.
    #[track_caller]
    pub fn radio_with(
        &mut self,
        radio: impl Into<crate::Radio>,
        selected: usize,
        option: usize,
        on_select: impl Fn(usize) -> M,
    ) -> Response<'a> {
        let radio = radio.into();
        let key = self.next_key();
        let response = self.radio_shown(key, radio.label, selected == option, radio.style);
        if selected != option {
            self.set_handler(Handler::Message(on_select(option)));
        }
        response
    }

    #[track_caller]
    fn radio_shown(
        &mut self,
        key: WidgetKey,
        label: String,
        selected: bool,
        style: Option<Style>,
    ) -> Response<'a> {
        self.control(
            key,
            Kind::Radio,
            label.clone(),
            style.unwrap_or_else(Style::button),
            Control::Widget(Box::new(RadioWidget { label, selected })),
        )
    }
}

/// The control of a radio button declared with `label` as its name.
#[cfg(test)]
pub(crate) fn control(label: String, selected: bool) -> Control {
    Control::Widget(Box::new(RadioWidget { label, selected }))
}

/// What a declared radio button holds between declarations.
#[derive(Clone, Debug, PartialEq)]
struct RadioWidget {
    label: String,
    selected: bool,
}

impl WidgetKind for RadioWidget {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn selected(&self) -> Option<bool> {
        Some(self.selected)
    }

    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        super::mark::paint_mark(cx, true, self.selected, scene);
    }
}
