//! The retained tree behind one window. `Context` and the records it is made
//! of are declared here; what it does is in the child modules:
//!
//! - `context`, `host`, `declare`: the defaults and settings of a `Context`,
//!   what it exchanges with the host, and what a declaration asks of it.
//! - `node`, `bound`, `types`: the retained node, labels that follow a text
//!   source, and the public records the tree hands out.
//! - `run`, `handlers`, `measure`, `animation_state`: one declaration, what
//!   nodes send, text measurement and layout styles, and animations.
//! - `bounds`, `appearance`, `paint`, `paint_chunk`, `control_paint`, `ellipsis`,
//!   `image`, `rich_text`: where nodes are, how they look, painting and the
//!   chunks the scene is assembled from.
//! - `events`, `actions`, `cursor`, `press_count`, `scrolling`, `edge_scroll`
//!   and the `*_input` modules: routing input and what each kind of widget
//!   does with it.
//! - `rich_editor`, `editor_text`, `submenu_hover`, `toasts`: state the tree
//!   keeps for editors, submenus and toasts.
//! - `snapshot`, `diagnostics`: what the tree reports to tests, the inspector
//!   and accessibility.

// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use crate::{
    Axis, CustomWidget, Length, Shortcut, Style, Ui,
    focus::ScopeState,
    style::{Flow, Paint, ResolvedText},
    stylesheet::StyleSheet,
    theme::Theme,
    ui::{Element, Kind, WidgetKey},
};
use crate::{
    TextEdit, TextSelection,
    controls::{Control, ControlUpdate, PopupState},
    editor::Editor,
};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
#[cfg(any(test, debug_assertions))]
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use glassmere_scene::{
    Color, Corners, Point, Primitive, Rect, Scene, Size, TextAlign, TextMeasurer, TextStyle,
    TextWrap,
};
mod actions;
mod animation_state;
mod appearance;
mod bound;
mod bounds;
mod collection_input;
mod context;
mod control_input;
mod control_paint;
mod cursor;
mod declare;
pub mod diagnostics;
mod dock_input;
mod drag_input;
mod edge_scroll;
mod editor_text;
mod ellipsis;
mod events;
mod field_input;
#[cfg(test)]
pub(crate) use appearance::row_hover;
#[doc(hidden)]
pub use field_input::FieldState;
pub(crate) use scrollbar_input::MIN_THUMB;
mod focus_input;
mod focus_state;
mod handlers;
mod host;
mod image;
mod measure;
mod node;
mod overlay_input;
mod paint;
mod paint_chunk;
mod palette_input;
mod pointer;
mod popup_input;
mod press_count;
mod rich_editor;
mod rich_text;
mod run;
mod scrollbar_input;
mod scrolling;
mod slider_input;
mod snapshot;
mod submenu_hover;
mod text_area_input;
mod toasts;
mod touch_input;
mod types;
mod widget_cx;
mod widget_paint;
mod zoom;
use crate::clock::Instant;
use crate::collections::{HashMap, HashSet};
use crate::widget_kind::WidgetKind;
use alloc::rc::Rc;
#[cfg(feature = "std")]
use alloc::sync::Arc;
use bound::{Bound, DeclaredBound};
use core::time::Duration;
#[cfg(feature = "std")]
use host::Watched;
use measure::*;
use node::*;
use paint_chunk::*;
pub use touch_input::{GestureResponse, Pen, Swipe, SwipeDirection, TouchPhase};
pub use types::*;
pub use widget_cx::{InputCx, NodeRef};
pub use widget_paint::PaintCx;

/// Why a call to Taffy on a node of this tree cannot fail: every node's
/// `layout_id` is in the Taffy tree from the node's creation to its removal.
const TAFFY_NODE: &str = "a node's layout id is in the Taffy tree while the node is";

/// What one walk over the nodes finds for `prepare_controls`, by what each
/// needs done.
#[derive(Default)]
struct Preparing {
    baseline_rows: Vec<NodeId>,
    text_areas: Vec<NodeId>,
    rich_texts: Vec<NodeId>,
    rich_editors: Vec<NodeId>,
    /// Sliders whose label is measured.
    labelled: Vec<NodeId>,
    /// Rows whose hint is measured.
    hinted: Vec<NodeId>,
    editors: Vec<NodeId>,
    /// Text leaves that end an overlong line with an ellipsis.
    ellipsized: Vec<NodeId>,
    /// Whether the lists hold what a walk over the nodes finds: set once
    /// `prepare_controls` has stored them, dropped by every declaration. It
    /// holds because nodes are created, removed, and given a kind, style,
    /// children or editor only while a declaration reconciles; whatever
    /// else starts to do that must drop it too.
    valid: bool,
    /// Counts declarations, which are the only time a node's style changes.
    epoch: u64,
}

impl Preparing {
    fn clear(&mut self) {
        self.baseline_rows.clear();
        self.text_areas.clear();
        self.rich_texts.clear();
        self.rich_editors.clear();
        self.labelled.clear();
        self.hinted.clear();
        self.editors.clear();
        self.ellipsized.clear();
    }
}

/// The key of the panel menu a dock puts at the end of a tab strip.
const STRIP_MENU: &str = "$menu";
/// How wide the buttons that scroll an overflowing tab strip are.
pub(crate) const STRIP_BUTTON: f32 = 22.0;
/// How far the shade beside a scroll button reaches over the tabs.
const STRIP_SHADE: f32 = 14.0;
/// A second press on a title bar this soon and this near the first means
/// "maximize" rather than another move.
const TITLE_DOUBLE_PRESS: Duration = Duration::from_millis(400);
const TITLE_DOUBLE_PRESS_NEAR: f32 = 24.0;
/// How far the pointer moves from a press, in logical pixels, before the
/// press is a drag.
const DRAG_SLOP: f32 = 6.0;

/// The retained state of one window: the node tree and its layout, focus,
/// hover and pointer capture, queued input, the scene last painted and the
/// framework diagnostics. `Context::run` declares a view into it, `event` and
/// `action` feed it input, and `scene` hands what to draw to a renderer.
/// A host keeps one `Context` per window.
///
/// A panic in a handler or a view that unwinds out of the `Context` running
/// it leaves that context half updated and without its handlers: a host that
/// catches one drops the context and makes another, and does not go on with it.
pub struct Context {
    nodes: crate::collections::FastMap<NodeId, Node>,
    layout: taffy::TaffyTree<Measurement>,
    root: NodeId,
    pub(crate) frame: u64,
    /// What `Ui::cut_text` has worked out.
    pub(crate) cuts: core::cell::RefCell<ellipsis::Cuts>,
    /// The number of the last layout computation begun; a measurer's answer
    /// that a leaf remembers is good only within the one that got it.
    layout_run: u64,
    next_id: u64,
    /// Which node has the keyboard, and how it got there.
    focus: focus_state::FocusState,
    pending: Dirty,
    stats: FrameStats,
    /// Where the pointer is, what it is over and holds, and its drags.
    pointer: pointer::PointerState,
    diagnostic: diagnostics::DiagnosticState,
    toast: toasts::ToastState,
    state_graph: Vec<crate::GraphNode>,
    now: Duration,
    /// What widgets keep on their nodes between declarations, see
    /// [`InputCx::set_state`].
    widget_states: HashMap<NodeId, Box<dyn core::any::Any>>,
    paint: PaintState,
    census: Census,
    declaration: Declaration,
    dispatch: Dispatch,
    pub(crate) overlays: Overlays,
    input: InputState,
    touch: TouchState,
    host: HostLink,
    #[cfg(feature = "std")]
    files: FileState,
    window: WindowState,
    pub(crate) config: Config,
    animation: AnimationState,
    collections: CollectionState,
    redeclare: Redeclare,
    watch: Watch,
}

/// The nodes whose "is the pointer over it or anything inside" is followed:
/// the columns of `Ui::region` and the event areas with an `on_hover`.
#[derive(Default)]
struct Watch {
    /// Those of the last declaration, parents before children.
    watched: Vec<NodeId>,
    /// Those the pointer was inside at the last look.
    inside: Vec<NodeId>,
}

/// The scene last painted, the chunks and damage it is assembled from, and
/// what the bounds walk found.
struct PaintState {
    scene: Scene,
    /// The number of the last scene assembly begun, which paint chunks
    /// remember. It starts at 1 and is raised before each assembly, so the
    /// first is 2 and none is 0, the number of a chunk not yet in a scene.
    assembly: u64,
    /// The chunks that nodes had when their paint was invalidated, by node,
    /// until they are painted again: the new chunk is written over the old one
    /// when nothing else holds it. A node is cached by its `paint_cache` alone;
    /// what is here is not, and is never looked at to tell.
    spare_chunks: crate::collections::FastMap<NodeId, Rc<PaintChunk>>,
    /// The chunks of the nodes removed since the last paint, for nodes that
    /// have none of their own to be written over, so that a list that shows
    /// other rows paints them into what the rows it no longer shows left. A
    /// node's comes after its children's, so the first taken is a row's,
    /// which lets go of the chunks of its children for the children of the
    /// row painted into it.
    loose_chunks: Vec<Rc<PaintChunk>>,
    pending_damage: Vec<Rect>,
    damage: Vec<Rect>,
    /// Where each node painted with a transform was drawn: its box moved by
    /// the transform and cut by the clips around it, which its own clip says
    /// nothing of. It is damaged when the node is painted again or removed.
    transformed: crate::collections::FastMap<NodeId, Rect>,
    /// What the overlays painted straight into the last scene. They are not
    /// nodes, so nothing invalidates them: the frame one appears, moves or
    /// goes has to name its rectangle itself.
    painted_overlays: Vec<Rect>,
    /// The panels of the menus in the last scene.
    painted_panels: Vec<NodeId>,
    /// Where the title bars and caption buttons are that the scrims of the
    /// modal dialogs in the last scene keep off.
    captions: Vec<Rect>,
    geometry_dirty: bool,
    /// A node was hidden or shown by the last bounds walk, so what the user
    /// was focused on or holding may no longer be there to be.
    hidden_changed: bool,
    /// Some node is `unclipped`, so a clip says nothing about what is under
    /// it, as when there is a popup. Set by the bounds walk.
    has_unclipped: bool,
    /// Whether the bounds walk is the plain one the tests compare it with.
    #[cfg(test)]
    reference_walk: bool,
    /// Whether the layout places every node, as the tests compare `Ui::place`
    /// with.
    #[cfg(test)]
    reference_layout: bool,
    /// Whether the node being painted is in a row of a list, tree or grid.
    in_row: bool,
    /// While the children of a button that holds content are painted: the
    /// ink the button resolved to, and the ink it is shown in now, which
    /// the text inside it that inherited the first is drawn in.
    content_ink: Option<(Color, Color)>,
    /// Whether every node is painted where it is, which the tests compare
    /// painting from a node's corner with.
    #[cfg(test)]
    in_place: bool,
    /// Whether every clip was cut from its parent's by the last
    /// `refresh_bounds` and no node has been given another parent since.
    clips_valid: bool,
}

impl Default for PaintState {
    fn default() -> Self {
        Self {
            scene: Scene::default(),
            assembly: 1,
            spare_chunks: HashMap::default(),
            loose_chunks: Vec::new(),
            pending_damage: Vec::new(),
            damage: Vec::new(),
            transformed: HashMap::default(),
            painted_overlays: Vec::new(),
            painted_panels: Vec::new(),
            captions: Vec::new(),
            geometry_dirty: false,
            hidden_changed: false,
            has_unclipped: false,
            #[cfg(test)]
            reference_walk: false,
            #[cfg(test)]
            reference_layout: false,
            in_row: false,
            content_ink: None,
            #[cfg(test)]
            in_place: false,
            clips_valid: false,
        }
    }
}

/// What the tree holds, counted so that painting, hit testing and
/// `prepare_controls` can skip what is not there.
#[derive(Default)]
struct Census {
    /// How many popovers the tree holds.
    popover_count: usize,
    /// How many popups the tree holds.
    popup_count: usize,
    /// How many dock floats, toasts and dialogs the tree holds. With the
    /// popups and popovers, they are the nodes that can cover what is under them.
    layer_count: usize,
    /// How many tab strips the tree holds.
    tab_list_count: usize,
    /// How many nodes have a `z_index` other than 0. While there are none,
    /// painting and hit testing go through the children as they are.
    z_count: usize,
    /// How many text areas the tree holds.
    text_area_count: usize,
    /// How many rich editors the tree holds.
    rich_editor_count: usize,
    /// The nodes that hold an editor, the state of a text area or the state of
    /// a rich editor, which is all that `cancel_compositions_except` has to
    /// visit. A node is added when it first holds one; a node that is gone or
    /// holds none any more is left out the next time the set is walked.
    editable: crate::collections::FastSet<NodeId>,
    /// The nodes `prepare_controls` found last frame, kept for their room.
    preparing: Preparing,
    /// A box has changed width since `prepare_controls` last ran, so the
    /// lines cut and the editors shaped to a width are due again. The bounds
    /// walk sets it; whatever else gives a node a width must too. Short of a
    /// declaration, nothing but this and the two below has them done again.
    resized: bool,
    /// A text leaf's text or widget was changed outside a declaration since
    /// `prepare_controls` last cut the lines that end with an ellipsis.
    /// Whatever does that must set it.
    ellipses_due: bool,
    /// An editor was changed outside a declaration since `prepare_controls`
    /// last prepared the editors, or that left one of them with more to do.
    /// Whatever changes an editor must set it, as `Context::editor_mut` does.
    editors_due: bool,
    /// Tabs that became selected in this declaration; layout scrolls their
    /// strips to show them.
    reveal_tabs: Vec<NodeId>,
}

/// What declaring a view tallies, recycles and finds; much of it is in cells
/// because `Ui` holds the context by a shared reference.
#[derive(Default)]
struct Declaration {
    /// The owners of the menus and lists that were open at the last
    /// declaration, and the widgets that changed themselves since.
    popup_owners: Vec<NodeId>,
    /// Who was hovered, focused and pressed at the last declaration.
    interaction: Interaction,
    /// Nodes that contain something with input waiting, so that a memoized
    /// container above it declares again. Rebuilt for each declaration.
    awaiting: HashSet<NodeId>,
    /// Subtrees the declaration just skipped. A cell because `Ui` only holds
    /// a shared reference to the context.
    skipped: core::cell::Cell<usize>,
    /// Elements the view built, and the bytes of key and text in them.
    declared: core::cell::Cell<usize>,
    declared_bytes: core::cell::Cell<usize>,
    /// Font families the declaration named, for the host to check.
    families: core::cell::RefCell<alloc::collections::BTreeSet<String>>,
    /// Emptied lists of node ids, which placing the children of a node copies
    /// them into.
    id_spare: Vec<Vec<NodeId>>,
    /// The list a node's children are named to Taffy in, kept for its room.
    layout_ids: Vec<taffy::NodeId>,
    /// The Taffy nodes of removed nodes, each with no parent and no child,
    /// for the nodes made next: see `Context::keep_layout`.
    layout_spare: Vec<taffy::NodeId>,
    /// For each node that holds an overlay and is sized by measuring, the leaf
    /// the layout measures in its place: see `Context::measure_anchor`. Never
    /// more than the overlays open.
    measures: Vec<(taffy::NodeId, taffy::NodeId)>,
    /// The value and the placeholder of each text field the last reconcile
    /// replaced, in the order it met them, which is the order the next
    /// declaration writes its own in.
    text_spare: core::cell::RefCell<alloc::collections::VecDeque<(String, String)>>,
    /// The emptied vectors the children of each node the last reconcile
    /// removed were declared in, in the order it met them, which is the order
    /// the next declaration creates containers in.
    vector_spare: core::cell::RefCell<alloc::collections::VecDeque<Vec<Element>>>,
    /// The boxes of the check boxes the last reconcile replaced.
    check_spare: core::cell::RefCell<Vec<Box<dyn crate::widget_kind::WidgetKind>>>,
    /// The emptied names of the keys the last reconcile let go of, which the
    /// framework's own widgets write the names of their parts into.
    name_spare: core::cell::RefCell<Vec<String>>,
    /// How many names the declaration has taken, and how many the one
    /// before it took: a reconcile keeps no more, so a view that takes none
    /// pays nothing for them.
    names_taken: core::cell::Cell<usize>,
    names_wanted: usize,
    /// The emptied tables of the scopes that told many siblings apart.
    key_spare: core::cell::RefCell<Vec<crate::ui::KeyIndex>>,
    /// Elements whose hover or focus the view read before their node existed.
    observed_new: core::cell::RefCell<Vec<u32>>,
    /// Where in its parent each element is that was declared with its place,
    /// by which element of the declaration it is: see `Ui::place`.
    placed: core::cell::RefCell<Vec<Option<Rect>>>,
    /// The parent of each node that began or stopped being placed, until
    /// that parent's reconcile ends.
    replaced: Vec<NodeId>,
    /// Elements declared with a text source this frame, with the version of
    /// it they were declared at, in the order they were declared.
    bound_new: core::cell::RefCell<Vec<DeclaredBound>>,
    /// The rows declared with a hash of what they read, by sequence number,
    /// in the order they were declared.
    rows_new: core::cell::RefCell<Vec<(u32, u64)>>,
    /// What the collections declared for the first time scrolled to, by
    /// sequence number.
    reveals_new: core::cell::RefCell<Vec<(u32, RevealTarget)>>,
    /// For each collection row whose model gave it a revision: the hash of
    /// everything its last declaration read, which the next one compares its
    /// own with to leave the row as it is. Here and not in the node, which
    /// every widget has.
    row_hashes: crate::collections::FastMap<NodeId, u64>,
    /// The nodes that follow a text source.
    bound_nodes: Vec<NodeId>,
    /// The dock being declared or reconciled, whose panels are found by id
    /// wherever they sit. A cell because `Ui` only holds a shared reference
    /// to the context.
    dock: core::cell::Cell<Option<NodeId>>,
    /// The node of each panel's content, by dock and panel id. The content
    /// of a panel whose tab is not selected stays here, parked: its nodes
    /// have no parent and the tree does not reach them. Ordered by id, so
    /// that panels that go in one frame are removed in the same order in
    /// every run: which scope is removed first decides where focus returns.
    panels: HashMap<NodeId, alloc::collections::BTreeMap<String, NodeId>>,
}

/// What nodes send: the handler slab of the application, and what has reached
/// the nodes since the last batch.
#[derive(Default)]
struct Dispatch {
    /// The handler slab of the `App` driving this context, typed by its
    /// message; `None` before an `App` has declared.
    handlers: Option<Box<dyn core::any::Any>>,
    /// What reconcile did to handlers, for the typed code to apply: the
    /// declared handler each node now has, and the slots of removed nodes.
    handler_moves: Vec<(NodeId, Option<u32>)>,
    freed_handlers: Vec<u32>,
    clicks: HashSet<NodeId>,
    /// The clicks a pointer made, as opposed to keys or assistive
    /// technology: a widget that hears pointer events gets no `Activate` for them.
    pointer_clicks: HashSet<NodeId>,
    submitted: HashSet<NodeId>,
    updates: HashMap<NodeId, ControlUpdate>,
    /// Activations, edits and submissions in the order they arrived, beside
    /// the per-kind maps.
    queued: VecDeque<(NodeId, Queued)>,
    /// What each `Queued::Declared` stands for, in the same order.
    declared: Vec<(NodeId, crate::collection::CollectionInput)>,
    /// Nodes whose text the user edited in the batch being resolved.
    text_typed: HashSet<NodeId>,
    /// Events that came before the declaration they have to wait for, and
    /// when they came. The next batch delivers them.
    early: Vec<(Duration, Event)>,
    /// Event areas of the last declaration, and what has reached each of them
    /// since. Both are empty in a view that declares none, and the dispatch
    /// then costs a lookup.
    areas: HashMap<NodeId, crate::EventArea>,
    /// A cell because `Ui` holds the context by a shared reference.
    pending_area_events: core::cell::RefCell<HashMap<NodeId, VecDeque<crate::UiEvent>>>,
}

/// The popup menus, popovers and tooltips on show or about to be.
#[derive(Default)]
pub(crate) struct Overlays {
    pub(crate) popup: Option<PopupState>,
    /// The menus the open popup is a submenu of, outermost first. `popup`
    /// is the innermost, which has the keyboard. Empty whenever `popup` is
    /// none.
    pub(crate) popup_parents: Vec<PopupState>,
    /// The row of an open menu the pointer is resting on, which opens a
    /// submenu or closes the open one when the wait is over.
    menu_dwell: Option<submenu_hover::MenuDwell>,
    new_popovers: Vec<NodeId>,
    hover_since: Option<(NodeId, Duration)>,
    /// The tooltip on show, and what brought it.
    tooltip: Option<(NodeId, overlay_input::Dwell)>,
    /// When a tooltip last went because its widget was left.
    tooltip_left: Option<Duration>,
    /// Has a long popup declare every row, for the test that compares it with
    /// one that does not.
    #[cfg(test)]
    whole_popups: bool,
}

/// What keys and presses leave between events, apart from the focus, the
/// pointer and touch contacts.
struct InputState {
    /// The word or paragraph a double or triple press took in a selectable
    /// label, as a byte range of its text, while that press is held.
    taken_range: Option<(NodeId, core::ops::Range<usize>)>,
    keyboard_pressed: Option<(NodeId, Key)>,
    /// The last press of the pointer, for counting a double and a triple
    /// click.
    last_press: Option<press_count::Press>,
    /// Which press of a quick row the press or release being handled is (1, 2
    /// or 3). Set only while `Context::event` hands one on and for the release
    /// of a double tap, and 1 at every other time, so that a press reaching
    /// `handle_event` another way (touch) is always a single one.
    press_count: u8,
    /// The last press that event areas could hear, for `UiEvent::DoubleClick`.
    heard_press: Option<press_count::HeardPress>,
    /// Source of a drag the host handed to the operating system.
    exported_drag: Option<NodeId>,
    /// The node whose scrollbar the pointer is on, drawn wider.
    bar_hovered: Option<NodeId>,
    /// When a selection drag held outside an editor last scrolled it.
    edge_scroll_at: Option<Duration>,
    /// The text whose find bar's query to focus and select at the next
    /// declaration.
    find_query_wanted: Option<NodeId>,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            taken_range: None,
            keyboard_pressed: None,
            last_press: None,
            press_count: 1,
            heard_press: None,
            exported_drag: None,
            bar_hovered: None,
            edge_scroll_at: None,
            find_query_wanted: None,
        }
    }
}

/// The contacts of a touch screen and what they are turning into.
#[derive(Default)]
struct TouchState {
    /// Whether the events being handled are a contact's, which may yet turn
    /// out to be a pan and no tap.
    touching: bool,
    /// A contact has just touched down: its press leaves the text being
    /// composed alone, since it may yet pan.
    may_pan: bool,
    /// Ordered by id, so that what is done for each is done in one order.
    touches: alloc::collections::BTreeMap<u64, touch_input::Touch>,
    /// When and where the last tap ended, for telling a double tap.
    last_tap: Option<(Duration, Point, Option<NodeId>)>,
    fling: Option<touch_input::Fling>,
    /// The primary button is down in a gesture area that the mouse pans.
    mouse_pan: Option<touch_input::MousePan>,
}

/// What the host has been given and what it has said back, apart from files
/// and the window.
#[derive(Default)]
struct HostLink {
    /// What `Effects::copy` left for the host, what `Effects::paste` asked
    /// for, and what the host last read back.
    clip_out: Option<crate::Clip>,
    paste_requested: bool,
    clip_in: Option<crate::Clip>,
    notifications: Vec<crate::Notification>,
    menu_out: Option<crate::Menu>,
    tray_out: Option<Option<crate::Tray>>,
    /// What the host has been given, so that declaring the same menu or
    /// tray again asks for nothing.
    menu_shown: Option<crate::Menu>,
    /// The view drew `menu_shown` itself in the last frame, in an app bar or
    /// with `Ui::menu_bar`.
    menu_drawn: bool,
    tray_shown: Option<crate::Tray>,
    redraw_requested: bool,
    hot_save: bool,
    hot_state: Option<String>,
}

/// What the host has been asked for among files and images, and what it has
/// answered.
#[cfg(feature = "std")]
#[derive(Default)]
struct FileState {
    file_request: Option<crate::FileRequest>,
    chosen_files: Option<Vec<std::path::PathBuf>>,
    opened_files: Vec<std::path::PathBuf>,
    watched: HashMap<std::path::PathBuf, Watched>,
    watch_requests: Vec<std::path::PathBuf>,
    images: HashMap<std::path::PathBuf, image::LoadedImage>,
    image_requests: Vec<std::path::PathBuf>,
}

/// The window the context is in: its size and zoom, and what its title bar
/// and the host say about it.
struct WindowState {
    /// The view placed a title bar of its own in the last frame, so the
    /// window has no use for the system's.
    frameless: bool,
    /// The window's title, which an app bar shows unless it is given another.
    window_title: String,
    /// What a title bar of the application's own asked the window to do,
    /// what the host says about the window, and the size it was last given.
    window_commands: Vec<crate::WindowCommand>,
    window_info: crate::WindowInfo,
    size: Size,
    /// When and where the title bar was last pressed, for telling a second
    /// press that means "maximize" from two separate ones.
    last_title_press: Option<(Duration, Point)>,
    /// Minimize, maximize and close of a title bar the view draws, for a
    /// host that has to tell the platform where they are. The nodes rather
    /// than their rectangles, because they are found when the tree is
    /// reconciled and only laid out after.
    caption_buttons: [Option<NodeId>; 3],
    /// Every title bar the view draws and every caption button, in the order
    /// they were made: what a modal dialog leaves free.
    captions: Vec<NodeId>,
    resizing: bool,
    /// How much bigger than the system's scale the host draws the window;
    /// see `Context::zoom`.
    zoom: f32,
    /// How many zoom requests of the app this context has applied.
    zoom_applied: u64,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            frameless: false,
            window_title: String::new(),
            window_commands: Vec::new(),
            window_info: crate::WindowInfo::default(),
            size: Size::default(),
            last_title_press: None,
            caption_buttons: [None; 3],
            captions: Vec::new(),
            resizing: false,
            zoom: 1.0,
            zoom_applied: 0,
        }
    }
}

/// What the host and the application configure: the theme and style sheet,
/// the accessibility switches, the language, and the key bindings.
pub(crate) struct Config {
    theme: Theme,
    /// `theme` before the style sheet's tokens: what the sheet is applied to
    /// again when it is replaced.
    base_theme: Theme,
    stylesheet: StyleSheet,
    style_warnings: Vec<String>,
    high_contrast: bool,
    reduced_motion: bool,
    direction: crate::Direction,
    caret_movement: crate::CaretMovement,
    /// The pointer over a widget that takes a press, unless a style says
    /// otherwise; a hand by default.
    pressable_cursor: crate::Cursor,
    bindings: HashMap<String, Option<Shortcut>>,
    /// How many theme, messages, format and binding requests of the app this
    /// context has applied.
    pub(crate) settings: (u64, u64, u64, u64),
    pub(crate) messages: Option<Box<dyn crate::Messages>>,
    pub(crate) format: Option<Box<dyn crate::LocaleFormat>>,
    pub(crate) missing_messages: core::cell::RefCell<Vec<String>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: Theme::dark(),
            base_theme: Theme::dark(),
            stylesheet: StyleSheet::default(),
            style_warnings: Vec::new(),
            high_contrast: false,
            reduced_motion: false,
            direction: crate::Direction::Ltr,
            caret_movement: crate::CaretMovement::Visual,
            pressable_cursor: crate::Cursor::Pointer,
            bindings: HashMap::new(),
            settings: (0, 0, 0, 0),
            messages: None,
            format: None,
            missing_messages: core::cell::RefCell::new(Vec::new()),
        }
    }
}

/// What is moving: animated nodes, the ghosts of removed ones, and images
/// that play.
#[derive(Default)]
struct AnimationState {
    animating_nodes: Vec<NodeId>,
    ghosts: Vec<animation_state::Ghost>,
    progress_memo: Option<animation_state::ProgressMemo>,
    /// Animated images being shown, by the node that shows them. They are
    /// repainted in the order of the table, so it is one that is the same in
    /// every run.
    image_plays: crate::collections::FastMap<NodeId, image::Play>,
}

/// The row a list was last asked to scroll to, and which request that was; see
/// `ListState::reveal_target`.
type RevealTarget = (Option<crate::ItemId>, u32);

/// What the grids and lists of the message form keep between declarations.
#[derive(Default)]
struct CollectionState {
    /// Pending filters each grid declared, read by the next batch.
    grid_filters: core::cell::RefCell<Vec<(NodeId, crate::collection::FilterNote)>>,
    /// The filter delays of grids, by the node of their rows.
    grid_timers: HashMap<NodeId, crate::collection::FilterTimer>,
    /// What grids declared with `data_grid` keep: cursor, sideways scroll
    /// and the cell being edited, by the node of their rows.
    grid_nodes: core::cell::RefCell<HashMap<NodeId, crate::collection::GridNode>>,
    /// Collection input a declaration queued for the next batch.
    grid_pending: core::cell::RefCell<Vec<(NodeId, crate::collection::CollectionInput)>>,
    /// Updates a declaration found for a handler of its own.
    declared_updates: core::cell::RefCell<Vec<(NodeId, ControlUpdate)>>,
    /// The selection a message-form collection last scrolled into view.
    revealed: core::cell::RefCell<HashMap<NodeId, RevealTarget>>,
    /// The top row of each message-form list, kept in place across a reorder.
    list_anchors: core::cell::RefCell<HashMap<NodeId, crate::collection::ListAnchor>>,
    /// The selection each message-form collection last reported as lost, so
    /// an application that keeps it is told once, not every batch.
    lost_selections: core::cell::RefCell<HashMap<NodeId, crate::ItemId>>,
    /// The highlighted match of each command palette, by the name of its
    /// dialog. The first declaration has no node to keep it for, and the
    /// first key can come before the second.
    palettes: core::cell::RefCell<HashMap<String, palette_input::Palette>>,
}

/// What decides whether the view is declared again.
struct Redeclare {
    /// Something the view reads may have changed since it last declared.
    view_stale: bool,
    /// Input arrived that handlers answered in full. It declares the view
    /// through the messages they send, and only when the application does
    /// not say that the view reads nothing those change; see
    /// `App::view_state`.
    view_stale_handled: bool,
    /// Whether the declaration running now read the offset of a scroll area,
    /// as a grid that declares only the rows in view does, and whether the
    /// last one did. A wheel step that moves a plain scroll area declares the
    /// view again only in the second case: nothing else reads the offset.
    reading_scroll: core::cell::Cell<bool>,
    view_reads_scroll: bool,
    /// As `reading_scroll`, for `Ui::focus_from_keyboard`.
    reading_modality: core::cell::Cell<bool>,
    view_reads_modality: bool,
    /// The laid-out widths, and heights (`true`), that something was last
    /// built from, a virtual range for one: in this declaration, or in an
    /// earlier one that a memo has kept since.
    sizes: core::cell::RefCell<crate::collections::FastMap<(NodeId, bool), BuiltFor>>,
    /// Whether the last declaration had something new in it that is to be
    /// built again once layout has seen it.
    awaits_layout: bool,
    /// The containers of this declaration that scale their content to fit,
    /// with the size they were found at, and whether one of them is new.
    fitted: core::cell::RefCell<Vec<(NodeId, Option<Size>)>>,
    fits_new: bool,
    settling: Settling,
    /// What the wheel step in progress moved: a plain scroll area, whose
    /// offset only the kernel uses, and anything else, which the view reads.
    wheel_moved_plain: bool,
    wheel_moved_other: bool,
    /// How many times a new theme or language had everything repainted: a
    /// grid's header is kept by it, besides what the grid gives it.
    looks: u64,
}

/// A width or height that something was built from.
#[derive(Default)]
struct BuiltFor {
    /// `None` from when it is not the node's any longer until something is
    /// built from the node's again.
    size: Option<f32>,
    /// What it was in the declaration before.
    before: Option<f32>,
}

/// The declarations in a row that nothing but what layout did asked for.
#[derive(Default)]
struct Settling {
    rounds: u8,
    /// Whether the last one had every size go back to what it was before it.
    went_back: bool,
}

impl Default for Redeclare {
    fn default() -> Self {
        Self {
            view_stale: true,
            view_stale_handled: false,
            reading_scroll: core::cell::Cell::new(false),
            view_reads_scroll: false,
            reading_modality: core::cell::Cell::new(false),
            view_reads_modality: false,
            sizes: core::cell::RefCell::default(),
            awaits_layout: false,
            fitted: core::cell::RefCell::default(),
            fits_new: false,
            settling: Settling::default(),
            wheel_moved_plain: false,
            wheel_moved_other: false,
            looks: 0,
        }
    }
}

/// What reached a node, in the order of `Context::queued`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Queued {
    Click,
    Update,
    Submit,
    /// What a declaration found about a collection's rows. It has an entry of
    /// its own: input that came later and merged with it would be sent before
    /// what came between the two.
    Declared,
    Area,
    /// The pointer entered (`true`) or left an event area with an `on_hover`.
    Hover(bool),
}

/// Who is hovered, focused and pressed, compared from frame to frame for the
/// nodes the view observed.
#[derive(Clone, Debug, Default)]
pub(crate) struct Interaction {
    hovered: Option<NodeId>,
    focused: Option<NodeId>,
    /// By the pointer, a key or a finger.
    pressed: Vec<NodeId>,
    /// The regions with the pointer and with the focus somewhere inside.
    inside: Vec<NodeId>,
    focus_inside: Vec<NodeId>,
    /// Whether the last input that could move focus was the keyboard.
    keyboard: bool,
}

impl Interaction {
    fn each(&self) -> [&[NodeId]; 5] {
        [
            self.hovered.as_slice(),
            self.focused.as_slice(),
            &self.pressed,
            &self.inside,
            &self.focus_inside,
        ]
    }

    /// The nodes that one of `was` and `is` has and the other has not.
    fn moved<'a>(was: &'a [NodeId], is: &'a [NodeId]) -> impl Iterator<Item = NodeId> + 'a {
        let gone = was.iter().filter(|id| !is.contains(id));
        gone.chain(is.iter().filter(|id| !was.contains(id)))
            .copied()
    }
}

#[cfg(test)]
mod tests;
