//! What a declaration asks of the `Context` while a view runs: spare
//! vectors, element counts, what the view observed, and the child a parent
//! declares next.

use super::*;

impl super::Declaration {
    /// The children of a node, copied because reconciling one needs the
    /// tree mutably: into a list from an earlier frame when there is one,
    /// which `give_ids` takes back. A node with no children takes none.
    #[inline]
    pub(super) fn copy_ids(&mut self, children: &[NodeId]) -> Vec<NodeId> {
        if children.is_empty() {
            return Vec::new();
        }
        let mut copy = self.id_spare.pop().unwrap_or_default();
        copy.extend_from_slice(children);
        copy
    }

    /// Takes out of the control a node is about to let go of what a
    /// declaration can fill in again: the strings of a text field and the
    /// box of a check box, neither of which holds anything of the
    /// application's. The rest stays for the node to drop. A value with room
    /// for more than four times what it holds was written into the string of
    /// another, far longer field, and is let go, so that no field keeps that
    /// room. So is a long one, which the tree would otherwise hold twice
    /// until the next declaration.
    #[inline]
    pub(super) fn recycle(&mut self, old: &mut Control) {
        const LONGEST: usize = 4096;
        match old {
            Control::TextInput {
                value, placeholder, ..
            } => {
                let mut value = core::mem::take(value);
                if value.capacity() > LONGEST.min(4 * value.len().max(16)) {
                    value = String::new();
                }
                let spare = self.text_spare.get_mut();
                spare.push_back((value, core::mem::take(placeholder)));
            }
            Control::Widget(widget) if crate::widgets::checkbox::recycles(&**widget) => {
                if let Control::Widget(widget) = core::mem::take(old) {
                    self.check_spare.get_mut().push(widget);
                }
            }
            _ => {}
        }
    }

    /// Lets go of what the view did not take: it declared fewer text fields
    /// or check boxes, or created fewer containers, than the reconcile before
    /// it replaced.
    pub(super) fn drop_spares(&mut self) {
        self.vector_spare.get_mut().clear();
        self.text_spare.get_mut().clear();
        self.check_spare.get_mut().clear();
        self.name_spare.get_mut().clear();
        self.names_wanted = self.names_taken.take();
    }

    /// Keeps the name of a key that is let go of, emptied, for `Context::name`,
    /// while the declaration took more than are kept. A long one is the
    /// application's and is not kept.
    #[inline]
    pub(super) fn keep_name(&self, key: &mut WidgetKey) {
        const LONGEST: usize = 64;
        if self.names_wanted > 0
            && let WidgetKey::Named(name) = key
            && name.capacity() > 0
            && name.capacity() <= LONGEST
        {
            let mut spare = self.name_spare.borrow_mut();
            if spare.len() < self.names_wanted {
                let mut name = core::mem::take(name);
                name.clear();
                spare.push(name);
            }
        }
    }
}

impl Context {
    /// The state hash a memoized container was declared from.
    pub(crate) fn memo_hash(&self, id: NodeId) -> Option<u64> {
        match self.nodes.get(&id)?.control {
            Control::Memo(hash) => Some(hash),
            _ => None,
        }
    }

    /// How many times everything was repainted for a new theme or language.
    pub(crate) fn looks(&self) -> u64 {
        self.redeclare.looks
    }

    /// What the host can change under a view, which no `Ui::memo` state
    /// names: the theme and language, and what it says about the window.
    pub(crate) fn hash_surroundings(&self, hasher: &mut impl core::hash::Hasher) {
        use core::hash::Hash;
        self.redeclare.looks.hash(hasher);
        let window = &self.window;
        window.window_info.maximized.hash(hasher);
        window.window_info.focused.hash(hasher);
        window.window_title.hash(hasher);
        window.zoom.to_bits().hash(hasher);
        matches!(self.config.direction, crate::Direction::Rtl).hash(hasher);
        #[cfg(feature = "std")]
        self.files.opened_files.hash(hasher);
    }

    /// The hash the row `id` was last declared with, or zero.
    pub(crate) fn row_hash(&self, id: NodeId) -> u64 {
        self.declaration.row_hashes.get(&id).copied().unwrap_or(0)
    }

    /// The row just declared as element `seq` read what `hash` covers.
    pub(crate) fn note_row(&self, seq: u32, hash: u64) {
        self.declaration.rows_new.borrow_mut().push((seq, hash));
    }

    /// The collection just declared as element `seq`, which has no node yet,
    /// scrolled to `target`.
    pub(crate) fn note_reveal(&self, seq: u32, target: RevealTarget) {
        self.declaration
            .reveals_new
            .borrow_mut()
            .push((seq, target));
    }

    /// Whether anything in the subtree has input waiting to be applied. Kept
    /// as a set of ancestors so that asking is a lookup, not a walk.
    pub(crate) fn awaits_declaration(&self, id: NodeId) -> bool {
        self.declaration.awaiting.contains(&id)
    }

    /// An empty vector for the children of `parent`: the one its children
    /// were last declared in, when it has been declared before, else one a
    /// node that was removed left.
    pub(crate) fn take_spare(&self, parent: Option<NodeId>) -> Vec<Element> {
        match parent.and_then(|id| self.nodes.get(&id)) {
            Some(node) => node.spare.take(),
            None => self
                .declaration
                .vector_spare
                .borrow_mut()
                .pop_front()
                .unwrap_or_default(),
        }
    }

    /// Keeps the vector of a node that is being removed, which `give_spare`
    /// already let go of if it had room for over four times what it held,
    /// for a node that is created. The caps are those of the vectors a
    /// row of a table or a node of a tree has, not of a list's, and a
    /// declaration lets go of what it did not take.
    pub(super) fn keep_spare(&mut self, vector: Vec<Element>) {
        const KEEP: usize = 512;
        const LARGEST: usize = 64;
        let spare = self.declaration.vector_spare.get_mut();
        if vector.capacity() > 0 && vector.capacity() <= LARGEST && spare.len() < KEEP {
            spare.push_back(vector);
        }
    }

    /// Keeps the emptied vector the children of `parent` were declared in
    /// for its next declaration, which then allocates none. One with room
    /// for more than four times what it held is let go: a container that
    /// was once far larger does not keep that room, and one that fills its
    /// own vector never has that much to spare.
    pub(crate) fn give_spare(&self, parent: NodeId, mut vector: Vec<Element>) {
        // A node that was declared again kept its own key, not its element's.
        if !vector.is_empty() && self.declaration.names_wanted > 0 {
            for element in &mut vector {
                self.declaration.keep_name(&mut element.key);
            }
        }
        if vector.capacity() > 0
            && vector.capacity() <= 4 * vector.len()
            && let Some(node) = self.nodes.get(&parent)
        {
            vector.clear();
            node.spare.set(vector);
        }
    }

    /// Keeps an emptied list for the next copy. The caps are well above a
    /// real tree's depth and breadth, so a one-off container with a great
    /// many children does not leave its room behind.
    #[inline]
    pub(super) fn give_ids(&mut self, mut ids: Vec<NodeId>) {
        const KEEP: usize = 256;
        const LARGEST: usize = 4096;
        if ids.capacity() > 0 && ids.capacity() <= LARGEST && self.declaration.id_spare.len() < KEEP
        {
            ids.clear();
            self.declaration.id_spare.push(ids);
        }
    }

    /// The strings the text field declared now writes its value and its
    /// placeholder into: those of the field that was reconciled in its place
    /// last time, which is the same field while the view declares the same
    /// ones, and so has the room. Empty ones when none are left.
    pub(crate) fn take_texts(&self) -> (String, String) {
        self.declaration
            .text_spare
            .borrow_mut()
            .pop_front()
            .unwrap_or_default()
    }

    /// `name` as a string, written into one a key that was let go of had
    /// when there is one: a table that shows other rows each frame names
    /// hundreds of cells, and allocates for none of the names.
    pub(crate) fn name(&self, name: &str) -> String {
        let mut spare = self.spare_name();
        spare.push_str(name);
        spare
    }

    /// As `name`, of what `name` writes.
    #[expect(
        clippy::let_underscore_must_use,
        reason = "writing to a String cannot fail"
    )]
    pub(crate) fn name_of(&self, name: core::fmt::Arguments<'_>) -> String {
        let mut spare = self.spare_name();
        let _ = core::fmt::Write::write_fmt(&mut spare, name);
        spare
    }

    fn spare_name(&self) -> String {
        let taken = &self.declaration.names_taken;
        taken.set(taken.get() + 1);
        self.declaration
            .name_spare
            .borrow_mut()
            .pop()
            .unwrap_or_default()
    }

    /// The box a check box was last declared in, to hold the next one.
    pub(crate) fn take_check(&self) -> Option<Box<dyn crate::widget_kind::WidgetKind>> {
        self.declaration.check_spare.borrow_mut().pop()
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

    /// The number for the text style a child of the root inherits, which
    /// `Style::inherited_text` makes the others from: the window's direction.
    pub(crate) fn inherited_at_root(&self) -> u64 {
        u64::from(self.config.direction == crate::Direction::Rtl)
    }

    /// Whether a widget says where its parts are, as `Ui::place` lets it:
    /// always, but where a test has the layout place every node.
    pub(crate) fn placing(&self) -> bool {
        #[cfg(test)]
        let every_node = self.paint.reference_layout;
        #[cfg(not(test))]
        let every_node = false;
        !every_node
    }

    /// Element `seq` of the declaration is at `rect` in its parent.
    pub(crate) fn place_element(&self, seq: u32, rect: Rect) {
        let mut placed = self.declaration.placed.borrow_mut();
        let at = seq as usize;
        if placed.len() <= at {
            placed.resize(at + 1, None);
        }
        placed[at] = Some(rect);
    }

    /// The view read this node's hover or focus.
    pub(crate) fn observe_node(&self, id: NodeId) {
        if let Some(node) = self.nodes.get(&id) {
            node.observing.set(true);
        }
    }

    /// Whether the pointer was inside this watched node at the last look.
    pub(crate) fn pointer_was_inside(&self, id: NodeId) -> bool {
        self.watch.inside.contains(&id)
    }

    /// Whether the node has the keyboard, or something inside it does.
    pub(crate) fn focus_was_inside(&self, id: NodeId) -> bool {
        self.focus
            .current
            .is_some_and(|focused| self.within(focused, id))
    }

    /// The view read the modality of the last input.
    pub(crate) fn read_modality(&self) -> bool {
        self.redeclare.reading_modality.set(true);
        self.focus.keyboard_modality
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
            _ => *self.nodes.get(&parent?)?.child_by_key(&self.nodes, key)?,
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
    /// type of widget. `place` is where among its siblings the element is
    /// declared: a child is nearly always where it was last time, and there
    /// its key is compared and not hashed, and the parent needs no table of
    /// its children's keys. A panel is where its dock put it, not where it
    /// is declared.
    pub(crate) fn child_of(
        &self,
        parent: Option<NodeId>,
        element: &Element,
        place: usize,
    ) -> Option<NodeId> {
        let in_place = parent
            .filter(|_| !matches!(element.key, WidgetKey::Panel(_)))
            .and_then(|parent| self.nodes.get(&parent)?.children.get(place))
            .filter(|id| {
                self.nodes
                    .get(*id)
                    .is_some_and(|node| node.key == element.key)
            });
        match in_place {
            Some(id) => Some(*id),
            None => self.child_by_key(parent, &element.key),
        }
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
