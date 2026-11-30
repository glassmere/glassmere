//! Watching the events of a subtree, and stopping them.
//!
//! Widgets read their own input through their `Response`. An `Ui::event_area`
//! is for what is above them: a panel that wants to know what happened inside
//! it, one that takes an event before the widgets do, or a widget that tells
//! its container something without the application threading state through.
use crate::Key;
use alloc::string::String;
use glassmere_scene::Point;

/// What reached an area, in the order it arrived.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum UiEvent {
    /// A pointer press, at the position it happened, in the coordinates of the
    /// area (or widget) that receives it.
    PointerDown(Point),
    /// A pointer release, at its position in the receiver's coordinates. A
    /// press holds the pointer, so a release reaches the area the press began
    /// in wherever the pointer has gone.
    PointerUp(Point),
    /// The pointer moved to this position, in the receiver's coordinates. While
    /// a press is held it keeps reaching the area the press began in.
    PointerMoved(Point),
    /// A wheel or trackpad scroll over the area, in logical pixels. Positive
    /// `delta_y` moves toward the end of the content and positive `delta_x`
    /// moves the view to the right.
    Scroll {
        /// How far to scroll horizontally, in logical pixels.
        delta_x: f32,
        /// How far to scroll vertically, in logical pixels.
        delta_y: f32,
    },
    /// A key pressed while focus is inside the area. A capturing area cannot
    /// keep `Tab` or `Escape` from the widgets, so it cannot trap the
    /// keyboard.
    Key {
        /// The key that was pressed.
        key: Key,
        /// Whether Shift was held.
        shift: bool,
    },
    /// Text typed or inserted into the focused widget, such as a typed
    /// character or a composed string from an input method.
    Text(String),
    /// The widget was activated by Enter or Space on it, or by the Activate
    /// that assistive technology sends. A pointer click is not repeated as
    /// `Activate`: it reaches the widget as its pointer events.
    Activate,
}

impl UiEvent {
    pub(crate) fn pointer(&self) -> bool {
        matches!(
            self,
            Self::PointerDown(_) | Self::PointerUp(_) | Self::PointerMoved(_)
        )
    }

    fn keyboard(&self) -> bool {
        matches!(self, Self::Key { .. } | Self::Text(_))
    }
}

/// What an area watches, and whether it lets the event through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventArea {
    /// Whether the area watches pointer presses, releases and moves.
    pub pointer: bool,
    /// Whether the area watches key presses and typed text from the widget that
    /// has the focus inside it.
    pub keyboard: bool,
    /// Whether the area watches scrolling over it.
    pub scroll: bool,
    /// See the event before the widgets inside rather than after them.
    pub capture: bool,
    /// Nothing else sees the event: no widget, and no area further along.
    pub consume: bool,
}

impl EventArea {
    /// An area that watches pointer events only.
    pub fn pointer() -> Self {
        Self {
            pointer: true,
            ..Self::default()
        }
    }

    /// An area that watches keys and typed text only.
    pub fn keyboard() -> Self {
        Self {
            keyboard: true,
            ..Self::default()
        }
    }

    /// An area that watches scrolling only.
    pub fn scroll() -> Self {
        Self {
            scroll: true,
            ..Self::default()
        }
    }

    /// An area that watches pointer, keyboard and scroll events.
    pub fn all() -> Self {
        Self {
            pointer: true,
            keyboard: true,
            scroll: true,
            ..Self::default()
        }
    }

    /// Before the widgets inside, so that consuming keeps it from them.
    pub fn capturing(mut self) -> Self {
        self.capture = true;
        self
    }

    /// Keeps an event it watches from everything else. A non-capturing area
    /// keeps it from the areas further out; a capturing one also keeps it from
    /// the widgets inside, except `Tab` and `Escape`, and except pointer events
    /// for a widget of the application's own, which cannot keep them from what
    /// is under it.
    pub fn consuming(mut self) -> Self {
        self.consume = true;
        self
    }

    pub(crate) fn watches(&self, event: &UiEvent) -> bool {
        match event {
            _ if event.pointer() => self.pointer,
            _ if event.keyboard() => self.keyboard,
            UiEvent::Scroll { .. } => self.scroll,
            _ => false,
        }
    }
}
