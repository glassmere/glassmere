//! The public records the tree hands out: identities, roles, events, actions
//! and statistics.

use super::*;
use alloc::string::String;
use alloc::vec::Vec;

/// Monotonic within a Context; a removed node's identity is never reused there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(pub u64);

bitflags::bitflags! {
    /// Kinds of work a change asks for. The context collects them while a
    /// declaration or input runs and decides from them what to redo; a
    /// declaration reports what it needed in `FrameStats::dirty`, and for one node
    /// in `NodeDetails::changed`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Dirty: u8 {
        /// Nodes were created, removed or reordered.
        const TREE = 1;
        /// A style, or what text properties resolve to, changed.
        const STYLE = 2;
        /// Sizes or positions may have changed, so layout has to run again.
        const LAYOUT = 4;
        /// Appearance changed, so the scene has to be painted again.
        const PAINT = 8;
        /// What assistive technology is told changed: roles, names, values,
        /// states, focus or bounds.
        const ACCESSIBILITY = 16;
        /// Text, or a font property that affects how it is shaped, changed, so
        /// it has to be measured again.
        const TEXT = 32;
    }
}

/// What a node is to assistive technology and to the keyboard. The tree
/// derives it from the widget; a widget of the application's own declares it
/// in its `Semantics`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Role {
    /// A container with no meaning of its own. What layout containers and
    /// widgets with no more specific role report.
    #[default]
    Group,
    /// Static text, including rich text.
    Label,
    /// A button, a disclosure triangle or a link.
    Button,
    /// A container that scrolls its content.
    ScrollView,
    /// A single-line text field.
    TextInput,
    /// A text area, a code editor or a rich text editor.
    MultilineTextInput,
    /// A single-line text field whose text is masked.
    PasswordInput,
    /// A check box, or a switch when `Semantics::switch` is set.
    Checkbox,
    /// A radio button.
    Radio,
    /// A value chosen on a scale by moving a thumb.
    Slider,
    /// A field that opens a list of choices.
    ComboBox,
    /// A button that opens a menu.
    MenuButton,
    /// The panel of a menu or context menu.
    Menu,
    /// A list of choices: the popup of a combo box or an autocomplete
    /// field, or a list collection.
    ListBox,
    /// One choice in a list box, or a row of a list collection.
    Option,
    /// An item of a menu, including one that opens a submenu.
    MenuItem,
    /// A tree collection.
    Tree,
    /// A row of a tree collection.
    TreeItem,
    /// A table of rows and columns: a grid widget, or the month of a calendar.
    Grid,
    /// A row of a grid, or a week of a calendar.
    Row,
    /// The rows of a grid collection, between its header and its end.
    RowGroup,
    /// A cell of a grid, or a day of a calendar.
    Cell,
    /// The header of a grid column, or a weekday heading of a calendar.
    ColumnHeader,
    /// A dialog, or the calendar popup of a date picker.
    Dialog,
    /// The strip that holds a set of tabs.
    TabList,
    /// One tab of a tab list; it is selected or not.
    Tab,
    /// The content that a tab shows.
    TabPanel,
    /// A divider or handle that resizes the panes beside it.
    Splitter,
    /// An image that has an accessible name. An image without one is
    /// decorative and reports as a [`Role::Group`].
    Image,
    /// A text field for a number, which `Action::Increment` and
    /// `Action::Decrement` step.
    SpinButton,
    /// A toast, a progress bar or a spinner; error toasts are `Alert`.
    Status,
    /// A toast that is announced at once, which is how an error toast is
    /// reported.
    Alert,
}

impl Role {
    /// Whether a widget of the application's own with this role is pressed:
    /// clicked, and activated with Enter or Space. A slider or a dial is
    /// moved rather than pressed, and takes its own events.
    pub(crate) fn is_pressed(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::Checkbox
                | Self::Radio
                | Self::Tab
                | Self::MenuButton
                | Self::MenuItem
                | Self::Option
        )
    }
}

/// What a node is, for the keyboard, the accessibility tree and the tests.
/// A widget of the application's own fills this in itself; `value` and
/// `numeric` are what assistive technology reads out, so a dial that reports
/// neither is a dial that says nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Semantics {
    /// What the node is.
    pub role: Role,
    /// The accessible name: what assistive technology calls the node.
    pub label: String,
    /// Whether the node ignores input.
    pub disabled: bool,
    /// Joins the tab order and can be given the keyboard, whatever the role.
    pub focusable: bool,
    /// What it holds, read out after the label.
    pub value: Option<String>,
    /// What it holds on a scale, for a slider or a dial.
    pub numeric: Option<NumericValue>,
    /// Whether it is on, for a checkbox or a switch of the application's own.
    /// `None` is a widget that has no such state.
    pub checked: Option<bool>,
    /// Whether it is the chosen one, for a radio button, a tab or an option.
    pub selected: Option<bool>,
    /// Whether what it opens is open, for a disclosure or a menu button.
    pub expanded: Option<bool>,
    /// A `Checkbox` that is announced as a switch, which assistive technology
    /// reads as "on" and "off" where a checkbox is "checked". Every
    /// `Ui::switch` has it; a switch of the application's own sets it.
    pub switch: bool,
}

/// What the tree says about one node: its place in the hierarchy, its
/// geometry and its semantics. A copy, taken by `Context::node` or
/// `Context::snapshots`; it does not change when the node does.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct NodeSnapshot {
    /// The node's identity.
    pub id: NodeId,
    /// The node's parent; `None` for the root.
    pub parent: Option<NodeId>,
    /// The node's children in order. Children that are not reported, such as
    /// hidden ones, are left out.
    pub children: Vec<NodeId>,
    /// The node's box in logical pixels, in window coordinates, with the
    /// offsets of its scrolled ancestors already applied. It can reach outside
    /// the visible area; see `clip`.
    pub bounds: Rect,
    /// The role and states that come from the node's widget.
    pub semantics: Semantics,
    /// Whether the node has keyboard focus.
    pub focused: bool,
    /// The part of the window, in logical pixels, in which the node can be
    /// seen: the clips of its ancestors applied to its own box. Hit testing
    /// uses it.
    pub clip: Rect,
    /// How far the node is scrolled, for the nodes that scroll: scroll views,
    /// popup panels and collections. `None` for the rest.
    pub scroll: Option<ScrollState>,
    /// What the node holds, read out after its label. A text field gives its
    /// text as it is shown, a password field its bullets; a text area or a rich
    /// editor the line or block the caret is in; a combo box its chosen item; a
    /// determinate progress bar a percentage. A widget of the application's own
    /// gives what its semantics say.
    pub value: Option<String>,
    /// Whether the node is on, for a check box or a switch. `None` for a node
    /// with no such state.
    pub checked: Option<bool>,
    /// Whether the node is the chosen one, for a radio button, a tab, a
    /// calendar day, a collection row or an option. `None` for a node with no
    /// such state.
    pub selected: Option<bool>,
    /// The node's value on a scale: a slider, a number field, a progress
    /// bar (as a percentage from 0 to 100), a splitter (its size, or its
    /// position as a percentage) or a widget of the application's own that
    /// reports one.
    pub numeric: Option<NumericValue>,
    /// Set for toasts.
    pub live: Option<Live>,
    /// Whether what the node opens is open: a disclosure, a menu button, a
    /// combo box, a submenu, an autocomplete field or an expandable collection
    /// row. `None` for a node that opens nothing.
    pub expanded: Option<bool>,
    /// The descendant that has the keyboard's attention while focus stays on
    /// this node: the highlighted item of an open popup or menu, the day with
    /// the cursor in a calendar, or the selected row of a collection.
    pub active_descendant: Option<NodeId>,
    /// The selection of a single-line text field, as byte offsets into its
    /// text. `None` for a node without such an editor.
    pub text_selection: Option<TextSelection>,
    /// Whether the node is a popup panel or a popover, which paints over the
    /// rest of the window.
    pub is_popup: bool,
    /// A modal dialog layer; assistive technology treats it as modal.
    pub modal: bool,
    /// Tooltip text, exposed as the accessible description.
    pub description: Option<String>,
    /// Splitter dividers report the axis their panes are laid out along.
    pub orientation: Option<crate::Axis>,
    /// Where the node sits in a list, tree, grid or calendar, and how big the
    /// collection is. `None` for a node outside one.
    pub collection: Option<CollectionInfo>,
    /// Whether the node is a drag source or a drop target, and the state of the
    /// drag. `None` for a node that is neither.
    pub drag: Option<crate::DragInfo>,
}

/// A place in an editor's text: a paragraph and a byte offset into its text.
/// A single-line field has one paragraph, a text area numbers its paragraphs
/// by document line and a rich editor by block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditorPoint {
    /// The paragraph, counting from zero.
    pub paragraph: usize,
    /// The offset in bytes from the start of the paragraph's text.
    pub byte: usize,
}

/// The text of an editor as assistive technology navigates it: one entry per
/// shaped line, with the selection. A text area declares only the lines
/// around its view, so only those are here.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct EditorText {
    /// The shaped lines, in document order.
    pub lines: Vec<EditorLine>,
    /// Absent when an end of the selection is in a line that is not declared.
    pub selection: Option<EditorSelection>,
}

/// The ends of a selection; a caret has both in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorSelection {
    /// Where the selection started, which stays put as it grows or shrinks.
    pub anchor: EditorPoint,
    /// Where the selection ends, which is where the caret is.
    pub focus: EditorPoint,
}

/// One visual line of an editor, in window coordinates.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct EditorLine {
    /// The paragraph the line belongs to, and the byte offset in it where the
    /// line starts. A wrapped paragraph has several lines.
    pub paragraph: usize,
    /// The offset in bytes where the line starts in its paragraph's text.
    pub start: usize,
    /// The line's text. The last line of a paragraph that is followed by
    /// another one ends in a line break.
    pub text: String,
    /// The line's box in logical pixels, in window coordinates.
    pub bounds: Rect,
    /// Whether the line runs right to left.
    pub rtl: bool,
    /// The selectable characters (grapheme clusters) of `text` in reading
    /// order. Their lengths add up to the length of `text`.
    pub characters: Vec<EditorCharacter>,
    /// Byte offsets in `text` where a word starts.
    pub word_starts: Vec<usize>,
}

/// One selectable character of an editor line.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct EditorCharacter {
    /// Length in bytes, 255 at most.
    pub len: usize,
    /// Distance from the line's start edge, along its direction, and the
    /// advance. Both are in pixels of the logical window.
    pub position: f32,
    /// The character's advance, in the same units as `position`.
    pub width: f32,
}

/// Where a node sits in a list, tree, grid or calendar. Which fields are
/// set depends on what the node is: a collection, one of its rows, a grid, a
/// cell or a calendar day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CollectionInfo {
    /// The application's identity for the item the row shows. `None` for
    /// anything that is not a collection row.
    pub item: Option<crate::ItemId>,
    /// The position of the row or cell, counting from zero. For a cell, the
    /// index of its row; for a calendar day, the row below the weekday headings
    /// is 1.
    pub index: usize,
    /// How many items the collection has, counting the ones that are not
    /// declared because they are out of view. For a grid, its number of rows.
    /// Zero where it does not apply.
    pub total: usize,
    /// How deeply a tree row is nested, counting from 1 for the top level.
    /// Zero outside a tree.
    pub level: usize,
    /// The column of a grid cell or calendar day, counting from zero.
    pub column: Option<usize>,
    /// How many columns a grid or a calendar has.
    pub columns: Option<usize>,
    /// The direction the column of a header cell is sorted in, if it is.
    pub sort: Option<crate::SortDirection>,
}

/// How assistive technology announces a node whose content appears on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live {
    /// Announced when assistive technology has finished what it is saying.
    Polite,
    /// Announced at once, interrupting what is being said.
    Assertive,
}

/// A value on a scale, as assistive technology reads it out for a slider or
/// a dial.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumericValue {
    /// The current value.
    pub value: f64,
    /// The smallest value the scale allows.
    pub min: f64,
    /// The largest value the scale allows.
    pub max: f64,
    /// How far `Action::Increment` and `Action::Decrement` move the value.
    pub step: f64,
}

/// How far a scrolling node is scrolled on each axis, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollState {
    /// Vertical offset and how far it can go.
    pub offset: f32,
    /// The largest vertical offset: how far the content reaches past the
    /// viewport.
    pub maximum: f32,
    /// Horizontal offset from the start side (the left, or the right in a
    /// right-to-left container) and how far it can go.
    pub offset_x: f32,
    /// The largest horizontal offset.
    pub maximum_x: f32,
}

/// Actions from accessibility or another host use the same retained identities
/// and activation queue as pointer and keyboard input. Removed IDs are ignored.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Action {
    /// Gives the node keyboard focus, if it can take it.
    Focus,
    /// Does what a click on the node does, such as pressing a button or
    /// toggling a check box.
    Activate,
    /// Scrolls vertically by a number of logical pixels. Positive moves toward
    /// the end of the content.
    ScrollBy(f32),
    /// Scrolls vertically to an offset in logical pixels from the top.
    ScrollTo(f32),
    /// Horizontal, in physical direction: positive moves the view right.
    ScrollByX(f32),
    /// Horizontal offset from the start side.
    ScrollToX(f32),
    /// Scrolls the node's scrolling ancestors until the node is visible.
    ScrollIntoView,
    /// Replaces the text of a text field.
    SetText(String),
    /// Sets the value of a slider, a number field or a splitter. A splitter
    /// divider takes a percentage from 0 to 100; a sizer takes a size.
    SetNumber(f64),
    /// Raises a slider or number field by one step.
    Increment,
    /// Lowers a slider or number field by one step.
    Decrement,
    /// Opens what the node controls: a menu, a combo box popup, a disclosure,
    /// or a tree row's children.
    Expand,
    /// Closes what the node controls, as `Expand` opens it.
    Collapse,
    /// Moves the caret, or selects from `anchor` to `focus`, in an editor.
    SetSelection {
        /// Where the selection starts.
        anchor: EditorPoint,
        /// Where it ends, and where the caret goes.
        focus: EditorPoint,
    },
    /// Picks up a drag source, as pressing it and moving would.
    StartDrag,
    /// Delivers the drag in progress to a drop target.
    Drop,
}

/// The keys the tree acts on. A host translates its own key events into
/// these; what a key does depends on the widget that has focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Key {
    /// Moves focus to the next widget, or to the previous one with `shift`.
    Tab,
    /// Activates the focused widget, on release.
    Enter,
    /// Activates the focused widget, on release.
    Space,
    /// Cancels a press, closes a popup, popover or menu, and ends a drag.
    Escape,
    /// Moves up: through a list or menu, or a caret a line, or scrolls the
    /// focused viewport.
    ArrowUp,
    /// Moves down: through a list or menu, or a caret a line, or scrolls the
    /// focused viewport.
    ArrowDown,
    /// Moves or scrolls up by about a page.
    PageUp,
    /// Moves or scrolls down by about a page.
    PageDown,
    /// Goes to the start: of a line, a list or a scroll range.
    Home,
    /// Goes to the end: of a line, a list or a scroll range.
    End,
    /// Moves left: the caret in a text field, or a slider. In an open menu it
    /// leaves a submenu (or enters one, in a right-to-left window).
    ArrowLeft,
    /// Moves right: the caret in a text field, or a slider. In an open menu it
    /// opens the highlighted submenu (or leaves one, in a right-to-left window).
    ArrowRight,
    /// Deletes before the caret in a text field.
    Backspace,
    /// Deletes after the caret in a text field.
    Delete,
    /// The Menu key or Shift+F10.
    ContextMenu,
    /// Starts editing the current cell of a grid.
    F2,
}

/// What a host feeds a context: pointer, keyboard, text, touch and window
/// events, in logical pixels. `Context::event` delivers one and says whether
/// it changed anything.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Event {
    /// The mouse pointer moved to a point in logical window pixels.
    PointerMoved(Point),
    /// The mouse pointer left the window. Hover clears; a press that is held
    /// stays captured until release.
    PointerLeft,
    /// The primary mouse button went down at the pointer's last position.
    PointerDown,
    /// The primary button went down with Shift held, which extends a
    /// selection in a text field.
    PointerDownWithShift,
    /// The primary button was released.
    PointerUp,
    /// A key went down.
    KeyDown {
        /// The key.
        key: Key,
        /// Whether Shift is held.
        shift: bool,
        /// Whether this is an auto-repeat of a key already held.
        repeat: bool,
    },
    /// A key was released. Enter and Space activate on this event.
    KeyUp(Key),
    /// The window lost focus. Presses and drags end.
    FocusLost,
    /// Logical pixels. Positive `delta_y` moves toward the end of content;
    /// positive `delta_x` moves the view to the right.
    Scroll {
        /// Horizontal scroll, positive toward the right.
        delta_x: f32,
        /// Vertical scroll, positive toward the end of the content.
        delta_y: f32,
    },
    /// An edit for the focused text field: typed text, a deletion, a caret
    /// move or input method composition.
    Text(TextEdit),
    /// A shortcut the user pressed. It activates the enabled command bound to
    /// it.
    Shortcut(crate::Shortcut),
    /// A command chosen somewhere outside the window: a native menu, a tray
    /// icon, or an application's own path to it. Activates the command
    /// declared with this id, as its button would.
    Command(String),
    /// The host supplies a logical drop point for external data.
    DropAt {
        /// Where the data was dropped, in logical window pixels.
        position: Point,
        /// What was dropped.
        payload: crate::DragPayload,
    },
    /// A context-menu request (right click) at a logical point.
    ContextMenu(Point),
    /// A command for the focused code editor, such as find or add cursor.
    Editor(crate::EditorCommand),
    /// A finger or a pen. Each contact is a pointer of its own, told apart by
    /// `id`, which the host may reuse once the contact has ended.
    Touch {
        /// Tells the contacts apart.
        id: u64,
        /// What the contact is doing.
        phase: TouchPhase,
        /// Where the contact is, in logical window pixels.
        position: Point,
        /// Pressure from 0 to 1, where the device reports it.
        force: Option<f32>,
        /// Tilt and buttons, for a pen that reports them.
        pen: Option<Pen>,
    },
    /// A pinch on a trackpad, or Ctrl with the wheel, for the gesture area
    /// under the pointer: 1.1 is a tenth larger. Not handled when there is no
    /// such area, so that a host can fall back to scrolling.
    Zoom(f32),
    /// A turn on a trackpad for the gesture area under the pointer, in
    /// clockwise radians.
    Rotate(f32),
}

/// What the latest declaration did and what it cost: nodes made, kept and
/// removed, layout and paint work, and how long each phase took. Reset at
/// the start of each declaration; `Context::stats` returns it.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct FrameStats {
    /// Nodes created.
    pub created: usize,
    /// Nodes matched with one from the previous declaration.
    pub reused: usize,
    /// Nodes removed, counting every descendant of a removed subtree.
    pub removed: usize,
    /// Subtrees `Ui::memo` kept without declaring them again.
    pub skipped: usize,
    /// How many text measurements the declaration made.
    pub text_measures: usize,
    /// Number of root layout requests (Taffy caches unchanged subtrees internally).
    pub layout_passes: usize,
    /// Whether the scene was assembled again this frame.
    pub scene_rebuilt: bool,
    /// The work this declaration needed, collected across the frame.
    pub dirty: Dirty,
    /// Nodes whose paint was generated again.
    pub paint_nodes: usize,
    /// Nodes whose cached paint was reused as it was.
    pub paint_cache_hits: usize,
    /// Monotonic declaration counter for this context.
    pub frame: u64,
    /// CPU time spent running the view and reconciling the tree.
    pub declare: Duration,
    /// CPU time spent in layout and bounds propagation; zero when skipped.
    pub layout: Duration,
    /// CPU time spent generating and flattening paint chunks; zero when skipped.
    pub paint: Duration,
    /// CPU time the text measurer spent shaping and measuring, which is part
    /// of declare, layout and paint rather than extra to them.
    pub shaping: Duration,
    /// Elements the view built this frame. Each one is a declaration the
    /// framework allocated and threw away, so this is what a frame costs in
    /// allocation, and what `Ui::memo` saves.
    pub elements: usize,
    /// Bytes of keys and text those elements carried.
    pub element_bytes: usize,
    /// Whether the view ran this frame. An `App` declares only when
    /// something it reads may have changed; `Context::run` always does.
    pub declared: bool,
    /// Messages the batch delivered to `App::update`.
    pub messages: usize,
}

/// What the framework is holding on the CPU. Counted by walking the tree, so
/// it is exact for what it names and silent about what it cannot see: the
/// layout engine's own arena, the allocator's overhead, and the glyph atlas,
/// which lives on the GPU behind glyphon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct MemoryReport {
    /// How many nodes the tree holds.
    pub nodes: usize,
    /// The nodes themselves, without what they point at.
    pub node_bytes: usize,
    /// Text, keys and resolved style strings the nodes hold.
    pub text_bytes: usize,
    /// Primitives in the last scene, and what they occupy.
    pub scene_primitives: usize,
    /// Bytes the primitives of the last scene occupy.
    pub scene_bytes: usize,
    /// Nodes holding a paint cache, and the primitives in those caches.
    pub cached_nodes: usize,
    /// Primitives held in those paint caches.
    pub cached_primitives: usize,
    /// Decoded images kept, and their pixels.
    pub images: usize,
    /// Bytes of decoded pixels the images occupy.
    pub image_bytes: usize,
}

/// Inspector-facing facts about one node that ordinary semantics do not carry.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct NodeDetails {
    /// Explicit key, or the declaring call site as `file.rs:line:column`,
    /// with `#n` for the n-th repeat of one site.
    pub key: String,
    /// Whether the key was given with `Ui::keyed` rather than taken from
    /// the call site.
    pub explicit: bool,
    /// The widget kind of the node, by name, such as `Button` or `Scroll`.
    pub kind: String,
    /// The text the node was declared with, such as a label's content or a
    /// button's caption; empty if it has none.
    pub text: String,
    /// The node's style as declared, before text properties are inherited.
    pub style: Style,
    /// Text properties after inheritance from ancestors and the theme.
    pub resolved: ResolvedText,
    /// What the most recent declaration changed on this node; empty if untouched.
    pub changed: Dirty,
    /// Whether this node's paint chunk was regenerated by the most recent declaration.
    pub painted: bool,
}
