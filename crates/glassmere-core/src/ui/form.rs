//! Form fields: a control with its label, a line of help under it, a
//! validation error in place of the help, and a mark for a field that must
//! be filled in, as Qt's `QFormLayout` rows, GTK's labelled entries and the
//! web's `<label>`, `aria-invalid` and `aria-required`.

use super::*;
use alloc::format;
use alloc::vec::Vec;

/// What a [`Ui::form_field`] says around its control: the label over it,
/// help under it, an error in place of the help, and whether it must be
/// filled in. `ui.form_field("Email", ..)` is the short form of
/// `FormField::new("Email")`.
///
/// ```
/// use glassmere_core::FormField;
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # struct State { email: String }
/// # let state = State { email: "ada".to_owned() };
/// # #[derive(Clone)]
/// # enum Msg { Email(String) }
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
/// let error = (!state.email.contains('@')).then(|| "Enter an email address".to_owned());
/// // `.error(None)` while it is valid, and `.error("message".to_owned())` works too.
/// ui.form_field(
///     FormField::new("Email").required(true).help("Used to sign in").error(error),
///     |ui| { ui.text_input("", &state.email, Msg::Email); },
/// );
/// # }));
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct FormField {
    pub(crate) label: String,
    pub(crate) help: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) required: bool,
}

impl FormField {
    /// A field labelled `label`, with no help or error, that may be left
    /// empty.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    /// A line under the control on what to enter, shown while there is no
    /// error. It is also the control's accessible description.
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into()).filter(|help: &String| !help.is_empty());
        self
    }

    /// What is wrong with the value, or `None` while it is valid. An error
    /// is shown under the control in the theme's `danger` colour in place of
    /// the help, the control is outlined in that colour, and assistive
    /// technology is told the value is invalid and reads the error as the
    /// control's description. An empty error counts as none.
    ///
    /// Glassmere does not decide when a value is wrong: the application
    /// checks it, usually when the field loses focus or the form is
    /// submitted, and passes the result here.
    pub fn error(mut self, error: impl Into<Option<String>>) -> Self {
        self.error = error.into().filter(|error| !error.is_empty());
        self
    }

    /// Whether the field must be filled in. The label gets a `*` and
    /// assistive technology is told it is required. Glassmere does not
    /// check this itself; the application reports an empty required field
    /// with [`FormField::error`].
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }
}

from_text!(FormField);

/// What a form field says about its control, kept on the control's node.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FieldNote {
    /// The field's label, the control's accessible name when it has none.
    pub label: String,
    pub help: Option<String>,
    pub error: Option<String>,
    pub required: bool,
}

impl FieldNote {
    /// What assistive technology reads after the name: the error, else the
    /// help.
    pub(crate) fn description(&self) -> Option<&str> {
        self.error.as_deref().or(self.help.as_deref())
    }
}

impl<M: 'static> Ui<'_, M> {
    /// A form field: `field`'s label, then the control `content` declares,
    /// then the error or the help, one under the other. The first control
    /// inside `content` (a text input or area, a combo box, a date picker, a
    /// check box, switch, radio button or slider) is the field's control: it
    /// is named by the label when it has no name of its own, described by
    /// the error or the help, outlined while there is an error, and reported
    /// as invalid and required as `field` says.
    ///
    /// The label is keyed `$label` and the line under the control `$note`,
    /// so that the content's own widgets keep their place when an error
    /// comes and goes. The control's
    /// [`NodeSnapshot::labelled_by`](crate::NodeSnapshot::labelled_by) is the label.
    #[track_caller]
    pub fn form_field(
        &mut self,
        field: impl Into<FormField>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let field = field.into();
        let theme = self.context.theme();
        let column = Style {
            gap: 4.0,
            ..Style::default()
        };
        let label = if field.required && !field.label.is_empty() {
            format!("{} *", field.label)
        } else {
            field.label.clone()
        };
        let note = field.error.as_ref().map_or_else(
            || field.help.as_ref().map(|help| (help, theme.text_muted)),
            |error| Some((error, theme.danger)),
        );
        self.column(column, |ui| {
            if !label.is_empty() {
                ui.keyed("$label", |ui| ui.label(label));
            }
            let outer = core::mem::replace(&mut ui.host.in_field, true);
            content(ui);
            ui.host.in_field = outer;
            if let Some((text, color)) = note {
                let style = Style {
                    foreground: Some(color),
                    font_size: Some(theme.font_size * 0.85),
                    ..Style::default()
                };
                ui.keyed("$note", |ui| {
                    ui.label(Label::new(text.clone()).style(style));
                });
            }
        });
        let Some(element) = self.declared() else {
            return;
        };
        let note = FieldNote {
            label: field.label,
            help: field.help,
            error: field.error,
            required: field.required,
        };
        for control in element
            .children
            .iter_mut()
            .find_map(field_control)
            .into_iter()
            .flat_map(focusable_parts)
        {
            control.field = Some(Box::new(note.clone()));
        }
    }
}

/// The first control at or under `element` that takes a value, in the order
/// it was declared, and that no form field inside this one has taken. A
/// control's own parts, such as a combo box's popup, are not searched, and
/// neither are popups and popovers.
fn field_control(element: &mut Element) -> Option<&mut Element> {
    if element.field.is_some() || matches!(element.kind, Kind::Popup | Kind::Popover) {
        return None;
    }
    let takes_value = matches!(
        element.kind,
        Kind::TextInput
            | Kind::TextArea
            | Kind::RichEditor
            | Kind::ComboBox
            | Kind::Slider
            | Kind::RangeSlider
            | Kind::Collection
    ) || (element.kind == Kind::Widget
        && matches!(&element.control, Control::Widget(widget)
            if widget.flags().contains(WidgetFlags::TAKES_VALUE)));
    if takes_value {
        return Some(element);
    }
    // A code or rich editor is a group around its find bar or toolbar and
    // the editor itself, which is what the field is about.
    if element.kind == Kind::CodeEditor {
        return element
            .children
            .iter_mut()
            .find(|child| matches!(child.kind, Kind::TextArea | Kind::RichEditor));
    }
    element.children.iter_mut().find_map(field_control)
}

/// The parts of `control` that take focus, which carry the note: both thumbs
/// of a range slider, and the control itself otherwise.
fn focusable_parts(control: &mut Element) -> Vec<&mut Element> {
    if control.kind == Kind::RangeSlider {
        control
            .children
            .iter_mut()
            .filter(|child| child.kind == Kind::Slider)
            .collect()
    } else {
        alloc::vec![control]
    }
}
