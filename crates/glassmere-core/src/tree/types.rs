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
    /// declaration or input runs. Layout runs only when `LAYOUT` was collected
    /// and painting only when `PAINT` was; the others are reported and decide
    /// nothing. The set a frame collected is in `FrameStats::dirty`, and what a
    /// declaration changed on one node is in `NodeDetails::changed`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Dirty: u8 {
        /// Nodes were created, removed or reordered.
        const TREE = 1;
        /// A node's declared style changed, or a new theme, message source or
        /// number format asked for everything to be drawn again. Text
        /// properties a node inherits are not counted: a change in them is
        /// `TEXT` and `PAINT` on the node.
        const STYLE = 2;
        /// Sizes or positions may have changed, so layout has to run again.
        const LAYOUT = 4;
        /// Appearance changed, so the scene has to be painted again.
        const PAINT = 8;
        /// What assistive technology reads may have changed: a node's text,
        /// control, enabled state or tooltip, focus, a scroll offset or
        /// bounds.
        const ACCESSIBILITY = 16;
        /// A node's text, or the font, size, weight, alignment, spacing,
        /// wrapping or direction it is shaped with, changed. A node that
        /// shows text is measured again.
        const TEXT = 32;
    }
}

/// What a node is to assistive technology. The tree derives it from the
/// widget; a widget of the application's own declares it in its `Semantics`,
/// where `Button`, `Link`, `Checkbox`, `Radio`, `Tab`, `MenuButton`,
/// `MenuItem` and `Option` also make it a widget that is pressed: clicked, and
/// activated with Enter or Space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Role {
    /// A container with no meaning of its own. What layout containers and
    /// widgets with no more specific role report.
    #[default]
    Group,
    /// Static text, including rich text.
    Label,
    /// A button or a disclosure triangle.
    Button,
    /// A link: `Ui::link`.
    Link,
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
    /// A field that opens a popup: a list of choices, or the calendar of a
    /// date picker.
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
    /// A table of rows and columns: a data grid, or the month of a calendar.
    Grid,
    /// A row of a grid, or a week of a calendar.
    Row,
    /// The collection of a data grid that holds its data rows; the header
    /// cells are outside it.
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
    /// The divider between the two panes of a split, or the handle that
    /// resizes a data grid column.
    Splitter,
    /// An image that has an accessible name. An image without one is
    /// decorative and reports as a [`Role::Group`].
    Image,
    /// A text field for a number, which `Action::Increment` and
    /// `Action::Decrement` step.
    SpinButton,
    /// A toast; error toasts are `Alert`.
    Status,
    /// A toast that is an assertive live region, which is how an error toast
    /// is reported.
    Alert,
    /// A row of tool buttons: `Ui::toolbar`. Arrow keys move between them.
    Toolbar,
    /// The strip along the bottom of a window that tells what the
    /// application is doing: `Ui::status_bar`.
    StatusBar,
    /// A progress bar, which has a value between 0 and 100 when the work can
    /// say how far it is; a progress bar without one, and a spinner, are busy.
    ProgressBar,
}

impl Role {
    /// Whether a widget of the application's own with this role is pressed:
    /// clicked, and activated with Enter or Space. A slider or a dial is
    /// moved rather than pressed, and takes its own events.
    pub(crate) fn is_pressed(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::Link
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
    /// Whether it is the chosen one, for a radio button, a tab, an option or a
    /// button that stays on, which a screen reader reads as pressed.
    pub selected: Option<bool>,
    /// Whether what it opens is open, for a disclosure or a menu button.
    pub expanded: Option<bool>,
    /// A `Checkbox` that is reported to assistive technology as a switch
    /// rather than a check box. Every `Ui::switch` has it; a switch of the
    /// application's own sets it.
    pub switch: bool,
    /// A text area, a code editor or a rich editor whose text can be selected
    /// and copied but not changed.
    pub read_only: bool,
    /// Work is going on whose end it cannot say: a spinner, or a progress bar
    /// with no value.
    pub busy: bool,
    /// A short hint for a text field that is empty, such as an example of what
    /// to type, which assistive technology reads after the name. Empty for
    /// none. It never stands in for `label`.
    pub placeholder: String,
}

/// What the tree says about one node: its place in the hierarchy, its
/// geometry and its semantics. A copy, taken by `Context::node` or
/// `Context::snapshots`; it does not change when the node does.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct NodeSnapshot {
    /// The node's identity.
    pub id: NodeId,
    /// The node's parent; `None` for the root, and for dock panel content
    /// that is parked because its tab is not the selected one.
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
    /// seen: its own box cut by the clips of its ancestors, or, for a popup
    /// panel or a popover, by the window. Empty for a hidden node. Hit testing
    /// uses it.
    pub clip: Rect,
    /// How far the node is scrolled, for the nodes that scroll: scroll views,
    /// popup panels and collections. `None` for the rest.
    pub scroll: Option<ScrollState>,
    /// What the node holds, read out after its label. A text field gives its
    /// text, including what was typed since the last declaration, and a
    /// password field one bullet for each character, or its text while it is
    /// revealed; a text area or a rich editor gives the line or block the
    /// caret is in; a combo box its
    /// chosen item; a determinate progress bar a whole-number percentage such
    /// as `40%`; a date picker its date as written, if it has one. A widget of
    /// the application's own gives what its semantics say.
    pub value: Option<String>,
    /// Whether the node is on, for a check box or a switch, or what the
    /// semantics of a widget of the application's own say. `None` for a node
    /// with no such state.
    pub checked: Option<bool>,
    /// Whether the node is the chosen one, for a radio button, a tab, a
    /// calendar day, a collection row, an option or a button with
    /// `Button::selected`. `None` for a node with no such state.
    pub selected: Option<bool>,
    /// The node's value on a scale: a slider, a number field, a determinate
    /// progress bar (as a percentage from 0 to 100), a splitter divider (its
    /// position as a percentage from 0 to 100), a data grid column sizer (its
    /// width) or a widget of the application's own that reports one.
    pub numeric: Option<NumericValue>,
    /// Set for toasts.
    pub live: Option<Live>,
    /// Whether what the node opens is open: a disclosure, a menu button, a
    /// combo box or date picker, a submenu, an autocomplete field or an
    /// expandable collection row. `None` for a node that opens nothing.
    pub expanded: Option<bool>,
    /// The descendant that has the keyboard's attention while focus stays on
    /// this node: the highlighted item of an open popup or menu, the day with
    /// the cursor in a calendar or in the open popup of a date picker, or the
    /// selected row of a collection.
    pub active_descendant: Option<NodeId>,
    /// The selection of a single-line text field or of selectable text, as
    /// byte offsets into its text. `None` for a node without such an editor.
    pub text_selection: Option<TextSelection>,
    /// Whether the node is a popup panel or a popover, which paints over the
    /// rest of the window.
    pub is_popup: bool,
    /// A modal dialog layer; assistive technology treats it as modal.
    pub modal: bool,
    /// The accessible description: the error or help of the form field the
    /// node is the control of, else its tooltip text, else the hint written
    /// beside a menu item or the shortcut of a command button.
    pub description: Option<String>,
    /// The keys that run the node from anywhere, as written beside it: a
    /// menu item's hint, a command palette row's or a command button's
    /// shortcut. It is not part of the label.
    pub shortcut: Option<String>,
    /// The node is the control of a form field with an error; see
    /// [`FormField::error`](crate::FormField::error).
    pub invalid: bool,
    /// The node is the control of a form field that must be filled in; see
    /// [`FormField::required`](crate::FormField::required).
    pub required: bool,
    /// The label a form field shows for the node, when the node is the control
    /// of a [`FormField`](crate::FormField) that has one: the label names the
    /// control unless it has a name of its own. `None` for every other node,
    /// the label itself included.
    pub labelled_by: Option<NodeId>,
    /// Splitter dividers report the axis their panes are laid out along, and
    /// a data grid column sizer reports `Horizontal`.
    pub orientation: Option<crate::Axis>,
    /// Where the node sits in a list, tree, grid, calendar or tab strip or in
    /// a long menu, and how big that is. `None` for a node outside one.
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
    /// The line's text, as far as the next line starts: the spaces it wraps
    /// at and the line break after it are its last characters, though nothing
    /// is drawn of them. The last line of a paragraph that is followed by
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

/// Where a node sits in a list, tree, grid, calendar or tab strip, or in an
/// open menu or drop-down list of more than 100 items, which has only the rows
/// in view in the tree. Which fields are set depends on what the node is: a
/// collection, one of its rows, a row of a menu, a grid, a cell, a calendar
/// day or a tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CollectionInfo {
    /// The application's identity for the item the row shows. `None` for
    /// anything that is not a collection row.
    pub item: Option<crate::ItemId>,
    /// The position of the row or cell, counting from zero. For a data grid
    /// cell, the index of its row in the model, which is 0 for a header cell as
    /// well as for the first data row, and counts a footer row after the data
    /// rows. For a calendar day or week, the row of weekday headings is 0 and
    /// the first week is 1. For a tab, its place in the strip. For a row of a
    /// menu or drop-down list, its place with the separators left out.
    pub index: usize,
    /// How many items the collection has, counting the ones that are not
    /// declared because they are out of view. For a data grid, its number of
    /// rows, footer rows included and header rows not; for a calendar, its
    /// weeks and the row of weekday headings; for a tab, the strip's tabs; for a
    /// row of a menu or drop-down list, the items that are not separators.
    /// Zero where it does not apply.
    pub total: usize,
    /// How deeply a collection row is nested: `ListModel::depth` of the row
    /// plus 1, so 1 is the top level, which is where a list leaves every row.
    /// Zero for a node that is not a collection row.
    pub level: usize,
    /// The column of a data grid cell or header cell, a calendar day or a
    /// calendar weekday heading, counting from zero.
    pub column: Option<usize>,
    /// How many columns a data grid shows, or a calendar has.
    pub columns: Option<usize>,
    /// The direction the column of a header cell is sorted in, if it is.
    pub sort: Option<crate::SortDirection>,
}

/// How assistive technology announces a node whose content appears on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live {
    /// Passed on to assistive technology as a polite live region, which is
    /// what a toast other than an error is.
    Polite,
    /// Passed on to assistive technology as an assertive live region, which is
    /// what an error toast is.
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
    /// The size of one step. `Action::Increment` and `Action::Decrement` move
    /// a slider or a number field by it. A progress bar, a splitter divider and
    /// a column sizer report one too, but those two actions do nothing to them.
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
    /// Gives the node keyboard focus, if it can take it. On a collection row
    /// it selects the row and focuses the collection. A row of an open menu or
    /// list is highlighted, and what opened it keeps the focus.
    Focus,
    /// Does what a click on the node does, such as pressing a button or
    /// toggling a check box.
    Activate,
    /// Scrolls a scroll view, popup, collection or editor vertically by a
    /// number of logical pixels. Positive moves toward the end of the content.
    /// The offset stays within the scrollable range, and the action is not
    /// taken when the offset does not change.
    ScrollBy(f32),
    /// Scrolls vertically to an offset in logical pixels from the top, kept
    /// within the scrollable range like `ScrollBy`.
    ScrollTo(f32),
    /// Horizontal, in physical direction: positive moves the view right.
    ScrollByX(f32),
    /// Horizontal offset from the start side.
    ScrollToX(f32),
    /// Scrolls the scroll views, popups, collections and tab strips around the
    /// node so that it comes into view, as far as their ranges allow. Not taken
    /// when nothing needed to move.
    ScrollIntoView,
    /// Replaces the text of a single-line text field.
    SetText(String),
    /// Sets the value of a slider, a number field, a splitter divider or a
    /// column sizer. A slider keeps the value within its range and on its
    /// step. A number field takes it as typed text and commits it as Enter
    /// does. A divider takes a percentage from 0 to 100, kept within the
    /// minimum sizes of its panes; a sizer takes a width in logical pixels,
    /// kept between its minimum and maximum.
    SetNumber(f64),
    /// Raises a slider or number field by one step.
    Increment,
    /// Lowers a slider or number field by one step.
    Decrement,
    /// Opens what the node controls: a menu or submenu, a combo box or date
    /// picker popup, a disclosure, or a tree row's children.
    Expand,
    /// Closes what the node controls, as `Expand` opens it.
    Collapse,
    /// Moves the caret, or selects from `anchor` to `focus`, in a single-line
    /// text field (not a password field), a text area or a rich editor, and
    /// focuses it. Not taken while text is being composed.
    SetSelection {
        /// Where the selection starts.
        anchor: EditorPoint,
        /// Where it ends, and where the caret goes.
        focus: EditorPoint,
    },
    /// Picks up a drag source, as pressing it and moving would.
    StartDrag,
    /// Delivers the drag in progress to a drop target. Not taken when no drag
    /// is under way or the target does not accept what is dragged.
    Drop,
}

/// The keys the tree acts on. A host translates its own key events into
/// these; what a key does depends on the widget that has focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Key {
    /// Moves focus to the next focusable widget, or to the previous one with
    /// `shift`. A text area or code editor that is not read-only indents with
    /// it instead (outdents with `shift`), unless Escape was the last key the
    /// editor took.
    Tab,
    /// Presses the focused button, check box, link or other widget that takes
    /// a press, which activates on release. In a single-line field it submits
    /// the text, in a text area or rich editor that is not read-only it
    /// starts a new line, and with a menu or list popup open it chooses the
    /// highlighted row.
    Enter,
    /// Presses the focused widget that takes a press, other than a link, which
    /// activates on release. With a menu or combo box popup open it chooses
    /// the highlighted row.
    Space,
    /// Cancels a press, closes a popup, popover or menu, ends a drag, and
    /// asks a dismissible dialog to close.
    Escape,
    /// Moves up: the current row of a list, the highlight of a menu, the caret
    /// of a text area or rich editor by a line, or the scroll position of the
    /// nearest scroll view around the focus. A slider or number field takes it as
    /// one step up.
    ArrowUp,
    /// Moves down: the current row of a list, the highlight of a menu, the
    /// caret of a text area or rich editor by a line, or the scroll position
    /// of the nearest scroll view around the focus. A slider or number field
    /// takes it as one step down.
    ArrowDown,
    /// Moves or scrolls up by about a page. A slider or number field takes it
    /// as ten steps up.
    PageUp,
    /// Moves or scrolls down by about a page. A slider or number field takes it
    /// as ten steps down.
    PageDown,
    /// Goes to the start: of a line, a list, a menu or a scroll range, or to a
    /// slider's minimum.
    Home,
    /// Goes to the end: of a line, a list, a menu or a scroll range, or to a
    /// slider's maximum.
    End,
    /// Moves left: the caret in a text field, or a slider. In an open menu it
    /// leaves a submenu (or enters one, in a right-to-left window).
    ArrowLeft,
    /// Moves right: the caret in a text field, or a slider. In an open menu it
    /// opens the highlighted submenu (or leaves one, in a right-to-left window).
    ArrowRight,
    /// Deletes before the caret in a text field, text area or rich editor.
    Backspace,
    /// Deletes after the caret in a text field, text area or rich editor. On a
    /// closable tab it closes the tab.
    Delete,
    /// Opens the context menu of the focused widget or of the one around it.
    /// The winit host sends it for the Menu key and for Shift+F10.
    ContextMenu,
    /// A function key, as its number: `F(5)` is F5, and [`Key::F2`] names
    /// `F(2)`. The winit host sends F1 to F24 this way. Only F2 has an effect
    /// on its own: a grid starts editing on it. For the others it is for a
    /// command's shortcut (`ShortcutKey::Named`) and for what an event area or
    /// a widget of your own hears. A number outside 1 to 24 names no key: a
    /// host does not send it, and nothing acts on it if one does.
    F(u8),
}

impl Key {
    /// Function key 2, which is `Key::F(2)`: a grid starts editing the current
    /// cell on it. A constant, so it works in a `match` pattern as the
    /// variant of 0.1 did, but it cannot be imported with `use`.
    pub const F2: Key = Key::F(2);
}

/// The keyboard modifiers held while a pointer or key event happened. A host
/// that cannot tell leaves them all false, which is `Modifiers::default()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    /// Whether Ctrl is held.
    pub control: bool,
    /// Whether Alt is held.
    pub alt: bool,
    /// Whether Shift is held.
    pub shift: bool,
    /// Whether the super modifier is held: the Windows key, or Command on a
    /// Mac.
    pub super_key: bool,
}

/// The mouse button of a press or release.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PointerButton {
    /// The left button for a right-handed mouse. It presses, selects and
    /// drags; every widget acts on it alone.
    #[default]
    Primary,
    /// The right button. The winit host sends `Event::ContextMenu` on its
    /// release as well.
    Secondary,
    /// The wheel button.
    Middle,
    /// The side button for going back, as on a browser's mouse.
    Back,
    /// The side button for going forward.
    Forward,
    /// Any other button, as the host numbers it.
    Other(u16),
}

/// What a host feeds a context: pointer, keyboard, text, touch and window
/// events, in logical pixels. `Context::event` delivers one and says whether
/// a declaration or redraw is needed.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Event {
    /// The mouse pointer moved to a point in logical window pixels.
    PointerMoved {
        /// Where the pointer is.
        position: Point,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// The mouse pointer left the window. Hover clears; a press that is held
    /// stays captured until release.
    PointerLeft,
    /// A mouse button went down at the pointer's last position. Only the
    /// primary button presses widgets and moves the focus; another one
    /// reaches event areas and widgets of the application's own as a
    /// `UiEvent` and does nothing else. With Shift held, the primary button
    /// extends a selection in a text field, and with Alt held it adds a caret
    /// in a code editor.
    PointerDown {
        /// The button.
        button: PointerButton,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// A mouse button was released. See `PointerDown` for what a button other
    /// than the primary one does.
    PointerUp {
        /// The button.
        button: PointerButton,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// A key went down.
    KeyDown {
        /// The key.
        key: Key,
        /// The modifiers held.
        modifiers: Modifiers,
        /// Whether this is an auto-repeat of a key already held.
        repeat: bool,
    },
    /// A key was released. A widget that Enter or Space pressed activates on
    /// this event.
    KeyUp(Key),
    /// The window lost focus. Presses, drags and touches end, hover clears,
    /// an open popup closes and no node has the focus afterwards.
    FocusLost,
    /// Logical pixels. Positive `delta_y` moves toward the end of content;
    /// positive `delta_x` moves the view to the right.
    Scroll {
        /// Horizontal scroll, positive toward the right.
        delta_x: f32,
        /// Vertical scroll, positive toward the end of the content.
        delta_y: f32,
        /// The modifiers held.
        modifiers: Modifiers,
    },
    /// An edit for the focused text field, text area or rich editor: typed
    /// text, a deletion, a caret move or input method composition.
    Text(TextEdit),
    /// A shortcut the user pressed. It activates the enabled command bound to
    /// it; while a widget that takes typed text has the focus, only a command
    /// declared to work while editing. A modal dialog keeps the commands
    /// beneath it out ([`DialogOptions::modal`](crate::DialogOptions::modal)).
    Shortcut(crate::Shortcut),
    /// A command chosen somewhere outside the window: a native menu, a tray
    /// icon, or an application's own path to it. Activates the command
    /// declared with this id, as its button would. A modal dialog keeps the
    /// commands beneath it out, a Quit of the menu or the tray included
    /// ([`DialogOptions::modal`](crate::DialogOptions::modal)).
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

impl Event {
    /// A pointer move with no modifier held.
    #[must_use]
    pub fn pointer_moved(position: Point) -> Self {
        Self::PointerMoved {
            position,
            modifiers: Modifiers::default(),
        }
    }

    /// A press of the primary button with no modifier held.
    #[must_use]
    pub fn pointer_down() -> Self {
        Self::PointerDown {
            button: PointerButton::Primary,
            modifiers: Modifiers::default(),
        }
    }

    /// A release of the primary button with no modifier held.
    #[must_use]
    pub fn pointer_up() -> Self {
        Self::PointerUp {
            button: PointerButton::Primary,
            modifiers: Modifiers::default(),
        }
    }

    /// A wheel scroll with no modifier held.
    #[must_use]
    pub fn scroll(delta_x: f32, delta_y: f32) -> Self {
        Self::Scroll {
            delta_x,
            delta_y,
            modifiers: Modifiers::default(),
        }
    }

    /// A press or release of a button other than the primary one.
    pub(crate) fn other_button(&self) -> bool {
        matches!(
            self,
            Self::PointerDown { button, .. } | Self::PointerUp { button, .. }
                if *button != PointerButton::Primary
        )
    }

    /// A press with Shift held, which extends a selection. Only presses of
    /// the primary button get this far.
    pub(crate) fn extends_selection(&self) -> bool {
        matches!(
            self,
            Self::PointerDown {
                modifiers: Modifiers { shift: true, .. },
                ..
            }
        )
    }
}

/// What the latest frame did and what it cost: nodes made, kept and
/// removed, layout and paint work, and how long each phase took. Reset at
/// the start of each frame, whether or not the view is declared in it;
/// `declared` says which. `Context::stats` returns it.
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
    /// How many text measurements the frame made, while declaring and while
    /// laying out.
    pub text_measures: usize,
    /// Number of root layout requests (Taffy caches unchanged subtrees internally).
    pub layout_passes: usize,
    /// Whether the scene was assembled again this frame.
    pub scene_rebuilt: bool,
    /// Everything that asked for work since the previous frame ended: input
    /// as well as this frame's declaration.
    pub dirty: Dirty,
    /// Nodes whose paint was generated this frame.
    pub paint_nodes: usize,
    /// Nodes whose cached paint was reused as it was this frame.
    pub paint_cache_hits: usize,
    /// Monotonic declaration counter for this context.
    pub frame: u64,
    /// CPU time spent running the view and reconciling the tree.
    pub declare: Duration,
    /// CPU time spent in the layout step: layout when something asked for it,
    /// and the bounds that follow. A frame with nothing to lay out still
    /// spends a little here.
    pub layout: Duration,
    /// CPU time spent generating and flattening paint chunks; zero when skipped.
    pub paint: Duration,
    /// CPU time spent inside the text measurer during the frame, wherever it
    /// was called from: the view, layout, control preparation or paint. The
    /// declare, layout and paint times include the part of it that falls in
    /// them.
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

/// What the framework is holding on the CPU, counted by walking the tree. The
/// sizes of nodes and primitives are the size of the type times a count, so
/// what those point at is not in them, and neither are the layout engine's own
/// arena or the allocator's overhead. The glyph atlas of the GPU renderer is
/// not counted either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct MemoryReport {
    /// How many nodes the tree holds.
    pub nodes: usize,
    /// The nodes themselves, without what they point at.
    pub node_bytes: usize,
    /// Bytes of the nodes' text and of their explicit keys; a key taken from
    /// the call site counts as nothing.
    pub text_bytes: usize,
    /// Primitives in the last scene, and what they occupy.
    pub scene_primitives: usize,
    /// The size of a primitive times `scene_primitives`: what the text or paths
    /// a primitive points at take is not in it.
    pub scene_bytes: usize,
    /// Nodes holding a paint cache, and the primitives in those caches.
    pub cached_nodes: usize,
    /// Primitives held in those paint caches.
    pub cached_primitives: usize,
    /// Files in the image cache, loaded or not. Zero without the `std`
    /// feature.
    pub images: usize,
    /// Bytes of the decoded pixels of the raster images among them. Zero
    /// without the `std` feature.
    pub image_bytes: usize,
}

/// Inspector-facing facts about one node that ordinary semantics do not carry.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct NodeDetails {
    /// The key as a path segment: its name for a named key, `$panel:` and the
    /// panel's name for a dock panel, or else the declaring call site as
    /// `file.rs:line:column`, with `#n` for the n-th repeat of one site.
    pub key: String,
    /// Whether the key is a name, as `Ui::keyed` gives, rather than a call
    /// site or a dock panel. Names the framework gives its own nodes, such as
    /// `$popup`, count as well.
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
    /// What the latest frame changed on this node: everything for a node it
    /// created. Empty if the declaration left the node alone, and in a frame
    /// that did not declare the view.
    pub changed: Dirty,
    /// Whether this node's paint chunk was regenerated in the latest frame.
    pub painted: bool,
}
