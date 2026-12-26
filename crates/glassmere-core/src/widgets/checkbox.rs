//! A check box: a box with a tick while it is checked, and its label beside
//! it. The builder and `ui.checkbox` are in `glassmere-widgets`; the control
//! stays in the kernel because the text area's find bar uses it too.

use crate::controls::Control;
use crate::ui::{Kind, MARK, Response, Ui};
use crate::widget_kind::{PaintCx, WidgetFlags, WidgetKind};
use crate::{Length, Role, Style};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::String;
use core::any::Any;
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
        let widget = CheckboxWidget {
            label: Some(label.into()),
            checked,
            side: MARK,
        };
        let control = Control::Widget(boxed(self.context.take_check(), widget));
        self.control(
            key,
            Kind::Widget,
            shown.to_owned(),
            style.unwrap_or_else(Style::toggle),
            control,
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
        self.checkbox_sized(label, checked, style, MARK)
    }

    /// [`checkbox_labelled`](Self::checkbox_labelled) with a box `side`
    /// logical pixels wide and tall.
    #[track_caller]
    #[doc(hidden)]
    pub fn checkbox_sized(
        &mut self,
        label: String,
        checked: bool,
        style: Option<Style>,
        side: f32,
    ) -> Response<'a> {
        let side = if side > 0.0 && side.is_finite() {
            side
        } else {
            MARK
        };
        let mut style = style.unwrap_or_else(Style::toggle);
        // A box bigger than the default may be taller than the text, which
        // alone gives the control its height.
        if side > MARK {
            let needed = side + 2.0 * style.inset();
            if match style.min_height {
                Length::Auto => true,
                Length::Px(least) => least < needed,
                _ => false,
            } {
                style.min_height = Length::Px(needed);
            }
        }
        let key = self.next_key();
        let widget = CheckboxWidget {
            label: None,
            checked,
            side,
        };
        let control = Control::Widget(boxed(self.context.take_check(), widget));
        self.control(key, Kind::Widget, label, style, control)
    }
}

/// The control of a check box declared with `label` as its name.
#[cfg(test)]
pub(crate) fn control(label: String, checked: bool) -> Control {
    Control::Widget(Box::new(CheckboxWidget {
        label: Some(label),
        checked,
        side: MARK,
    }))
}

/// `widget` in `spare`, the box of a check box declared before, or in a new
/// one.
fn boxed(spare: Option<Box<dyn WidgetKind>>, widget: CheckboxWidget) -> Box<dyn WidgetKind> {
    match spare.map(|spare| (spare as Box<dyn Any>).downcast::<CheckboxWidget>()) {
        Some(Ok(mut spare)) => {
            *spare = widget;
            spare
        }
        _ => Box::new(widget),
    }
}

/// Whether `widget` is a check box's, whose box the tree keeps for the next
/// declaration of one when a node lets go of it. It holds a name and a
/// flag, nothing whose drop the application sees.
// ponytail: the one widget the kernel boxes for itself in every row of a
// form. The widgets crate boxes its own before the kernel sees them, so they
// need a kernel function to take a spare box from.
pub(crate) fn recycles(widget: &dyn WidgetKind) -> bool {
    (widget as &dyn Any).is::<CheckboxWidget>()
}

/// What a declared check box holds between declarations.
#[derive(Clone, Debug, PartialEq)]
struct CheckboxWidget {
    /// Its name, when that is not the text beside the box.
    label: Option<String>,
    checked: bool,
    /// The side of the box.
    side: f32,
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
        self.side + 10.0
    }

    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        super::mark::paint_sized(cx, self.side, false, self.checked, scene);
    }
}
