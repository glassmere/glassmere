//! Which node has the keyboard, and what the context remembers about how it
//! got there: whether the focus ring shows, what the last frame saw, and
//! where focus goes back to when a dialog or popover closes.
use crate::NodeId;
use alloc::vec::Vec;
use core::time::Duration;

pub(super) struct FocusState {
    /// The node that has the keyboard.
    pub(super) current: Option<NodeId>,
    /// A node in a title bar that took focus from a press, which shows no
    /// focus ring: a desktop's title bar never does.
    pub(super) quiet: Option<NodeId>,
    /// Whether the last input that could move focus was the keyboard, which
    /// is what shows the focus ring on a widget that takes no typed text.
    /// True before any input, so a window that opens with something focused
    /// shows it.
    pub(super) keyboard_modality: bool,
    /// The focus `note_focus` last saw, to tell a move and send blur and
    /// focus events for it.
    pub(super) noted: Option<NodeId>,
    /// Where focus goes back to once the dialog, popover or restoring scope
    /// that took it is removed: one target for each that went, in the order
    /// they went.
    pub(super) pending_restore: Vec<NodeId>,
    /// Where the keyboard moved focus last, and when: the dwell of the
    /// tooltip it brings up.
    pub(super) since: Option<(NodeId, Duration)>,
    /// A node focused before the layout that places it ran, scrolled into
    /// view once that layout has run.
    pub(super) reveal: Option<NodeId>,
}

impl Default for FocusState {
    fn default() -> Self {
        Self {
            current: None,
            quiet: None,
            keyboard_modality: true,
            noted: None,
            pending_restore: Vec::new(),
            since: None,
            reveal: None,
        }
    }
}
