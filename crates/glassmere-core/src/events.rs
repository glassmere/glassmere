//! Watching the events of a subtree, and stopping them.
//!
//! Widgets read their own input through their `Response`. An `Ui::event_area`
//! is for what is above them: a panel that wants to know what happened inside
//! it, one that takes an event before the widgets do, or a widget that tells
//! its container something without the application threading state through.
use crate::{Key, Modifiers, PointerButton};
use alloc::string::String;
use glassmere_scene::Point;

/// What reached an area, in the order it arrived.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum UiEvent {
    /// A mouse button press, at its position measured from the top left
    /// corner of the area (or widget) that receives it. Only the primary
    /// button presses widgets; a press of another one reaches areas and
    /// widgets of the application's own and holds nothing, so a handler that
    /// acts on a press should check `button`.
    PointerDown {
        /// Where the pointer is.
        position: Point,
        /// The button.
        button: PointerButton,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// A mouse button release, at its position measured from the receiver's
    /// top left corner, which can be outside it. A press of the primary button
    /// on a control that takes the pointer, such as a button, holds the
    /// pointer, so the release reaches an area around that control wherever
    /// the pointer has gone. A press on content that takes no pointer holds
    /// nothing, and neither does a press of another button: the release goes
    /// to whatever is then under the pointer. It is also sent, at the last
    /// position, when the window loses the focus during a press.
    PointerUp {
        /// Where the pointer is.
        position: Point,
        /// The button.
        button: PointerButton,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// The pointer moved to this position, measured from the receiver's top
    /// left corner. While a press that landed on a control is held, moves
    /// keep reaching an area around that control.
    PointerMoved {
        /// Where the pointer is.
        position: Point,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// Two quick clicks of the primary button on one spot, or two quick taps
    /// of a finger: a second press within 400 milliseconds and 4 logical
    /// pixels of the first (24 for a finger), let go where it was made. It
    /// follows the second `PointerUp` and what that release clicked, so the
    /// message of a button inside an area comes before it, and it reaches the
    /// areas and widgets that heard both presses. A finger on a
    /// [gesture area](crate::Ui::gesture_area) reaches no area around it:
    /// its double tap is [`GestureResponse::double_tapped`](crate::GestureResponse::double_tapped).
    /// The keyboard and assistive technology never send this, so what it does
    /// needs another way too.
    DoubleClick {
        /// Where the pointer is, measured from the receiver's top left corner.
        position: Point,
        /// The modifiers held at the second release.
        modifiers: Modifiers,
    },
    /// A wheel or trackpad scroll over the area, in logical pixels. Positive
    /// `delta_y` moves toward the end of the content and positive `delta_x`
    /// moves the view to the right.
    Scroll {
        /// How far to scroll horizontally, in logical pixels.
        delta_x: f32,
        /// How far to scroll vertically, in logical pixels.
        delta_y: f32,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// A key pressed while focus is inside the area. A capturing area cannot
    /// keep `Tab` or `Escape` from the widgets, so it cannot trap the
    /// keyboard.
    Key {
        /// The key that was pressed.
        key: Key,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// Text typed while focus is inside the area, in a text field or not, or
    /// pasted into one. Other edits of the text (a deletion, a caret move) and
    /// the composition and commit of an input method are not reported.
    Text(String),
    /// The widget was activated by Enter or Space on it, or by the Activate
    /// that assistive technology sends. A pointer click is not repeated as
    /// `Activate`: it reaches the widget as its pointer events.
    Activate,
    /// Assistive technology set the widget's number, or stepped it up or
    /// down: the number it asks for, kept within the `numeric` range of the
    /// widget's semantics and, for a step, one `step` from the number the
    /// widget showed. Nothing is sent to a widget whose semantics have no
    /// `numeric` for a step. It is heard whatever `CustomWidget::input`
    /// watches; the widget applies it as it does a key.
    SetNumber(f64),
}

impl UiEvent {
    pub(crate) fn pointer(&self) -> bool {
        matches!(
            self,
            Self::PointerDown { .. }
                | Self::PointerUp { .. }
                | Self::PointerMoved { .. }
                | Self::DoubleClick { .. }
        )
    }

    fn keyboard(&self) -> bool {
        matches!(self, Self::Key { .. } | Self::Text(_))
    }
}

/// What an area watches, and whether it lets the event through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventArea {
    /// Whether the area watches pointer presses, releases, moves and double
    /// clicks.
    pub pointer: bool,
    /// Whether the area watches key presses and inserted text while the focus
    /// is inside it.
    pub keyboard: bool,
    /// Whether the area watches scrolling over it.
    pub scroll: bool,
    /// See the event before the widgets inside rather than after them.
    pub capture: bool,
    /// Keeps the event from what has not seen it yet. A capturing area that
    /// consumes keeps it from the areas and widgets inside it and from the
    /// areas that do not capture; one that does not capture keeps it only from
    /// the areas further out. See [`EventArea::consuming`].
    pub consume: bool,
}

impl EventArea {
    /// An area that watches pointer events only.
    #[must_use]
    pub fn pointer() -> Self {
        Self {
            pointer: true,
            ..Self::default()
        }
    }

    /// An area that watches keys and typed text only.
    #[must_use]
    pub fn keyboard() -> Self {
        Self {
            keyboard: true,
            ..Self::default()
        }
    }

    /// An area that watches scrolling only.
    #[must_use]
    pub fn scroll() -> Self {
        Self {
            scroll: true,
            ..Self::default()
        }
    }

    /// An area that watches pointer, keyboard and scroll events.
    #[must_use]
    pub fn all() -> Self {
        Self {
            pointer: true,
            keyboard: true,
            scroll: true,
            ..Self::default()
        }
    }

    /// Before the widgets inside, so that consuming keeps it from them.
    #[must_use]
    pub fn capturing(mut self) -> Self {
        self.capture = true;
        self
    }

    /// Keeps an event it watches from what has not seen it yet. A
    /// non-capturing area keeps it from the areas further out, and the widgets
    /// still act on it. A capturing one keeps it from the capturing areas and
    /// the widgets inside it and from every area that does not capture, except
    /// `Tab` and `Escape`; and a capturing area that is itself a widget of the
    /// application's own (`Ui::widget`) keeps no pointer event from anything.
    #[must_use]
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
