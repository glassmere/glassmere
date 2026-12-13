//! What a declaration asks of the `Context` while a view runs: spare
//! vectors, element counts, what the view observed, and the child a parent
//! declares next.

use super::*;

impl Context {
    /// The state hash a memoized container was declared from.
    pub(crate) fn memo_hash(&self, id: NodeId) -> Option<u64> {
        match self.nodes.get(&id)?.control {
            Control::Memo(hash) => Some(hash),
            _ => None,
        }
    }

    /// Whether anything in the subtree has input waiting to be applied. Kept
    /// as a set of ancestors so that asking is a lookup, not a walk.
    pub(crate) fn awaits_declaration(&self, id: NodeId) -> bool {
        self.declaration.awaiting.contains(&id)
    }

    /// An empty vector for the children of `parent`: the one its children
    /// were last declared in, when it has been declared before.
    pub(crate) fn take_spare(&self, parent: Option<NodeId>) -> Vec<Element> {
        parent
            .and_then(|id| self.nodes.get(&id))
            .map(|node| node.spare.take())
            .unwrap_or_default()
    }

    /// Keeps the emptied vector the children of `parent` were declared in
    /// for its next declaration, which then allocates none. One with room
    /// for more than four times what it held is let go: a container that
    /// was once far larger does not keep that room, and one that fills its
    /// own vector never has that much to spare.
    pub(crate) fn give_spare(&self, parent: NodeId, mut vector: Vec<Element>) {
        if vector.capacity() > 0
            && vector.capacity() <= 4 * vector.len()
            && let Some(node) = self.nodes.get(&parent)
        {
            vector.clear();
            node.spare.set(vector);
        }
    }

    /// The children of `parent`, copied because reconciling one needs the
    /// tree mutably: into a list from an earlier frame when there is one,
    /// which `give_ids` takes back. A node with no children takes none.
    pub(super) fn copy_children(&mut self, parent: NodeId) -> Vec<NodeId> {
        let children = &self.nodes[&parent].children;
        let mut copy = if children.is_empty() {
            Vec::new()
        } else {
            self.declaration.id_spare.pop().unwrap_or_default()
        };
        copy.extend_from_slice(children);
        copy
    }

    /// Keeps an emptied list for the next copy. The caps are well above a
    /// real tree's depth and breadth, so a one-off container with a great
    /// many children does not leave its room behind.
    pub(super) fn give_ids(&mut self, mut ids: Vec<NodeId>) {
        const KEEP: usize = 256;
        const LARGEST: usize = 4096;
        if ids.capacity() > 0 && ids.capacity() <= LARGEST && self.declaration.id_spare.len() < KEEP
        {
            ids.clear();
            self.declaration.id_spare.push(ids);
        }
    }

    /// The emptied table of a scope of many siblings, for the next one.
    pub(crate) fn take_key_index(&self) -> Option<crate::ui::KeyIndex> {
        self.declaration.key_spare.borrow_mut().pop()
    }

    /// Keeps the table a scope that is over told its siblings apart with,
    /// when it had one, for another. The caps are those of `give_ids`, for
    /// the same reason; scopes that are open at once are few.
    pub(crate) fn give_keys(&self, keys: crate::ui::Keys) {
        const KEEP: usize = 16;
        const LARGEST: usize = 4096;
        if let Some(mut index) = keys.into_index()
            && index.1.capacity() <= LARGEST
        {
            let mut spare = self.declaration.key_spare.borrow_mut();
            if spare.len() < KEEP {
                index.1.clear();
                spare.push(index);
            }
        }
    }

    /// A font family a style named, kept for the host to check once the
    /// declaration is over.
    pub(crate) fn note_family(&self, name: &str) {
        let mut families = self.declaration.families.borrow_mut();
        if !families.contains(name) {
            families.insert(name.to_owned());
        }
    }

    /// One more element, with the bytes its key and text carry.
    /// Returns which element of the declaration it is, from 1.
    pub(crate) fn count_element(&self, bytes: usize) -> u32 {
        let count = self.declaration.declared.get() + 1;
        self.declaration.declared.set(count);
        self.declaration
            .declared_bytes
            .set(self.declaration.declared_bytes.get() + bytes);
        count as u32
    }

    /// The view read this node's hover or focus.
    pub(crate) fn observe_node(&self, id: NodeId) {
        if let Some(node) = self.nodes.get(&id) {
            node.observing.set(true);
        }
    }

    /// The view read the offset of a scroll area to decide what to declare.
    pub(crate) fn note_scroll_read(&self) {
        self.redeclare.reading_scroll.set(true);
    }

    /// The view read the hover or focus of an element whose node does not
    /// exist yet; it is observed from the moment it is created.
    pub(crate) fn observe_element(&self, seq: u32) {
        self.declaration.observed_new.borrow_mut().push(seq);
    }

    /// The element just declared follows `source`, which was at `version`
    /// when its text was read.
    pub(crate) fn bind_element(&self, seq: u32, source: Rc<dyn crate::TextSource>, version: u64) {
        self.declaration
            .bound_new
            .borrow_mut()
            .push((seq, source, version));
    }

    pub(crate) fn count_skipped(&self) {
        self.declaration
            .skipped
            .set(self.declaration.skipped.get() + 1);
    }

    /// The node under `parent` that `key` names, whatever its kind.
    #[inline(always)]
    fn child_by_key(&self, parent: Option<NodeId>, key: &WidgetKey) -> Option<NodeId> {
        Some(match key {
            // A panel's content is wherever the dock last put it.
            WidgetKey::Panel(panel) => *self
                .declaration
                .panels
                .get(&self.declaration.dock.get()?)?
                .get(panel)?,
            _ => *self.nodes.get(&parent?)?.children_by_key.get(key)?,
        })
    }

    pub(crate) fn child(
        &self,
        parent: Option<NodeId>,
        key: &WidgetKey,
        kind: Kind,
    ) -> Option<NodeId> {
        self.child_by_key(parent, key)
            .filter(|id| self.nodes[id].kind == kind)
    }

    /// The node that declaring `element` again would keep: [`Context::child`]
    /// for its key and kind, and for a `Kind::Widget` one that holds the same
    /// type of widget.
    pub(crate) fn child_of(&self, parent: Option<NodeId>, element: &Element) -> Option<NodeId> {
        self.child_by_key(parent, &element.key)
            .filter(|id| self.nodes[id].matches(element))
    }

    /// Declares the panels of `dock` to be the ones `child` finds, until
    /// [`Context::leave_dock`] is given what this returns.
    pub(crate) fn enter_dock(&self, dock: Option<NodeId>) -> Option<NodeId> {
        self.declaration.dock.replace(dock)
    }

    pub(crate) fn leave_dock(&self, outer: Option<NodeId>) {
        self.declaration.dock.set(outer);
    }
}
