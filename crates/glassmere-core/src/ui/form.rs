//! Form fields: a control with its label, a line of help under it, a
//! validation error in place of the help, and a mark for a field that must
//! be filled in, as Qt's `QFormLayout` rows, GTK's labelled entries and the
//! web's `<label>`, `aria-invalid` and `aria-required`.

use super::*;
use alloc::format;

/// What a [`Ui::form_field`] says around its control: the label over it,
/// help under it, an error in place of the help, and whether it must be
/// filled in. `ui.form_field("Email", ..)` is the short form of
/// `FormField::new("Email")`.
///
/// ```ignore
/// let error = (!state.email.contains('@')).then(|| "Enter an email address".to_owned());
/// ui.form_field(
///     FormField::new("Email").required(true).help("Used to sign in").error(error),
///     |ui| { ui.text_input("", &state.email, Msg::Email); },
/// );
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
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
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error
            .map(Into::into)
            .filter(|error: &String| !error.is_empty());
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

impl<'a, M: 'static> Ui<'a, M> {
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
    /// comes and goes.
    #[track_caller]
    pub fn form_field(
        &mut self,
        field: impl Into<FormField>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let field = field.into();
        let theme = self.theme().clone();
        let column = Style {
            gap: 4.0,
            ..Style::default()
        };
        let label = if field.required {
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
            content(ui);
            if let Some((text, color)) = note {
                let style = Style {
                    foreground: Some(color),
                    font_size: Some(13.0),
                    ..Style::default()
                };
                ui.keyed("$note", |ui| {
                    ui.label(Label::new(text.clone()).style(style))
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
        if let Some(control) = element.children.iter_mut().find_map(field_control) {
            control.field = Some(Box::new(note));
        }
    }
}

/// The first control at or under `element` that takes a value, in the order
/// it was declared. A control's own parts, such as a combo box's popup, are
/// not searched.
fn field_control(element: &mut Element) -> Option<&mut Element> {
    let takes_value = matches!(
        element.kind,
        Kind::TextInput
            | Kind::TextArea
            | Kind::CodeEditor
            | Kind::RichEditor
            | Kind::ComboBox
            | Kind::Checkbox
            | Kind::Switch
            | Kind::Radio
            | Kind::Slider
            | Kind::RangeSlider
            | Kind::Calendar
            | Kind::Collection
    );
    if takes_value {
        return Some(element);
    }
    element.children.iter_mut().find_map(field_control)
}
