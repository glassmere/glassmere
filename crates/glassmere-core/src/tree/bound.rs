//! Labels that follow a text source: a change to the source reaches the
//! node without the view running.

use super::*;

/// An element declared with a text source: its sequence number, the source
/// and the version of it the declared text was read at.
pub(super) type DeclaredBound = (u32, Rc<dyn crate::TextSource>, u64);

/// A label's text source: shown again when its version moves, whether or
/// not the view ran.
pub(super) struct Bound {
    source: Rc<dyn crate::TextSource>,
    seen: u64,
}

impl Declaration {
    /// Where in its parent element `seq` was declared to be, if it was
    /// declared with its place: see `Ui::place`. A place is counted from the
    /// left, so one that is laid out from the right has none: a style
    /// anywhere above it can turn it, which whoever declared it cannot see.
    #[inline]
    pub(super) fn place_of(&mut self, seq: u32, direction: crate::Direction) -> Option<Rect> {
        let place = self.placed.get_mut().get(seq as usize).copied().flatten();
        place.filter(|_| direction == crate::Direction::Ltr)
    }

    /// Whether a child of `parent` began or stopped being placed, which is
    /// then forgotten.
    #[inline]
    pub(super) fn replaced_under(&mut self, parent: NodeId) -> bool {
        let mut replaced = false;
        while self.replaced.last() == Some(&parent) {
            self.replaced.pop();
            replaced = true;
        }
        replaced
    }

    /// Gives `node`, declared as element `seq`, the text source it was
    /// declared with, or takes the one it had if it was declared without.
    /// Only a declaration does this.
    #[inline]
    pub(super) fn attach_bound(&mut self, id: NodeId, node: &mut Node, seq: u32) {
        let declared = {
            let bound = self.bound_new.borrow();
            if bound.is_empty() || seq == 0 {
                None
            } else {
                // Declared in order, so the sequence numbers only rise.
                bound
                    .binary_search_by_key(&seq, |(seq, ..)| *seq)
                    .ok()
                    .map(|at| (bound[at].1.clone(), bound[at].2))
            }
        };
        match declared {
            Some((source, seen)) => {
                if node.bound.is_none() {
                    self.bound_nodes.push(id);
                }
                node.bound = Some(Box::new(Bound { source, seen }));
            }
            // A stale entry in `bound_nodes` is dropped by the next refresh.
            None => node.bound = None,
        }
    }
}

impl Context {
    /// Shows the text of every label whose source has moved since it was
    /// shown. Runs after a declaration and on a frame without one, so a
    /// change made by `update` is on screen whether or not the view ran.
    pub(super) fn refresh_bound(&mut self, measurer: &mut impl TextMeasurer) {
        if self.declaration.bound_nodes.is_empty() {
            return;
        }
        let mut nodes = core::mem::take(&mut self.declaration.bound_nodes);
        nodes.retain(|id| self.refresh_bound_node(*id, measurer));
        // A node that was bound during the refresh cannot happen, but keep
        // whatever was pushed in case it does.
        nodes.append(&mut self.declaration.bound_nodes);
        self.declaration.bound_nodes = nodes;
    }

    /// Whether the source of any label has moved since it was shown.
    pub(super) fn bound_moved(&self) -> bool {
        let mut nodes = self.declaration.bound_nodes.iter();
        nodes.any(|id| {
            let bound = self.nodes.get(id).and_then(|node| node.bound.as_ref());
            bound.is_some_and(|bound| bound.source.version() != bound.seen)
        })
    }

    /// Returns whether the node still follows a source.
    fn refresh_bound_node(&mut self, id: NodeId, measurer: &mut impl TextMeasurer) -> bool {
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        let Some(bound) = node.bound.as_mut() else {
            return false;
        };
        let version = bound.source.version();
        if version == bound.seen {
            return true;
        }
        bound.seen = version;
        let text = bound.source.text();
        if node.text == text {
            return true;
        }
        if node.update_one_line(&text) {
            // The lines to cut are found again, and one line is held to its
            // box, which several are not.
            self.census.preparing.valid = false;
            if !node.placed {
                let style = layout_style(
                    &node.style,
                    node.kind,
                    node.kind.text_leaf(&node.control) && node.one_line,
                    node.control.holds_content(),
                    node.resolved.direction,
                );
                self.layout
                    .set_style(node.layout_id, style)
                    .expect(TAFFY_NODE);
                self.pending |= Dirty::LAYOUT;
            }
        }
        node.text = text;
        self.census.ellipses_due = true;
        let text_style = node.text_style();
        let measured = Measurement::text(&node.text, text_style, measurer);
        // `changed_frame` is a declaration's record of what it changed, and
        // what is prepared from it is for kinds this never binds, so it is
        // left alone; `pending` is what makes layout, paint and the
        // accessibility tree follow.
        let layout_id = node.layout_id;
        self.stats.text_measures += 1;
        if self.layout.get_node_context(layout_id) != Some(&measured) {
            self.layout
                .set_node_context(layout_id, Some(measured))
                .expect(TAFFY_NODE);
            self.pending |= Dirty::LAYOUT;
            self.diagnostic.layout_cause.get_or_insert(id);
        }
        self.pending |= Dirty::TEXT | Dirty::PAINT | Dirty::ACCESSIBILITY;
        self.invalidate_paint(id);
        true
    }
}
