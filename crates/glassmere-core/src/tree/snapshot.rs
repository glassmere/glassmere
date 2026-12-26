//! What the tree says about its nodes to tests, the inspector and
//! accessibility.

use super::*;
use alloc::format;
use alloc::vec::Vec;

impl Context {
    /// Parent-first snapshots for platform accessibility adapters and inspectors.
    pub fn snapshots(&self) -> Vec<NodeSnapshot> {
        let mut order = Vec::with_capacity(self.nodes.len());
        self.reported(self.root, &mut order);
        order.into_iter().filter_map(|id| self.node(id)).collect()
    }

    /// `order` without the nodes that are parked and without what is
    /// presentational.
    fn reported(&self, id: NodeId, result: &mut Vec<NodeId>) {
        let node = &self.nodes[&id];
        if !node.parked() {
            result.push(id);
        }
        for child in self.reported_children(node) {
            self.reported(child, result);
        }
    }

    /// The children of `node` as they are reported. A popover or popup
    /// anchored to a widget that is not reported takes its place.
    fn reported_children(&self, node: &Node) -> Vec<NodeId> {
        let mut children = Vec::with_capacity(node.children.len());
        for id in &node.children {
            if self.reports(node, *id) {
                children.push(*id);
            } else {
                self.popups_inside(*id, &mut children);
            }
        }
        children
    }

    fn popups_inside(&self, id: NodeId, result: &mut Vec<NodeId>) {
        for child in &self.nodes[&id].children {
            if matches!(self.nodes[child].kind, Kind::Popup | Kind::Popover) {
                result.push(*child);
            } else {
                self.popups_inside(*child, result);
            }
        }
    }

    /// The reported node that `node` is under: for a popover or popup, not
    /// the unreported widget it is anchored to.
    fn reported_parent(&self, node: &Node) -> Option<NodeId> {
        let mut parent = node.parent;
        if !matches!(node.kind, Kind::Popup | Kind::Popover) {
            return parent;
        }
        let mut up = node.parent;
        while let Some(id) = up {
            let ancestor = &self.nodes[&id];
            if ancestor.control.presents_content() {
                parent = Some(id);
            } else if parent == Some(id) && ancestor.control == Control::Presentational {
                parent = ancestor.parent;
            }
            if matches!(ancestor.kind, Kind::Popup | Kind::Popover) {
                break;
            }
            up = ancestor.parent;
        }
        parent
    }

    /// Whether `child` is reported under `parent`: all but a presentational
    /// label and what a button that holds content or a named group is made
    /// of. A popover or popup anchored to one is not part of it.
    fn reports(&self, parent: &Node, child: NodeId) -> bool {
        let child = &self.nodes[&child];
        child.control != Control::Presentational
            && (!parent.control.presents_content()
                || matches!(child.kind, Kind::Popup | Kind::Popover))
    }

    /// The snapshot of one node, or `None` if no node has that id, as for a
    /// removed one. Its children leave out the ones that are not reported, as
    /// [`Context::snapshots`] does, and what is presentational. Dock panel
    /// content that is parked, because its tab is not the selected one, is found
    /// here with no parent, though `snapshots` leaves it out.
    pub fn node(&self, id: NodeId) -> Option<NodeSnapshot> {
        self.nodes.get(&id).map(|node| NodeSnapshot {
            id,
            parent: self.reported_parent(node),
            children: self
                .reported_children(node)
                .into_iter()
                .filter(|child| !self.nodes[child].parked())
                .collect(),
            bounds: node.bounds,
            semantics: self.semantics_of(node),
            focused: self.focus.current == Some(id),
            clip: node.clip,
            scroll: matches!(node.kind, Kind::Scroll | Kind::Popup | Kind::Collection)
                .then(|| self.scroll_of(node)),
            value: value_of(node),
            checked: match node.control {
                Control::Widget(ref widget) => widget.checked(),
                Control::Choice { checked, .. } | Control::Command { checked, .. } => checked,
                _ => node
                    .custom
                    .as_ref()
                    .and_then(|widget| widget.semantics.checked),
            },
            selected: match node.control {
                Control::Widget(ref widget) => widget.selected(),
                Control::CollectionRow { selected, .. }
                | Control::Choice {
                    selected,
                    menu: false,
                    ..
                } => Some(selected),
                Control::Button { selected, .. } | Control::Command { selected, .. } => selected,
                _ => node
                    .custom
                    .as_ref()
                    .and_then(|widget| widget.semantics.selected),
            },
            numeric: match node.control {
                Control::TextInput { number, .. } => number,
                Control::Widget(ref widget) => widget.numeric(),
                Control::Sizer { size, min, max, .. } => Some(NumericValue {
                    value: f64::from(size),
                    min: f64::from(min),
                    max: f64::from(max),
                    step: 10.0,
                }),
                _ => node
                    .custom
                    .as_ref()
                    .and_then(|widget| widget.semantics.numeric),
            },
            live: match node.control {
                Control::Toast {
                    assertive: true, ..
                } => Some(Live::Assertive),
                Control::Toast { .. } => Some(Live::Polite),
                _ => None,
            },
            expanded: self.expanded_of(id, node),
            active_descendant: self.active_descendant_of(id, node),
            text_selection: node.editor.as_ref().map(|editor| editor.selection),
            is_popup: matches!(node.kind, Kind::Popup | Kind::Popover),
            modal: matches!(node.control, Control::Dialog { modal: true, .. }),
            // A form field's error or help says more about the value than
            // the tooltip does.
            description: node
                .field
                .as_ref()
                .and_then(|field| field.description())
                .map(alloc::borrow::ToOwned::to_owned)
                .or_else(|| node.tooltip.as_ref().map(|tooltip| tooltip.text.clone()))
                // Assistive technology reads a description; the platform
                // adapters do not pass a keyboard shortcut on yet.
                .or_else(|| hint_of(node)),
            shortcut: hint_of(node)
                .filter(|_| !matches!(node.control, Control::Choice { menu: false, .. })),
            invalid: node
                .field
                .as_ref()
                .is_some_and(|field| field.error.is_some()),
            required: node.field.as_ref().is_some_and(|field| field.required),
            labelled_by: self.labelled_by_of(node),
            orientation: match node.control {
                Control::Widget(ref widget) => widget.orientation(),
                Control::Sizer { .. } => Some(crate::Axis::Horizontal),
                _ => None,
            },
            drag: self.drag_of(id, node),
            collection: collection_of(node).or_else(|| self.item_place(id)),
        })
    }

    /// Where a row of a menu or drop-down list is among all of them,
    /// separators left out.
    fn item_place(&self, row: NodeId) -> Option<CollectionInfo> {
        let (owner, index) = self.row_place(row)?;
        let items = self.popup_items(owner)?;
        let count = |items: &[crate::MenuItem]| {
            let separators = items.iter().filter(|item| item.is_separator());
            items.len() - separators.count()
        };
        Some(CollectionInfo {
            index: count(items.get(..index)?),
            total: count(items),
            ..CollectionInfo::default()
        })
    }

    /// The `$label` of the form field that took the control, which is not the
    /// nearest one when the control is the second in a field inside that field.
    fn labelled_by_of(&self, node: &Node) -> Option<NodeId> {
        let name = &node.field.as_ref()?.label;
        if name.is_empty() {
            return None;
        }
        let key = WidgetKey::Named("$label".into());
        let mut ancestor = node.parent;
        while let Some(parent) = ancestor.and_then(|id| self.nodes.get(&id)) {
            if let Some(label) = parent.child_by_key(&self.nodes, &key)
                && self.nodes.get(label).is_some_and(|shown| {
                    shown.text.strip_suffix(" *").unwrap_or(&shown.text) == name
                        || shown.text == *name
                })
            {
                return Some(*label);
            }
            ancestor = parent.parent;
        }
        None
    }

    /// The node's semantics, with the label of a widget of the application's own
    /// translated from its role description.
    fn semantics_of(&self, node: &Node) -> Semantics {
        let mut semantics = node.semantics();
        let key = match node.control {
            Control::Widget(ref widget) => widget.role_description(),
            _ => None,
        };
        if let Some(key) = key {
            semantics.label = self.tr(key, &[]);
        }
        // A popup list or menu is named by what opens it, as a menu bar's
        // menu is named by its title.
        if node.kind == Kind::Popup
            && semantics.label.is_empty()
            && let Some(owner) = node.parent.and_then(|parent| self.nodes.get(&parent))
        {
            semantics.label = self.semantics_of(owner).label;
        }
        semantics
    }

    /// Whether the node is open, for what opens something.
    fn expanded_of(&self, id: NodeId, node: &Node) -> Option<bool> {
        if let Some(expanded) = node
            .custom
            .as_ref()
            .and_then(|widget| widget.semantics.expanded)
        {
            Some(expanded)
        } else if let Control::CollectionRow { expanded, .. } = node.control {
            expanded
        } else if let Some(open) = node.expanded() {
            Some(open)
        } else {
            let suggests = matches!(
                node.control,
                Control::TextInput {
                    suggestions: Some(_),
                    ..
                }
            );
            // An autocomplete list is open only while it has rows to show.
            let submenu = matches!(node.control, Control::Submenu { .. });
            (suggests || submenu || matches!(node.kind, Kind::ComboBox | Kind::MenuButton))
                .then_some(self.popup_of(id).is_some() && (!suggests || !node.children.is_empty()))
        }
    }

    /// The row that has the keyboard in the node's menu or collection.
    fn active_descendant_of(&self, id: NodeId, node: &Node) -> Option<NodeId> {
        // The row with the keyboard is in the innermost menu, and is
        // reported on the owner of the outermost, which has the focus.
        self.overlays
            .popup
            .filter(|_| {
                self.popup_levels()
                    .next()
                    .is_some_and(|outer| outer.owner == id)
                    && !node.free_popup()
            })
            .and_then(|popup| self.highlighted_row(popup))
            .or_else(|| self.widget_active_descendant(id))
            .or_else(|| self.palette_active_descendant(id))
            .or_else(|| {
                if let Control::Collection {
                    selected: Some(selected),
                    ..
                } = node.control
                {
                    node.children
                        .iter()
                        .find(|id| {
                            matches!(
                                self.nodes[*id].control,
                                Control::CollectionRow { item, .. } if item == selected
                            )
                        })
                        .copied()
                } else {
                    None
                }
            })
    }

    /// What the node says about a drag: that it starts one, or that it takes one.
    fn drag_of(&self, id: NodeId, node: &Node) -> Option<crate::DragInfo> {
        match node.control {
            Control::DragSource { .. } => Some(crate::DragInfo {
                source: node.enabled,
                can_drop: false,
                dragging: self
                    .pointer
                    .drag
                    .as_ref()
                    .is_some_and(|drag| drag.source == id && drag.active),
            }),
            Control::DropTarget { accepts, .. } => Some(crate::DragInfo {
                source: false,
                can_drop: node.enabled
                    && self
                        .pointer
                        .drag
                        .as_ref()
                        .is_some_and(|drag| drag.active && drag.payload.kind() == accepts),
                dragging: false,
            }),
            _ => None,
        }
    }

    /// Key, kind, style and change facts for inspectors and test harnesses.
    pub fn details(&self, id: NodeId) -> Option<NodeDetails> {
        self.nodes.get(&id).map(|node| NodeDetails {
            key: node.key.describe(),
            explicit: matches!(node.key, WidgetKey::Named(_)),
            kind: match &node.control {
                Control::Widget(widget) if node.kind == Kind::Widget => widget.name().to_owned(),
                _ => format!("{:?}", node.kind),
            },
            text: node.text.clone(),
            style: node.style.clone(),
            resolved: node.resolved.clone(),
            changed: if node.changed_frame == self.frame {
                node.changed
            } else {
                Dirty::empty()
            },
            painted: node.painted_frame == self.frame,
        })
    }

    /// Find explicit keys relative to the root, e.g. &["main", "save"].
    pub fn find(&self, path: &[&str]) -> Option<NodeId> {
        let mut id = self.root;
        for key in path {
            id = *self.nodes[&id].child_by_key(&self.nodes, &WidgetKey::Named((*key).into()))?;
        }
        Some(id)
    }
}

/// What a node holds, as assistive technology reads it.
fn value_of(node: &Node) -> Option<String> {
    match &node.control {
        // What the field shows, so a draft typed since the last
        // declaration is read as it is typed.
        // A password is read as its bullets.
        Control::TextInput { value, .. } => Some(node.editor.as_ref().map_or_else(
            || value.clone(),
            |editor| {
                if editor.masked {
                    editor.shown()
                } else {
                    editor.text.clone()
                }
            },
        )),
        // Assistive technology reads the caret's line.
        Control::TextArea {
            lines,
            first_line,
            primary,
            ..
        } => primary
            .0
            .checked_sub(*first_line)
            .and_then(|index| lines.get(index))
            .map(|line| line.text.clone()),
        Control::RichEditor { blocks, cursor, .. } => {
            blocks.get(cursor.block).map(|block| block.text.clone())
        }
        Control::Combo {
            items, selected, ..
        } => items.get(*selected).map(|item| item.label.clone()),
        Control::Widget(widget) => widget.value(),
        // A widget of the application's own says what it holds.
        _ => node
            .custom
            .as_ref()
            .and_then(|widget| widget.semantics.value.clone()),
    }
}

/// What is written beside a node's name: the hint of a menu, list or palette
/// row, or the shortcut of a command button.
fn hint_of(node: &Node) -> Option<String> {
    match &node.control {
        Control::Choice { hint, .. } | Control::Hint(hint) => {
            Some(hint.clone()).filter(|hint| !hint.is_empty())
        }
        Control::Command { shortcut, .. } => shortcut.as_ref().map(crate::Shortcut::describe),
        _ => None,
    }
}

/// The node's place among the items of a collection.
fn collection_of(node: &Node) -> Option<CollectionInfo> {
    match node.control {
        Control::Collection { count, .. } => Some(CollectionInfo {
            item: None,
            index: 0,
            total: count,
            level: 0,
            column: None,
            columns: None,
            sort: None,
        }),
        Control::CollectionRow {
            item,
            index,
            total,
            depth,
            ..
        } => Some(CollectionInfo {
            item: Some(item),
            index,
            total,
            level: depth + 1,
            column: None,
            columns: None,
            sort: None,
        }),
        Control::Widget(ref widget) => widget.collection_info(),
        _ => None,
    }
}
