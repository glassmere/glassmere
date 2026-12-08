//! The list models behind the inspector's virtual lists: the visible tree
//! rows, the events and the frames.

use crate::model::{InspectedNode, InspectorModel};
use crate::record::{EventRecord, FrameRecord};
use glassmere_core::{ItemId, ListModel, NodeId};
use std::collections::{HashMap, HashSet};

/// Visible tree rows over the captured nodes, honoring collapsed subtrees.
pub(super) struct Rows<'a> {
    model: &'a InspectorModel,
    collapsed: &'a HashSet<NodeId>,
    accessibility: bool,
    visible: Vec<usize>,
    position: HashMap<NodeId, usize>,
}

impl<'a> Rows<'a> {
    pub(super) fn new(
        model: &'a InspectorModel,
        collapsed: &'a HashSet<NodeId>,
        accessibility: bool,
    ) -> Self {
        let mut rows = Self {
            model,
            collapsed,
            accessibility,
            visible: Vec::new(),
            position: HashMap::new(),
        };
        rows.rebuild();
        rows
    }

    fn rebuild(&mut self) {
        self.visible.clear();
        self.position.clear();
        let mut shown = HashSet::new();
        for (index, node) in self.model.nodes().iter().enumerate() {
            let snapshot = &node.snapshot;
            let visible = match snapshot.parent {
                None => true,
                Some(parent) => shown.contains(&parent) && !self.collapsed.contains(&parent),
            };
            if visible {
                shown.insert(snapshot.id);
                self.position.insert(snapshot.id, self.visible.len());
                self.visible.push(index);
            }
        }
    }

    pub(super) fn node(&self, index: usize) -> &InspectedNode {
        &self.model.nodes()[self.visible[index]]
    }

    pub(super) fn text(&self, index: usize) -> String {
        let node = self.node(index);
        let snapshot = &node.snapshot;
        let details = &node.details;
        let mut text = match self.expanded(index) {
            Some(true) => "▾ ",
            Some(false) => "▸ ",
            None => "  ",
        }
        .to_owned();
        if self.accessibility {
            text.push_str(&format!(
                "{:?} \"{}\"",
                snapshot.semantics.role,
                truncate(&snapshot.semantics.label)
            ));
            if let Some(value) = &snapshot.value {
                text.push_str(&format!(" = \"{}\"", truncate(value)));
            }
            if let Some(checked) = snapshot.checked {
                text.push_str(if checked { " ☑" } else { " ☐" });
            }
            if snapshot.selected == Some(true) {
                text.push_str(" selected");
            }
            if let Some(expanded) = snapshot.expanded {
                text.push_str(if expanded { " expanded" } else { " collapsed" });
            }
            if snapshot.focused {
                text.push_str(" ● focus");
            }
            if snapshot.semantics.disabled {
                text.push_str(" disabled");
            }
        } else {
            text.push_str(&format!("{} · {}", details.key, details.kind));
            if !snapshot.semantics.label.is_empty() {
                text.push_str(&format!(" \"{}\"", truncate(&snapshot.semantics.label)));
            }
            if !details.changed.is_empty() {
                text.push_str(" ✎");
            }
            if details.painted {
                text.push_str(" ▮");
            }
        }
        text
    }
}

fn truncate(text: &str) -> String {
    let mut chars = text.chars();
    let short: String = chars.by_ref().take(40).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

impl ListModel for Rows<'_> {
    fn len(&self) -> usize {
        self.visible.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(self.node(index).snapshot.id.0)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.position.get(&NodeId(id.0)).copied()
    }
    fn label(&self, index: usize) -> String {
        self.text(index)
    }
    fn depth(&self, index: usize) -> usize {
        self.node(index).depth
    }
    fn expanded(&self, index: usize) -> Option<bool> {
        let snapshot = &self.node(index).snapshot;
        (!snapshot.children.is_empty()).then(|| !self.collapsed.contains(&snapshot.id))
    }
    fn parent(&self, id: ItemId) -> Option<ItemId> {
        self.model
            .node(NodeId(id.0))
            .and_then(|node| node.snapshot.parent)
            .map(|parent| ItemId(parent.0))
    }
}

pub(super) struct EventRows<'a>(pub(super) &'a [EventRecord]);

impl ListModel for EventRows<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(self.0[index].sequence)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        let first = self.0.first()?.sequence;
        id.0.checked_sub(first)
            .map(|offset| offset as usize)
            .filter(|offset| *offset < self.0.len())
    }
    fn label(&self, index: usize) -> String {
        self.0[index].description.clone()
    }
}

pub(super) struct FrameRows<'a>(pub(super) &'a [FrameRecord]);

impl ListModel for FrameRows<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(self.0[index].stats.frame)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        // Frames are recorded in order, but a window may skip numbers between
        // declarations, so search instead of assuming contiguity.
        self.0
            .binary_search_by_key(&id.0, |frame| frame.stats.frame)
            .ok()
    }
    fn label(&self, index: usize) -> String {
        self.0[index].summary()
    }
}
