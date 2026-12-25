//! Semantic actions: what assistive technology and tests ask a node to do.

use super::*;

impl Context {
    /// Asks `target` to do `action`, the way assistive technology or a test
    /// would. Returns whether the node took it: `false` for a node that is
    /// gone, not attached to the tree or beneath a modal dialog (where only the
    /// window buttons of a title bar can be activated), a disabled one (which
    /// still scrolls, as it does with the wheel), an action the node has no
    /// meaning for, or one that changes nothing, such as scrolling past the
    /// end. What the action does is what the matching pointer or keyboard
    /// input does: `Activate` on a button queues its click, for example, so
    /// the widget's message is sent in the next batch.
    pub fn action(&mut self, target: NodeId, action: Action) -> bool {
        // Parked content is not there to act on, whatever the host was told,
        // and neither is what a modal dialog covers. It leaves the caption
        // buttons to be pressed, but keeps the focus.
        let pressed = |id| matches!(action, Action::Activate) && self.nodes[&id].caption();
        if !self.attached(target) || self.under_dialog(target) && !pressed(target) {
            return false;
        }
        let focus = matches!(action, Action::Focus);
        let queued = self.dispatch.queued.len();
        self.take_plain_scroll();
        let handled = self.handle_action(target, action);
        self.note_focus();
        // Focus only repaints unless the view observed it, or it scrolled what
        // the view reads, such as a list, whose rows go by the offset.
        let scrolled = self.redeclare.wheel_moved_plain || self.redeclare.wheel_moved_other;
        if handled && (!focus || scrolled && !self.take_plain_scroll()) {
            self.note_handled(queued);
        }
        handled
    }

    pub(super) fn handle_action(&mut self, target: NodeId, action: Action) -> bool {
        if let Some(handled) = self.drag_action(target, &action) {
            return handled;
        }
        if let Some(handled) = self.collection_action(target, &action) {
            return handled;
        }
        if let Some(handled) = self.control_action(target, &action) {
            return handled;
        }
        let Some(node) = self.nodes.get(&target) else {
            return false;
        };
        match action {
            Action::Focus if node.focusable() => {
                if let Some(old) = self.focus.current {
                    self.invalidate_paint(old);
                }
                self.focus.current = Some(target);
                self.invalidate_paint(target);
                self.input.keyboard_pressed = None;
                self.scroll_into_view(target);
                self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
                true
            }
            Action::Activate if node.activatable() => self.activate(target),
            Action::ScrollBy(delta) => self.set_scroll(target, node.scroll.offset + delta),
            Action::ScrollTo(offset) => self.set_scroll(target, offset),
            Action::ScrollByX(delta) => self.scroll_x_by(target, delta),
            Action::ScrollToX(offset) => self.set_scroll_x(target, offset),
            Action::ScrollIntoView => self.scroll_into_view(target),
            _ => false,
        }
    }
}
