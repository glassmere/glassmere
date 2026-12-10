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

    /// An empty element vector, reusing one from an earlier frame when
    /// there is one.
    pub(crate) fn take_spare(&self) -> Vec<Element> {
        self.declaration
            .spare
            .borrow_mut()
            .pop()
            .unwrap_or_default()
    }

    /// Keeps an emptied vector for the next declaration. The cap is well
    /// above any real declaration's depth and breadth, so this holds on to
    /// nothing that matters.
    pub(crate) fn give_spare(&self, mut vector: Vec<Element>) {
        const KEEP: usize = 512;
        let mut spare = self.declaration.spare.borrow_mut();
        if spare.len() < KEEP && vector.capacity() > 0 {
            vector.clear();
            spare.push(vector);
        }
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
