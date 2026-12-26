//! Options for focus scopes and dialogs, and what a scope remembers about
//! focus between frames.
use crate::{Length, NodeId, Style};
use alloc::string::String;
use alloc::vec::Vec;

/// Focus behavior of a `Ui::focus_scope` group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FocusScope {
    /// Tab and Shift+Tab cycle inside the scope while it holds focus.
    pub trap: bool,
    /// When the scope disappears, focus returns to the node focused before it.
    pub restore: bool,
    /// Arrow keys move focus geometrically between focusables in the scope,
    /// except from controls that use arrows themselves. Page Up and Page Down
    /// move it about a page of the scroll view around the scope, and Home and
    /// End to the first and the last focusable; a page key with nowhere to
    /// go scrolls the view instead, as it does outside the scope.
    pub arrows: bool,
    /// When the scope appears, focus moves to its first focusable control.
    pub autofocus: bool,
    /// Keys that move between the fields of a form, independent of `arrows`.
    /// A field is what is filled in: a single-line text field (also a
    /// password, number, autocomplete, time or date field), a combo box, a
    /// date picker, a check box and a switch.
    ///
    /// Enter in a single-line text field moves to the next field of the scope
    /// in Tab order, and Shift+Enter to the previous one. A field with an
    /// `on_submit` message keeps Enter, and so does the last field (the first,
    /// for Shift+Enter). Up and Down move to the nearest field above or below;
    /// Left and Right stay with the caret. A number field keeps Up and Down,
    /// which step it, and an autocomplete field keeps Down, which opens its
    /// list. A combo box, date picker, check box and switch keep all their
    /// keys, as does a text area, an open list or popup, and an input method
    /// that is composing. A held Enter moves or submits once.
    ///
    /// Leaving a field this way is like leaving it with Tab: a number or date
    /// field commits what was typed. Disabled and hidden fields are skipped,
    /// the nearest enclosing scope that has `fields` decides, and a dialog,
    /// popover or trapping scope inside it is not left.
    pub fields: bool,
}

/// Presentation of a `Ui::dialog`. Modal dialogs paint a scrim, block pointer
/// and wheel input to content behind them, trap Tab and keep the commands and
/// shortcuts declared outside them from firing; non-modal dialogs float over
/// content, and only their panel takes the pointer.
///
/// Build it with [`DialogOptions::new`] or [`DialogOptions::bare`] and the
/// methods, or with `..Default::default()`.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct DialogOptions {
    /// Heading shown at the top of the panel, in bold text with a font size of
    /// 20 logical pixels. An empty title shows no heading.
    pub title: String,
    /// Whether the dialog is modal: it paints a scrim, shields the content
    /// behind it from the pointer, the wheel and assistive technology, traps
    /// Tab, and keeps the commands beneath it from running: while it is the
    /// topmost modal dialog, a shortcut or a menu pick (`Event::Command`)
    /// reaches only a command declared inside it or in a layer stacked above
    /// it, such as a menu or popover opened from it or a dialog declared
    /// inside it or after it, so a command meant to work in the dialog is
    /// declared there. A menu already open behind it takes none. A title bar
    /// that the view draws goes on moving, minimizing, maximizing and closing
    /// the window, as the system's does. `false` paints no scrim and leaves the
    /// content outside the panel to the pointer, the wheel, Tab and the
    /// commands; the panel still takes the pointer over what it covers.
    pub modal: bool,
    /// Whether Escape and, for a modal dialog, a click on the scrim ask for the
    /// dialog to be closed: `Ui::dialog` sends `on_open(false)`. Escape reaches
    /// a dialog that is not modal only while focus is inside it.
    pub dismissible: bool,
    /// Width of the panel, which replaces the `width` of [`style`](Self::style).
    /// [`DialogOptions::new`] sets 420 logical pixels. Unless the style sets a
    /// `max_width`, the panel is no wider than the window less 12 logical
    /// pixels on each side, and what it holds is laid out in that width.
    pub width: Length,
    /// Takes [`style`](Self::style) exactly: the panel gets no padding,
    /// radius, background, edge or shadow that the style does not ask for, so
    /// 0 is 0, and no heading is drawn. The title still names the dialog for
    /// assistive technology. [`width`](Self::width) applies, and the panel
    /// still keeps inside the window. [`DialogOptions::bare`] sets it.
    pub bare: bool,
    /// Panel style, unless the dialog is [`bare`](Self::bare). A background
    /// left `None` takes the theme's `popup` colour, and a radius or padding
    /// left at 0 takes 12 or 20 logical pixels, so
    /// 0 itself cannot be asked for. A shadow left `None` takes the theme's
    /// dialog shadow, and a `border` of 0 with no `border_color` gets a 1 px
    /// edge in the theme's `popup_border`; a shadow, a `border` or a
    /// `border_color` of your own replaces them (a `border_color` with a
    /// `border` of 0 draws no edge).
    pub style: Style,
}

/// An untitled modal dialog, as [`DialogOptions::new`] makes it.
impl Default for DialogOptions {
    fn default() -> Self {
        Self::new("")
    }
}

impl DialogOptions {
    /// A modal, dismissible dialog titled `title`, 420 logical pixels wide,
    /// with the default panel style.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            modal: true,
            dismissible: true,
            width: Length::Px(420.0),
            bare: false,
            style: Style::default(),
        }
    }

    /// Like [`new`](Self::new) with [`bare`](Self::bare) set: the panel shows
    /// what the dialog declares and nothing else, such as a picture to the
    /// edges. `title` is not drawn.
    ///
    /// ```
    /// use glassmere_core::{DialogOptions, Style};
    ///
    /// let options = DialogOptions::bare("Preview").style(Style::default().radius(6.0));
    /// assert!(options.bare);
    /// ```
    pub fn bare(title: impl Into<String>) -> Self {
        Self {
            bare: true,
            ..Self::new(title)
        }
    }
    /// Sets [`modal`](Self::modal).
    pub fn modal(mut self, modal: bool) -> Self {
        self.modal = modal;
        self
    }
    /// Sets [`dismissible`](Self::dismissible).
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }
    /// Sets the panel [`width`](Self::width).
    pub fn width(mut self, width: Length) -> Self {
        self.width = width;
        self
    }
    /// Sets the panel [`style`](Self::style).
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
}

/// How many places a scope keeps to give the focus back to: as many dialogs
/// can close at once, each with what had the focus in it.
pub(crate) const RESTORE_TARGETS: usize = 16;

/// Retained per-scope focus memory.
#[derive(Clone, Debug, Default)]
pub(crate) struct ScopeState {
    pub last_focused: Option<NodeId>,
    /// What had the focus before the scope, the latest first and no more than
    /// [`RESTORE_TARGETS`]. Once the scope is gone, the first of them that is
    /// still there has it again.
    pub restore_to: Vec<NodeId>,
}
