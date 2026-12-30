//! What the built-in controls are made of between the `Ui` methods that
//! declare them and the tree that runs them: the public option types
//! ([`MenuItem`], [`NumberOptions`], [`DockAction`]), the `Control` data a node
//! carries, and the `ControlUpdate` its input leaves for the next declaration.
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::DoubleExt as _;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// One row of a popup menu such as the one `Ui::menu` opens: a label, whether
/// it can be chosen, and a shortcut hint.
///
/// Build one with [`MenuItem::new`] and its relatives, or as a literal that
/// ends with `..MenuItem::default()`, so that a later release can add a field
/// without breaking it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct MenuItem {
    /// The text of the item. A disabled item with an empty label and no hint is
    /// a separator.
    pub label: String,
    /// Whether the item can be chosen. A disabled item is shown dimmed and
    /// skipped by the keyboard.
    pub enabled: bool,
    /// Written along the end edge of the item, such as `Ctrl+S`.
    pub hint: String,
    /// A picture at the start of the item. `None` unless set.
    pub icon: Option<crate::Icon>,
    /// Whether the item is a check item, and whether it is checked: a check
    /// mark at its start when `Some(true)`, nothing when `Some(false)`, and
    /// assistive technology is told either way. `None`, the default, is an
    /// ordinary item. A checked item shows the mark in place of its icon.
    pub checked: Option<bool>,
}

impl Default for MenuItem {
    /// An enabled item with an empty label and no hint.
    fn default() -> Self {
        Self::new("")
    }
}

impl MenuItem {
    /// An enabled item with the given label and no hint.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            enabled: true,
            hint: String::new(),
            icon: None,
            checked: None,
        }
    }
    /// A disabled item with the given label and no hint.
    pub fn disabled(label: impl Into<String>) -> Self {
        Self {
            enabled: false,
            ..Self::new(label)
        }
    }
    /// A line between groups of items. It is disabled, so it is skipped by
    /// the keyboard and cannot be chosen, and a menu draws it as a rule.
    pub fn separator() -> Self {
        Self::disabled("")
    }
    /// Whether this is [`MenuItem::separator`]: an empty label and nothing
    /// that could be chosen.
    pub(crate) fn is_separator(&self) -> bool {
        !self.enabled
            && self.label.is_empty()
            && self.hint.is_empty()
            && self.icon.is_none()
            && self.checked.is_none()
    }

    /// Sets the picture at the start of the item.
    pub fn icon(mut self, icon: crate::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Makes this a check item, checked or not; see [`MenuItem::checked`].
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// Room at the start of every item of a menu for an icon or a check
    /// mark, when any of them has one, so that their labels line up.
    pub(crate) fn lead(items: &[Self]) -> f32 {
        if items
            .iter()
            .any(|item| item.icon.is_some() || item.checked.is_some())
        {
            crate::ui::ICON_LEAD
        } else {
            0.0
        }
    }
    /// A menu item for a command: its label, whether it is enabled, its
    /// shortcut as the hint, and its icon and check state. Pass `Ui::command(&command)` to honour a binding
    /// the user changed.
    pub fn command(command: &crate::Command) -> Self {
        Self {
            label: command.label.clone(),
            enabled: command.enabled,
            hint: command
                .shortcut
                .as_ref()
                .map_or_else(String::new, crate::Shortcut::describe),
            icon: command.icon.clone(),
            checked: command.checked,
        }
    }
}

/// Range, step and formatting of `Ui::number_input`.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct NumberOptions {
    /// Unbounded by default.
    pub min: f64,
    /// Largest value allowed. Unbounded by default.
    pub max: f64,
    /// What one arrow key, wheel notch or button press adds, and the grid
    /// committed values snap to (counted from `min`, or from zero without
    /// one). Zero or less disables snapping.
    pub step: f64,
    /// Digits after the decimal point, at most a hundred are shown. `None`
    /// shows the fewest that write `step` exactly, at most nine: a step that
    /// needs more, or is below 1e-9, gets nine, and a step of zero gets none.
    pub decimals: Option<usize>,
    /// Shown after the number, such as `" px"`; typing it is optional.
    pub suffix: String,
    /// Style of the whole field; 160 wide unless it says otherwise.
    pub style: crate::Style,
    /// Style of the text field inside it: 44 tall with a padding of 10
    /// unless it says otherwise. Its width is what the row leaves it.
    pub field_style: Option<crate::Style>,
    /// Style of each of the two buttons that step the number: 32 by 44
    /// unless it says otherwise.
    pub stepper_style: Option<crate::Style>,
    /// Whether the buttons that step the number are shown. The arrow keys and
    /// the wheel step it either way.
    pub steppers: bool,
}

impl Default for NumberOptions {
    fn default() -> Self {
        Self {
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
            step: 1.0,
            decimals: None,
            suffix: String::new(),
            style: crate::Style::default(),
            field_style: None,
            stepper_style: None,
            steppers: true,
        }
    }
}

impl NumberOptions {
    /// Sets the smallest and largest value. A `max` below `min` is raised to
    /// `min`.
    pub fn range(mut self, min: f64, max: f64) -> Self {
        // Not `max.max(min)`, which closes a range whose `max` is NaN.
        (self.min, self.max) = (min, if max < min { min } else { max });
        self
    }

    /// Sets the step: what one arrow key, wheel notch or button press adds, and
    /// the grid that committed values snap to. Zero or less turns snapping off.
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// Sets the number of digits shown after the decimal separator, instead of
    /// the fewest that write the step exactly (at most nine). At most a
    /// hundred are shown.
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    /// Sets the text shown after the number, such as `" px"`. Typing it is
    /// optional.
    pub fn suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = suffix.into();
        self
    }

    /// Sets the style of the whole field.
    pub fn style(mut self, style: crate::Style) -> Self {
        self.style = style;
        self
    }

    /// The style of the text field inside, for a field that is not 44 tall.
    pub fn field_style(mut self, style: crate::Style) -> Self {
        self.field_style = Some(style);
        self
    }

    /// The style of each of the buttons that step the number.
    pub fn stepper_style(mut self, style: crate::Style) -> Self {
        self.stepper_style = Some(style);
        self
    }

    /// No buttons: the field alone, which the arrow keys and the wheel still
    /// step. For a number in a tight place.
    pub fn without_steppers(mut self) -> Self {
        self.steppers = false;
        self
    }

    fn places(&self) -> usize {
        // `format!` panics past 65535 digits, and markup reads `1 / 0` as
        // `usize::MAX`; a number has no use for a hundred.
        const MOST: usize = 100;
        self.decimals
            .unwrap_or_else(|| {
                // The fewest digits that write the step exactly, up to nine. A
                // step that rounds to nothing at some count of digits is not
                // written by it: only a step of zero gets none.
                if self.step == 0.0 {
                    return 0;
                }
                (0..9)
                    .find(|places| {
                        let scaled = self.step.abs() * 10f64.powi(*places);
                        scaled.round() >= 1.0 && (scaled - scaled.round()).abs() < 1e-9
                    })
                    .unwrap_or(9) as usize
            })
            .min(MOST)
    }

    /// Clamps to the range, snaps to the step and drops floating-point dust:
    /// the result is rounded to nine decimal places before it is clamped.
    #[must_use]
    pub fn constrain(&self, value: f64) -> f64 {
        let origin = if self.min.is_finite() { self.min } else { 0.0 };
        if !value.is_finite() {
            return origin.min(self.max);
        }
        let snapped = if self.step > 0.0 && self.step.is_finite() {
            origin + ((value - origin) / self.step).round() * self.step
        } else {
            value
        };
        let scale = 1e9;
        // Not `clamp`, which panics when `min` is above `max` or either is
        // NaN: the fields are public. The lower bound wins, as in `range`,
        // and a NaN bound leaves that side open.
        let rounded = (snapped * scale).round() / scale;
        // A number too large to scale has no decimals left to round.
        let rounded = if rounded.is_finite() {
            rounded
        } else {
            snapped
        };
        rounded.min(self.max).max(self.min)
    }

    /// Plain notation: no grouping and a decimal point. Widgets show numbers
    /// in the locale installed on their context instead; see `format_in`.
    #[must_use]
    pub fn format(&self, value: f64) -> String {
        format!(
            "{}{}",
            crate::locale_format::plain_number(value, self.places()),
            self.suffix
        )
    }

    /// The number as the context's locale writes it, with the suffix.
    pub fn format_in(&self, context: &crate::Context, value: f64) -> String {
        format!("{}{}", self.bare_in(context, value), self.suffix)
    }

    /// Without the suffix, for an editor whose unit is shown beside it.
    pub(crate) fn bare_in(&self, context: &crate::Context, value: f64) -> String {
        context.format_number(value, self.places())
    }

    /// The constrained number in text typed in the context's locale.
    pub fn parse_in(&self, context: &crate::Context, text: &str) -> Option<f64> {
        let text = text.trim();
        let text = text.strip_suffix(self.suffix.trim()).unwrap_or(text);
        context
            .parse_number(text)
            .map(|number| self.constrain(number))
    }

    /// The constrained number in `text`, which may carry the suffix and use a
    /// decimal comma; `None` when it is not a number.
    #[must_use]
    pub fn parse(&self, text: &str) -> Option<f64> {
        let text = text.trim();
        let text = text
            .strip_suffix(self.suffix.trim())
            .unwrap_or(text)
            .trim()
            .replace('\u{2212}', "-");
        let text = if text.contains('.') {
            text
        } else {
            text.replace(',', ".")
        };
        text.parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .map(|number| self.constrain(number))
    }
}

impl Control {
    /// Whether the node is a label whose text can be selected.
    pub(crate) fn selectable_text(&self) -> bool {
        matches!(
            self,
            Self::SelectableText
                | Self::CutStart {
                    selectable: true,
                    ..
                }
        )
    }

    /// Whether the node is a label left out of what is reported.
    pub(crate) fn presentational_text(&self) -> bool {
        matches!(
            self,
            Self::Presentational
                | Self::CutStart {
                    presentational: true,
                    ..
                }
        )
    }
}

/// What a node needs to know to behave as a built-in control: the values its
/// declaration gave it, which input handling, painting and semantics read.
#[derive(Clone, Debug, Default, PartialEq)]
#[expect(
    missing_docs,
    reason = "named only by the widgets crate, through `kernel`"
)]
#[expect(
    private_interfaces,
    reason = "only the widgets crate names it, through `kernel`"
)]
pub enum Control {
    #[default]
    None,
    /// The container's content is scaled by this; see `Ui::zoomed`.
    Zoom(f32),
    /// A built-in widget that the kernel reaches through its hooks rather
    /// than by matching on a variant of its own.
    Widget(alloc::boxed::Box<dyn crate::widget_kind::WidgetKind>),
    /// A memoized container, holding the hash of the state it was declared
    /// from. An unchanged hash keeps the subtree.
    Memo(u64),
    /// Text written along the end edge of a control, such as a shortcut.
    Hint(String),
    /// A label whose text can be selected and copied; its node keeps the
    /// selection in an editor that is never edited.
    SelectableText,
    /// A label that is cut at the start where it does not fit; with
    /// `selectable` it is also a `SelectableText`, and with `presentational`
    /// a `Presentational`.
    CutStart {
        selectable: bool,
        presentational: bool,
    },
    /// A label left out of what is reported: see `Label::presentational`.
    Presentational,
    /// An event area with an `on_hover`: an `EventArea` whose pointer is
    /// followed.
    HoverArea(crate::EventArea),
    /// The column of `Ui::region`.
    Region,
    /// The column of `Ui::named_group`: one node with this name, its content
    /// presentational.
    NamedGroup {
        label: String,
    },
    EventArea(crate::EventArea),
    /// A strip that moves the window, and maximizes it when pressed twice.
    TitleBar,
    /// The row of a drawn menu bar. While the menu of one heading is open,
    /// the pointer and the arrows move on to the others.
    MenuBar,
    /// The buttons of a title bar the application draws. Windows asks where
    /// they are, to show their tooltips and offer its snap layouts over the
    /// maximize one.
    MinimizeButton,
    MaximizeButton,
    CloseButton,
    /// An edge or a corner that resizes the window.
    ResizeGrip(crate::ResizeEdge),
    /// The track of a grid's sideways scrollbar. The grid scrolls its own
    /// columns, so a drag is passed on as how far the content moves for
    /// each pixel the thumb does.
    GridScrollbar {
        ratio: f32,
    },
    TextInput {
        label: String,
        value: String,
        placeholder: String,
        /// Number fields: the committed value with its range, which arrow
        /// keys, the wheel and assistive technology step.
        number: Option<crate::NumericValue>,
        /// Autocomplete fields: what the popup offers; `None` for plain inputs.
        suggestions: Option<Vec<MenuItem>>,
        /// Number fields: the text is what the user is typing, not a value
        /// the field formatted. Only such text is ever parsed back.
        draft: bool,
        /// The typed text is held until Enter or leaving the field, then sent
        /// to the handler to be read as a value, as a number field's is. A
        /// pick from the suggestions still sends at once.
        commit: bool,
        password: bool,
    },
    /// A row of a menu that opens a menu of its own beside it. It is an
    /// item of the menu it is in and the owner of the one it opens.
    Submenu {
        items: Vec<MenuItem>,
        /// The mark at its end edge that says it opens.
        hint: String,
        /// Room at the start, as for the other items of its menu.
        lead: f32,
        index: usize,
    },
    /// A button the keyboard skips because the field beside it has the keys.
    Stepper,
    /// The button beside a password field that shows or hides its text. Its
    /// name is what it does next, which is read instead of its short text.
    Reveal {
        name: String,
        /// The text it shows in its other state. The button is as wide as
        /// the wider of the two, so the field beside it keeps its width.
        other: String,
    },
    Toast {
        label: String,
        /// Errors interrupt a screen reader; the rest wait their turn.
        assertive: bool,
    },
    /// The track and the caption of a range slider, whose children are its
    /// two thumbs.
    RangeSlider {
        label: String,
    },
    Combo {
        label: String,
        selected: usize,
        items: Vec<MenuItem>,
    },
    Menu {
        items: Vec<MenuItem>,
    },
    Popup {
        menu: bool,
    },
    FocusScope {
        scope: crate::FocusScope,
        /// The scope is a toolbar, reported as one.
        toolbar: bool,
    },
    /// The strip of `Ui::status_bar`.
    StatusBar,
    /// The panel of `Ui::color_picker`, named by its label.
    ColorPicker {
        label: String,
    },
    Dialog {
        title: String,
        modal: bool,
        dismissible: bool,
    },
    /// A button over the start or the end edge of a tab strip that scrolls
    /// it by a tab. It shows only while tabs are hidden on its side, takes
    /// presses without taking the keyboard, and scrolls toward the end when
    /// `end`.
    StripScroll {
        end: bool,
    },
    Dock {
        area: crate::DockArea,
        native: bool,
    },
    DockGroup {
        /// Visible panel ids in tab order.
        panels: Vec<String>,
        /// For each visible panel, its position in the group's full list of
        /// panels ([`DockTabs::panels`](crate::DockTabs::panels)), which also
        /// holds the ids the app does not declare.
        slots: Vec<usize>,
        float: bool,
    },
    /// A WYSIWYG editor over an app-owned `RichDocument`.
    RichEditor {
        label: String,
        blocks: Vec<crate::rich_editor::RichBlockView>,
        anchor: crate::RichPosition,
        cursor: crate::RichPosition,
        font_size: f32,
        read_only: bool,
    },
    Image {
        /// `None` while a file loads or after it failed to.
        image: Option<glassmere_scene::Image>,
        failed: bool,
        fit: crate::ImageFit,
        tint: crate::ImageTint,
    },
    RichText {
        runs: Vec<crate::RichRun>,
        /// Number of link runs; a block with links is focusable.
        links: usize,
    },
    /// A multi-line editor over an app-owned document: the declared window of
    /// lines plus what is needed to paint and navigate it.
    #[cfg_attr(
        not(feature = "std"),
        allow(dead_code, reason = "used only with the `std` feature")
    )]
    TextArea {
        label: String,
        lines: Vec<crate::text_area::AreaLine>,
        first_line: usize,
        total_lines: usize,
        /// The line of the whole document with the most columns, which sets
        /// the horizontal range wherever the view is scrolled to.
        widest: String,
        selections: Vec<crate::text_area::AreaSelection>,
        selection_count: usize,
        primary: (usize, usize),
        font_size: f32,
        line_numbers: bool,
        read_only: bool,
        scroll_y: f32,
        marks: Vec<crate::text_area::AreaMark>,
        gutter_marks: Vec<(usize, crate::Severity)>,
    },
    /// A handle at the end edge of something sized in pixels, such as a grid
    /// column: dragging it or pressing the arrows asks for a new size.
    Sizer {
        label: String,
        size: f32,
        min: f32,
        max: f32,
    },
    ContextMenu {
        items: Vec<MenuItem>,
    },
    Popover {
        /// Drawn with nothing its style does not ask for.
        bare: bool,
        /// The side of its anchor it prefers.
        placement: crate::TooltipPlacement,
    },
    Choice {
        /// Written along the end edge, such as a shortcut.
        hint: String,
        /// Drawn at the start, in the room `lead` keeps.
        icon: Option<crate::Icon>,
        /// A check item, and whether it is checked.
        checked: Option<bool>,
        /// Room at the start for an icon or a check mark, the same for every
        /// item of the menu so that their labels line up.
        lead: f32,
        index: usize,
        selected: bool,
        menu: bool,
    },
    Collection {
        label: String,
        kind: crate::collection::CollectionKind,
        count: usize,
        row_height: f32,
        /// Rows that Page Up and Page Down move when row heights differ.
        pages: Option<(usize, usize)>,
        offset: f32,
        selected: Option<crate::ItemId>,
    },
    CollectionRow {
        label: String,
        item: crate::ItemId,
        index: usize,
        total: usize,
        selected: bool,
        kind: crate::collection::CollectionKind,
        depth: usize,
        expanded: Option<bool>,
    },
    Command {
        id: String,
        shortcut: Option<crate::Shortcut>,
        while_editing: bool,
        scoped: bool,
        /// The accessible name: the command's label, also when a tool button
        /// shows only its icon.
        label: String,
        /// The picture a tool button shows before its text, or alone.
        icon: Option<crate::Icon>,
        /// A toggle's state, reported as the button's pressed state.
        checked: Option<bool>,
        /// As `Control::Button`'s.
        selected: Option<bool>,
        /// The room the icon takes before the text.
        lead: f32,
        /// The button holds the children its declaration gave it, not text
        /// of its own: see `Control::holds_content`.
        content: bool,
    },
    /// A button with no command that is more than its text.
    Button {
        /// The accessible name.
        label: String,
        /// The state of a button that stays on or off.
        selected: Option<bool>,
        /// Whether what the button shows and hides is shown.
        expanded: Option<bool>,
        /// As `Control::Command`'s.
        content: bool,
    },
    DragSource {
        label: String,
        payload: crate::DragPayload,
    },
    DropTarget {
        label: String,
        accepts: crate::DropKind,
    },
    /// A gesture area whose declaration asked for the mouse to pan it.
    GestureArea {
        mouse_pans: bool,
    },
}

impl Control {
    /// Whether this is a button whose declaration gave it children to draw,
    /// not text: they are laid out in a row, painted in the button's colours
    /// and reported to assistive technology as nothing but the button.
    pub(crate) fn holds_content(&self) -> bool {
        matches!(
            self,
            Self::Button { content: true, .. } | Self::Command { content: true, .. }
        )
    }

    /// Whether what is inside is left out of what is reported, and takes no
    /// input: a button that holds content, or a named group.
    pub(crate) fn presents_content(&self) -> bool {
        self.holds_content() || matches!(self, Self::NamedGroup { .. })
    }

    /// The room at the start of a menu row or a tab for an icon or a check
    /// mark, which the text comes after.
    pub(crate) fn lead(&self) -> f32 {
        match self {
            Self::Choice { lead, .. } | Self::Submenu { lead, .. } => *lead,
            Self::Widget(widget) => widget.lead(),
            Self::Command { lead, .. } => *lead,
            _ => 0.0,
        }
    }

    /// The display position of a data grid cell that is not a header.
    pub(crate) fn grid_cell(&self) -> Option<usize> {
        let Self::Widget(widget) = self else {
            return None;
        };
        if widget.role() != Some(crate::Role::Cell) {
            return None;
        }
        widget.collection_info()?.column
    }

    /// A tab's position in its strip, and whether it is the selected one.
    pub(crate) fn tab(&self) -> Option<(usize, bool)> {
        let Self::Widget(widget) = self else {
            return None;
        };
        if widget.role() != Some(crate::Role::Tab) {
            return None;
        }
        Some((
            widget.collection_info()?.index,
            widget.selected() == Some(true),
        ))
    }
}

/// What input did to a control since it was last declared. The tree queues
/// one per node, and the control's next declaration takes it and turns it
/// into the application's message.
#[derive(Clone, Debug)]
#[expect(
    missing_docs,
    reason = "named only by the widgets crate, through `kernel`"
)]
#[expect(
    private_interfaces,
    reason = "only the widgets crate names it, through `kernel`"
)]
pub enum ControlUpdate {
    Text(String),
    Number(f64),
    Choice(usize),
    /// A day picked in a calendar.
    Date(crate::Date),
    /// The days picked in a range calendar, once both ends are.
    Range(crate::DateRange),
    /// The month a calendar with a month of the application's turned to: the
    /// first day of it.
    Month(crate::Date),
    /// A pick inside a submenu: the index at each level, from the menu's own
    /// items down to the item picked.
    Path(Vec<usize>),
    Collection(Vec<crate::collection::CollectionInput>),
    Drop(crate::DragPayload),
    DragEnded(crate::DragOutcome),
    Gesture(crate::GestureResponse),
    Dismiss,
    Dock(DockAction),
    TextOps(Vec<crate::text_area::TextOp>),
    RichOps(Vec<crate::rich_editor::RichOp>),
}

/// What a drag, click or menu pick in a dock asks of its layout. Applied by
/// [`crate::DockLayout::apply`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum DockAction {
    /// Move a panel to a new place. Sent when a tab is dropped, or when an
    /// entry of the panel menu such as "Dock left" or "Float" is chosen.
    Move {
        /// Id of the panel being moved.
        panel: String,
        /// Where it goes.
        target: crate::DockTarget,
    },
    /// A floating group was moved by its grip or resized by its corner handle,
    /// with the pointer or with the arrow keys on a focused handle. It also
    /// becomes the frontmost float.
    FloatRect {
        /// Id of the group's first panel, which identifies the floating group.
        float: String,
        /// New left edge, in logical pixels from the dock's top-left corner.
        x: f32,
        /// New top edge, in logical pixels from the dock's top-left corner.
        y: f32,
        /// New width in logical pixels.
        width: f32,
        /// New height in logical pixels.
        height: f32,
    },
    /// A floating group was pressed and should be drawn in front of the others.
    /// The string is the id of the group's first panel.
    Raise(String),
    /// A tab was selected in its group.
    Select(String),
    /// A panel was closed by its tab button, the Delete key or the panel menu.
    Close(String),
    /// A divider moved. `path` leads from the area's root to the split (0 is
    /// its first side, 1 its second); `fraction` is the first side's share.
    Ratio {
        /// The dock surface that holds the split.
        area: crate::DockArea,
        /// The steps from the area's root to the split: 0 for the first side, 1
        /// for the second. Empty means the root itself.
        path: Vec<usize>,
        /// The new share of the first side, between 0 and 1.
        fraction: f32,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PopupState {
    pub owner: crate::NodeId,
    pub highlighted: usize,
    pub reveal_highlight: bool,
    /// Absolute logical anchor for context menus; `None` opens below the owner.
    pub anchor: Option<glassmere_scene::Point>,
    /// Focus to restore when the owner itself is not focusable.
    pub return_focus: Option<crate::NodeId>,
}

/// `value` clamped to `min..=max` and snapped to the nearest `step` from
/// `min`; a value that is not finite is `min`, and a `step` that is not finite
/// and positive snaps nothing.
#[must_use]
pub fn slider_value(value: f64, min: f64, max: f64, step: f64) -> f64 {
    let value = if value.is_finite() { value } else { min };
    if value <= min {
        return min;
    }
    if value >= max {
        return max;
    }
    if !(step > 0.0 && step.is_finite()) {
        return value;
    }
    (min + ((value - min) / step).round() * step).clamp(min, max)
}

/// How many decimals a slider's caption shows: as many as `step` has, so a
/// step of 1 shows whole numbers and a step of 0.05 shows two, up to six.
#[must_use]
pub fn step_decimals(step: f64) -> usize {
    let mut scaled = step;
    for decimals in 0..6 {
        // Loose enough for the rounding error of a sum or of an `f32`, and
        // capped, so that a large value keeps its fraction. A number that
        // still rounds to 0 needs more decimals, unless it is so small that
        // it is nothing but such an error.
        let whole = (scaled - scaled.round()).abs() < (1e-6 * scaled.abs().max(1.0)).min(0.1);
        if whole && (scaled.round() != 0.0 || step.abs() < 1e-9) {
            return decimals;
        }
        scaled *= 10.0;
    }
    6
}

/// How far a slider's track is inset from either side of its box, in logical
/// pixels: the room for the thumb at the end of the track, whose radius is 8
/// under the pointer. It is also the default padding of a slider, so that the
/// track starts where its caption does.
pub const SLIDER_INSET: f32 = 10.0;

/// Where a slider's track runs: along the bottom of its box, inset by
/// [`SLIDER_INSET`] to leave room for the thumb at either end. The kernel maps a
/// press on it to a value, and the slider paints on it.
#[must_use]
pub fn slider_track(bounds: glassmere_scene::Rect) -> glassmere_scene::Rect {
    glassmere_scene::Rect {
        x: bounds.x + SLIDER_INSET,
        y: bounds.y + bounds.height - 17.0,
        width: (bounds.width - 2.0 * SLIDER_INSET).max(1.0),
        height: 4.0,
    }
}
