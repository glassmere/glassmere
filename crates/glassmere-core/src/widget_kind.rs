//! The interface between the kernel and a built-in widget.
//!
//! The tree keeps one [`Control`](crate::controls::Control) per node and
//! matches on it to paint the node, take its input and describe it to
//! assistive technology. A widget that implements [`WidgetKind`] sits in
//! `Control::Widget` instead of having a variant of its own, and the kernel
//! asks it through these hooks. It sees the kernel only through the context
//! each hook is given, such as [`PaintCx`], never through `Context`'s fields,
//! so its code can live with its builder in `widgets/`.
//!
//! A widget is declared on `Kind::Widget`, the one kind the kernel keeps for
//! a widget that can state its own facts, and the kernel reads from these
//! hooks what it would read from the kind of any other node:
//!
//! - What it is: [`role`](WidgetKind::role) (a pressed role makes the node
//!   activatable, and `Role::Radio` puts it in the radio set of its parent),
//!   [`label`](WidgetKind::label), [`value`](WidgetKind::value),
//!   [`checked`](WidgetKind::checked), [`selected`](WidgetKind::selected),
//!   [`expanded`](WidgetKind::expanded), [`numeric`](WidgetKind::numeric) and
//!   [`name`](WidgetKind::name), the string inspectors show.
//! - How it is laid out and filled: [`flags`](WidgetKind::flags) (text
//!   measured as a label's, a form field's value, a switch, a handle),
//!   [`lead`](WidgetKind::lead), [`background`](WidgetKind::background),
//!   [`paint`](WidgetKind::paint) and [`paint_over`](WidgetKind::paint_over).
//! - How it takes input: [`focus_stop`](WidgetKind::focus_stop),
//!   [`press`](WidgetKind::press), [`drag`](WidgetKind::drag),
//!   [`key`](WidgetKind::key), [`activate`](WidgetKind::activate),
//!   [`set_number`](WidgetKind::set_number) and
//!   [`take_number`](WidgetKind::take_number).
//!
//! A node has a `Kind` of its own only where the kernel runs something for it
//! that a widget cannot state: layout and structure, text leaves and editors,
//! the engines whose state is on `Context`, the numeric track of a slider and
//! the data grid's column sizer. The `Kind` enum lists them, and
//! `docs/architecture.md` says why each stays.
//!
//! The trait grows as widgets move onto it: a hook is added when the first
//! widget that needs it moves, not before, as `name` and `background` came
//! with the progress bar and `flags` and `lead` with the check box.

use crate::NumericValue;
use alloc::boxed::Box;
use alloc::string::String;
use core::any::Any;
use core::fmt::Debug;
use glassmere_scene::{Color, Scene};

pub use crate::tree::{InputCx, NodeRef, PaintCx};
use crate::{CollectionInfo, Key, NodeId, Role, Shortcut, Theme};

bitflags::bitflags! {
    /// What the kernel does for a `Kind::Widget` node because the widget
    /// asks, see [`WidgetKind::flags`].
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct WidgetFlags: u8 {
        /// Its node's text is measured and placed as a label's is, with the
        /// room [`WidgetKind::lead`] keeps before it, and ends in an
        /// ellipsis when its style asks.
        const TEXT_LEAF = 1;
        /// It holds the value of a form field, so the label, help and error
        /// of a `form_field` around it are given to it.
        const TAKES_VALUE = 2;
        /// Assistive technology is told it is a switch, a check box that is
        /// on or off, rather than a plain check box.
        const SWITCH = 4;
        /// It is a handle that the pointer or a finger drags and the arrow
        /// keys move, as a split's divider is: the pointer it captured goes
        /// to its [`drag`](WidgetKind::drag), a finger on it drags rather than
        /// pans, and an arrow key is its own and does not move the focus.
        const HANDLE = 8;
    }
}

/// What a built-in widget tells the kernel about itself. The value is what
/// the widget's last declaration said, and is replaced by the next one.
pub trait WidgetKind: WidgetValue + Any + Debug + Send + Sync {
    /// The name assistive technology reads, when it is not the node's text.
    fn label(&self) -> Option<&str> {
        None
    }

    /// What inspectors and test dumps call a `Kind::Widget` node, in place of
    /// the word "Widget". A node of another kind keeps its own name.
    fn name(&self) -> &'static str {
        "Widget"
    }

    /// Whether it draws something that keeps moving while it is on screen,
    /// so the window keeps redrawing.
    fn busy(&self) -> bool {
        false
    }

    /// What it holds, as assistive technology reads it, such as "40%".
    fn value(&self) -> Option<String> {
        None
    }

    /// Whether it is checked, for a widget that can be.
    fn checked(&self) -> Option<bool> {
        None
    }

    /// Whether it is the chosen one of a set, for a widget that can be.
    fn selected(&self) -> Option<bool> {
        None
    }

    /// Whether what it opens is open, for a widget that opens something.
    fn expanded(&self) -> Option<bool> {
        None
    }

    /// The number it holds with its range, for a widget that has one.
    fn numeric(&self) -> Option<NumericValue> {
        None
    }

    /// For a thumb that sits on a track wider than its own range, such as
    /// one of a range slider's, the range of the whole track.
    fn track_span(&self) -> Option<(f64, f64)> {
        None
    }

    /// Takes a number that input asks for, snapped and clamped as the widget
    /// does, and answers it when that changes what the widget holds.
    fn set_number(&mut self, _number: f64) -> Option<f64> {
        None
    }

    /// Where an animated thumb is heading, from 0 to 1: the kernel eases
    /// the painted thumb toward it with the style's transition, and paints
    /// with how far it has got, [`PaintCx::knob`].
    fn knob(&self) -> f32 {
        0.0
    }

    /// What it is to assistive technology, when its node's kind does not say.
    /// On a `Kind::Widget` a pressed role (`Button`, `Link`, `Checkbox`, `Radio`,
    /// `Tab`, `MenuButton`, `MenuItem` or `Option`) also makes the node
    /// activatable: a click and the `Activate` action send its handler's message,
    /// and Enter and Space do too once it is a [`focus_stop`](Self::focus_stop).
    /// `Radio` also makes it one of a set, the radio buttons declared side by
    /// side in one parent: Tab stops at the [`selected`](Self::selected) one
    /// only, and the arrow keys choose another.
    fn role(&self) -> Option<Role> {
        None
    }

    /// Where it sits in a list, a tree or a grid, for assistive technology.
    fn collection_info(&self) -> Option<CollectionInfo> {
        None
    }

    /// The message that names its kind for assistive technology in place of
    /// its role's name, such as "splitter".
    fn role_description(&self) -> Option<&'static str> {
        None
    }

    /// The direction it runs in, for a widget that has one.
    fn orientation(&self) -> Option<crate::Axis> {
        None
    }

    /// The pointer shape over it, when its style does not choose one.
    fn cursor(&self) -> Option<crate::Cursor> {
        None
    }

    /// Answers assistive technology setting its number, for a widget whose
    /// range depends on the layout; [`set_number`](Self::set_number) covers
    /// the rest. The kernel asks it of the widget of a `Kind::Widget` node
    /// only. `Some(true)` says it took the number and now looks different,
    /// `Some(false)` that it took it and nothing changed, and `None` that it
    /// does not answer, which the kernel counts as `Some(false)`.
    fn take_number(&self, _cx: &mut InputCx<'_>, _number: f64) -> Option<bool> {
        None
    }

    /// Answers a press of the pointer at `position`; `Some` gives it the
    /// keyboard, without a ring, and the pointer until the release, which
    /// [`drag`](Self::drag) then follows. `Some(true)` says the press changed
    /// what is shown, so the window redraws, and `Some(false)` that it did
    /// not. `None` leaves the press to the kernel.
    fn press(&self, _cx: &mut InputCx<'_>, _position: glassmere_scene::Point) -> Option<bool> {
        None
    }

    /// Follows the pointer that a press on it captured, for a widget that is
    /// dragged and says so with [`WidgetFlags::HANDLE`], such as a split's
    /// divider. `None` when it is not, which leaves the drag to the kernel, as
    /// for a column sizer. Any `Some` is an answer, and the kernel redraws for
    /// it whichever its bool is.
    fn drag(&self, _cx: &mut InputCx<'_>, _position: glassmere_scene::Point) -> Option<bool> {
        None
    }

    /// Whether it is a stop of the Tab order whatever its node's kind, such
    /// as the selected tab of a strip.
    fn focus_stop(&self) -> bool {
        false
    }

    /// What else the kernel does for a `Kind::Widget` node, none by default.
    /// The kernel asks it of a widget on that kind only.
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::empty()
    }

    /// A picture drawn before its text, in room the node keeps for it.
    fn icon(&self) -> Option<&crate::Icon> {
        None
    }

    /// The room before its text, along the start edge, counting the gap to the
    /// text: what the widget draws there, such as a check box's box. By default
    /// the room of its [`icon`](Self::icon), if it has one, and none if not.
    fn lead(&self) -> f32 {
        if self.icon().is_some() {
            crate::ui::ICON_LEAD
        } else {
            0.0
        }
    }

    /// Whether a press may give it the keyboard. A day of a calendar does
    /// not: the calendar keeps it, see [`keyboard_owner`](Self::keyboard_owner).
    fn takes_focus(&self) -> bool {
        true
    }

    /// The node that takes the keyboard when this one, or a node inside it,
    /// is pressed, for a widget that is part of one that has it. The nearest
    /// widget that answers decides.
    fn keyboard_owner(&self, _this: NodeRef<'_>) -> Option<NodeId> {
        None
    }

    /// The node the keys act on while this one has the keyboard, which
    /// assistive technology follows, such as a calendar's day.
    fn active_descendant(&self, _this: NodeRef<'_>) -> Option<NodeId> {
        None
    }

    /// Answers a click, Enter or Space; `None` leaves the node's handler to
    /// send its message, as for a button.
    fn activate(&self, _cx: &mut InputCx<'_>) -> Option<bool> {
        None
    }

    /// Whether the popup it owns is a panel of its own, such as a calendar,
    /// rather than rows for the kernel to highlight. The keys go to
    /// [`popup_key`](Self::popup_key) while it is open, and the arrows do not
    /// open it.
    fn free_popup(&self) -> bool {
        false
    }

    /// Answers a key pressed while its free popup is open; `None` for a key
    /// that is not the popup's.
    fn popup_key(&self, _cx: &mut InputCx<'_>, _key: Key) -> Option<bool> {
        None
    }

    /// Whether [`popup_key`](Self::popup_key) answers `key` while its free
    /// popup is open, which keeps a command bound to it from running then.
    fn popup_claims(&self, _key: Key) -> bool {
        false
    }

    /// Answers a shortcut that no command takes while it has the keyboard.
    fn shortcut(&self, _cx: &mut InputCx<'_>, _shortcut: &Shortcut) -> bool {
        false
    }

    /// Whether its text is a placeholder for a value it does not have, which
    /// is drawn muted.
    fn shows_placeholder(&self) -> bool {
        false
    }

    /// Answers a key pressed while it has the keyboard; `None` for a key
    /// that is not its own.
    fn key(&self, _cx: &mut InputCx<'_>, _key: Key) -> Option<bool> {
        None
    }

    /// What fills the box of a `Kind::Widget` node in the state it is in, when
    /// its style does not set a background: `None` for no fill. The style's own
    /// background, and the colours its states give, replace it. A node of
    /// another kind is filled as its kind says, and this is not asked.
    fn background(
        &self,
        _theme: &Theme,
        _enabled: bool,
        _hovered: bool,
        _pressed: bool,
    ) -> Option<Color> {
        None
    }

    /// Whether what it paints depends on which node inside it the pointer is
    /// over, such as the days a range calendar previews up to it. The whole
    /// widget is then painted again when the pointer moves from one node
    /// inside it to another, and not only the nodes the pointer left and
    /// reached.
    fn follows_pointer(&self) -> bool {
        false
    }

    /// Paints over the node and its children, such as the marks a calendar
    /// puts on its days.
    fn paint_over(&self, _cx: &PaintCx<'_>, _scene: &mut Scene) {}

    /// Paints what the widget draws over its node's box: the box itself,
    /// its background, border and text, is painted before this.
    fn paint(&self, _cx: &PaintCx<'_>, _scene: &mut Scene) {}
}

/// Cloning and comparing a widget behind `dyn WidgetKind`, which `Control`
/// needs for its own `Clone` and `PartialEq`. Every widget gets it from its
/// `Clone` and `PartialEq`; there is nothing to implement.
pub trait WidgetValue {
    /// A copy of the widget, boxed.
    fn clone_box(&self) -> Box<dyn WidgetKind>;
    /// Whether `other` is a widget of the same type with the same value.
    fn eq_dyn(&self, other: &dyn WidgetKind) -> bool;
}

impl<T: WidgetKind + Clone + PartialEq> WidgetValue for T {
    fn clone_box(&self) -> Box<dyn WidgetKind> {
        Box::new(self.clone())
    }

    fn eq_dyn(&self, other: &dyn WidgetKind) -> bool {
        (other as &dyn Any)
            .downcast_ref::<T>()
            .is_some_and(|other| other == self)
    }
}

impl Clone for Box<dyn WidgetKind> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

impl PartialEq for dyn WidgetKind {
    fn eq(&self, other: &Self) -> bool {
        self.eq_dyn(other)
    }
}
