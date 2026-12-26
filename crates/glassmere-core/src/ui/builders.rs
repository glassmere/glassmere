//! What a widget method takes.
//!
//! Every widget is one method. Its first argument is the plain thing it needs
//! most of the time, and a builder of the same name when it needs more:
//!
//! ```
//! use glassmere_core::{Button, Style};
//! # use glassmere_core::{Context, MonospaceMeasurer};
//! # use glassmere_scene::Size;
//! # let (danger, saving) = (Style::button(), false);
//! # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
//! ui.button("Save");
//! ui.button(Button::new("Save").style(danger).enabled(!saving));
//! # });
//! ```
//!
//! Identity is not here. A widget is identified by where it is declared, and
//! [`Ui::keyed`](crate::Ui::keyed) names one when that is not enough.

use crate::{Style, TextCut};
use alloc::string::String;

/// Text. `ui.label("Ready")` is the short form of `Label::new("Ready")`.
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Label {
    pub(crate) text: String,
    pub(crate) style: Option<Style>,
    pub(crate) selectable: bool,
    pub(crate) cut: TextCut,
    pub(crate) presentational: bool,
}

impl Label {
    /// A label showing `text` in `Style::default()`, not selectable.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: None,
            selectable: false,
            cut: TextCut::End,
            presentational: false,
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

    /// Which end of the line gives way when it does not fit. With
    /// [`TextCut::Start`] the line keeps its end and starts with `…`.
    ///
    /// It says where `TextOverflow::Ellipsis` puts the `…` and nothing else,
    /// so a label that wraps or has `TextOverflow::Clip` ignores it. A screen
    /// reader and a copy of a selection still get the whole text.
    ///
    /// ```
    /// use glassmere_core::{Label, TextCut};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.label(Label::new("/home/ana/projects/app/src/main.rs").cut(TextCut::Start));
    /// # });
    /// ```
    pub fn cut(mut self, cut: TextCut) -> Self {
        self.cut = cut;
        self
    }

    /// Draws and lays the text out as usual and leaves it out of the
    /// accessibility tree, `snapshots` and the test harness's finders: for
    /// text that only repeats what something else already says.
    /// [`Label::selectable`] text takes input, so it is always reported and
    /// this has no effect on it.
    ///
    /// ```
    /// use glassmere_core::Label;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui: &mut glassmere_core::Ui<'_>| {
    /// ui.label(Label::new("***").presentational());
    /// # });
    /// ```
    pub fn presentational(mut self) -> Self {
        self.presentational = true;
        self
    }
}

/// A button. `ui.button("Save")` is the short form of `Button::new("Save")`,
/// and `Button::new("Save").on_click(Msg::Save)` sends a message when it is
/// clicked.
#[derive(Clone, Debug)]
#[must_use]
pub struct Button<M = ()> {
    pub(crate) text: String,
    pub(crate) style: Option<Style>,
    pub(crate) enabled: bool,
    pub(crate) selected: Option<bool>,
    pub(crate) on_click: Option<M>,
    pub(crate) command: Option<crate::Command>,
}

impl<M> Default for Button<M> {
    /// `Button::new("")`: enabled, with no text.
    fn default() -> Self {
        Self::new(String::new())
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
            selected: None,
            on_click: None,
            command: None,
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

    /// Makes this a button that stays on or off, such as one of a few choices,
    /// a filter or a row that can be picked, and says which it is:
    /// assistive technology reads it as pressed or not pressed, and
    /// `NodeSnapshot::selected` has it. The click still only sends its message;
    /// what is selected is the application's to change.
    ///
    /// A selected button in the default style is drawn in the theme's accent.
    /// One with a [`Button::style`] is drawn as that says, so give the selected
    /// one a style that can be told from the others.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::Button;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Show(usize) }
    /// # let shown = 0;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// for (index, name) in ["Day", "Week", "Month"].into_iter().enumerate() {
    ///     ui.keyed(name, |ui| {
    ///         ui.button(
    ///             Button::new(name)
    ///                 .selected(shown == index)
    ///                 .on_click(Msg::Show(index)),
    ///         );
    ///     });
    /// }
    /// # }));
    /// ```
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Makes this the button of `command`, whatever its style: the shortcut of
    /// the command, as the user has bound it (see [`Ui::command`](crate::Ui::command)), and a menu
    /// pick of it, activate the button, which sends the message of
    /// [`Button::on_click`]. [`Ui::command_button`](crate::Ui::command_button) is this with the
    /// default style. A debug build panics if another enabled command in the same
    /// scope has the shortcut; see `Ui::command_button`.
    ///
    /// The command's label becomes the button's text and its accessible name,
    /// replacing the text given to [`Button::new`]. The button is enabled only
    /// when the command is and [`Button::enabled`] says so, whether that is
    /// called before or after this: a disabled command is not enabled by
    /// `enabled(true)`, and `enabled(false)` disables a command that is
    /// enabled. A button with a command and no `on_click` is declared as the
    /// command's button like any other, so it takes the shortcut, and sends
    /// nothing.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::{Button, Command, Shortcut, Style};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Save }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// let save = Command::with_id("save", "Save", Some(Shortcut::primary('s')));
    /// ui.button(Button::new("").command(&save).style(Style::default().padding(4.0)).on_click(Msg::Save));
    /// # }));
    /// ```
    pub fn command(mut self, command: &crate::Command) -> Self {
        self.command = Some(command.clone());
        self
    }
}

/// A link: accent-coloured, underlined text that sends a message like a
/// button. `ui.link("Documentation")` is the short form of
/// `Link::new("Documentation")`, and `Link::new("Documentation")
/// .on_click(Msg::Open)` sends a message when it is clicked. Opening an
/// address is the application's to do in that message.
#[derive(Clone, Debug)]
#[must_use]
pub struct Link<M = ()> {
    pub(crate) text: String,
    pub(crate) style: Option<Style>,
    pub(crate) enabled: bool,
    pub(crate) on_click: Option<M>,
}

impl<M> Default for Link<M> {
    /// `Link::new("")`: enabled, with no text.
    fn default() -> Self {
        Self::new(String::new())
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

/// A single-line text field. `ui.text_input("Name", &name, Msg::Name)` is the
/// short form of `TextInput::new("Name")`; the string it edits stays a separate
/// argument, so the builder can be reused and the borrow ends with the call.
#[derive(Clone, Debug)]
#[must_use]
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
    /// and its button are then a row, which takes the field's key and what
    /// its style says about size, margin, placement, opacity and visibility.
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

    /// Replaces the default style, which is `Style::button()` with a width of
    /// 280, a height of 44 and a padding of 10. Nothing is merged: start from
    /// `Style::button()` and repeat the padding and height to keep that look.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

/// A drop-down. `ui.combo_box("Theme", choice, &items, Msg::Theme)` is the
/// short form of `ComboBox::new("Theme")`.
#[derive(Clone, Debug, Default)]
#[must_use]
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

    /// Replaces the default style, which is `Style::button()` with a width of
    /// 280, a height of 44 and a padding of 10. Nothing is merged: start from
    /// `Style::button()` and repeat the padding and height to keep that look.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

/// A button that drops a menu down. `ui.command_menu("Menu", &menu)` is the
/// short form of `ui.command_menu_with(MenuButton::new("Menu"), &menu)`, and
/// `ui.menu` and `ui.menu_with` are the same for a list of items.
///
/// ```
/// use glassmere_core::{Length, Menu, MenuButton, Style};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # let menu = Menu::default();
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// // As wide as its label, like a button, over a popup 220 px wide.
/// let button = MenuButton::new("Menu")
///     .style(Style::button())
///     .popup_width(Length::Px(220.0));
/// ui.command_menu_with(button, &menu);
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct MenuButton {
    pub(crate) label: String,
    pub(crate) style: Option<Style>,
    pub(crate) popup_width: Option<crate::Length>,
}

impl MenuButton {
    /// A menu button showing `label` and a `▾`. The label is also its
    /// accessible name.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
            popup_width: None,
        }
    }

    /// Replaces the default style, which is `Style::button()` with a width of
    /// 220, a height of 44 and a padding of 10. Nothing is merged:
    /// `Style::button()` alone makes the button as wide as its label.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// The width of the popup and of the submenus that open beside it. By
    /// default the popup is as wide as the button, which suits the default
    /// 220 px; give a button that fits its label a popup width that fits the
    /// menu's items.
    pub fn popup_width(mut self, width: crate::Length) -> Self {
        self.popup_width = Some(width);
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

pub(crate) use from_text;

from_text!(Label);
from_text!(Button<M>);
from_text!(TextInput<M>);
from_text!(ComboBox);
from_text!(Link<M>);
from_text!(MenuButton);

/// The title bar of a window that draws its own: the window's title, an
/// optional menu, and the buttons that minimize, maximize and close it.
/// Place it first in the view, with [`Ui::app_bar`](crate::Ui::app_bar); what
/// comes after it is the body. A window with the system's title bar has that
/// turned off for as long as an app bar is placed.
///
/// ```
/// use glassmere_core::{AppBar, Menu};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # let (menu, other) = (Menu::default(), Menu::default());
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// ui.app_bar(AppBar::new().menu(menu));
/// ui.menu_bar(&other); // a second bar, in the body
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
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
