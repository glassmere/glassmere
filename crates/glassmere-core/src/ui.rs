//! The declarative builder API: `Ui`, which a view declares its widgets
//! into, the `Element`s a declaration is made of, how a widget is keyed (by
//! the source line that declares it, or by name), and the `Response` a
//! widget reports back. The basic containers are declared here; the
//! submodules add the builder methods of each family of widgets.

use crate::collections::HashMap;
use crate::collections::HashSet;
use crate::collections::KeyState;
use crate::controls::{Control, ControlUpdate};
use crate::widget_kind::WidgetFlags;
use crate::window::caption;
use crate::{Axis, Component, Context, CustomWidget, NodeId, Style};
#[cfg(feature = "std")]
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
#[cfg(feature = "std")]
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::panic::Location;
use glassmere_scene::{Color, Size};
mod builders;
pub use crate::widgets::{
    split::SplitOptions,
    tabs::{Tab, TabStyle},
};
pub(crate) use builders::from_text;
pub use builders::{AppBar, Button, ComboBox, Label, Link, MenuButton, TextInput};
mod controls;
#[doc(hidden)]
pub use controls::FieldExtra;
mod fields;
pub use fields::{Autocomplete, suggest};
mod image;
mod overlays;
pub use overlays::CommandPalette;
mod property_grid;
pub use property_grid::PropertyGrid;
mod areas;
mod bars;
pub(crate) mod color;
mod form;
pub(crate) use form::FieldNote;
pub use form::FormField;
mod basic;
pub use areas::{AreaBuilder, DragSourceBuilder, DropTargetBuilder, GestureBuilder};
mod collections;
pub(crate) use collections::is_grid_cell;
mod dialog;
mod rich_editor;
mod rich_text;
#[cfg(feature = "std")]
mod text_area;
mod toasts;
mod window;
mod zoom;
pub(crate) use toasts::ToastOutbox;
pub use window::WindowButtons;
pub use zoom::ScaleToFit;

pub use crate::widgets::dock::{DockOptions, DockPanel};

/// What identifies a widget among its siblings from one declaration to
/// the next.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    missing_docs,
    reason = "named only by the widgets crate, through `kernel`"
)]
pub enum WidgetKey {
    Named(String),
    /// Where in the source the widget was declared, and how many siblings
    /// declared from the same place came before it.
    Site(&'static Location<'static>, u32),
    /// The content of a dock panel, named by the panel's id. It is identified
    /// by the dock that shows it, not by the group it is in, so it follows
    /// the panel when the dock moves it.
    Panel(String),
}

/// Equal keys hash alike under one state. A call site is hashed by its
/// content, never its address, because two `Location`s of one place are equal
/// keys. It is made of integers only, which is cheap and needs no allocation:
/// a call site is the key of every widget that has no name. A name is chosen
/// by the application, so its bytes are given to the hasher whole, for the
/// keyed hash of a `KeyState`.
impl core::hash::Hash for WidgetKey {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::Named(name) => {
                state.write_u8(0);
                state.write(name.as_bytes());
            }
            Self::Site(site, nth) => {
                state.write_u8(1);
                state.write_u32(site.line());
                state.write_u32(site.column());
                state.write_u32(*nth);
                let (words, rest) = site.file().as_bytes().as_chunks::<8>();
                state.write_usize(site.file().len());
                for word in words {
                    state.write_u64(u64::from_le_bytes(*word));
                }
                if !rest.is_empty() {
                    let mut word = [0u8; 8];
                    word[..rest.len()].copy_from_slice(rest);
                    state.write_u64(u64::from_le_bytes(word));
                }
            }
            Self::Panel(name) => {
                state.write_u8(2);
                state.write(name.as_bytes());
            }
        }
    }
}

impl WidgetKey {
    /// A key named by the application or a widget, such as `"$strip"`.
    pub fn named(key: impl Into<String>) -> Self {
        Self::Named(key.into())
    }

    /// The key as a path segment: the name, or `file.rs:line:column`, with
    /// `#n` for the n-th repeat of one site such as a loop body.
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::Named(name) => name.clone(),
            Self::Site(site, nth) => {
                let file = site.file().rsplit(['/', '\\']).next().unwrap_or_default();
                let at = format!("{file}:{}:{}", site.line(), site.column());
                if *nth == 0 { at } else { format!("{at}#{nth}") }
            }
            Self::Panel(id) => format!("$panel:{id}"),
        }
    }

    /// Whether two keys are equal, which is what `==` says too, with the
    /// cheap fields compared before the file path of a call site.
    fn same(&self, other: &Self) -> bool {
        #[cfg(all(test, feature = "std"))]
        KEY_COMPARISONS.with(|count| count.set(count.get() + 1));
        match (self, other) {
            (Self::Named(a), Self::Named(b)) | (Self::Panel(a), Self::Panel(b)) => a == b,
            (Self::Site(a, n), Self::Site(b, m)) => n == m && same_site(a, b),
            _ => false,
        }
    }
}

#[cfg(all(test, feature = "std"))]
std::thread_local! {
    /// How many times `WidgetKey::same` ran on this thread.
    static KEY_COMPARISONS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// How many source locations a scope counts in an array before it builds a
/// table for them.
const SITES_INLINE: usize = 8;

/// How many style warnings a context keeps, so that a value that changes
/// every frame cannot grow the list without end.
const MAX_STYLE_WARNINGS: usize = 64;

/// How many widgets each source location has declared in one scope.
///
/// A scope declares its widgets from a handful of lines, so the counts sit
/// in a short array, and only a scope that declares from more lines than
/// that pays for a table.
#[derive(Default)]
pub(crate) struct Sites {
    inline: [Option<(&'static Location<'static>, u32)>; SITES_INLINE],
    /// Every count so far, once the array was full; then the array is not
    /// read again.
    spilled: Option<crate::collections::FastMap<&'static Location<'static>, u32>>,
}

/// Whether two locations are the same place in the source, which is what
/// `==` says too. It looks at the line and column first, because the file
/// path is long and most locations of one file differ before it.
fn same_site(a: &'static Location<'static>, b: &'static Location<'static>) -> bool {
    core::ptr::eq(a, b)
        || (a.line() == b.line() && a.column() == b.column() && a.file() == b.file())
}

impl Sites {
    /// How many widgets `site` has declared before this one, counting this
    /// one from now on.
    fn next(&mut self, site: &'static Location<'static>) -> u32 {
        let counts = match &mut self.spilled {
            Some(counts) => counts,
            None => {
                for slot in &mut self.inline {
                    match slot {
                        Some((seen, count)) if same_site(seen, site) => {
                            let before = *count;
                            *count += 1;
                            return before;
                        }
                        Some(_) => {}
                        None => {
                            *slot = Some((site, 1));
                            return 0;
                        }
                    }
                }
                self.spilled
                    .insert(self.inline.iter().flatten().copied().collect())
            }
        };
        let count = counts.entry(site).or_default();
        let before = *count;
        *count += 1;
        before
    }
}

/// How many keys a scope compares a new one against, one by one, before it
/// keeps a table of their hashes.
const KEYS_SCANNED: usize = 8;

/// Which keys of one scope are taken.
///
/// The keys of the siblings declared so far are in the scope's `elements`
/// already, so a scope with few of them compares against those and keeps
/// nothing of its own; only a bigger one keeps a table of hashes, and no key
/// is copied into it.
#[derive(Default)]
pub(crate) struct Keys {
    /// The hash of every key that is taken, once the scope is big enough to
    /// want it, and the state that made them. Equal keys have equal hashes,
    /// so a hash that is not here belongs to a key that is free; one that is
    /// here is only a candidate.
    index: Option<KeyIndex>,
    /// How many of the first `elements` have their hash in `index`.
    indexed: usize,
    /// The keys of elements `take_declared` took back out, which stay taken.
    retired: Vec<WidgetKey>,
}

/// The hashes of the keys a scope has taken, and the state that made them.
pub(crate) type KeyIndex = (KeyState, crate::collections::FastSet<u64>);

/// The hash a scope's table holds a key by.
fn digest_of(state: &KeyState, key: &WidgetKey) -> u64 {
    use core::hash::BuildHasher;
    state.hash_one(key)
}

impl Keys {
    /// Whether `key` is free among the siblings in `elements`, and takes it
    /// if so. `elements` are the siblings before the element, which stays
    /// right behind them after a `true`.
    /// A scope that has just grown past what it scans takes its table from
    /// `spare`, which an earlier scope emptied and left with its room.
    fn claim(
        &mut self,
        elements: &[Element],
        key: &WidgetKey,
        spare: impl FnOnce() -> Option<KeyIndex>,
    ) -> bool {
        self.claim_with(elements, key, digest_of, spare)
    }

    /// `claim` with the hash chosen, so that a test can make keys collide.
    fn claim_with(
        &mut self,
        elements: &[Element],
        key: &WidgetKey,
        digest: fn(&KeyState, &WidgetKey) -> u64,
        spare: impl FnOnce() -> Option<KeyIndex>,
    ) -> bool {
        if self.index.is_none() && elements.len() + self.retired.len() <= KEYS_SCANNED {
            return !elements.iter().any(|element| element.key.same(key))
                && !self.retired.iter().any(|retired| retired.same(key));
        }
        let (state, index) = match &mut self.index {
            Some(index) => index,
            None => {
                let (state, mut index) = spare().unwrap_or_default();
                index.extend(self.retired.iter().map(|key| digest(&state, key)));
                self.index.insert((state, index))
            }
        };
        // The siblings from before the table was built, and any added
        // without a claim, such as a popup's, are not in it yet.
        for element in &elements[self.indexed.min(elements.len())..] {
            index.insert(digest(state, &element.key));
        }
        self.indexed = elements.len();
        // Another key can have the same hash, so a hash that is there is
        // looked for among the keys themselves.
        if !index.insert(digest(state, key))
            && (elements.iter().any(|element| element.key.same(key))
                || self.retired.iter().any(|retired| retired.same(key)))
        {
            return false;
        }
        self.indexed = elements.len() + 1;
        true
    }

    /// The table, once the scope is over and has no more use for it.
    pub(crate) fn into_index(self) -> Option<KeyIndex> {
        self.index
    }

    /// Keeps `key` taken after its element, the last of the scope, was taken
    /// back out and `elements_len` are left.
    fn retire(&mut self, key: WidgetKey, elements_len: usize) {
        self.retire_with(key, elements_len, digest_of);
    }

    /// `retire` with the hash chosen, to go with `claim_with`.
    fn retire_with(
        &mut self,
        key: WidgetKey,
        elements_len: usize,
        digest: fn(&KeyState, &WidgetKey) -> u64,
    ) {
        if let Some((state, index)) = &mut self.index {
            index.insert(digest(state, &key));
        }
        self.indexed = self.indexed.min(elements_len);
        self.retired.push(key);
    }
}

/// What a declaration hands to the host besides the tree.
#[derive(Default)]
pub(crate) struct HostOutbox {
    /// How often something was declared that is not in the tree where it was
    /// declared, or not in it at all, and that goes when a frame does not
    /// declare it: a layer, a title bar, a drawn menu, a file, a store.
    pub outside: u32,
    /// Whether anything new is to be declared again once layout has seen it.
    pub awaits_layout: bool,
    /// A container that scales its content to fit has no size to go by yet.
    pub fits_new: bool,
    #[cfg(feature = "std")]
    pub watched: Vec<std::path::PathBuf>,
    /// The native menu and tray icon as the view last declared them.
    pub menu: Option<crate::Menu>,
    /// The menus the view drew itself, and whether it placed a title bar.
    pub drawn_menus: Vec<crate::Menu>,
    pub frameless: bool,
    /// Whether what is being declared sits in a title bar.
    pub in_title_bar: bool,
    /// Whether what is being declared sits in a form field.
    pub in_field: bool,
    pub tray: Option<Option<crate::Tray>>,
    /// Commands a menu the framework drew itself chose.
    pub commands: Vec<String>,
    #[cfg(feature = "std")]
    pub images: Vec<std::path::PathBuf>,
    pub toasts: ToastOutbox,
    /// Misuses a release build skipped, with the parent they were declared in.
    pub misuse: Vec<(Option<crate::NodeId>, String)>,
}

/// What the kernel knows a node as, besides its [`Control`].
///
/// A built-in widget that can state its own facts is [`Kind::Widget`]: its
/// [`WidgetKind`](crate::widget_kind::WidgetKind) says what the kernel would
/// read from a kind (its role, whether it is a Tab stop, how its text is
/// placed, what fills its box, its name), so it adds no variant here. A
/// variant is for what the kernel lays out or runs itself:
///
/// - Layout, scroll and structure, which the kernel lays out, clips,
///   hit-tests and scrolls: `Column`, `Row`, `Grid`, `Container`,
///   `FocusScope`, `Scroll`, `Split`, `SplitRow`, `Tabs`, `TabList`,
///   `TabPanel`, `Dock`, `DockGroup`, `DockFloat`, `Dialog`, `Toasts`,
///   `Toast`, `ContextArea`, `GestureArea`, `EventArea`, `Memo`, `Image`
///   and `Popover`.
/// - Text leaves, measured as text and styled by hover and press (`Label`,
///   `Button`, `Link`, `Choice`, `MenuButton`, `ComboBox`, `Tab`,
///   `RichText`), and editors that keep a caret, a selection, an input
///   method and undo on the node (`TextInput`, `TextArea`, `CodeEditor`,
///   `RichEditor`).
/// - Engines whose state is on `Context`: `Popup` (the popup engine),
///   `Collection` and `CollectionRow`, `DragSource` and `DropTarget`.
/// - The numeric track, `Slider` and `RangeSlider`: one engine shares its
///   geometry, its right-to-left mirror, the range slider's two thumbs and
///   the snapping of a number. A widget supplies the value, the range and
///   the paint through `WidgetKind::numeric`, `set_number` and `paint`.
/// - `Divider`, the data grid's column sizer.
/// - `Custom`, the leaf of `Ui::widget` and `Ui::custom`.
///
/// This type is reachable only through the hidden `kernel` module and is not
/// a stable interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    missing_docs,
    reason = "named only by the widgets crate, through `kernel`"
)]
pub enum Kind {
    Column,
    Row,
    Grid,
    Container,
    FocusScope,
    Dialog,
    Tabs,
    TabList,
    Tab,
    TabPanel,
    Split,
    SplitRow,
    /// The data grid's column sizer: pointer only, no focus.
    Divider,
    Dock,
    DockGroup,
    DockFloat,
    TextArea,
    CodeEditor,
    RichEditor,
    RichText,
    Image,
    /// The stack of toasts in the window corner, and one toast in it.
    Toasts,
    Toast,
    ContextArea,
    GestureArea,
    /// A container that watches what reaches the widgets inside it.
    EventArea,
    /// A container that keeps its subtree when the state it was declared from
    /// has not changed.
    Memo,
    Popover,
    Label,
    Button,
    Scroll,
    Custom,
    /// A leaf or container whose facts come from its
    /// [`WidgetKind`](crate::widget_kind::WidgetKind). Two widgets of
    /// different types under one key are different nodes. The widget must be
    /// in `Element::control` when the element is pushed: a control set
    /// afterwards with `set_control` is not seen by the lookup that builds
    /// the [`Response`], which then reports no hover, press or focus.
    Widget,
    TextInput,
    Link,
    Slider,
    RangeSlider,
    ComboBox,
    MenuButton,
    Popup,
    Choice,
    Collection,
    CollectionRow,
    DragSource,
    DropTarget,
}

/// Width and height of a switch's track.
pub const SWITCH_TRACK: (f32, f32) = (40.0, 22.0);
/// The side of a checkbox's box and of a radio button's ring.
pub const MARK: f32 = 18.0;
/// The side of an [`Icon`](crate::Icon) in a menu item, a tab or a tree row.
pub(crate) const ICON: f32 = 16.0;
/// The room an icon or a check mark takes at the start of a row: the icon
/// and the gap after it.
pub(crate) const ICON_LEAD: f32 = ICON + 8.0;

impl Kind {
    /// Whether the node is a field: a text field, text area, rich editor or
    /// combo box, which is outlined at rest and greyed out while disabled.
    pub(crate) fn is_field(self) -> bool {
        matches!(
            self,
            Self::TextInput | Self::TextArea | Self::RichEditor | Self::ComboBox
        )
    }

    /// Whether the node only holds others, so its box is laid out by its
    /// padding and border alone: what `Style::padding_sides` and
    /// `Style::border_sides` apply to. The rest draw their own content at the
    /// one `padding` and `border`.
    pub(crate) fn holds_nodes(self) -> bool {
        matches!(
            self,
            Self::Column
                | Self::Row
                | Self::Grid
                | Self::Container
                | Self::FocusScope
                | Self::EventArea
                | Self::Memo
                | Self::ContextArea
                | Self::GestureArea
        )
    }

    /// Whether the node is measured and placed as text: a kind that always is,
    /// or a `Kind::Widget` whose widget says so, from its `control`.
    pub(crate) fn text_leaf(self, control: &Control) -> bool {
        // A button that holds content has none of its own.
        (self == Self::Button && !control.holds_content())
            || matches!(
                self,
                Self::Label
                    | Self::Link
                    | Self::Choice
                    | Self::MenuButton
                    | Self::ComboBox
                    | Self::Tab
                    | Self::RichText
            )
            || (self == Self::Widget
                && matches!(control, Control::Widget(widget)
                if widget.flags().contains(WidgetFlags::TEXT_LEAF)))
    }
}

/// How a view asks the host's text measurer for the size of some text.
pub(crate) type MeasureFn<'a> =
    dyn Fn(&str, &glassmere_scene::TextStyle, Option<f32>) -> glassmere_scene::Size + 'a;

/// One declared widget with its children, as a view builds it; the tree
/// reconciles its nodes against these after the declaration.
#[expect(
    missing_docs,
    reason = "named only by the widgets crate, through `kernel`"
)]
#[expect(
    private_interfaces,
    reason = "only the widgets crate names it, through `kernel`"
)]
pub struct Element {
    /// Where among the declaration's handlers this element's is.
    pub handler: Option<u32>,
    /// Which element of the declaration this is, from 1; 0 for one that did
    /// not go through `Ui::push`.
    pub seq: u32,
    pub key: WidgetKey,
    pub kind: Kind,
    pub text: String,
    pub style: Style,
    pub enabled: bool,
    pub children: Vec<Element>,
    pub custom: Option<CustomWidget>,
    pub tooltip: Option<Box<crate::Tooltip>>,
    /// The label, help, error and required mark of a form field around it.
    pub field: Option<Box<form::FieldNote>>,
    pub control: Control,
}

impl Element {
    /// An enabled element with no text, children, handler or control. The
    /// builders that run once per widget (`leaf`, `label`, `group`,
    /// `control` and `text_field`) write every field themselves, so that no
    /// element is built only to have most of it replaced; they spell out
    /// these defaults and must be kept in step with them.
    #[must_use]
    pub fn new(key: WidgetKey, kind: Kind) -> Self {
        Element {
            handler: None,
            seq: 0,
            key,
            kind,
            text: String::new(),
            style: Style::default(),
            enabled: true,
            children: Vec::new(),
            custom: None,
            tooltip: None,
            field: None,
            control: Control::None,
        }
    }
}

/// What a widget reports about itself. Reading [`Response::hovered`],
/// [`Response::pressed`] or [`Response::focused`] tells the framework the view depends on that state,
/// so a change in it declares the view again; a change in a state nobody
/// read only repaints.
///
/// What the view shows for such a change can change the state in turn: a
/// popover shown while a field has the keyboard takes it from the field. The
/// view is not declared again for that alone, which could go on without end;
/// it reads the new state the next time it is declared.
#[derive(Clone, Copy, Default)]
pub struct Response<'a> {
    hovered: bool,
    pressed: bool,
    pub(crate) focused: bool,
    observer: Option<(&'a Context, Observed)>,
}

/// The node a response is about, or the element that will become it.
#[derive(Clone, Copy)]
enum Observed {
    Node(NodeId),
    Element(u32),
}

impl core::fmt::Debug for Response<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Response")
            .field("hovered", &self.hovered)
            .field("pressed", &self.pressed)
            .field("focused", &self.focused)
            .finish()
    }
}

impl Response<'_> {
    /// Whether the pointer is over the widget; the view is declared again
    /// when that changes.
    #[must_use]
    pub fn hovered(&self) -> bool {
        self.observe();
        self.hovered
    }

    /// Whether the widget is being held down, by pointer, touch or keyboard;
    /// the view is declared again when that changes.
    #[must_use]
    pub fn pressed(&self) -> bool {
        self.observe();
        self.pressed
    }

    /// Whether the widget has the keyboard; the view is declared again when
    /// that changes.
    #[must_use]
    pub fn focused(&self) -> bool {
        self.observe();
        self.focused
    }

    /// The same response, held for as long as `context` is: for one
    /// declared in a nested scope and returned from the outer one.
    #[doc(hidden)]
    pub fn rebind(self, context: &Context) -> Response<'_> {
        Response {
            hovered: self.hovered,
            pressed: self.pressed,
            focused: self.focused,
            observer: self.observer.map(|(_, observed)| (context, observed)),
        }
    }

    /// Marks the node as one whose hover, focus and press the view reads.
    pub(crate) fn observe(&self) {
        match self.observer {
            Some((context, Observed::Node(id))) => context.observe_node(id),
            Some((context, Observed::Element(seq))) => context.observe_element(seq),
            None => {}
        }
    }
}

/// What [`Ui::region`] reports about itself and everything inside it. As for
/// a [`Response`], the answer is the last frame's, reading one makes the view
/// declare again when it changes, and one nobody reads costs nothing. A move
/// from one child to another is no change.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct Region<'a> {
    hovered: bool,
    focused: bool,
    observer: Option<Response<'a>>,
}

impl Region<'_> {
    /// Whether the pointer is over the region or anything inside it, its own
    /// empty area and popups and popovers anchored inside included, and not
    /// through something that covers it, such as a dialog. Touch does not
    /// hover.
    #[must_use]
    pub fn hovered(&self) -> bool {
        self.observe();
        self.hovered
    }

    /// Whether the keyboard focus is on the region or anything inside it,
    /// popups and popovers anchored inside included.
    #[must_use]
    pub fn focused(&self) -> bool {
        self.observe();
        self.focused
    }

    fn observe(&self) {
        if let Some(response) = &self.observer {
            response.observe();
        }
    }
}

/// What [`Ui::popup_effects`] gives to what floats over the page.
#[derive(Clone, Copy)]
pub(crate) struct PopupEffects {
    enter: Option<crate::Effect>,
    exit: Option<crate::Effect>,
}

/// Declarations are rebuilt on input; matching nodes and layout caches persist.
///
/// A widget is identified by where it is declared: the source line that
/// declares a button declares the same button next frame, whatever was
/// declared conditionally before it. Repeats of one line, such as a loop
/// body, are told apart by order, and [`Ui::keyed`] names them when items
/// move. Keys are scoped to the parent.
pub struct Ui<'a, M: 'static = ()> {
    pub(crate) context: &'a Context,
    /// Measures text with the measurer this frame's layout uses, so that the
    /// answer is the size the text will have.
    pub(crate) measure: &'a MeasureFn<'a>,
    pub(crate) parent: Option<NodeId>,
    /// The name [`Ui::keyed`] gave the next element declared, taken by the
    /// first one that asks for a key.
    pub(crate) pending_key: Option<String>,
    /// Clicks and changes that reached widgets without a handler: the
    /// framework's own composites, which read them while declaring.
    pub(crate) clicks: &'a mut HashSet<NodeId>,
    /// The widgets declared in this scope, in order. Only `push` adds to it,
    /// apart from the popup a context menu puts first. `take_declared` takes
    /// one out and leaves its key taken; `push` takes out the one it just
    /// added when its key was taken already, which leaves nothing to retire.
    /// No key is changed in place, because `keys` reads the siblings' keys
    /// from here.
    pub(crate) elements: Vec<Element>,
    /// Which keys of `elements` and of the ones taken back out are taken. It
    /// reads the siblings from `elements`, so a widget enters it by being
    /// pushed there.
    pub(crate) keys: Keys,
    /// Where in `elements` the last declaration went, or `None` when it was
    /// skipped as a misuse.
    pub(crate) declared: Option<usize>,
    /// How many widgets each source location has declared here so far.
    pub(crate) sites: Sites,
    pub(crate) updates: &'a mut HashMap<NodeId, ControlUpdate>,
    pub(crate) warnings: &'a mut Vec<String>,
    /// The store `Ui::observe` asked for, read after the declaration so the
    /// graph shows what this frame read, whenever `observe` was called.
    pub(crate) observed: &'a mut Option<crate::Store>,
    pub(crate) redraw: &'a mut bool,
    pub(crate) focus: &'a mut Option<(Option<NodeId>, WidgetKey)>,
    pub(crate) host: &'a mut HostOutbox,
    /// Dialog layers, appended after normal content as root children.
    pub(crate) layers: &'a mut Vec<Element>,
    #[doc(hidden)]
    pub enabled: bool,
    /// A number for the text style the widgets declared here inherit, as
    /// [`Style::inherited_text`] makes it from the styles declared above
    /// them. What is kept from an earlier frame is kept under the same one.
    pub(crate) text: u64,
    /// How many of the window's logical pixels one is that is declared here:
    /// 1 but in [`Ui::zoomed`] and [`Ui::scale_to_fit`].
    pub(crate) zoom: f32,
    /// How what floats over the page comes and goes here, as
    /// [`Ui::popup_effects`] says; `None` for at once.
    pub(crate) popup_effects: Option<Rc<PopupEffects>>,
    /// What the widgets of this declaration send, in the order they were
    /// declared; an element names its own by index.
    pub(crate) handlers: &'a mut Vec<crate::app::Handler<M>>,
    /// Where this list starts among the declaration's handlers. Nonzero
    /// inside `Ui::map`, whose handlers are converted and appended at its end.
    pub(crate) handler_base: u32,
}

impl<'a, M: 'static> Ui<'a, M> {
    /// Design tokens of the active theme, for application-owned surfaces.
    #[track_caller]
    #[must_use]
    pub fn theme(&self) -> &crate::Theme {
        self.context.theme()
    }

    /// The window's zoom, 1.0 at the system's scale; see `Effects::set_zoom`.
    /// The scale of a container, [`Ui::zoomed`] for one, is not in it.
    #[must_use]
    pub fn zoom(&self) -> f32 {
        self.context.zoom()
    }

    /// How big `text` is in `style`, on one line, as the layout will measure
    /// it: the same font system the host draws with, so a control you paint
    /// yourself can size itself to its label with no table of glyph widths.
    ///
    /// ```
    /// use glassmere_scene::Size;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// let style = ui.text_style();
    /// let label = ui.measure_text("Save changes", &style);
    /// let size = Size::new(label.width + 24.0, label.height + 12.0);
    /// # });
    /// ```
    ///
    /// Shaping costs time, so measure once and keep the answer when the text
    /// does not change.
    #[must_use]
    pub fn measure_text(
        &self,
        text: &str,
        style: &glassmere_scene::TextStyle,
    ) -> glassmere_scene::Size {
        (self.measure)(text, style, None)
    }

    /// `text` whole if it fits in `width`, else cut to what fits with `…` at
    /// the end that [`TextCut`](crate::TextCut) names, for text you paint
    /// yourself with `Primitive::StyledText`. A label does this by itself.
    ///
    /// ```
    /// use glassmere_core::TextCut;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// let style = ui.text_style();
    /// let shown = ui.cut_text("/var/log/app/today.log", &style, 120.0, TextCut::Start);
    /// assert!(shown.starts_with('\u{2026}') && shown.ends_with(".log"));
    /// # });
    /// ```
    ///
    /// The cut falls between grapheme clusters. Text with a line break is
    /// returned as it is. A width that not even `…` fits in, which includes
    /// zero, a negative number and NaN, gives `…` alone, and empty text
    /// stays empty.
    ///
    /// The result is kept for as long as each declaration asks for it again
    /// with the same text, style, width and cut, so asking for hundreds of
    /// texts every time costs a lookup each.
    #[must_use]
    pub fn cut_text(
        &self,
        text: &str,
        style: &glassmere_scene::TextStyle,
        width: f32,
        cut: crate::TextCut,
    ) -> String {
        self.context
            .cuts
            .borrow_mut()
            .cut(text, style, width, cut, self.context.frame, |text| {
                (self.measure)(text, style, None).width
            })
    }

    /// How big `text` is when it wraps at `width`.
    #[must_use]
    pub fn measure_text_wrapped(
        &self,
        text: &str,
        style: &glassmere_scene::TextStyle,
        width: f32,
    ) -> glassmere_scene::Size {
        (self.measure)(text, style, Some(width))
    }

    /// The text style the theme gives plain text: its size, family, weight
    /// and direction. Change what you need before measuring.
    #[must_use]
    pub fn text_style(&self) -> glassmere_scene::TextStyle {
        self.context
            .base_text()
            .text_style(glassmere_scene::TextWrap::None)
    }

    /// Files the operating system asked the application to open, from the
    /// command line or from an association. Empty when it was started
    /// without any.
    #[cfg(feature = "std")]
    #[track_caller]
    #[must_use]
    pub fn opened_files(&self) -> &[std::path::PathBuf] {
        self.context.opened_files()
    }

    /// Shows a reactive store's dependency graph in the inspector: what its
    /// values are, what each derived one read, and which moved last. The
    /// store is otherwise none of the framework's business, so nothing is
    /// observed unless this is called.
    #[track_caller]
    pub fn observe(&mut self, store: &crate::Store) {
        *self.observed = Some(store.clone());
        self.host.outside += 1;
    }

    /// Asks the host for another frame after this one, for work that spreads
    /// over frames without an input event or animation driving it.
    #[track_caller]
    pub fn request_redraw(&mut self) {
        *self.redraw = true;
        // A memo must not skip what asked for the frame.
        self.host.outside += 1;
    }

    /// Asks for a declaration after the next layout, for what is new and has
    /// no node or no size to go by yet.
    pub(crate) fn await_layout(&mut self) {
        self.host.awaits_layout = true;
        self.host.outside += 1;
    }

    /// Content of a file the host keeps current: it is loaded after the first
    /// declaration that asks for it, reloaded when it changes on disk, and a
    /// redraw follows each change. `None` until the first load; a failed
    /// reload keeps the last good content (see `Context::watch_error`).
    #[cfg(feature = "std")]
    #[track_caller]
    pub fn watched_bytes(&mut self, path: impl AsRef<std::path::Path>) -> Option<Arc<[u8]>> {
        let path = path.as_ref();
        self.host.outside += 1;
        if !self.host.watched.iter().any(|known| known == path) {
            self.host.watched.push(path.to_owned());
        }
        self.context.watched_bytes(path)
    }

    /// `watched_bytes` for UTF-8 text files; `None` also for invalid UTF-8.
    #[cfg(feature = "std")]
    #[track_caller]
    pub fn watched_text(&mut self, path: impl AsRef<std::path::Path>) -> Option<Arc<str>> {
        let path = path.as_ref();
        self.watched_bytes(path)?;
        self.context.watched_text(path)
    }

    /// Moves keyboard focus to the widget declared with `key` in this same
    /// container, once this declaration has been reconciled: for the
    /// framework's own composites, whose focus follows what they show.
    #[track_caller]
    pub(crate) fn request_focus(&mut self, key: impl Into<String>) {
        *self.focus = Some((self.parent, WidgetKey::Named(key.into())));
    }

    /// A named class from the installed stylesheet. Unknown names return the
    /// default style and are reported through `Context::style_warnings`.
    #[track_caller]
    pub fn class(&mut self, name: &str) -> Style {
        match self.context.stylesheet().class(name) {
            Some(style) => style.clone(),
            None => {
                self.style_warning(format!("unknown style class `{name}`"));
                Style::default()
            }
        }
    }

    /// Reports a problem with a style that came from outside the program,
    /// such as a value in a markup file, through `Context::style_warnings`.
    /// A text already reported is not added again, and at most 64 are kept.
    pub fn style_warning(&mut self, message: impl Into<String>) {
        let message = message.into();
        if self.warnings.len() < MAX_STYLE_WARNINGS && !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }

    /// Adds an element to this scope, which every builder ends in: claims
    /// its key among the siblings (a duplicate is a misuse and is left
    /// out), and answers with the state of the node it matches, if any.
    #[track_caller]
    #[doc(hidden)]
    pub fn push(&mut self, element: Element) -> Response<'a> {
        // The element goes into its place before anything borrows, reads or
        // changes it, and is finished there: an argument that is touched
        // first is copied once more on its way. It is in the list from here
        // on, so a way out before `declared` is set must pop it first, as a
        // duplicate does.
        let index = self.elements.len();
        self.elements.push(element);
        let (siblings, slot) = self.elements.split_at_mut(index);
        let element = &mut slot[0];
        element.enabled &= self.enabled;
        // A background file becomes its image once the host has delivered it,
        // and that style change is what repaints the node.
        #[cfg(feature = "std")]
        if let Some(background) = &mut element.style.background_image
            && let crate::ImageSource::File(path) = &background.source
        {
            self.host.outside += 1;
            if !self.host.images.contains(path) {
                self.host.images.push(path.clone());
            }
            if let (Some(image), _) = self.context.image_file(path) {
                background.source = crate::ImageSource::Image(image);
            }
        }
        let context = self.context;
        if !self
            .keys
            .claim(siblings, &element.key, || context.take_key_index())
        {
            let message = format!("duplicate widget key among siblings: {:?}", element.key);
            // It leaves the list before `misuse`, which can panic, so that
            // it is dropped where a widget that was never added is.
            let duplicate = self.elements.pop();
            self.misuse(message);
            drop(duplicate);
            return Response::default();
        }
        if let Some(crate::FontFamily::Named(name)) = &element.style.font_family {
            self.context.note_family(name);
        }
        element.seq = self.context.count_element(
            element.text.len()
                + match &element.key {
                    WidgetKey::Named(key) | WidgetKey::Panel(key) => key.len(),
                    WidgetKey::Site(..) => 0,
                },
        );
        let existing = self.context.child_of(self.parent, element, index);
        let context: &'a Context = self.context;
        let response = match existing {
            Some(id) => Response {
                hovered: context.hovered() == Some(id),
                pressed: context.pressed(id),
                focused: context.focused() == Some(id),
                observer: Some((context, Observed::Node(id))),
            },
            None => Response {
                observer: Some((context, Observed::Element(element.seq))),
                ..Response::default()
            },
        };
        self.declared = Some(index);
        response
    }

    /// A use of the API the framework does not support. A debug build stops
    /// with `message`; a release build leaves out what was being declared
    /// and reports a [`crate::DiagnosticKind::Misuse`] diagnostic instead.
    #[track_caller]
    #[doc(hidden)]
    pub fn misuse(&mut self, message: String) {
        assert!(!self.context.misuse_panics(), "{message}");
        self.declared = None;
        self.host.misuse.push((self.parent, message));
    }

    /// The element the last declaration added, unless it was skipped.
    #[track_caller]
    pub(crate) fn declared(&mut self) -> Option<&mut Element> {
        self.declared.and_then(|index| self.elements.get_mut(index))
    }

    /// Takes the element the last declaration added back out. Its key stays
    /// taken.
    #[track_caller]
    pub(crate) fn take_declared(&mut self) -> Option<Element> {
        let index = self.declared.take()?;
        if index + 1 != self.elements.len() {
            return None;
        }
        let element = self.elements.pop()?;
        self.keys.retire(element.key.clone(), self.elements.len());
        Some(element)
    }

    /// Gives the element just declared what it sends.
    #[doc(hidden)]
    pub fn set_handler(&mut self, handler: crate::app::Handler<M>) {
        let index = self.handler_base + self.handlers.len() as u32;
        if let Some(element) = self.declared() {
            element.handler = Some(index);
            self.handlers.push(handler);
        }
    }

    /// Says where in its parent the element just declared is and how large,
    /// which the layout then does not work out: `rect` must be what the
    /// layout would give it. Everything declared inside a placed element is
    /// placed too, since the layout never reaches it, and none of it has a
    /// `Style::layout_transition`, which eases from where the layout had it.
    /// The layout gives what it is in no size for it, so that is an element
    /// with a size of its own. An element laid out right to left goes by the
    /// layout all the same.
    pub(crate) fn place(&mut self, rect: glassmere_scene::Rect) {
        if let Some(seq) = self.declared().map(|element| element.seq) {
            self.context.place_element(seq, rect);
        }
    }

    /// Gives the element just declared the control that makes it what it is.
    #[track_caller]
    #[doc(hidden)]
    pub fn set_control(&mut self, control: Control) {
        if let Some(element) = self.declared() {
            element.control = control;
        }
    }

    #[track_caller]
    fn leaf(
        &mut self,
        key: WidgetKey,
        kind: Kind,
        text: String,
        style: Style,
        enabled: bool,
    ) -> Response<'a> {
        self.push(Element {
            handler: None,
            seq: 0,
            key,
            kind,
            text,
            style,
            enabled,
            children: Vec::new(),
            custom: None,
            tooltip: None,
            field: None,
            control: Control::None,
        })
    }

    /// What the next element is identified by: the name [`Ui::keyed`] gave
    /// it, or failing that where it is being declared.
    #[track_caller]
    #[doc(hidden)]
    pub fn next_key(&mut self) -> WidgetKey {
        if let Some(key) = self.pending_key.take() {
            return WidgetKey::Named(key);
        }
        let site = Location::caller();
        let nth = self.sites.next(site);
        WidgetKey::Site(site, nth)
    }

    /// Names the next widget declared inside, so the framework can follow it
    /// when its siblings change.
    ///
    /// A widget is normally identified by the line that declares it, which
    /// survives conditional siblings. A line that runs in a loop declares its
    /// widgets in order, though, and when items are inserted, removed or
    /// reordered that order stops meaning the same thing from one frame to
    /// the next: focus, scroll offset, selection and undo history follow the
    /// identity, so they end up on the wrong row. A key taken from the data
    /// fixes that. A helper of the application's that declares widgets can be
    /// `#[track_caller]`, so its widgets are told apart by where it is called.
    ///
    /// ```
    /// use glassmere_core::Style;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # struct Pane { id: u32, title: String }
    /// # let panes = [Pane { id: 1, title: "Inbox".into() }, Pane { id: 2, title: "Sent".into() }];
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// for pane in &panes {
    ///     ui.keyed(pane.id.to_string(), |ui| {
    ///         ui.column(Style::default(), |ui| ui.label(&pane.title));
    ///     });
    /// }
    /// # });
    /// ```
    ///
    /// The name is scoped to the parent, and two siblings may not share one.
    ///
    /// # Panics
    ///
    /// In a debug build, if a sibling in the same parent already has this
    /// name. A release build leaves the later widget out and reports a
    /// [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse) diagnostic.
    #[track_caller]
    pub fn keyed<R>(
        &mut self,
        key: impl Into<String>,
        content: impl FnOnce(&mut Ui<'a, M>) -> R,
    ) -> R {
        let outer = self.pending_key.replace(key.into());
        let result = content(self);
        self.pending_key = outer;
        result
    }

    /// A piece of text. `ui.label("Ready")` is the whole of it, and
    /// [`Label::new`] carries a style when one is wanted.
    #[track_caller]
    pub fn label(&mut self, label: impl Into<Label>) {
        let label = label.into();
        let key = self.next_key();
        self.push(Element {
            handler: None,
            seq: 0,
            key,
            kind: Kind::Label,
            text: label.text,
            style: label.style.unwrap_or_default(),
            enabled: true,
            children: Vec::new(),
            custom: None,
            tooltip: None,
            field: None,
            control: match (label.cut, label.selectable) {
                (crate::TextCut::Start, selectable) => Control::CutStart {
                    selectable,
                    presentational: label.presentational && !selectable,
                },
                (_, true) => Control::SelectableText,
                (_, false) if label.presentational => Control::Presentational,
                (_, false) => Control::None,
            },
        });
    }

    /// A label that shows a [`Signal`](crate::Signal) or [`Memo`](crate::Memo)
    /// of text and follows it. When the source changes, the label's text is
    /// replaced in the tree, measured and repainted without the view running
    /// again; see [`App::view_state`](crate::App::view_state) for how a view is kept from running
    /// after a message.
    ///
    /// The view reads the text when it declares, so a view that does run
    /// shows the same text. A label declared this way without the source
    /// next frame is an ordinary label again.
    #[track_caller]
    pub fn bound_label<S: crate::TextSource + Clone + 'static>(&mut self, source: &S) {
        let version = source.version();
        let before = self.elements.len();
        self.label(source.text());
        // A duplicate key leaves nothing behind to follow the source.
        if let Some(element) = self.elements.get(before)
            && element.kind == Kind::Label
        {
            self.context
                .bind_element(element.seq, Rc::new(source.clone()), version);
        }
    }

    /// A button. `ui.button("Save")` is the whole of it, and
    /// [`Button::new`] carries a style, a disabled state, and with
    /// [`Button::on_click`] the message a click sends.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::{Button, Style};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Save }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// ui.button("Save");
    /// ui.button(Button::new("Save").style(Style::button()).on_click(Msg::Save));
    /// ui.button(Button::new("Delete").enabled(false));
    /// # }));
    /// ```
    #[track_caller]
    pub fn button(&mut self, button: impl Into<Button<M>>) -> Response<'a> {
        let mut button = button.into();
        let key = self.next_key();
        let style = self.button_style(&mut button);
        let (text, enabled, control) = self.button_control(&mut button, false);
        let response = self.leaf(key, Kind::Button, text, style, enabled);
        self.set_control(control);
        if let Some(message) = button.on_click {
            self.set_handler(crate::app::Handler::Message(message));
        }
        response
    }

    /// The style of a button: its own, or the default one, in the accent
    /// while the button is on.
    fn button_style(&self, button: &mut Button<M>) -> Style {
        button.style.take().unwrap_or_else(|| {
            let checked = button.command.as_ref().and_then(|command| command.checked);
            if button.selected.or(checked) != Some(true) {
                return Style::button();
            }
            let theme = self.context.theme();
            Style::button()
                .background(theme.accent)
                .foreground(crate::contrast::on_accent(theme, theme.accent))
                // The two colours of a disabled button, the other way round.
                .on_disabled(crate::Paint {
                    background: Some(theme.text_disabled),
                    foreground: Some(theme.control_disabled),
                    ..crate::Paint::default()
                })
        })
    }

    /// The text, enabled state and control of a button. The command is read as
    /// the user has bound it: its label replaces the text, and the button is
    /// enabled only when the command is too. A button that holds `content` has
    /// no text: its name is in the control.
    fn button_control(&self, button: &mut Button<M>, content: bool) -> (String, bool, Control) {
        let text = core::mem::take(&mut button.text);
        let (enabled, selected) = (button.enabled, button.selected);
        let Some(command) = button.command.take() else {
            if !content && selected.is_none() {
                return (text, enabled, Control::None);
            }
            let label = text.clone();
            return (
                if content { String::new() } else { text },
                enabled,
                Control::Button {
                    label,
                    selected,
                    expanded: None,
                    content,
                },
            );
        };
        let command = self.command(&command);
        (
            if content {
                String::new()
            } else {
                command.label.clone()
            },
            enabled && command.enabled,
            Control::Command {
                id: command.id,
                shortcut: command.shortcut,
                while_editing: command.while_editing,
                scoped: command.scoped,
                label: command.label,
                icon: None,
                checked: command.checked,
                selected,
                lead: 0.0,
                content,
            },
        )
    }

    /// A button that shows what `content` declares instead of its text:
    /// `Button::new("Edit")` names it for assistive technology and is not
    /// drawn, so a label and a key cap beside it can be, or an icon and a
    /// label. [`Button::command`], [`Button::enabled`], [`Button::style`] and
    /// [`Button::on_click`] work as for [`Ui::button`], and a disabled
    /// button disables its content.
    ///
    /// The content is a row laid out by the button's style: its `gap`,
    /// `justify_content` (`Justify::SpaceBetween` puts a shortcut at the far
    /// end of a wide button) and `align_items`, which is `Center` where the
    /// style has the default `Start`. The button is as wide and as tall as its
    /// content unless the style gives a size.
    ///
    /// The button is one target: a press, a hover, a touch and the keyboard
    /// reach it wherever they land on the content, whose text takes the
    /// button's colours (hovered, pressed or disabled) unless it has its own.
    /// It is also the one node that assistive technology, `snapshots` and the
    /// test harness report of it: the content is presentational, and the
    /// inspector does not list it.
    ///
    /// # Panics
    ///
    /// In a debug build, once the view is declared, if the content holds a
    /// widget that takes input of its own, such as a button, a link or a
    /// field: it could not be reached through the button. A release build
    /// reports a [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse)
    /// diagnostic and leaves the widget in.
    #[track_caller]
    pub fn button_with(
        &mut self,
        button: impl Into<Button<M>>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) -> Response<'a> {
        let mut button = button.into();
        let key = self.next_key();
        let mut element = Element::new(key, Kind::Button);
        element.style = self.button_style(&mut button);
        let (_, enabled, control) = self.button_control(&mut button, true);
        // The label and the key cap differ in height.
        if element.style.align_items == crate::Align::Start {
            element.style.align_items = crate::Align::Center;
        }
        element.enabled = enabled;
        element.control = control;
        let enabled_here = self.enabled;
        self.enabled &= enabled;
        let response = self.declare_with(element, content);
        self.enabled = enabled_here;
        if let Some(message) = button.on_click {
            self.set_handler(crate::app::Handler::Message(message));
        }
        response
    }

    /// Declares `content`, whose widgets send `N`, as part of this view:
    /// each message they send reaches this one's as `f(message)`. Declares
    /// no node of its own.
    #[track_caller]
    pub fn map<N: Clone + 'static>(
        &mut self,
        f: impl Fn(N) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, N>),
    ) {
        let mut handlers = Vec::new();
        let mut inner = Ui {
            context: self.context,
            measure: self.measure,
            parent: self.parent,
            pending_key: self.pending_key.take(),
            clicks: &mut *self.clicks,
            elements: core::mem::take(&mut self.elements),
            keys: core::mem::take(&mut self.keys),
            declared: self.declared,
            sites: core::mem::take(&mut self.sites),
            updates: &mut *self.updates,
            warnings: &mut *self.warnings,
            observed: &mut *self.observed,
            redraw: &mut *self.redraw,
            focus: &mut *self.focus,
            host: &mut *self.host,
            layers: &mut *self.layers,
            enabled: self.enabled,
            text: self.text,
            zoom: self.zoom,
            popup_effects: self.popup_effects.clone(),
            handlers: &mut handlers,
            handler_base: self.handler_base + self.handlers.len() as u32,
        };
        content(&mut inner);
        self.pending_key = inner.pending_key;
        self.elements = inner.elements;
        self.keys = inner.keys;
        self.declared = inner.declared;
        self.sites = inner.sites;
        if !handlers.is_empty() {
            let f: alloc::rc::Rc<dyn Fn(N) -> M> = alloc::rc::Rc::new(f);
            self.handlers
                .extend(handlers.into_iter().map(|handler| handler.map(&f)));
        }
    }

    /// A `Ui` that declares the children of `parent`, sharing everything
    /// else with this one.
    pub(crate) fn scope(&mut self, parent: Option<NodeId>) -> Ui<'_, M> {
        Ui {
            context: self.context,
            measure: self.measure,
            parent,
            pending_key: None,
            clicks: self.clicks,
            elements: self.context.take_spare(parent),
            keys: Keys::default(),
            declared: None,
            sites: Sites::default(),
            updates: self.updates,
            warnings: self.warnings,
            observed: self.observed,
            redraw: self.redraw,
            focus: self.focus,
            host: self.host,
            layers: self.layers,
            enabled: self.enabled,
            text: self.text,
            zoom: self.zoom,
            popup_effects: self.popup_effects.clone(),
            handlers: self.handlers,
            handler_base: self.handler_base,
        }
    }

    #[track_caller]
    #[doc(hidden)]
    pub fn group(
        &mut self,
        key: WidgetKey,
        kind: Kind,
        style: Style,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        // The body of `declare_with`, spelled out here: a call would pass the
        // element on as a copy of its own, half a kilobyte or more of stack
        // for every level of nesting in a build that does not optimise.
        let mut element = Element::new(key, kind);
        element.style = style;
        let parent = self
            .context
            .child_of(self.parent, &element, self.elements.len());
        let text = element.style.inherited_text(self.text);
        let mut child = self.scope(parent);
        child.text = text;
        content(&mut child);
        element.children = child.elements;
        if child.keys.index.is_some() {
            let keys = child.keys;
            self.context.give_keys(keys);
        }
        self.push(element);
    }

    /// The node that `path` leads to from where this `Ui` declares, each
    /// step a key and the kind declared under it last frame; none before
    /// the first frame that declared it.
    #[doc(hidden)]
    #[must_use]
    pub fn node_under(&self, path: &[(&WidgetKey, Kind)]) -> Option<NodeId> {
        let mut parent = self.parent;
        for (key, kind) in path {
            parent = Some(self.context.child(parent, key, *kind)?);
        }
        parent
    }

    /// Whether the popup of the node `owner` is open.
    #[doc(hidden)]
    #[must_use]
    pub fn popup_open(&self, owner: NodeId) -> bool {
        self.context.popup_of(owner).is_some()
    }

    /// The node `id` as a widget reads it, with the state it kept.
    #[doc(hidden)]
    #[must_use]
    pub fn node_ref(&self, id: NodeId) -> Option<crate::widget_kind::NodeRef<'_>> {
        self.context.node_ref(id)
    }

    /// The text field `id`: its text, whether that is the user's typing,
    /// and whether it has focus.
    #[doc(hidden)]
    #[must_use]
    pub fn field_state(&self, id: NodeId) -> Option<crate::tree::FieldState> {
        self.context.field_state(id)
    }

    /// Where the slider `id` has its thumb: the value it was declared with,
    /// or the one the user moved it to since.
    #[doc(hidden)]
    #[must_use]
    pub fn slider_number(&self, id: NodeId) -> Option<f64> {
        self.context.slider_number(id)
    }

    /// What the user is typing into the text field `id` while it has focus,
    /// when that is not what the field was declared with.
    #[doc(hidden)]
    #[must_use]
    pub fn field_draft(&self, id: NodeId) -> Option<String> {
        let state = self.context.field_state(id)?;
        (state.focused && state.draft).then_some(state.text)
    }

    /// Declares `element` with what `content` declares as its children,
    /// which are keyed under it as under any parent.
    #[track_caller]
    #[doc(hidden)]
    pub fn declare_with(
        &mut self,
        mut element: Element,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) -> Response<'a> {
        let parent = self
            .context
            .child_of(self.parent, &element, self.elements.len());
        let text = element.style.inherited_text(self.text);
        let mut child = self.scope(parent);
        child.text = text;
        content(&mut child);
        element.children = child.elements;
        if child.keys.index.is_some() {
            let keys = child.keys;
            self.context.give_keys(keys);
        }
        self.push(element)
    }

    /// A column whose content is declared again only when `state` differs from
    /// the last frame, or when something inside it has input waiting. The
    /// retained subtree is kept as it was otherwise: it still paints, scrolls,
    /// animates and takes part in layout, so this costs nothing in appearance.
    ///
    /// `state` must cover everything the content reads, the window's size
    /// ([`Ui::window_size`]) among it, and the content's
    /// `Response` values are not delivered on a frame that was skipped. Use it
    /// for a large subtree over stable data, not for a handful of widgets.
    /// Returns whether the content ran.
    ///
    /// What lies outside the subtree is not kept with it, so content that
    /// declares a dialog, a title bar, a menu bar or a file, or observes a
    /// store, runs every frame. So does content whose declaration follows
    /// scrolling or layout (a virtual list, tree or grid, a property grid, a
    /// text area or code editor, [`Ui::responsive`]), content that calls
    /// [`Ui::request_redraw`], and a memo inside a form field. It also runs
    /// while a menu or list inside it is open, when the hover, focus or press
    /// of something it read moves, when a split, custom widget or dock with
    /// floating groups in it gets another size, for a split when the window
    /// does, and after a change of theme, language, bindings, whether it is
    /// enabled, or what the host says about the window.
    #[track_caller]
    pub fn memo<S: core::hash::Hash>(
        &mut self,
        state: &S,
        style: Style,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) -> bool {
        use core::hash::{Hash, Hasher};
        let key = self.next_key();
        let mut hasher = crate::collections::StableHasher::new();
        // With what the content reads that the caller cannot name.
        (state, self.enabled, self.zoom.to_bits()).hash(&mut hasher);
        self.context.hash_surroundings(&mut hasher);
        let hash = hasher.finish();
        let existing = self.context.child(self.parent, &key, Kind::Memo);
        // Input waiting inside the subtree has to reach the widget that owns
        // it, so the frame that carries it is never skipped.
        // In a form field it is always declared: the field's error and help
        // are put on the control declared in it.
        let declare = self.host.in_field
            || existing.is_none_or(|id| {
                self.context.memo_hash(id) != Some(hash) || self.context.awaits_declaration(id)
            });
        let mut outside = 0;
        if declare {
            self.group(key, Kind::Memo, style, |ui| {
                let before = ui.host.outside;
                content(ui);
                outside = ui.host.outside - before;
            });
        } else {
            self.group(key, Kind::Memo, style, |_| {});
            self.context.count_skipped();
        }
        // Without its hash it is declared again by the next frame.
        if outside == 0 {
            self.set_control(Control::Memo(hash));
        }
        declare
    }

    /// A column that tells its content how much room it had on the last
    /// frame, so that a view can change with the space it is given: a wide
    /// window shows two panes, a narrow one shows tabs.
    ///
    /// The width is the content box, inside the padding, and it is zero on
    /// the frame the container appears, because nothing has been laid out
    /// yet. A view that changes its structure at a threshold therefore
    /// settles on the second frame. The width is returned as well.
    #[track_caller]
    pub fn responsive(&mut self, style: Style, content: impl FnOnce(&mut Ui<'_, M>, f32)) -> f32 {
        let key = self.next_key();
        // Its content follows the layout, which no `Ui::memo` state names.
        self.host.outside += 1;
        // Reading the viewport asks for another frame when layout changes
        // it; one that was never laid out has to be asked for here.
        let width = self
            .context
            .child(self.parent, &key, Kind::Container)
            .and_then(|id| self.context.read_viewport(id, Axis::Horizontal));
        if width.is_none() {
            self.await_layout();
        }
        let inside = width.map_or(0.0, |width| (width - 2.0 * style.inset()).max(0.0));
        self.group(key, Kind::Container, style, |ui| content(ui, inside));
        inside
    }

    /// [`responsive`](Self::responsive) that tells the height as well as the
    /// width, both inside the padding and both zero on the frame the
    /// container appears. The content is declared again when either changes,
    /// and the size is returned as well.
    ///
    /// Give the container a height from outside: a `height`, `grow` in a
    /// column that has one, or a stretch across a row. A box as tall as its
    /// content reads back what that content made of it, so content that
    /// follows the height feeds back into it.
    ///
    /// ```
    /// use glassmere_core::{Length, Style};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// let style = Style::default().height(Length::Px(120.0));
    /// ui.responsive_size(style, |ui, size| {
    ///     // As many rows of 24 as there is room for.
    ///     for row in 0..(size.height / 24.0) as usize {
    ///         ui.keyed(row.to_string(), |ui| ui.label(format!("Row {row}")));
    ///     }
    /// });
    /// # });
    /// ```
    #[track_caller]
    pub fn responsive_size(
        &mut self,
        style: Style,
        content: impl FnOnce(&mut Ui<'_, M>, Size),
    ) -> Size {
        let key = self.next_key();
        // As in `responsive`.
        self.host.outside += 1;
        let size = self
            .context
            .child(self.parent, &key, Kind::Container)
            .and_then(|id| self.context.read_size(id));
        if size.is_none() {
            self.await_layout();
        }
        let inside = size.map_or(Size::new(0.0, 0.0), |size| {
            let inner = |side: f32| (side - 2.0 * style.inset()).max(0.0);
            Size::new(inner(size.width), inner(size.height))
        });
        self.group(key, Kind::Container, style, |ui| content(ui, inside));
        inside
    }

    /// Children one under the other.
    #[track_caller]
    pub fn column(&mut self, style: Style, content: impl FnOnce(&mut Ui<'_, M>)) {
        let key = self.next_key();
        self.group(key, Kind::Column, style, content);
    }

    /// A column, laid out as [`Ui::column`] is, that assistive technology,
    /// `snapshots`, the inspector and the test harness report as one node
    /// with the accessible name `name`, such as a metric card read as
    /// "Revenue: 12 EUR". Its content is presentational: drawn, and not
    /// reported. A popover or popup anchored inside still is.
    ///
    /// It takes no focus, pointer input or hover look, and is not activated.
    /// Its role is [`Role::Label`](crate::Role::Label), which screen readers
    /// read as plain text.
    ///
    /// ```
    /// use glassmere_core::Style;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui: &mut glassmere_core::Ui<'_>| {
    /// ui.named_group("Revenue: 12 EUR", Style::default(), |ui| {
    ///     ui.label("Revenue");
    ///     ui.label("12 EUR");
    /// });
    /// # });
    /// ```
    ///
    /// # Panics
    ///
    /// In a debug build, once the view is declared, if the content holds a
    /// widget that takes input. A release build reports a
    /// [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse) diagnostic
    /// and leaves the widget in.
    #[track_caller]
    pub fn named_group(
        &mut self,
        name: impl Into<String>,
        style: Style,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        self.group(key, Kind::Column, style, content);
        self.set_control(Control::NamedGroup { label: name.into() });
    }

    /// A column, laid out as [`Ui::column`] is, that says whether the pointer
    /// is over it and whether the focus is in it, counting everything inside.
    ///
    /// ```
    /// use glassmere_core::Style;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui: &mut glassmere_core::Ui<'_>| {
    /// let card = ui.region(Style::default(), |ui| {
    ///     ui.label("Report.pdf");
    /// });
    /// if card.hovered() || card.focused() {
    ///     ui.label("Press Enter to open");
    /// }
    /// # });
    /// ```
    #[track_caller]
    pub fn region(&mut self, style: Style, content: impl FnOnce(&mut Ui<'_, M>)) -> Region<'a> {
        let key = self.next_key();
        let node = self.context.child(self.parent, &key, Kind::Column);
        self.group(key, Kind::Column, style, content);
        self.set_control(Control::Region);
        let (hovered, focused) = node.map_or((false, false), |id| {
            (
                self.context.pointer_was_inside(id),
                self.context.focus_was_inside(id),
            )
        });
        let observed = match node {
            Some(id) => Some(Observed::Node(id)),
            None => self
                .declared()
                .map(|element| Observed::Element(element.seq)),
        };
        Region {
            hovered,
            focused,
            observer: observed.map(|observed| Response {
                observer: Some((self.context, observed)),
                ..Response::default()
            }),
        }
    }

    /// Whether the last input that moved the focus, or could have, was the
    /// keyboard: what shows the focus ring on a widget that takes no typed
    /// text, and true before any input. The view is declared again when it
    /// changes.
    ///
    /// ```
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui: &mut glassmere_core::Ui<'_>| {
    /// if ui.focus_from_keyboard() {
    ///     ui.label("Press F1 for the shortcuts");
    /// }
    /// # });
    /// ```
    #[track_caller]
    pub fn focus_from_keyboard(&mut self) -> bool {
        // No `Ui::memo` state names it.
        self.host.outside += 1;
        self.context.read_modality()
    }

    /// Children side by side.
    #[track_caller]
    pub fn row(&mut self, style: Style, content: impl FnOnce(&mut Ui<'_, M>)) {
        let key = self.next_key();
        self.group(key, Kind::Row, style, content);
    }

    /// Children fill `style.columns` cells in row-major order, wrapping into
    /// implicit rows sized by `auto_rows`; a child's `area` places it explicitly,
    /// and its `area_name` places it in one of the container's `areas`.
    /// Items without a width stretch to their cell. A percentage width is a
    /// fraction of the item's grid area, as [`Length::Percent`](crate::Length::Percent) says.
    ///
    /// # Panics
    ///
    /// In a debug build, if `style.areas` is ragged or names an area that is
    /// not one rectangle. A release build leaves the grid out and reports a
    /// [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse)
    /// diagnostic.
    #[track_caller]
    pub fn grid(&mut self, style: Style, content: impl FnOnce(&mut Ui<'_, M>)) {
        let key = self.next_key();
        if let Err(message) = crate::style::template_areas(&style.areas) {
            self.misuse(message);
            return;
        }
        self.group(key, Kind::Grid, style, content);
    }

    /// A vertical group whose children form a focus region: Tab cycles inside
    /// when `scope.trap` is set, focus returns to the previously focused node
    /// when a `scope.restore` group disappears, and re-entering by Tab lands on
    /// the last focused child. `scope.arrows` adds geometric arrow-key navigation,
    /// and `scope.fields` moves between the fields of a form with Enter and Up
    /// and Down.
    #[track_caller]
    pub fn focus_scope(
        &mut self,
        scope: crate::FocusScope,
        style: Style,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        self.group(key, Kind::FocusScope, style, content);
        self.set_control(Control::FocusScope {
            scope,
            toolbar: false,
        });
    }

    /// A vertical group with its own background, padding, and rectangular clip.
    #[track_caller]
    pub fn container(&mut self, style: Style, content: impl FnOnce(&mut Ui<'_, M>)) {
        let key = self.next_key();
        self.group(key, Kind::Container, style, content);
    }

    /// An empty box that only takes room: a fixed gap when `style` gives it a
    /// width or a height, or with `grow(1.0)` the space that pushes what
    /// follows to the far end of a row. It draws nothing, takes no input and
    /// is left out of the accessibility tree (its style is made `hidden`), so
    /// a screen reader does not meet an empty node where an empty label would
    /// have been.
    #[track_caller]
    pub fn spacer(&mut self, style: Style) {
        self.container(style.hidden(true), |_| {});
    }

    /// A vertical scroll viewport. Give it a constrained height. Positive wheel
    /// deltas move toward the end; offsets survive keyed reconciliation.
    #[track_caller]
    pub fn scroll(&mut self, style: Style, content: impl FnOnce(&mut Ui<'_, M>)) {
        let key = self.next_key();
        self.group(key, Kind::Scroll, style, content);
    }

    /// Disables everything declared in `content` without changing widget identities.
    #[track_caller]
    pub fn enabled(&mut self, enabled: bool, content: impl FnOnce(&mut Ui<'_, M>)) {
        let previous = self.enabled;
        self.enabled &= enabled;
        content(self);
        self.enabled = previous;
    }

    /// Gives every menu, submenu, drop-down list and popover declared in
    /// `content` an effect to appear with and one to disappear with, without
    /// changing widget identities. They come and go at once unless this says
    /// otherwise, and `None` says so again for a part of the view. A popover
    /// with an effect of its own in [`PopoverOptions::style`](crate::PopoverOptions::style)
    /// keeps it.
    ///
    /// A popup answers from its first frame, and what is still fading out
    /// takes no input. Nothing moves or fades under
    /// [`Context::set_reduced_motion`].
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::{Effect, MenuItem, Style};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Row(usize) }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// ui.popup_effects(Some(Effect::fade(120)), Some(Effect::fade(90)), |ui| {
    ///     let items = [MenuItem::new("Copy"), MenuItem::new("Delete")];
    ///     ui.context_menu(&items, Style::default(), Msg::Row, |ui| {
    ///         ui.label("A row with a menu");
    ///     });
    /// });
    /// # }));
    /// ```
    #[track_caller]
    pub fn popup_effects(
        &mut self,
        enter: Option<crate::Effect>,
        exit: Option<crate::Effect>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let effects =
            (enter.is_some() || exit.is_some()).then(|| Rc::new(PopupEffects { enter, exit }));
        let previous = core::mem::replace(&mut self.popup_effects, effects);
        content(self);
        self.popup_effects = previous;
    }

    /// Gives `style`, of a panel over the page, the effects of
    /// [`Ui::popup_effects`] where it has none of its own.
    pub(crate) fn give_popup_effects(&self, style: &mut Style) {
        let Some(effects) = &self.popup_effects else {
            return;
        };
        if style.enter.is_none() {
            style.enter = effects.enter.map(Box::new);
        }
        if style.exit.is_none() {
            style.exit = effects.exit.map(Box::new);
        }
    }
}

impl<M: 'static> Ui<'_, M> {
    /// A part of the application with a message of its own, in a container
    /// of its own: its messages reach this view's as `f(message)`. The
    /// parent forwards them back to [`Component::update`].
    #[track_caller]
    pub fn component<C: Component>(
        &mut self,
        style: Style,
        component: &C,
        f: impl Fn(C::Message) -> M + 'static,
    ) {
        let key = self.next_key();
        self.group(key, Kind::Container, style, |ui| {
            ui.map(f, |ui| component.view(ui));
        });
    }
}

#[cfg(test)]
mod tests;
