//! What a widget method takes.
//!
//! Every widget is one method. Its first argument is the plain thing it needs
//! most of the time, and a builder of the same name when it needs more:
//!
//! ```ignore
//! ui.button("Save");
//! ui.button(Button::new("Save").style(danger).enabled(!saving));
//! ```
//!
//! Identity is not here. A widget is identified by where it is declared, and
//! [`Ui::keyed`](crate::Ui::keyed) names one when that is not enough.

use crate::{Date, DateStyle, Style, Weekday};
use alloc::string::String;

/// Text. `ui.label("Ready")` is the short form of `Label::new("Ready")`.
#[derive(Clone, Debug, Default)]
pub struct Label {
    pub(crate) text: String,
    pub(crate) style: Option<Style>,
    pub(crate) selectable: bool,
}

impl Label {
    /// A label showing `text` in `Style::default()`, not selectable.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: None,
            selectable: false,
        }
    }

    /// Replaces the default style, which is `Style::default()`.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// Lets the text be selected and copied, but never edited: by dragging
    /// across it, by a double click (a word) or a triple click (a paragraph),
    /// or with the keyboard once Tab has brought focus to it (Shift and the
    /// arrow keys, Shift and Up or Down to move by line, Home and End,
    /// Ctrl/Cmd + A, then Ctrl/Cmd + C). It draws no border and no
    /// background.
    pub fn selectable(mut self) -> Self {
        self.selectable = true;
        self
    }
}

/// A button. `ui.button("Save")` is the short form of `Button::new("Save")`,
/// and `Button::new("Save").on_click(Msg::Save)` sends a message when it is
/// clicked.
#[derive(Clone, Debug)]
pub struct Button<M = ()> {
    pub(crate) text: String,
    pub(crate) style: Option<Style>,
    pub(crate) enabled: bool,
    pub(crate) on_click: Option<M>,
}

impl<M> Default for Button<M> {
    fn default() -> Self {
        Self {
            text: String::new(),
            style: None,
            enabled: false,
            on_click: None,
        }
    }
}

impl<M> Button<M> {
    /// An enabled button showing `text`, which is also its accessible name. It
    /// sends nothing until [`Button::on_click`] gives it a message.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: None,
            enabled: true,
            on_click: None,
        }
    }

    /// The message a click sends: by pointer, keyboard, touch or assistive
    /// technology alike.
    pub fn on_click(mut self, message: M) -> Self {
        self.on_click = Some(message);
        self
    }

    /// Replaces the default style, which is `Style::button()`.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// Greys the button out and stops it answering. `Ui::enabled` does the
    /// same to everything declared in it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// A link: accent-coloured, underlined text that sends a message like a
/// button. `ui.link("Documentation")` is the short form of
/// `Link::new("Documentation")`, and `Link::new("Documentation")
/// .on_click(Msg::Open)` sends a message when it is clicked. Opening an
/// address is the application's to do in that message.
#[derive(Clone, Debug)]
pub struct Link<M = ()> {
    pub(crate) text: String,
    pub(crate) style: Option<Style>,
    pub(crate) enabled: bool,
    pub(crate) on_click: Option<M>,
}

impl<M> Default for Link<M> {
    fn default() -> Self {
        Self {
            text: String::new(),
            style: None,
            enabled: false,
            on_click: None,
        }
    }
}

impl<M> Link<M> {
    /// An enabled link showing `text`, which is also its accessible name. It
    /// sends nothing until [`Link::on_click`] gives it a message.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: None,
            enabled: true,
            on_click: None,
        }
    }

    /// The message a click sends: by pointer, keyboard, touch or assistive
    /// technology alike. Enter activates a focused link; Space does not.
    pub fn on_click(mut self, message: M) -> Self {
        self.on_click = Some(message);
        self
    }

    /// Replaces the default style, which has a little padding and no
    /// background. A foreground in the style replaces the accent, and the
    /// text stays on one line whatever the style's wrapping says.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// Greys the link out and stops it answering. `Ui::enabled` does the
    /// same to everything declared in it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// A slider with two thumbs. `ui.range_slider("Price", low..=high, range,
/// step, Msg::Price)` is the short form of `RangeSlider::new("Price")`; the
/// label is written above the track, and names each thumb as "Price minimum"
/// and "Price maximum".
#[derive(Clone, Debug, Default)]
pub struct RangeSlider {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
}

impl RangeSlider {
    /// A range slider. The label is written above the track and names the two
    /// thumbs.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is 280 by 64 pixels, narrower in a
    /// narrower box, with the caption in its padding. The thumbs fill the
    /// box, so give it a size.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

/// A single-line text field. `ui.text_input("Name", &mut name)` is the short
/// form of `TextInput::new("Name")`; the string it edits stays a separate
/// argument, so the builder can be reused and the borrow ends with the call.
#[derive(Clone, Debug)]
pub struct TextInput<M = ()> {
    pub(crate) label: String,
    pub(crate) placeholder: String,
    pub(crate) style: Option<Style>,
    pub(crate) on_submit: Option<M>,
    pub(crate) password: bool,
    pub(crate) reveal: bool,
}

impl<M> Default for TextInput<M> {
    fn default() -> Self {
        Self::new("")
    }
}

impl<M> TextInput<M> {
    /// The label is what a screen reader announces, not what is drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            placeholder: String::new(),
            style: None,
            on_submit: None,
            password: false,
            reveal: false,
        }
    }

    /// A password field: it draws a bullet for each character, will not copy
    /// or cut, and tells assistive technology it holds a password, which
    /// then reads neither the text nor where its words are.
    pub fn password(mut self) -> Self {
        self.password = true;
        self
    }

    /// A password field with a button beside it that shows the text and
    /// hides it again. While the text is shown the field behaves as a plain
    /// one: it can be copied, and assistive technology reads it. The field
    /// and its button are then a row, which takes the field's key and width.
    pub fn password_with_reveal(mut self) -> Self {
        self.password = true;
        self.reveal = true;
        self
    }

    /// The message Enter sends.
    pub fn on_submit(mut self, message: M) -> Self {
        self.on_submit = Some(message);
        self
    }

    /// Greyed text shown while the field is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Replaces the default style, which is a field-sized `Style::button()`.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

/// A drop-down. `ui.combo_box("Theme", &mut choice, &items)` is the short form
/// of `ComboBox::new("Theme")`.
#[derive(Clone, Debug, Default)]
pub struct ComboBox {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
}

impl ComboBox {
    /// A drop-down. The label names it for a screen reader; the field itself
    /// shows the selected item.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is a field-sized `Style::button()`.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

/// A progress bar. `ui.progress("Upload", Some(0.4))` is the short form of
/// `Progress::new("Upload")`; the label is what a screen reader announces, and
/// is not drawn.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
}

impl Progress {
    /// A progress bar. The label is what a screen reader announces, and is not
    /// drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is a bar 280 wide and 8 high. The
    /// style's background is the track, its foreground is the filled part,
    /// and its radius rounds both ends.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

/// A busy indicator for work that cannot say how far it is, drawn as dots
/// that turn. `ui.spinner("Loading")` is the short form of
/// `Spinner::new("Loading")`; the label is what a screen reader announces,
/// and is not drawn.
#[derive(Clone, Debug, Default)]
pub struct Spinner {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
}

impl Spinner {
    /// A spinner. The label is what a screen reader announces, and is not
    /// drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is 24 square. The smaller side is
    /// the diameter, and the foreground colors the dots.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

/// An on/off switch. `ui.switch("Wi-Fi", on, Msg::Wifi)` is the short form of
/// `Switch::new("Wi-Fi")`; the label is written beside the switch and is its
/// accessible name.
#[derive(Clone, Debug, Default)]
pub struct Switch {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
}

impl Switch {
    /// A switch. The label is written beside it and is its accessible name.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is a button's padding with a short
    /// transition that moves the thumb. The label stays on one line whatever
    /// the style's wrapping says.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

/// A check box. `ui.checkbox("Notify me", on, Msg::Notify)` is the short form
/// of [`Ui::checkbox_with`](crate::Ui::checkbox_with) with `Checkbox::new("Notify me")`; the label is
/// written beside the box and is its accessible name.
#[derive(Clone, Debug, Default)]
pub struct Checkbox {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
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

/// One of a set of choices. `ui.radio("Quiet", mode, 0, Msg::Mode)` is the
/// short form of [`Ui::radio_with`](crate::Ui::radio_with) with `Radio::new("Quiet")`.
#[derive(Clone, Debug, Default)]
pub struct Radio {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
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

/// How the tabs of [`Ui::tabs_styled`](crate::Ui::tabs_styled) look: the style of every tab, and the
/// style of the selected one in its place. The default tabs give the selected
/// one a surface behind it and the others a hover; a style of your own brings
/// whatever it needs, such as an underline for the selected tab, in `active`
/// and states in `tab`.
#[derive(Clone, Debug, Default)]
pub struct TabStyle {
    /// The style of every tab.
    pub tab: Style,
    /// The style of the selected tab, in place of `tab`.
    pub active: Style,
}

impl TabStyle {
    /// A tab style from the style of every tab and the style of the selected
    /// one.
    pub fn new(tab: Style, active: Style) -> Self {
        Self { tab, active }
    }
}

/// A section that its header opens and closes. `ui.collapsible("Advanced",
/// open, Msg::Advanced, |ui| ..)` is the short form of
/// `Collapsible::new("Advanced")`; the label is written in the header and is
/// its accessible name.
#[derive(Clone, Debug, Default)]
pub struct Collapsible {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
}

impl Collapsible {
    /// A collapsible section. The label is written in the header and is its
    /// accessible name.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style of the header, which is a padded row with
    /// no background of its own. The header's label stays on one line
    /// whatever the style's wrapping says; the content is styled by what the
    /// application declares in it.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

/// A month to pick a day from. `ui.calendar("Departure", selected, Msg::Pick)`
/// is the short form of `Calendar::new("Departure")`.
#[derive(Clone, Debug, Default)]
pub struct Calendar {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
    pub(crate) min: Option<Date>,
    pub(crate) max: Option<Date>,
    pub(crate) first_weekday: Option<Weekday>,
    pub(crate) today: Option<Date>,
}

impl Calendar {
    /// The label is what a screen reader announces, not what is drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    /// Replaces the default style, which pads the calendar by 8 pixels.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// The earliest day that can be picked; earlier days are disabled.
    pub fn min(mut self, min: Date) -> Self {
        self.min = Some(min);
        self
    }

    /// The latest day that can be picked; later days are disabled.
    pub fn max(mut self, max: Date) -> Self {
        self.max = Some(max);
        self
    }

    /// The weekday each row starts with; Monday by default.
    pub fn first_weekday(mut self, weekday: Weekday) -> Self {
        self.first_weekday = Some(weekday);
        self
    }

    /// Today, which the application tells because the framework has no
    /// clock. Its day is marked with a dot, and a calendar with no selection
    /// shows its month first.
    pub fn today(mut self, today: Date) -> Self {
        self.today = Some(today);
        self
    }
}

/// A field that shows a date and opens a calendar to pick another.
/// `ui.date_picker("Departure", value, Msg::Departure)` is the short form of
/// `DatePicker::new("Departure")`.
#[derive(Clone, Debug, Default)]
pub struct DatePicker {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
    pub(crate) min: Option<Date>,
    pub(crate) max: Option<Date>,
    pub(crate) first_weekday: Option<Weekday>,
    pub(crate) today: Option<Date>,
    pub(crate) date_style: DateStyle,
    pub(crate) placeholder: String,
}

impl DatePicker {
    /// The label is what a screen reader announces, not what is drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    /// Replaces the default style, which is a field-sized `Style::button()`.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// The earliest day that can be picked; earlier days are disabled.
    pub fn min(mut self, min: Date) -> Self {
        self.min = Some(min);
        self
    }

    /// The latest day that can be picked; later days are disabled.
    pub fn max(mut self, max: Date) -> Self {
        self.max = Some(max);
        self
    }

    /// The weekday each row of the calendar starts with; Monday by default.
    pub fn first_weekday(mut self, weekday: Weekday) -> Self {
        self.first_weekday = Some(weekday);
        self
    }

    /// Today, which the application tells because the framework has no
    /// clock. Its day is marked in the calendar with a dot, and a calendar
    /// opened with no date shows its month first.
    pub fn today(mut self, today: Date) -> Self {
        self.today = Some(today);
        self
    }

    /// How the field writes its date; `Medium` by default.
    pub fn date_style(mut self, style: DateStyle) -> Self {
        self.date_style = style;
        self
    }

    /// Greyed text shown while there is no date.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }
}

/// `impl From<&str>` and `impl From<String>` for a builder whose first field
/// is its text, so `ui.button("Save")` and `ui.button(Button::new("Save"))`
/// are the same call.
macro_rules! from_text {
    ($type:ident $(<$message:ident>)?) => {
        impl$(<$message>)? From<&str> for $type$(<$message>)? {
            fn from(text: &str) -> Self {
                Self::new(text)
            }
        }

        impl$(<$message>)? From<String> for $type$(<$message>)? {
            fn from(text: String) -> Self {
                Self::new(text)
            }
        }

        impl$(<$message>)? From<&String> for $type$(<$message>)? {
            fn from(text: &String) -> Self {
                Self::new(text.as_str())
            }
        }

        impl$(<$message>)? From<alloc::borrow::Cow<'_, str>> for $type$(<$message>)? {
            fn from(text: alloc::borrow::Cow<'_, str>) -> Self {
                Self::new(text.into_owned())
            }
        }
    };
}

from_text!(Label);
from_text!(Button<M>);
from_text!(TextInput<M>);
from_text!(ComboBox);
from_text!(Progress);
from_text!(Spinner);
from_text!(Switch);
from_text!(Checkbox);
from_text!(Radio);
from_text!(Collapsible);
from_text!(RangeSlider);
from_text!(Link<M>);
from_text!(Calendar);
from_text!(DatePicker);

/// The title bar of a window that draws its own: the window's title, an
/// optional menu, and the buttons that minimize, maximize and close it.
/// Place it first in the view, with [`Ui::app_bar`](crate::Ui::app_bar); what
/// comes after it is the body. A window with the system's title bar has that
/// turned off for as long as an app bar is placed.
///
/// ```ignore
/// ui.app_bar(AppBar::new().menu(menu));
/// ui.menu_bar(&other); // a second bar, in the body
/// ```
#[derive(Clone, Debug, Default)]
pub struct AppBar {
    pub(crate) title: Option<String>,
    pub(crate) menu: Option<crate::Menu>,
}

impl AppBar {
    /// An app bar with the window's title and no menu.
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows this instead of the window's title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Draws `menu` as flat headings in the bar, after the title. Declare the
    /// same menu with `Ui::set_menu` where the platform has a menu of its own
    /// for it: the window's own menu bar on Windows is left out then, since
    /// the menu is already drawn here.
    pub fn menu(mut self, menu: crate::Menu) -> Self {
        self.menu = Some(menu);
        self
    }
}
