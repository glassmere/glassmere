//! The retained node: what the tree keeps for one element between frames,
//! and what its kind, style and control say about focus, pointer input and
//! accessibility.

use super::*;

pub(super) struct Node {
    pub(super) key: WidgetKey,
    pub(super) kind: Kind,
    pub(super) parent: Option<NodeId>,
    pub(super) children: Vec<NodeId>,
    /// The children by their keys: see [`Node::child_by_key`], the only
    /// reader. `adopt_children`, the only place the children change, empties
    /// it.
    pub(super) children_by_key: core::cell::OnceCell<crate::collections::KeyMap<NodeId>>,
    pub(super) text: String,
    pub(super) style: Style,
    pub(super) enabled: bool,
    pub(super) layout_id: taffy::NodeId,
    pub(super) bounds: Rect,
    pub(super) clip: Rect,
    /// How many of the window's logical pixels one of the node's own is: 1
    /// but in a container with a scale. What is in the node, but for what
    /// its widget and its tooltip say, is in the window's.
    pub(super) zoom: f32,
    pub(super) scroll: ScrollState,
    // Few nodes are a widget of the application's own; the rest pay one pointer.
    pub(super) custom: Option<Box<CustomWidget>>,
    pub(super) paint_cache: Option<Rc<PaintChunk>>,
    pub(super) control: Control,
    // Labels and other controls pay one pointer, not an inline editing history.
    pub(super) editor: Option<Box<Editor>>,
    pub(super) changed: Dirty,
    pub(super) changed_frame: u64,
    pub(super) painted_frame: u64,
    pub(super) resolved: ResolvedText,
    /// This node or an ancestor is `Style::hidden`; set by the bounds walk.
    pub(super) hidden: bool,
    pub(super) scope: Option<Box<ScopeState>>,
    pub(super) tooltip: Option<Box<crate::Tooltip>>,
    /// What a form field around the node says of it; see `Ui::form_field`.
    pub(super) field: Option<Box<crate::ui::FieldNote>>,
    pub(super) anim: Option<Box<animation_state::NodeAnim>>,
    pub(super) area: Option<Box<text_area_input::AreaState>>,
    pub(super) rich: Option<Box<rich_text::RichState>>,
    pub(super) rich_editor: Option<Box<rich_editor::RichEditorState>>,
    /// Width of the label of a control that is not a text leaf, for
    /// right-aligning it in right-to-left UI.
    pub(super) label_width: f32,
    /// Width of a menu item's hint, which is written along the end edge.
    pub(super) hint_width: f32,
    /// What a line that does not fit shows, for `TextOverflow::Ellipsis`.
    pub(super) ellipsis: Option<Box<ellipsis::Ellipsis>>,
    /// Consecutive frames in which all of this node's new children replaced
    /// as many removed ones.
    pub(super) churn: u8,
    /// Whether `text` is one line, which is looked for where the text is set
    /// and not each time a walk over the nodes asks: a paragraph is thousands
    /// of bytes.
    pub(super) one_line: bool,
    /// Parent-relative layout rectangle; layout animations start from the old one.
    pub(super) layout_rect: Rect,
    /// Whether `layout_rect` is what whoever declared the node worked out,
    /// and the layout is not asked about it: see `Ui::place`.
    pub(super) placed: bool,
    /// The slot of what this node sends, in the handler slab of the `App`
    /// driving the context.
    pub(super) handler: Option<u32>,
    /// Whether `handler` holds a message for Enter, which then stays with the
    /// field instead of moving on: see `FocusScope::fields`.
    pub(super) submits: bool,
    /// Whether the view read this node's hover or focus when it last
    /// declared it, and whether the declaration running now has. A change in
    /// an observed state declares again; in any other it only repaints.
    pub(super) observed: core::cell::Cell<bool>,
    /// The scroll offset at the last look for unstable keys.
    pub(super) churn_at: f32,
    pub(super) observing: core::cell::Cell<bool>,
    /// The text this label follows, and the version of it last shown. Set
    /// only by a declaration; `Context::refresh_bound` is what reads it.
    pub(super) bound: Option<Box<Bound>>,
    /// The emptied vector this node's children were last declared in. A
    /// declaration is thrown away every frame; the memory it used does not
    /// have to be, and it goes when the node does. A cell because `Ui` only
    /// holds a shared reference to the context.
    pub(super) spare: core::cell::Cell<Vec<Element>>,
}

impl Node {
    /// A node of `kind` with nothing yet: enabled, no text, scroll position,
    /// control or editor, and everything about it dirty. A declaration fills
    /// in what its element says over this.
    pub(super) fn new(
        key: WidgetKey,
        kind: Kind,
        parent: Option<NodeId>,
        style: Style,
        layout_id: taffy::NodeId,
        resolved: ResolvedText,
    ) -> Self {
        Self {
            key,
            kind,
            parent,
            children: Vec::new(),
            children_by_key: core::cell::OnceCell::new(),
            text: String::new(),
            style,
            enabled: true,
            layout_id,
            bounds: Rect::default(),
            clip: Rect::default(),
            zoom: 1.0,
            scroll: ScrollState::default(),
            submits: false,
            custom: None,
            paint_cache: None,
            anim: None,
            area: None,
            rich: None,
            rich_editor: None,
            label_width: 0.0,
            hint_width: 0.0,
            ellipsis: None,
            churn: 0,
            one_line: true,
            layout_rect: Rect::default(),
            placed: false,
            handler: None,
            observed: core::cell::Cell::new(false),
            churn_at: 0.0,
            observing: core::cell::Cell::new(false),
            bound: None,
            spare: core::cell::Cell::default(),
            control: Control::None,
            editor: None,
            changed: Dirty::all(),
            changed_frame: 0,
            painted_frame: 0,
            resolved,
            hidden: false,
            scope: None,
            tooltip: None,
            field: None,
        }
    }

    /// Whether the layout gives the node the size of what it draws, by
    /// measuring it, as it does a leaf: text, a widget of the application's
    /// own, or an image.
    pub(super) fn measured(&self) -> bool {
        self.kind.text_leaf(&self.control)
            || self.custom.is_some()
            || matches!(self.control, Control::Image { .. })
    }

    /// The child `key` names. The table of the children's keys is made the
    /// first time one of them is asked for, and not with the children: a row
    /// a table shows for one frame is never declared again, so nothing asks
    /// for its cells by key, and a table with a copy of each key was made and
    /// dropped for every container in it.
    #[inline]
    pub(super) fn child_by_key(
        &self,
        nodes: &crate::collections::FastMap<NodeId, Node>,
        key: &WidgetKey,
    ) -> Option<&NodeId> {
        match self.children_by_key.get() {
            Some(children) => children,
            None => self.index_children(nodes),
        }
        .get(key)
    }

    #[cold]
    fn index_children(
        &self,
        nodes: &crate::collections::FastMap<NodeId, Node>,
    ) -> &crate::collections::KeyMap<NodeId> {
        self.children_by_key.get_or_init(|| {
            self.children
                .iter()
                .filter_map(|id| Some((nodes.get(id)?.key.clone(), *id)))
                .collect()
        })
    }

    /// Takes the custom widget declared for the node, into the box it has
    /// when it has one, so that a widget declared again allocates nothing.
    pub(super) fn hold_custom(&mut self, widget: Option<CustomWidget>) {
        match (&mut self.custom, widget) {
            (Some(held), Some(widget)) => **held = widget,
            (held, widget) => *held = widget.map(Box::new),
        }
    }

    /// Whether this is the node `element` declares again: the same kind and,
    /// for a [`Kind::Widget`], the same type of widget, and for a button,
    /// that it holds content or does not. Another type under one key is a
    /// new node, with none of the old one's hover or focus.
    #[inline]
    pub(super) fn matches(&self, element: &Element) -> bool {
        self.kind == element.kind
            && (self.kind != Kind::Widget || same_widget(&self.control, &element.control))
            && (self.kind != Kind::Button
                || self.control.holds_content() == element.control.holds_content())
    }

    /// Whether the horizontal offset counts from the right. Editors lay their
    /// text out left to right whatever the direction around them.
    pub(super) fn scrolls_x_from_end(&self) -> bool {
        self.resolved.rtl() && self.kind != Kind::TextArea
    }

    /// How far from the edges of a side of `length` what is scrolled into view
    /// stays: inside the padding, and out of what fades at the edges.
    pub(super) fn clear_of_edges(&self, length: f32) -> f32 {
        let inset = self.style.inset();
        match self.style.scroll_fade.as_deref() {
            Some(fade) if self.kind != Kind::TabList => inset.max(fade.within(length)),
            _ => inset,
        }
    }

    /// Whether the box is laid out by its padding and border alone, so that
    /// each side can have its own: a container, or a button that holds content.
    pub(super) fn has_sides(&self) -> bool {
        self.kind.holds_nodes() || self.control.holds_content()
    }

    /// How wide the border is on each side: `border_sides` on a node that
    /// holds nodes, else `border` all round, as the border is painted.
    pub(super) fn border_edges(&self) -> crate::Edges {
        match self.style.border_sides {
            Some(sides) if self.has_sides() => crate::Edges {
                top: sides.top.max(0.0),
                right: sides.right.max(0.0),
                bottom: sides.bottom.max(0.0),
                left: sides.left.max(0.0),
            },
            _ => {
                let border = self.style.border.max(0.0);
                crate::Edges {
                    top: border,
                    right: border,
                    bottom: border,
                    left: border,
                }
            }
        }
    }

    /// The box inside the padding.
    pub(super) fn content_box(&self) -> Rect {
        let padding = self.style.inset();
        Rect {
            x: self.bounds.x + padding,
            y: self.bounds.y + padding,
            width: (self.bounds.width - padding * 2.0).max(0.0),
            height: (self.bounds.height - padding * 2.0).max(0.0),
        }
    }

    /// How far below the top of its room a line of text starts when the box
    /// has `spare` more height than the line. A control centres its line, and
    /// text (a label, a link) starts at the top. `align_content` places either,
    /// as it places the lines of a wrapping container; `align_items` is read
    /// where `align_content` is not set, as it was before controls centred.
    pub(super) fn line_share(&self, spare: f32) -> f32 {
        use crate::{Align, Justify};
        match self.style.align_content {
            Some(Justify::Center | Justify::SpaceAround | Justify::SpaceEvenly) => spare / 2.0,
            Some(Justify::End) => spare,
            Some(Justify::Start | Justify::Stretch | Justify::SpaceBetween) => 0.0,
            None => match self.style.align_items {
                Align::Center => spare / 2.0,
                Align::End => spare,
                _ if matches!(self.kind, Kind::Label | Kind::Link | Kind::RichText) => 0.0,
                _ => spare / 2.0,
            },
        }
    }

    /// Where the first line of an editor's text starts: the content box, moved
    /// by the scroll and the alignment along the line, and down by what
    /// `line_share` gives across it. The caret, the selection, the text and
    /// the pointer all measure from here.
    pub(super) fn field_origin(&self, editor: &Editor) -> Point {
        let content = self.content_box();
        let line = editor.geometry.size.height;
        Point {
            x: content.x - editor.scroll_x + editor.align_x,
            y: content.y
                + if line > 0.0 {
                    self.line_share((content.height - line).max(0.0))
                } else {
                    0.0
                },
        }
    }

    pub(super) fn text_style(&self) -> TextStyle {
        self.resolved.text_style(self.style.wrap)
    }

    /// The colour an editor's text is drawn in: a disabled editor's is a
    /// disabled button's.
    pub(super) fn ink(&self, shown: crate::animation::Shown) -> Color {
        if self.enabled {
            self.resolved.foreground
        } else {
            shown.foreground
        }
    }

    /// Whether the node draws something that moves while it is on screen.
    pub(super) fn busy(&self) -> bool {
        matches!(&self.control, Control::Widget(widget) if widget.busy())
    }

    /// The hint of a text field, empty when it has none or the node is no text
    /// field.
    fn placeholder(&self) -> &str {
        match &self.control {
            Control::TextInput { placeholder, .. } => placeholder,
            _ => "",
        }
    }

    /// The value, range and step of a slider or of a range slider's thumb,
    /// with the range of the whole track it sits on.
    pub(super) fn slider(&self) -> Option<(NumericValue, (f64, f64))> {
        let Control::Widget(widget) = &self.control else {
            return None;
        };
        if self.kind != Kind::Slider {
            return None;
        }
        let numeric = widget.numeric()?;
        Some((
            numeric,
            widget.track_span().unwrap_or((numeric.min, numeric.max)),
        ))
    }

    /// The value and the whole track of a range slider's thumb.
    pub(super) fn range_thumb(&self) -> Option<(f64, (f64, f64))> {
        let Control::Widget(widget) = &self.control else {
            return None;
        };
        Some((widget.numeric()?.value, widget.track_span()?))
    }

    /// Whether a widget or button that opens something, such as a section
    /// header, has it open; `None` for one that opens nothing.
    pub(super) fn expanded(&self) -> Option<bool> {
        match &self.control {
            Control::Widget(widget) => widget.expanded(),
            Control::Button { expanded, .. } => *expanded,
            _ => None,
        }
    }

    /// Whether the node is a handle that is dragged with the pointer or the
    /// arrow keys: a widget that says so with `WidgetFlags::HANDLE`.
    pub(super) fn handle(&self) -> bool {
        self.kind == Kind::Widget
            && matches!(&self.control, Control::Widget(widget)
                if widget.flags().contains(crate::widget_kind::WidgetFlags::HANDLE))
    }

    /// Whether the popup the node owns is a panel of its own; see
    /// [`WidgetKind::free_popup`](crate::widget_kind::WidgetKind::free_popup).
    pub(super) fn free_popup(&self) -> bool {
        matches!(&self.control, Control::Widget(widget) if widget.free_popup())
    }

    /// Whether the node is the chosen one of a set, such as a selected
    /// radio button.
    pub(super) fn chosen(&self) -> bool {
        matches!(&self.control, Control::Widget(widget) if widget.selected() == Some(true))
    }

    /// Whether the node is a radio button of the set its parent holds: a
    /// `Kind::Widget` whose role is `Role::Radio`.
    pub(super) fn radio(&self) -> bool {
        self.kind == Kind::Widget
            && matches!(&self.control, Control::Widget(widget)
                if widget.role() == Some(Role::Radio))
    }

    /// Whether the node can hold focus: it is a widget a press lands on, its
    /// style has not opted out, and a scroll container scrolls. A container
    /// that only lays things out, or scrolls nothing, is not a place for
    /// focus to be, or for the keyboard to land on.
    pub(super) fn focusable(&self) -> bool {
        self.focus_kind()
            && self.style.focusable
            && (self.kind != Kind::Scroll
                || self.scroll.maximum > 0.0
                || self.scroll.maximum_x > 0.0)
    }

    /// Whether the kind of widget is one that a press lands on and that can
    /// hold focus, before its style or its scrolling is asked.
    pub(super) fn focus_kind(&self) -> bool {
        self.enabled
            && !self.hidden
            && !matches!(
                self.control,
                Control::Stepper
                    | Control::StripScroll { .. }
            )
            && !matches!(&self.control, Control::Widget(widget) if !widget.takes_focus())
            // Pointer-only helpers: a column sizer, whose keyboard path is its
            // header's menu, and drag sources or drop targets without a name.
            && !matches!(
                &self.control,
                Control::Sizer { .. }
            )
            && !matches!(
                &self.control,
                Control::DragSource { label, .. } | Control::DropTarget { label, .. }
                    if label.is_empty()
            )
            && (matches!(
                self.kind,
                Kind::Button
                    | Kind::Scroll
                    | Kind::TextInput
                    | Kind::Link
                    | Kind::Slider
                    | Kind::ComboBox
                    | Kind::MenuButton
                    | Kind::Choice
                    | Kind::Collection
                    | Kind::DragSource
                    | Kind::DropTarget
                    | Kind::TextArea
                    | Kind::RichEditor
            ) || matches!(&self.control, Control::Widget(widget) if widget.focus_stop())
                || matches!(self.control, Control::RichText { links: 1.., .. })
                || self.control.selectable_text()
                || self
                    .custom
                    .as_ref()
                    .is_some_and(|widget| widget.semantics.focusable))
    }

    /// Whether the node is a popover drawn only as its style says.
    pub(super) fn bare(&self) -> bool {
        matches!(self.control, Control::Popover { bare: true, .. })
    }

    /// Its box does not cut off what is inside it: `Style::unclipped` on a
    /// kind that does not scroll or float.
    pub(super) fn unclipped(&self) -> bool {
        self.style.unclipped
            && !matches!(
                self.kind,
                Kind::Scroll | Kind::Collection | Kind::TabList | Kind::Popup | Kind::Popover
            )
    }

    /// Text that is selected and copied but never edited.
    pub(super) fn read_only(&self) -> bool {
        self.control.selectable_text()
    }

    /// A text area, code editor or rich editor whose text cannot be changed.
    fn editor_read_only(&self) -> bool {
        matches!(
            self.control,
            Control::TextArea {
                read_only: true,
                ..
            } | Control::RichEditor {
                read_only: true,
                ..
            }
        )
    }

    /// A tab strip's scroll button while no tabs are hidden on its side: it
    /// is laid out but neither drawn nor reachable, and not reported.
    pub(super) fn parked(&self) -> bool {
        self.hidden
            || matches!(self.control, Control::StripScroll { .. })
                && (self.clip.width <= 0.0 || self.clip.height <= 0.0)
    }

    /// Whether a press can land on this node: anything focusable or
    /// activatable, a modal dialog's scrim, the pointer-only column sizer,
    /// and the window frame a view draws for itself.
    pub(super) fn takes_pointer(&self) -> bool {
        !self.hidden
            && (self.style.blocks_pointer
                // A press on the scrim holds the pointer through the frames
                // until its release dismisses the dialog.
                || matches!(self.control, Control::Dialog { modal: true, .. })
                // A view the application draws into, and listens to the
                // pointer: a press on it is its own, and holds the pointer
                // until it is released, wherever it goes.
                || self.enabled
                    && self
                        .custom
                        .as_ref()
                        .is_some_and(|widget| widget.hole.is_some() && widget.input.pointer)
                || self.focus_kind()
                || self.activatable()
                || (self.enabled
                    && matches!(
                        self.control,
                        Control::Sizer { .. }
                            | Control::TitleBar
                            | Control::ResizeGrip(_)
                            | Control::GridScrollbar { .. }
                    )))
    }

    /// Whether this is the title bar a view draws, or a button of it.
    pub(super) fn caption(&self) -> bool {
        matches!(
            self.control,
            Control::TitleBar
                | Control::MinimizeButton
                | Control::MaximizeButton
                | Control::CloseButton
        )
    }

    /// Whether this is an edge or corner of the window, to resize it by.
    pub(super) fn resize_grip(&self) -> bool {
        matches!(self.control, Control::ResizeGrip(_))
    }

    pub(super) fn activatable(&self) -> bool {
        self.enabled
            && (matches!(
                self.kind,
                Kind::Button
                    | Kind::Link
                    | Kind::ComboBox
                    | Kind::MenuButton
                    | Kind::Choice
                    | Kind::CollectionRow
                    | Kind::Tab
            ) || (self.kind == Kind::Widget
                && matches!(&self.control, Control::Widget(widget)
                    if widget.role().is_some_and(Role::is_pressed)))
                || self
                    .custom
                    .as_ref()
                    .is_some_and(|widget| widget.semantics.role.is_pressed()))
    }

    /// The room at the start of a menu row or a tab for an icon or a check
    /// mark.
    pub(super) fn lead(&self) -> f32 {
        self.control.lead() * self.zoom
    }

    pub(super) fn semantics(&self) -> Semantics {
        if let Some(widget) = &self.custom {
            let mut semantics = widget.semantics.clone();
            semantics.focusable = self.focusable();
            return semantics;
        }
        let mut semantics = self.named();
        // A control whose text is a symbol, or nothing at all, is announced
        // by its tooltip: that is what makes an icon button nameable, and
        // what the `Inaccessible` diagnostic already counts as a name.
        if !semantics.label.chars().any(char::is_alphanumeric)
            && let Some(tooltip) = self
                .tooltip
                .as_ref()
                .filter(|tooltip| !tooltip.text.trim().is_empty())
        {
            semantics.label.clone_from(&tooltip.text);
        }
        // A control in a form field with no name of its own is named by
        // the field's label, as a web form's `<label for>` names its input.
        if !semantics.label.chars().any(char::is_alphanumeric)
            && let Some(field) = self
                .field
                .as_ref()
                .filter(|field| field.label.chars().any(char::is_alphanumeric))
        {
            semantics.label.clone_from(&field.label);
        }
        semantics
    }

    /// The name a control carries itself, before a tooltip is considered.
    #[expect(clippy::too_many_lines, reason = "two tables, one arm per control")]
    fn named(&self) -> Semantics {
        Semantics {
            role: match &self.control {
                Control::Collection { kind, .. } => match kind {
                    crate::collection::CollectionKind::List => Role::ListBox,
                    crate::collection::CollectionKind::Tree => Role::Tree,
                    crate::collection::CollectionKind::Grid => Role::RowGroup,
                },
                Control::CollectionRow { kind, .. } => match kind {
                    crate::collection::CollectionKind::List => Role::Option,
                    crate::collection::CollectionKind::Tree => Role::TreeItem,
                    crate::collection::CollectionKind::Grid => Role::Row,
                },
                Control::Widget(widget) if widget.role().is_some() => {
                    widget.role().unwrap_or_default()
                }
                // Read out as plain text where `Group` is a generic container
                // that platforms leave out, name and all.
                Control::NamedGroup { .. } => Role::Label,
                Control::FocusScope { toolbar: true, .. } => Role::Toolbar,
                Control::StatusBar => Role::StatusBar,
                Control::Sizer { .. } => Role::Splitter,
                Control::TextInput { password: true, .. } => Role::PasswordInput,
                Control::Submenu { .. } => Role::MenuItem,
                Control::TextInput {
                    number: Some(_), ..
                } => Role::SpinButton,
                Control::Toast {
                    assertive: true, ..
                } => Role::Alert,
                Control::Toast { .. } => Role::Status,
                _ => match self.kind {
                    Kind::Label | Kind::RichText => Role::Label,
                    // An image without a name is decorative.
                    Kind::Image if !self.text.is_empty() => Role::Image,
                    Kind::Button => Role::Button,
                    Kind::Link => Role::Link,
                    Kind::Scroll => Role::ScrollView,
                    Kind::TextInput => Role::TextInput,
                    Kind::TextArea | Kind::RichEditor => Role::MultilineTextInput,
                    Kind::Slider => Role::Slider,
                    Kind::ComboBox => Role::ComboBox,
                    Kind::MenuButton => Role::MenuButton,
                    Kind::Dialog => Role::Dialog,
                    Kind::Popup => {
                        if matches!(self.control, Control::Popup { menu: true }) {
                            Role::Menu
                        } else {
                            Role::ListBox
                        }
                    }
                    Kind::Choice => {
                        if matches!(self.control, Control::Choice { menu: true, .. }) {
                            Role::MenuItem
                        } else {
                            Role::Option
                        }
                    }
                    _ => Role::Group,
                },
            },
            label: match &self.control {
                // A data grid carries the name; its rows would only repeat it.
                Control::Collection {
                    kind: crate::collection::CollectionKind::Grid,
                    ..
                } => String::new(),
                Control::TextInput { label, .. }
                | Control::RangeSlider { label }
                | Control::Combo { label, .. }
                | Control::Collection { label, .. }
                | Control::CollectionRow { label, .. }
                | Control::TextArea { label, .. }
                | Control::RichEditor { label, .. }
                | Control::ColorPicker { label } => label.clone(),
                Control::DragSource { label, .. } | Control::DropTarget { label, .. } => {
                    label.clone()
                }
                Control::Widget(widget) => widget
                    .label()
                    .map_or_else(|| self.text.clone(), ToOwned::to_owned),
                Control::Dialog { title, .. } => title.clone(),
                Control::Command { label, .. } | Control::Button { label, .. } => label.clone(),
                Control::Toast { label, .. } => label.clone(),
                Control::Sizer { label, .. } => label.clone(),
                Control::Reveal { name, .. } => name.clone(),
                Control::NamedGroup { label } => label.clone(),
                // The arrow after a menu button's text is drawn, not read:
                // the role already says a menu opens. A button that is only
                // the arrow keeps it, and is named by its tooltip.
                Control::Menu { .. } => {
                    let name = self.text.trim_end_matches('▾').trim_end();
                    if name.is_empty() { &self.text } else { name }.to_owned()
                }
                _ => self.text.clone(),
            },
            disabled: !self.enabled,
            focusable: self.focusable(),
            value: None,
            numeric: None,
            checked: None,
            selected: None,
            expanded: None,
            switch: self.kind == Kind::Widget
                && matches!(&self.control, Control::Widget(widget)
                    if widget.flags().contains(crate::widget_kind::WidgetFlags::SWITCH)),
            read_only: self.editor_read_only(),
            busy: self.busy(),
            placeholder: self.placeholder().to_owned(),
        }
    }
}

/// Whether two controls of `Kind::Widget` nodes hold the same type of
/// widget. Two that hold none are not told apart: nothing is gained by
/// replacing the node over a misuse.
fn same_widget(old: &Control, new: &Control) -> bool {
    match (old, new) {
        (Control::Widget(old), Control::Widget(new)) => {
            // The type of the widget, not of the box around it.
            let (old, new): (&dyn core::any::Any, &dyn core::any::Any) = (&**old, &**new);
            old.type_id() == new.type_id()
        }
        (Control::Widget(_), _) | (_, Control::Widget(_)) => false,
        _ => true,
    }
}

/// A node the caller knows is in the tree, to change: an id taken from the
/// tree in this frame, a parent of a live node, or the root. A missing node
/// there is a bug in the kernel, and the panic names the node and the caller.
#[inline]
#[track_caller]
pub(super) fn live_mut(
    nodes: &mut crate::collections::FastMap<NodeId, Node>,
    id: NodeId,
) -> &mut Node {
    match nodes.get_mut(&id) {
        Some(node) => node,
        None => missing(id),
    }
}

#[cold]
#[track_caller]
fn missing(id: NodeId) -> ! {
    panic!("node {id:?} is not in the tree; a kernel invariant is broken")
}
