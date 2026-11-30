use crate::Key;
use alloc::format;
use alloc::string::String;

/// The key of a [`Shortcut`], without its modifiers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ShortcutKey {
    /// A character key, as a lowercase character: `Shortcut::primary`
    /// lowercases it and hosts report it lowercased.
    Character(char),
    /// A key that has no character of its own, such as an arrow key or `Enter`.
    Named(Key),
}

/// A key with the modifiers held while it is pressed. A command fires only when
/// the modifiers match exactly.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    /// The key pressed.
    pub key: ShortcutKey,
    /// Whether Ctrl is held.
    pub control: bool,
    /// Whether Alt (Option on macOS) is held.
    pub alt: bool,
    /// Whether Shift is held.
    pub shift: bool,
    /// Whether the Super key is held: Command on macOS, the Windows key on
    /// Windows.
    pub super_key: bool,
}
impl Shortcut {
    /// Ctrl on Windows/Linux, Command on macOS.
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
            // The variant names read the way keys are written.
            ShortcutKey::Named(key) => text.push_str(&format!("{key:?}")),
        }
        text
    }
}

/// An action the user can reach by a button, a menu item, a keyboard shortcut
/// or a command palette. Declare it with `Ui::command_button`; one declaration
/// serves all of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    /// Identity for binding overrides, and what a palette returns. Labels are
    /// translated; this is not.
    pub id: String,
    /// What the user reads on the button, menu item or palette entry.
    /// Translated text belongs here, not in `id`.
    pub label: String,
    /// The chord that activates the command, if it has one. The user may rebind
    /// it; see `Ui::command`.
    pub shortcut: Option<Shortcut>,
    /// Whether the command can be activated. A disabled command shows disabled
    /// and its shortcut does nothing. Starts true.
    pub enabled: bool,
    /// Explicit opt-in to intercept shortcuts while a text field is focused.
    pub while_editing: bool,
    /// Fires only while the focus is inside the focus scope, dialog or popover
    /// that declares it. A command without one is the window's.
    pub scoped: bool,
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
        }
    }

    /// Only while the focus is inside the scope that declares it.
    pub fn scoped(mut self) -> Self {
        self.scoped = true;
        self
    }
}
