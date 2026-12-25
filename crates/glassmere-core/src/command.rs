//! Commands and their keyboard shortcuts: one action reachable from a button,
//! a menu item, a shortcut and the command palette.
use crate::Key;
use alloc::format;
use alloc::string::String;
use core::fmt;

/// The key of a [`Shortcut`], without its modifiers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ShortcutKey {
    /// A character key. A shortcut matches only when it is equal, so the
    /// character has to be as the host reports it: `Shortcut::primary` and
    /// the winit host both lowercase it with `to_ascii_lowercase`.
    Character(char),
    /// A key the host reports by name, such as an arrow key or `Enter`.
    Named(Key),
}

/// A key with the modifiers held while it is pressed. A command's shortcut
/// activates it only when the key and all four modifiers are equal to the ones
/// pressed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    /// The key pressed.
    pub key: ShortcutKey,
    /// Whether Ctrl is held.
    pub control: bool,
    /// Whether Alt is held.
    pub alt: bool,
    /// Whether Shift is held.
    pub shift: bool,
    /// Whether the super modifier is held, which the winit host takes from
    /// winit's `super_key`: the Windows key, or Command on a Mac.
    pub super_key: bool,
}
impl Shortcut {
    /// Ctrl on Windows/Linux, Command on macOS.
    #[must_use]
    pub fn primary(character: char) -> Self {
        Self {
            key: ShortcutKey::Character(character.to_ascii_lowercase()),
            control: !cfg!(target_os = "macos"),
            alt: false,
            shift: false,
            super_key: cfg!(target_os = "macos"),
        }
    }

    /// How a menu writes it: `Ctrl+Shift+S`.
    #[must_use]
    pub fn describe(&self) -> String {
        let mut text = String::new();
        for (held, name) in [
            (self.control, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (
                self.super_key,
                if cfg!(target_os = "macos") {
                    "Cmd"
                } else {
                    "Super"
                },
            ),
        ] {
            if held {
                text.push_str(name);
                text.push('+');
            }
        }
        match &self.key {
            ShortcutKey::Character(character) => {
                text.extend(character.to_uppercase());
            }
            // A function key reads as its keycap does.
            ShortcutKey::Named(Key::F(number)) => text.push_str(&format!("F{number}")),
            // The variant names read the way keys are written.
            ShortcutKey::Named(key) => text.push_str(&format!("{key:?}")),
        }
        text
    }
}

/// Written as [`Shortcut::describe`] does: `Ctrl+Shift+S`, `Alt+F5`.
impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.describe())
    }
}

/// An action the user can reach by a button, a menu item or a keyboard
/// shortcut, and that a command palette lists. Declare it with
/// `Ui::command_button` or `Button::command`: its shortcut and a menu pick of it activate that
/// button, and a palette reports the index of the command picked.
///
/// Build one with [`Command::new`] or [`Command::with_id`], or as a literal
/// that ends with `..Command::default()`, so that a later release can add a
/// field without breaking it.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Command {
    /// Identity for binding overrides (`Effects::set_binding`) and for
    /// `Event::Command`, which a menu pick sends. Labels are translated; this
    /// is not.
    pub id: String,
    /// What the user reads on the button, menu item or palette entry.
    /// Translated text belongs here, not in `id`.
    pub label: String,
    /// The chord that activates the command, if it has one. A binding set with
    /// `Effects::set_binding` replaces it; see `Ui::command`.
    pub shortcut: Option<Shortcut>,
    /// Whether the command can be activated. A disabled command shows disabled
    /// and its shortcut does nothing. Starts true.
    pub enabled: bool,
    /// Explicit opt-in to intercept shortcuts while a text field is focused.
    pub while_editing: bool,
    /// Fires only while the focus is inside the focus scope, dialog or popover
    /// that declares it. A command without one is the window's, and does not
    /// fire while a modal dialog is open: declare a command that is to work
    /// in the dialog inside it.
    pub scoped: bool,
    /// The picture beside it in a menu. A native menu shows it too when it is
    /// a raster image kept in its own colours (`ImageTint::None`) and the
    /// command is not a check item. `None` unless set.
    pub icon: Option<crate::Icon>,
    /// Whether it is a toggle, such as "Show sidebar", and whether it is on:
    /// a menu shows a check mark for `Some(true)`, a native menu makes it a
    /// check item, and a button of it is on, as with
    /// [`Button::selected`](crate::Button::selected). `None`, the default, is
    /// an ordinary command.
    pub checked: Option<bool>,
}
impl Default for Command {
    /// An enabled command with an empty id and label and no shortcut, not
    /// scoped and not intercepting shortcuts while a text field is focused.
    /// Give it an `id` and a `label` before declaring it.
    fn default() -> Self {
        Self::with_id("", "", None)
    }
}

impl Command {
    /// The label is the identity as well; use `with_id` where labels are
    /// translated or where two commands share a label.
    pub fn new(label: impl Into<String>, shortcut: Option<Shortcut>) -> Self {
        let label = label.into();
        Self::with_id(label.clone(), label, shortcut)
    }

    /// A command with an `id` of its own, apart from its label. It starts
    /// enabled, not scoped and not intercepting shortcuts while a text field is
    /// focused.
    pub fn with_id(
        id: impl Into<String>,
        label: impl Into<String>,
        shortcut: Option<Shortcut>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shortcut,
            enabled: true,
            while_editing: false,
            scoped: false,
            icon: None,
            checked: None,
        }
    }

    /// Sets [`Command::shortcut`].
    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// Sets [`Command::enabled`].
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Sets [`Command::while_editing`]: the shortcut works while a text field
    /// has the keyboard.
    pub fn while_editing(mut self) -> Self {
        self.while_editing = true;
        self
    }

    /// Only while the focus is inside the scope that declares it.
    pub fn scoped(mut self) -> Self {
        self.scoped = true;
        self
    }

    /// Sets the picture shown beside it in menus.
    pub fn icon(mut self, icon: crate::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Makes it a toggle that is on or off; see [`Command::checked`].
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }
}
