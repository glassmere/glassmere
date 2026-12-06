//! What the pointer is doing: where it is, what it is over, what holds it and
//! which drag it is in. A touch contact keeps one of these of its own, which
//! is swapped in while that contact's events run, so every widget reads one
//! pointer whichever device moved it.
use super::{dock_input, scrollbar_input};
use crate::NodeId;
use alloc::boxed::Box;
use glassmere_scene::Point;

#[derive(Default)]
pub(super) struct PointerState {
    /// Where the pointer is, in window logical pixels, or `None` when it has
    /// left the window.
    pub(super) position: Option<Point>,
    /// The innermost node under the pointer that takes it.
    pub(super) hovered: Option<NodeId>,
    /// The node a press went to, which hears the pointer until it is released.
    pub(super) captured: Option<NodeId>,
    /// The innermost node under the last press, until it is released: areas
    /// hear a drag and its end from there, also where what holds the pointer
    /// is something around it.
    pub(super) pressed_on: Option<NodeId>,
    /// A drag from a `DragSource`, once it has moved past the threshold.
    pub(super) drag: Option<Box<crate::drag::DragState>>,
    /// A dock tab or panel being dragged to a new place.
    pub(super) dock_drag: Option<Box<dock_input::DockDrag>>,
    /// A press on a dock tab or splitter that may yet become a drag.
    pub(super) dock_grab: Option<dock_input::DockGrab>,
    /// A scrollbar thumb being dragged.
    pub(super) scrollbar_grab: Option<scrollbar_input::ScrollbarGrab>,
    /// A press held on a scrollbar's track, paging again while it lasts.
    pub(super) track_hold: Option<scrollbar_input::TrackHold>,
}
