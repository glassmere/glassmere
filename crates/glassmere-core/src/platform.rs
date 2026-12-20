//! What a window asks the desktop for: a file dialog, a notification, a menu
//! bar and a tray icon.
//!
//! The framework says what is asked for and what comes back; a host does it
//! with the platform's own dialogs and menus. Nothing here draws anything,
//! and a host that cannot do one of them does not.

use crate::Command;
use alloc::string::String;
use alloc::vec::Vec;
use glassmere_scene::Image;
#[cfg(feature = "std")]
use std::path::PathBuf;

/// What a file dialog is for.
#[cfg(feature = "std")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum FileKind {
    /// Pick one file. This is the default.
    #[default]
    Open,
    /// Several at once.
    OpenMany,
    /// Choose a file to save to, with a save dialog.
    Save,
    /// Pick a folder rather than a file.
    Directory,
}

/// A file dialog to put up after the batch. The answer arrives as the message
/// [`crate::Effects::choose_files`] was given, in a later batch, because a
/// dialog is modal and `update` cannot wait inside itself.
#[cfg(feature = "std")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct FileRequest {
    /// Which dialog to show: open one file, open several, save, or pick a
    /// directory.
    pub kind: FileKind,
    /// The dialog's window title.
    pub title: String,
    /// A name and the extensions it covers, such as
    /// `("Images", ["png", "jpg"])`. The winit host hands each pair to the
    /// platform dialog as it is.
    pub filters: Vec<(String, Vec<String>)>,
    /// Where it opens. The platform decides when this is `None`.
    pub directory: Option<PathBuf>,
    /// The name a save dialog starts with.
    pub file_name: Option<String>,
}

#[cfg(feature = "std")]
impl FileRequest {
    /// A request to open one file, with the given dialog title.
    pub fn open(title: impl Into<String>) -> Self {
        Self {
            kind: FileKind::Open,
            title: title.into(),
            ..Self::default()
        }
    }

    /// A request to open one or more files, with the given dialog title.
    pub fn open_many(title: impl Into<String>) -> Self {
        Self {
            kind: FileKind::OpenMany,
            title: title.into(),
            ..Self::default()
        }
    }

    /// A request for a save dialog with the given title.
    pub fn save(title: impl Into<String>) -> Self {
        Self {
            kind: FileKind::Save,
            title: title.into(),
            ..Self::default()
        }
    }

    /// A request to pick a folder, with the given dialog title.
    pub fn directory(title: impl Into<String>) -> Self {
        Self {
            kind: FileKind::Directory,
            title: title.into(),
            ..Self::default()
        }
    }

    /// Adds a file filter named `name` (such as `"Images"`) that covers
    /// `extensions` (such as `["png", "jpg"]`). Call it again for each
    /// additional filter.
    pub fn with_filter(
        mut self,
        name: impl Into<String>,
        extensions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.filters.push((
            name.into(),
            extensions.into_iter().map(Into::into).collect(),
        ));
        self
    }

    /// Sets the folder the dialog opens in, instead of the platform's choice.
    pub fn in_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = Some(directory.into());
        self
    }

    /// Sets the file name a save dialog starts with.
    pub fn named(mut self, file_name: impl Into<String>) -> Self {
        self.file_name = Some(file_name.into());
        self
    }
}

/// A message for the desktop's own notification area. Clicking one is the
/// platform's business; nothing comes back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct Notification {
    /// The title of the notification.
    pub title: String,
    /// The body text of the notification.
    pub body: String,
    /// Asks the platform to show it more insistently. See
    /// [`Notification::urgent`] for what the winit host does with it.
    pub urgent: bool,
}

impl Notification {
    /// A notification with the given `title` and `body` that is not urgent.
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            urgent: false,
        }
    }

    /// Marks the notification as urgent. The winit host asks the platform for
    /// critical urgency on every system except macOS, where it does not pass
    /// an urgency at all, so it makes no difference there.
    pub fn urgent(mut self) -> Self {
        self.urgent = true;
        self
    }
}

/// One line of a native menu. A command carries its own label, shortcut and
/// enabled state, and choosing it sends `Event::Command` with its id, so a
/// menu item and a button do the same thing by the same route.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum MenuEntry {
    /// A command that can be chosen. Choosing it sends `Event::Command` with
    /// the command's id; the item is disabled when the command is. While a
    /// modal dialog is open it does nothing unless the dialog declares the
    /// command.
    Command(Command),
    /// A rule between groups of items; it cannot be chosen.
    Separator,
    /// A nested menu opened from an item with the given label.
    Submenu {
        /// The text of the item that opens the submenu.
        label: String,
        /// The items inside the submenu, in order.
        entries: Vec<MenuEntry>,
    },
}

impl MenuEntry {
    /// A submenu entry labelled `label` that holds `entries`.
    pub fn submenu(label: impl Into<String>, entries: impl IntoIterator<Item = MenuEntry>) -> Self {
        Self::Submenu {
            label: label.into(),
            entries: entries.into_iter().collect(),
        }
    }
}

/// One level of a menu as the items of a popup: a command with its
/// shortcut, a rule for a separator, and a submenu by its label, enabled
/// while anything in it is.
pub(crate) fn level_items(entries: &[MenuEntry]) -> Vec<crate::MenuItem> {
    fn any_enabled(entries: &[MenuEntry]) -> bool {
        entries.iter().any(|entry| match entry {
            MenuEntry::Command(command) => command.enabled,
            MenuEntry::Separator => false,
            MenuEntry::Submenu { entries, .. } => any_enabled(entries),
        })
    }
    entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Command(command) => crate::MenuItem::command(command),
            MenuEntry::Separator => crate::MenuItem::separator(),
            MenuEntry::Submenu { label, entries } => crate::MenuItem {
                enabled: any_enabled(entries),
                ..crate::MenuItem::new(label.clone())
            },
        })
        .collect()
}

/// The command at the end of a way down through submenus, when it can be
/// chosen.
pub(crate) fn command_at<'a>(mut entries: &'a [MenuEntry], path: &[usize]) -> Option<&'a Command> {
    let (last, down) = path.split_last()?;
    for index in down {
        let MenuEntry::Submenu { entries: inner, .. } = entries.get(*index)? else {
            return None;
        };
        entries = inner;
    }
    match entries.get(*last)? {
        MenuEntry::Command(command) if command.enabled => Some(command),
        _ => None,
    }
}

/// A native menu: the window's menu bar at the top level, or the menu a tray
/// icon opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menu {
    /// The top-level entries, in order. A menu bar drawn by `Ui::menu_bar`
    /// shows each [`MenuEntry::Submenu`] among them as a heading and skips the
    /// other kinds of entry.
    pub entries: Vec<MenuEntry>,
}

impl Menu {
    /// A menu holding `entries`, in order.
    pub fn new(entries: impl IntoIterator<Item = MenuEntry>) -> Self {
        Self {
            entries: entries.into_iter().collect(),
        }
    }

    /// Whether the menu has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// An icon in the desktop's notification area, with the menu it opens.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct Tray {
    /// The tooltip text the winit host gives the platform's tray icon.
    pub tooltip: String,
    /// The icon image. It must be a raster image: the winit host gives its
    /// pixels (the first frame, for an animated image) to the platform at the
    /// image's own size, and a vector image shows no icon.
    pub icon: Option<Image>,
    /// The menu the icon opens. It is empty by default.
    pub menu: Menu,
}

impl Tray {
    /// A tray icon with the given tooltip, no icon image and an empty menu.
    pub fn new(tooltip: impl Into<String>) -> Self {
        Self {
            tooltip: tooltip.into(),
            ..Self::default()
        }
    }

    /// Sets the image shown in the notification area.
    pub fn with_icon(mut self, icon: Image) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Sets the menu the icon opens.
    pub fn with_menu(mut self, menu: Menu) -> Self {
        self.menu = menu;
        self
    }
}

/// Whether two declared trays show the same: the icon by its pixels rather
/// than by identity, so a view that makes its icon again on every run does
/// not have the platform's icon taken down and put up each time.
pub(crate) fn same_tray(a: Option<&Tray>, b: Option<&Tray>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let icons = match (&a.icon, &b.icon) {
                (Some(x), Some(y)) => x == y || x.pixels().is_some_and(|p| y.pixels() == Some(p)),
                (x, y) => x == y,
            };
            icons && a.tooltip == b.tooltip && a.menu == b.menu
        }
        (a, b) => a.is_none() && b.is_none(),
    }
}
