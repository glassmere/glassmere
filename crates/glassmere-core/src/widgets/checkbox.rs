//! A check box: a box with a tick while it is checked, and its label beside
//! it. The builder and `ui.checkbox` are in `glassmere-widgets`; the control
//! stays in the kernel because the text area's find bar uses it too.

use crate::controls::Control;
use crate::ui::{Kind, MARK, Response, Ui};
use crate::widget_kind::{PaintCx, WidgetFlags, WidgetKind};
use crate::{Role, Style};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::String;
use glassmere_scene::Scene;

impl<'a, M: 'static> Ui<'a, M> {
    /// A checkbox whose visible text differs from its accessible label, for
    /// layouts that show the name elsewhere.
    /// The text area's find bar and the property grid declare theirs with
    /// this; `glassmere-widgets` uses `checkbox_labelled`, for the common case
    /// where the text and the label are the same.
    #[track_caller]
    #[doc(hidden)]
    pub fn checkbox_shown(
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
            Kind::Widget,
            shown.to_owned(),
            style.unwrap_or_else(Style::toggle),
            control(label, checked),
        )
    }

    /// A checkbox whose visible text is its accessible label, which it takes
    /// by value and gives to the node: the widget keeps no name of its own,
    /// where `checkbox_shown` copies the text and keeps the label as well.
    /// `glassmere-widgets` declares its check boxes through this.
    #[track_caller]
    #[doc(hidden)]
    pub fn checkbox_labelled(
        &mut self,
        label: String,
        checked: bool,
        style: Option<Style>,
    ) -> Response<'a> {
        let key = self.next_key();
        self.control(
            key,
            Kind::Widget,
            label,
            style.unwrap_or_else(Style::toggle),
            Control::Widget(Box::new(CheckboxWidget {
                label: None,
                checked,
            })),
        )
    }
}

/// The control of a check box declared with `label` as its name.
pub(crate) fn control(label: String, checked: bool) -> Control {
    Control::Widget(Box::new(CheckboxWidget {
        label: Some(label),
        checked,
    }))
}

/// What a declared check box holds between declarations.
#[derive(Clone, Debug, PartialEq)]
struct CheckboxWidget {
    /// Its name, when that is not the text beside the box.
    label: Option<String>,
    checked: bool,
}

impl WidgetKind for CheckboxWidget {
    fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    fn name(&self) -> &'static str {
        "Checkbox"
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Checkbox)
    }

    fn checked(&self) -> Option<bool> {
        Some(self.checked)
    }

    fn focus_stop(&self) -> bool {
        true
    }

    fn flags(&self) -> WidgetFlags {
        WidgetFlags::TEXT_LEAF | WidgetFlags::TAKES_VALUE
    }

    /// The box and the gap to the text.
    fn lead(&self) -> f32 {
        MARK + 10.0
    }

    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        super::mark::paint_mark(cx, false, self.checked, scene);
    }
}
