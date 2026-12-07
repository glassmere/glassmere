//! Drag and drop: what a drag carries, which kinds a drop target accepts, how
//! a drag handed to the operating system ended, and the state the tree keeps
//! while one is in progress.
use crate::{ItemId, NodeId};
use alloc::string::String;
#[cfg(feature = "std")]
use alloc::vec::Vec;
use glassmere_scene::Point;

/// What a drag carries, as a drop target declares which it accepts. Each kind
/// corresponds to a [`DragPayload`] variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DropKind {
    /// Text, carried as [`DragPayload::Text`].
    Text,
    /// An application item, carried as [`DragPayload::Item`].
    Item,
    /// Files from another application, carried as `DragPayload::Files`, which
    /// exists with the `std` feature.
    Files,
}

/// In-process payloads. Dropping reports data; the app decides whether to copy,
/// move, load, or reject it. File payloads never trigger filesystem operations.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DragPayload {
    /// Plain text.
    Text(String),
    /// An item of the application's own, such as a row of a collection.
    Item {
        /// A name for what sort of item this is, so a drop target can tell its
        /// own items from another list's. The application chooses it; the
        /// framework compares it only for the column headers of
        /// `Ui::data_grid`, which use a name of their own beginning
        /// `grid-column:`.
        domain: String,
        /// Which item is being dragged.
        id: ItemId,
    },
    /// The paths of files dragged in from another application, or, on Windows
    /// and macOS, out to one. Present with the `std` feature.
    #[cfg(feature = "std")]
    Files(Vec<std::path::PathBuf>),
}
impl DragPayload {
    /// The [`DropKind`] a drop target must accept to receive this payload.
    #[must_use]
    pub fn kind(&self) -> DropKind {
        match self {
            Self::Text(_) => DropKind::Text,
            Self::Item { .. } => DropKind::Item,
            #[cfg(feature = "std")]
            Self::Files(_) => DropKind::Files,
        }
    }
}

/// How a drag that the host handed to the operating system ended. The
/// framework never touches the dragged files; an app that moves rather than
/// copies acts on `Dropped` itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DragOutcome {
    /// Another application, or another window, accepted the payload.
    Dropped,
    /// The drag ended without another application or window taking the payload.
    Cancelled,
}

/// What assistive technology is told about a node that takes part in a drag:
/// whether it can be picked up, whether it can take what is being dragged, and
/// whether it is being dragged.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct DragInfo {
    /// Whether the node is an enabled drag source.
    pub source: bool,
    /// Whether the node is an enabled drop target that accepts the kind of the
    /// drag now in progress.
    pub can_drop: bool,
    /// Whether a drag that began on this node is in progress.
    pub dragging: bool,
}

/// The drag the tree is tracking. A press on a draggable node starts one
/// that is not yet `active`; it becomes a drag once the pointer has moved
/// far enough from `start`. `over` is the drop target under the pointer.
pub(crate) struct DragState {
    pub source: NodeId,
    pub payload: DragPayload,
    pub start: Point,
    pub active: bool,
    pub over: Option<NodeId>,
}
