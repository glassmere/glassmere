//! Keyboard focus: Tab order, focus scopes and what they remember, arrow-key
//! navigation inside a scope, keeping focus within a modal dialog, and
//! Escape dismissing a dialog or popover.

use super::scrolling::is_grid;
use super::*;
use alloc::vec;
use alloc::vec::Vec;

/// How far apart two rectangles are along one axis, negative by as much as
/// they overlap.
fn gap(a: Rect, b: Rect, vertical: bool) -> f32 {
    if vertical {
        (b.y - (a.y + a.height)).max(a.y - (b.y + b.height))
    } else {
        (b.x - (a.x + a.width)).max(a.x - (b.x + b.width))
    }
}

/// Whether neither of two rectangles is past the other along the axis, as
/// widgets of one row are not above or below each other. Those that only
/// touch may overlap by a rounding error.
fn beside(a: Rect, b: Rect, vertical: bool) -> bool {
    gap(a, b, vertical) < -0.5
}

impl Context {
    pub(crate) fn within(&self, id: NodeId, ancestor: NodeId) -> bool {
        let mut next = Some(id);
        while let Some(current) = next {
            if current == ancestor {
                return true;
            }
            next = self.nodes.get(&current).and_then(|node| node.parent);
        }
        false
    }

    /// Whether `id` is in the tree, as opposed to removed or parked: dock
    /// panel content whose tab is not selected keeps its nodes, which nothing
    /// may focus, press or run a command of.
    pub(super) fn attached(&self, id: NodeId) -> bool {
        self.within(id, self.root)
    }

    /// Scope ancestors of `id`, innermost first.
    fn scopes_of(&self, id: NodeId) -> Vec<NodeId> {
        let mut scopes = Vec::new();
        let mut next = self.nodes.get(&id).and_then(|node| node.parent);
        while let Some(current) = next {
            let node = &self.nodes[&current];
            if node.scope.is_some() {
                scopes.push(current);
            }
            next = node.parent;
        }
        scopes
    }

    /// The innermost focus scope, dialog or popover holding `id`, which is
    /// the scope its commands belong to. A toolbar is a scope only for the
    /// arrow keys: a command in it belongs to what holds the toolbar.
    pub(super) fn scope_of(&self, id: NodeId) -> Option<NodeId> {
        self.scopes_of(id).into_iter().find(|scope| {
            !matches!(
                self.nodes[scope].control,
                Control::FocusScope { toolbar: true, .. }
            )
        })
    }

    fn traps(&self, scope: NodeId) -> bool {
        match &self.nodes[&scope].control {
            Control::FocusScope { scope, .. } => scope.trap,
            Control::Dialog { modal, .. } => *modal,
            _ => false,
        }
    }

    /// The topmost modal dialog layer, if one is open: an enabled one or not,
    /// as for the pointer ([`Self::covers`]), so that a dialog under a disabled
    /// ancestor still holds back the keyboard and the commands outside it.
    pub(super) fn top_modal(&self) -> Option<NodeId> {
        self.nodes[&self.root]
            .children
            .iter()
            .rev()
            .copied()
            .find(|id| matches!(self.nodes[id].control, Control::Dialog { modal: true, .. }))
    }

    /// Whether `id` lies beneath the modal dialog `modal`: in the content or in
    /// a layer stacked below it. What the dialog holds, and the layers above it
    /// (a menu or popover opened from it, a dialog declared inside it or after
    /// it, a toast), are not beneath it; the pointer reaches those too.
    pub(super) fn beneath(&self, id: NodeId, modal: NodeId) -> bool {
        let layers = &self.nodes[&self.root].children;
        let mut layer = id;
        while let Some(parent) = self.nodes.get(&layer).and_then(|node| node.parent) {
            if parent == self.root {
                break;
            }
            layer = parent;
        }
        layers.iter().position(|root| *root == layer)
            < layers.iter().position(|root| *root == modal)
    }

    /// Innermost trapping scope around the focus, or the top modal when nothing
    /// (or something outside it) is focused.
    fn traversal_root(&self) -> NodeId {
        if let Some(focused) = self.focus.current {
            for scope in self.scopes_of(focused) {
                if self.traps(scope) {
                    return scope;
                }
            }
        }
        self.top_modal().unwrap_or(self.root)
    }

    /// Focusable nodes in declaration order below `root`, with radio groups
    /// collapsed to their selected (or first enabled) option.
    pub(super) fn tab_candidates(&self, root: NodeId) -> Vec<NodeId> {
        let mut order = Vec::new();
        self.order(root, &mut order);
        order.retain(|id| {
            let node = &self.nodes[id];
            if !node.focusable() || node.kind == Kind::Choice {
                return false;
            }
            if node.radio() && !node.chosen() {
                let siblings = &self.nodes[&node.parent.unwrap()].children;
                let radios = || {
                    siblings
                        .iter()
                        .filter(|id| self.nodes[*id].radio() && self.nodes[*id].enabled)
                };
                return !radios().any(|id| self.nodes[id].chosen()) && radios().next() == Some(id);
            }
            true
        });
        order
    }

    fn tab(&mut self, shift: bool) {
        let root = self.traversal_root();
        let mut order = self.tab_candidates(root);
        if order.is_empty() && self.top_modal() == Some(root) {
            // The dialogs that float above one with nothing to focus.
            order = self.tab_candidates(self.root);
            order.retain(|id| self.withheld_by(*id).is_none());
        }
        // A radio button that has the focus without being the one of its
        // group in the order stands where that one does.
        let group = |id: NodeId| {
            let node = self.nodes.get(&id)?;
            node.radio().then_some(node.parent)?
        };
        let current = self.focus.current.and_then(|focused| {
            order.iter().position(|id| *id == focused).or_else(|| {
                let own = group(focused)?;
                order.iter().position(|id| group(*id) == Some(own))
            })
        });
        let Some(mut next) = (!order.is_empty()).then(|| {
            let index = match (current, shift) {
                (Some(index), true) => (index + order.len() - 1) % order.len(),
                (Some(index), false) => (index + 1) % order.len(),
                (None, true) => order.len() - 1,
                (None, false) => 0,
            };
            order[index]
        }) else {
            self.focus.current = None;
            self.input.keyboard_pressed = None;
            return;
        };
        // Entering a scope lands on the child it remembers.
        let entered: Vec<_> = self
            .scopes_of(next)
            .into_iter()
            .filter(|scope| {
                !self
                    .focus
                    .current
                    .is_some_and(|focused| self.within(focused, *scope))
            })
            .collect();
        for scope in entered.into_iter().rev() {
            if let Some(remembered) = self.nodes[&scope]
                .scope
                .as_ref()
                .and_then(|state| state.last_focused)
                && remembered != next
                && order.contains(&remembered)
                && self.within(remembered, scope)
            {
                next = remembered;
                break;
            }
        }
        self.focus.current = Some(next);
        self.input.keyboard_pressed = None;
    }

    /// Records focus movement into scopes: what to restore and what to remember.
    pub(super) fn note_focus(&mut self) {
        let focused = self.focus.current;
        if focused == self.focus.noted {
            return;
        }
        let previous = self.focus.noted;
        self.focus.noted = focused;
        self.cancel_compositions_except(focused);
        self.blur_tooltip();
        if let Some(old) = previous.filter(|old| Some(*old) != focused) {
            self.queue_blur(old);
        }
        // Such a field lists what to pick, and keeps text that it refused,
        // only while it has the keyboard, and a grid marks its current cell.
        for id in previous.into_iter().chain(focused) {
            if self.commits_text(id) || self.nodes.get(&id).is_some_and(is_grid) {
                self.declare_again(id);
            }
        }
        self.leave_popup(focused);
        let Some(new) = focused else {
            return;
        };
        let from = match previous {
            // Focus coming back from a node that is gone, such as a closed
            // nested dialog, keeps the scope's earlier target instead of the
            // dead node.
            Some(old) => Some(old).filter(|old| self.attached(*old)),
            // Into a dialog above one with nothing to focus: from where the
            // focus was before that one.
            None => (self.top_modal().filter(|top| !self.within(new, *top)))
                .and_then(|top| self.before(top)),
        };
        self.enter_scopes(from, new);
    }

    /// What `scope` gives the focus back to.
    fn before(&self, scope: NodeId) -> Option<NodeId> {
        let targets = &self.nodes[&scope].scope.as_ref().unwrap().restore_to;
        targets.iter().copied().find(|id| self.attached(*id))
    }

    /// Records in the scopes around `to` that the focus came there from `from`.
    fn enter_scopes(&mut self, from: Option<NodeId>, to: NodeId) {
        for scope in self.scopes_of(to) {
            if let Some(from) = from.filter(|from| !self.within(*from, scope)) {
                self.restore_after(scope, from);
            }
            let state = live_mut(&mut self.nodes, scope).scope.as_mut().unwrap();
            state.last_focused = Some(to);
        }
    }

    /// Has `from` take the focus once `scope` is gone. `from` may be gone by
    /// then too, alone or with a dialog that it is in: after it comes what had
    /// the focus before that dialog, and then what had it before `from`.
    fn restore_after(&mut self, scope: NodeId, from: NodeId) {
        let left = self.scopes_of(from).into_iter();
        let left = left.filter(|around| !self.within(scope, *around));
        let mut targets = vec![from];
        for around in left.chain([scope]) {
            for id in &self.nodes[&around].scope.as_ref().unwrap().restore_to {
                if targets.len() == crate::focus::RESTORE_TARGETS {
                    break;
                }
                let there = self.nodes.contains_key(id) && !self.within(*id, scope);
                if there && !targets.contains(id) {
                    targets.push(*id);
                }
            }
        }
        let state = live_mut(&mut self.nodes, scope).scope.as_mut().unwrap();
        state.restore_to = targets;
    }

    /// Gives the focus to `id`, which asks for it. A modal dialog above it that
    /// has the focus keeps it, with the draft, the open list or the key held
    /// down that would go with it, and `id` has it once the dialog is gone.
    pub(super) fn request_focus(&mut self, id: NodeId) {
        // One that opens in this very declaration takes the focus after it.
        let opens = self
            .focus
            .current
            .is_some_and(|id| self.withheld_by(id).is_some());
        let Some(dialog) = self.withheld_by(id).filter(|_| !opens) else {
            self.focus_control(id);
            return;
        };
        self.enter_scopes(self.before(dialog), id);
        self.restore_after(dialog, id);
        self.reveal_focus(id);
    }

    /// The modal dialog that keeps the focus from `id`, if one is open.
    fn withheld_by(&self, id: NodeId) -> Option<NodeId> {
        self.top_modal()
            .filter(|top| !self.within(id, *top) && !self.took_focus_above(id, *top))
    }

    /// Keeps focus inside the top modal dialog, choosing its remembered child
    /// or its first focusable when focus is outside or missing.
    pub(super) fn enforce_modal(&mut self) {
        let Some(top) = self.top_modal() else {
            return;
        };
        if let Some(id) = self.focus.current {
            if self.withheld_by(id).is_none() {
                return;
            }
            // What this declaration gave the focus has it again after the dialog.
            self.note_focus();
        }
        let remembered = self.nodes[&top]
            .scope
            .as_ref()
            .and_then(|state| state.last_focused)
            .filter(|id| self.nodes.get(id).is_some_and(Node::focusable) && self.within(*id, top));
        let target = remembered.or_else(|| self.tab_candidates(top).first().copied());
        match target {
            Some(id) => self.focus_control(id),
            None => {
                if let Some(old) = self.focus.current.take() {
                    self.invalidate_paint(old);
                    self.restore_after(top, old);
                }
                self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
            }
        }
    }

    /// Whether `id` is in a dialog that floats above the modal dialog `top` and
    /// has the focus since that one had it. A modal dialog that opens beneath
    /// a floating one takes the focus first, if it has something to focus.
    fn took_focus_above(&self, id: NodeId, top: NodeId) -> bool {
        let scope = self.nodes[&top].scope.as_ref();
        !self.beneath(id, top)
            && (scope.is_some_and(|state| state.last_focused.is_some())
                || self.tab_candidates(top).is_empty())
            && self
                .scopes_of(id)
                .iter()
                .any(|scope| matches!(self.nodes[scope].control, Control::Dialog { .. }))
    }

    fn dismiss(&mut self, dialog: NodeId) -> bool {
        if !matches!(
            self.nodes.get(&dialog).map(|node| &node.control),
            Some(Control::Dialog {
                dismissible: true,
                ..
            })
        ) {
            return false;
        }
        self.queue_update(dialog, ControlUpdate::Dismiss);
        self.invalidate_paint(dialog);
        self.pending |= Dirty::ACCESSIBILITY;
        true
    }

    /// The dialog that should receive Escape: the innermost one around the
    /// focus, else the topmost modal.
    fn escape_target(&self) -> Option<NodeId> {
        self.focus
            .current
            .and_then(|focused| {
                self.scopes_of(focused)
                    .into_iter()
                    .find(|scope| matches!(self.nodes[scope].control, Control::Dialog { .. }))
            })
            .or_else(|| self.top_modal())
    }

    /// The popover Escape closes when none is around the focus, as one with
    /// nothing to focus never is: the last one, within the dialog the key is
    /// for where there is one.
    fn unfocused_popover(&self) -> Option<NodeId> {
        let dialog = self.escape_target();
        self.popovers().into_iter().rev().find(|popover| {
            !self.nodes[popover].hidden && dialog.is_none_or(|dialog| self.within(*popover, dialog))
        })
    }

    fn consumes_arrows(&self, id: NodeId) -> bool {
        let node = &self.nodes[&id];
        self.overlays.popup.is_some()
            || matches!(
                node.kind,
                Kind::Slider
                    | Kind::TextInput
                    | Kind::Collection
                    | Kind::CollectionRow
                    | Kind::Scroll
                    | Kind::Choice
                    | Kind::Tab
                    | Kind::TextArea
                    | Kind::RichEditor
            )
            || node.radio()
            || node.handle()
    }

    /// Moves focus within a scope that asks for arrow navigation to the
    /// nearest candidate in the key's direction, counting sideways distance
    /// double. Page Up and Page Down go to the one about a page of the nearest
    /// scroll view away, or the farthest there is, and Home and End to the
    /// first and the last. `None` when the focused widget uses the key itself,
    /// when it is in no such scope, and for a page key with nowhere to go, so
    /// that the scroll view takes it.
    fn arrow_navigate(&mut self, key: Key) -> Option<bool> {
        let focused = self.focus.current?;
        if self.consumes_arrows(focused) {
            return None;
        }
        let scope = self.scopes_of(focused).into_iter().find(|scope| {
            matches!(
                self.nodes[scope].control,
                Control::FocusScope {
                    scope: crate::FocusScope { arrows: true, .. },
                    ..
                }
            )
        })?;
        let candidates = self.tab_candidates(scope);
        let best = match key {
            Key::Home => candidates.first().copied(),
            Key::End => candidates.last().copied(),
            _ => {
                // An arrow wants the nearest candidate, a page key the one a
                // page away.
                let wanted = if matches!(key, Key::PageUp | Key::PageDown) {
                    self.page_of(focused)?
                } else {
                    0.0
                };
                self.nearest(candidates, focused, key, wanted)
            }
        };
        match best {
            Some(id) => {
                self.focus_control(id);
                Some(true)
            }
            None if matches!(key, Key::PageUp | Key::PageDown) => None,
            None => Some(false),
        }
    }

    /// The candidate in the key's direction from `from` that is nearest to
    /// `wanted` logical pixels away, counting sideways distance double. That is
    /// the gap between the two, so that a wide widget is as near as a narrow
    /// one below the same edge; of two as near, the one whose middle is nearer.
    /// Something beside `from` rather than past it counts from middle to
    /// middle, or a neighbour a little taller would be nearer than the next row.
    fn nearest(
        &self,
        candidates: Vec<NodeId>,
        from: NodeId,
        key: Key,
        wanted: f32,
    ) -> Option<NodeId> {
        let center = |rect: Rect| (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let origin = self.nodes[&from].bounds;
        let (ox, oy) = center(origin);
        let vertical = !matches!(key, Key::ArrowLeft | Key::ArrowRight);
        candidates
            .into_iter()
            .filter(|id| *id != from)
            .filter_map(|id| {
                let bounds = self.nodes[&id].bounds;
                let (cx, cy) = center(bounds);
                let (dx, dy) = (cx - ox, cy - oy);
                let (forward, sideways) = match key {
                    Key::ArrowRight => (dx, dy),
                    Key::ArrowLeft => (-dx, dy),
                    Key::ArrowDown | Key::PageDown => (dy, dx),
                    Key::ArrowUp | Key::PageUp => (-dy, dx),
                    _ => return None,
                };
                let middle = sideways.abs();
                let aside = if beside(origin, bounds, vertical) {
                    middle
                } else {
                    gap(origin, bounds, !vertical).max(0.0)
                };
                let distance = (forward - wanted).abs() + 2.0 * aside;
                (forward > 0.5).then_some((id, distance, middle))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)))
            .map(|(id, ..)| id)
    }

    /// Whether `FocusScope::fields` stops at `id`: it is something that is
    /// filled in.
    fn is_field(&self, id: NodeId) -> bool {
        let node = &self.nodes[&id];
        match node.kind {
            Kind::TextInput => true,
            // A combo box and a date picker. The button that opens a date
            // field's calendar is a picker too, but what it fills in is the
            // field beside it.
            Kind::ComboBox => node.key != WidgetKey::named("$calendar"),
            // Check boxes and switches.
            Kind::Widget => matches!(&node.control, Control::Widget(widget)
                if widget.role() == Some(Role::Checkbox)),
            _ => false,
        }
    }

    /// The focused single-line text field and the fields it moves between, in
    /// Tab order, when the nearest scope with `fields` holds it. A dialog,
    /// popover or trapping scope inside that one bounds them. `None` while an
    /// input method composes, and in the editor of a grid cell, whose keys are
    /// the grid's.
    fn form_fields(&self) -> Option<(NodeId, Vec<NodeId>)> {
        let focused = self.focus.current?;
        let node = &self.nodes[&focused];
        if node.kind != Kind::TextInput
            || node.editor.as_ref().is_none_or(|editor| editor.composing())
            || self.grid_of_editor(focused).is_some()
        {
            return None;
        }
        let mut boundary = None;
        for scope in self.scopes_of(focused) {
            let node = &self.nodes[&scope];
            if boundary.is_none()
                && (self.traps(scope) || matches!(node.kind, Kind::Dialog | Kind::Popover))
            {
                boundary = Some(scope);
            }
            if matches!(
                node.control,
                Control::FocusScope {
                    scope: crate::FocusScope { fields: true, .. },
                    ..
                }
            ) {
                let mut fields = self.tab_candidates(boundary.unwrap_or(scope));
                fields.retain(|id| self.is_field(*id));
                return Some((focused, fields));
            }
        }
        None
    }

    /// Enter in a field of a form: the next field, or with Shift the previous
    /// one. `None` leaves the key to the field, as one that submits and the
    /// last one do. A held key does nothing more, or it would run through the
    /// form and then submit it over and over.
    pub(super) fn field_enter(&mut self, shift: bool, repeat: bool) -> Option<bool> {
        let (focused, fields) = self.form_fields()?;
        if repeat {
            return Some(false);
        }
        if self.nodes[&focused].submits {
            return None;
        }
        let at = fields.iter().position(|id| *id == focused)?;
        let next = if shift { at.checked_sub(1)? } else { at + 1 };
        // Leaving commits what the field holds, as it does with Tab.
        self.focus_control(*fields.get(next)?);
        Some(true)
    }

    /// Up or Down in a field of a form: the nearest field that way.
    fn field_arrow(&mut self, key: Key) -> Option<bool> {
        let (focused, mut fields) = self.form_fields()?;
        let bounds = self.nodes[&focused].bounds;
        fields.retain(|id| !beside(bounds, self.nodes[id].bounds, true));
        let next = self.nearest(fields, focused, key, 0.0)?;
        self.focus_control(next);
        Some(true)
    }

    /// How far a page key moves, in logical pixels: most of the height of the
    /// scroll view around `id`, as it scrolls by. `None` with no such view.
    fn page_of(&self, id: NodeId) -> Option<f32> {
        let mut parent = self.nodes[&id].parent;
        while let Some(current) = parent {
            let node = &self.nodes[&current];
            if node.kind == Kind::Scroll {
                return Some(node.bounds.height * events::PAGE_FRACTION);
            }
            parent = node.parent;
        }
        None
    }

    /// Tab and the arrows move focus, Escape and a press on a modal's scrim
    /// dismiss, and a wheel turn that a modal blocks goes no further.
    pub(super) fn navigation_event(&mut self, event: &Event) -> Option<bool> {
        match event {
            Event::KeyDown {
                key: Key::Tab,
                modifiers,
                ..
            } => {
                let before = self.focus.current;
                self.tab(modifiers.shift);
                for id in [before, self.focus.current].into_iter().flatten() {
                    self.invalidate_paint(id);
                }
                if let Some(id) = self.focus.current {
                    self.scroll_into_view(id);
                }
                self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
                Some(true)
            }
            Event::KeyDown {
                key: key @ (Key::ArrowUp | Key::ArrowDown),
                modifiers,
                ..
            } if *modifiers == Modifiers::default() => {
                self.field_arrow(*key).or_else(|| self.arrow_navigate(*key))
            }
            Event::KeyDown {
                key:
                    key @ (Key::ArrowUp
                    | Key::ArrowDown
                    | Key::ArrowLeft
                    | Key::ArrowRight
                    | Key::PageUp
                    | Key::PageDown
                    | Key::Home
                    | Key::End),
                ..
            } => self.arrow_navigate(*key),
            Event::KeyDown {
                key: Key::Escape,
                repeat: false,
                ..
            } => {
                if let Some(popover) = self.focused_popover().or_else(|| self.unfocused_popover()) {
                    self.pointer.captured = None;
                    self.input.keyboard_pressed = None;
                    return Some(self.dismiss_popover(popover));
                }
                let target = self.escape_target()?;
                self.pointer.captured = None;
                self.input.keyboard_pressed = None;
                Some(self.dismiss(target))
            }
            Event::PointerDown { .. } => {
                let id = self.pointer.hovered?;
                if self.nodes[&id].kind != Kind::Dialog {
                    return None;
                }
                self.pointer.captured = Some(id);
                self.input.keyboard_pressed = None;
                Some(true)
            }
            Event::PointerUp { .. } => {
                let id = self.pointer.captured?;
                if self
                    .nodes
                    .get(&id)
                    .is_none_or(|node| node.kind != Kind::Dialog)
                {
                    return None;
                }
                self.pointer.captured = None;
                Some(self.pointer.hovered == Some(id) && self.dismiss(id))
            }
            Event::Scroll { .. } => {
                let top = self.top_modal()?;
                let pointer = self.pointer.position?;
                let layer = self.layer_at(pointer);
                (!self.within(layer, top) || layer == top).then_some(false)
            }
            _ => None,
        }
    }
}
