//! A radio button: one of a set of choices, a ring with a dot while it is
//! the chosen one. The buttons of a set are the radios declared side by side
//! in one parent; Tab stops only at the chosen one, or at the first while
//! none is chosen, and a press moves the choice.

use alloc::boxed::Box;
use alloc::string::String;
use glassmere_core::Style;
use glassmere_core::kernel::Control;
use glassmere_core::kernel::Handler;
use glassmere_core::kernel::{Kind, WidgetKey};
use glassmere_core::kernel::{MARK, PaintCx, WidgetFlags, WidgetKind};
use glassmere_core::{Response, Role, Ui};
use glassmere_scene::Scene;

/// One of a set of choices. `ui.radio("Quiet", mode, 0, Msg::Mode)` is the
/// short form of [`UiWidgets::radio_with`](crate::UiWidgets::radio_with) with `Radio::new("Quiet")`.
///
/// # Examples
///
/// ```
/// use glassmere_core::Style;
/// use glassmere_widgets::{Radio, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let loud = Radio::new("Loud").style(Style::default().padding(4.0));
/// ui.radio_with(loud, 0, 1, |_selected| ());
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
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

    /// Replaces the default style, `Style::toggle()`: a padding of 6 and a
    /// height of at least 44.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(Radio);

/// One of a set of choices, selected while `selected == option`; a click
/// sends `on_select(option)`.
#[track_caller]
pub(crate) fn radio<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    label: impl Into<String>,
    selected: usize,
    option: usize,
    on_select: impl Fn(usize) -> M,
) -> Response<'a> {
    let key = ui.next_key();
    let response = radio_shown(ui, key, label.into(), selected == option, None);
    // Choosing what is already chosen changes nothing, so it sends
    // nothing, as a web page's `change` and a Qt `toggled` do not either.
    if selected != option {
        ui.set_handler(Handler::Message(on_select(option)));
    }
    response
}

/// [`radio`](Self::radio) with a style of its own: `Radio::new("Quiet").style(..)`.
#[track_caller]
pub(crate) fn radio_with<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    radio: impl Into<crate::Radio>,
    selected: usize,
    option: usize,
    on_select: impl Fn(usize) -> M,
) -> Response<'a> {
    let radio = radio.into();
    let key = ui.next_key();
    let response = radio_shown(ui, key, radio.label, selected == option, radio.style);
    if selected != option {
        ui.set_handler(Handler::Message(on_select(option)));
    }
    response
}

#[track_caller]
fn radio_shown<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    key: WidgetKey,
    label: String,
    selected: bool,
    style: Option<Style>,
) -> Response<'a> {
    ui.control(
        key,
        Kind::Widget,
        label.clone(),
        style.unwrap_or_else(Style::toggle),
        Control::Widget(Box::new(RadioWidget { label, selected })),
    )
}

/// What a declared radio button holds between declarations.
#[derive(Clone, Debug, PartialEq)]
struct RadioWidget {
    label: String,
    selected: bool,
}

impl WidgetKind for RadioWidget {
    fn name(&self) -> &'static str {
        "Radio"
    }

    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Radio)
    }

    fn selected(&self) -> Option<bool> {
        Some(self.selected)
    }

    fn focus_stop(&self) -> bool {
        true
    }

    fn flags(&self) -> WidgetFlags {
        WidgetFlags::TEXT_LEAF | WidgetFlags::TAKES_VALUE
    }

    /// The ring and the gap to the text.
    fn lead(&self) -> f32 {
        MARK + 10.0
    }

    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        glassmere_core::kernel::paint_mark(cx, true, self.selected, scene);
    }
}
