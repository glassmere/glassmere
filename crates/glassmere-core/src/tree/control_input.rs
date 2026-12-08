//! Input for the built-in controls. `control_event` and `control_action` are
//! tried after the more specific handlers in `handle_event` and `handle_action`;
//! they hand a control to `field_input` (text fields and selectable text),
//! `slider_input` or `popup_input` (combo boxes, menus and autocomplete lists), and
//! keep here what concerns no one of them: focus, pressing a control, radio
//! buttons and disclosures.

use super::*;
use alloc::string::ToString;
use alloc::vec::Vec;

impl Context {
    /// Focuses a widget and scrolls what is around it until it shows.
    pub(super) fn focus_control(&mut self, id: NodeId) {
        self.focus_in_place(id);
        self.scroll_into_view(id);
    }

    /// Focus given by a press. What was pressed is on screen already, and
    /// scrolling it into view would move it from under the pointer before the
    /// release, which loses the click.
    pub(super) fn focus_in_place(&mut self, id: NodeId) {
        if let Some(old) = self.focus.current {
            self.invalidate_paint(old);
        }
        self.focus.current = Some(id);
        self.input.keyboard_pressed = None;
        self.cancel_compositions_except(Some(id));
        self.pending |= Dirty::ACCESSIBILITY;
        self.invalidate_paint(id);
    }

    pub(super) fn activate(&mut self, id: NodeId) -> bool {
        if let Some(handled) = self.collection_action(id, &Action::Activate) {
            return handled;
        }
        if self.nodes.get(&id).is_some_and(Node::activatable)
            && let Some(handled) = self.widget_activate(id)
        {
            return handled;
        }
        let Some(node) = self.nodes.get(&id).filter(|node| node.activatable()) else {
            return false;
        };
        match node.control {
            Control::Combo { .. } | Control::Menu { .. } => {
                if self.popup_of(id).is_some() {
                    self.close_popup()
                } else {
                    self.open_popup(id)
                }
            }
            _ if node.free_popup() => {
                if self.popup_of(id).is_some() {
                    self.close_popup()
                } else {
                    self.open_popup(id)
                }
            }
            Control::Submenu { .. } => {
                if self.popup_of(id).is_some() {
                    // Its menu is open already: pressing it again leaves it so.
                    false
                } else {
                    self.open_popup(id)
                }
            }
            Control::Choice { index, .. } => {
                let Some(owner) = node.parent.and_then(|panel| self.nodes[&panel].parent) else {
                    return false;
                };
                self.choose(owner, index)
            }
            Control::StripScroll { end } => {
                let Some(strip) = node.parent else {
                    return false;
                };
                self.scroll_strip_step(strip, end)
            }
            Control::Reveal { .. } => {
                self.toggle_reveal(id);
                self.queue_click(id);
                self.invalidate_paint(id);
                true
            }
            _ if node.kind == Kind::Radio => {
                let siblings = self.nodes[&node.parent.unwrap()].children.clone();
                for sibling in siblings {
                    if self.nodes[&sibling].kind == Kind::Radio {
                        self.dispatch.clicks.remove(&sibling);
                    }
                }
                self.queue_click(id);
                self.invalidate_paint(id);
                true
            }
            _ => {
                self.queue_click(id);
                self.invalidate_paint(id);
                true
            }
        }
    }

    /// Pointer, key and text input for the controls this file covers.
    /// `None` leaves the event to the handlers after this one in
    /// `handle_event`.
    pub(super) fn control_event(&mut self, event: &Event) -> Option<bool> {
        match event {
            Event::FocusLost => {
                self.close_popup();
                self.cancel_compositions_except(None);
            }
            Event::Text(edit) => {
                return Some(
                    self.focus
                        .current
                        .is_some_and(|id| self.edit(id, edit.clone())),
                );
            }
            Event::ContextMenu(point) => {
                self.pointer.position = Some(*point);
                return Some(self.open_context_menu_at(*point));
            }
            Event::PointerMoved { position, .. } => return self.control_pointer_moved(*position),
            Event::PointerDown { .. } => {
                return self.control_pointer_down(event.extends_selection());
            }
            Event::KeyDown { key, modifiers, .. } => {
                return self.control_key_down(*key, modifiers.shift);
            }
            _ => {}
        }
        None
    }

    /// The pointer moving: drags what holds it, and lets an open menu's rows
    /// open or close submenus once the pointer rests.
    fn control_pointer_moved(&mut self, position: Point) -> Option<bool> {
        if let Some(id) = self.pointer.captured {
            if self.nodes[&id].kind == Kind::Slider {
                self.pointer.position = Some(position);
                return Some(self.slider_pointer(id, position));
            }
            if self.nodes[&id].kind == Kind::Divider || self.nodes[&id].kind == Kind::DockHandle {
                self.pointer.position = Some(position);
                if self.widget_drag(id, position).is_none() {
                    self.sizer_pointer(id, position);
                }
                return Some(true);
            }
            if self.nodes[&id].editor.is_some() {
                self.pointer.position = Some(position);
                return Some(self.editor_pointer(id, position, true));
            }
        }
        // A row of an open menu waits for the pointer to rest on it
        // before it opens a submenu or closes the one that is open.
        // The row whose submenu is open keeps it, and a pointer off
        // the rows waits for nothing.
        if self.popup_levels().next().is_none() {
            // No menu is open, so the pointer is on no row of one.
            self.overlays.menu_dwell = None;
        } else {
            match self
                .hit_test(position)
                .and_then(|id| Some((id, self.row_place(id)?)))
                .filter(|(id, (owner, _))| {
                    self.popup_of(*owner).is_some() && self.popup_of(*id).is_none()
                }) {
                Some((id, (owner, index))) => self.hover_menu_row(id, owner, index),
                None => self.overlays.menu_dwell = None,
            }
        }
        None
    }

    /// A press: closes a popup pressed outside, and focuses and captures a
    /// divider, slider or text field under the pointer. `shift` extends a
    /// text selection.
    fn control_pointer_down(&mut self, shift: bool) -> Option<bool> {
        self.input.taken_range = None;
        let position = self.pointer.position?;
        let target = self
            .hit_test(position)
            .map(|id| self.range_thumb_at(id, position));
        let outermost = self.popup_levels().next();
        if let Some(popup) = outermost {
            let inside = self
                .popup_panels()
                .iter()
                .any(|panel| self.nodes[panel].clip.contains(position));
            if target != Some(popup.owner) && !inside {
                self.close_popup();
            }
        }
        if let Some(id) = target.filter(|id| self.nodes[id].enabled) {
            if let Some(handled) = self.widget_press(id, position) {
                self.focus_in_place(id);
                self.pointer.captured = Some(id);
                return Some(handled);
            }
            let kind = self.nodes[&id].kind;
            if kind == Kind::Divider {
                // A column sizer is dragged without taking focus.
                if !matches!(self.nodes[&id].control, Control::Sizer { .. }) {
                    self.focus_in_place(id);
                }
                self.pointer.captured = Some(id);
                return Some(true);
            }
            if matches!(kind, Kind::TextInput | Kind::Slider) || self.nodes[&id].read_only() {
                self.focus_in_place(id);
                self.pointer.captured = Some(id);
                if kind == Kind::Slider {
                    self.slider_pointer(id, position);
                } else if self.nodes[&id].editor.is_some() && self.input.press_count >= 2 && !shift
                {
                    // Two presses in a row take the word under the
                    // pointer, three its paragraph. A press with
                    // Shift extends the selection whatever its count.
                    self.select_around(id, position, self.input.press_count >= 3);
                } else {
                    self.editor_pointer(id, position, shift);
                }
                return Some(true);
            }
        }
        None
    }

    /// A key for the focused control, after an open popup has had it.
    fn control_key_down(&mut self, key: Key, shift: bool) -> Option<bool> {
        if let Some(handled) = self.popup_key(key) {
            return Some(handled);
        }
        if key == Key::ContextMenu {
            return Some(self.open_context_menu_for_focus());
        }
        let id = self.focus.current?;
        let node = &self.nodes[&id];
        if !node.enabled {
            return Some(false);
        }
        match node.kind {
            Kind::Disclosure => {
                if let Some(handled) = self.disclosure_key(id, key) {
                    return Some(handled);
                }
            }
            Kind::Calendar | Kind::Tab | Kind::Divider | Kind::DockHandle => {
                if let Some(handled) = self.widget_key(id, key) {
                    return Some(handled);
                }
            }
            _ => {}
        }
        let node = &self.nodes[&id];
        if node.editor.is_some() {
            return self.editor_key(id, key, shift);
        }
        if let Some((
            NumericValue {
                value,
                min,
                max,
                step,
            },
            _,
        )) = node.slider()
        {
            // Left and Right follow the slider's direction on screen.
            let step = match key {
                Key::ArrowLeft | Key::ArrowRight if node.resolved.rtl() => -step,
                _ => step,
            };
            let next = match key {
                Key::ArrowLeft | Key::ArrowDown => value - step,
                Key::ArrowRight | Key::ArrowUp => value + step,
                Key::PageDown => value - step * 10.0,
                Key::PageUp => value + step * 10.0,
                Key::Home => min,
                Key::End => max,
                _ => return None,
            };
            return Some(self.set_number(id, next));
        }
        if node.kind == Kind::Radio
            && matches!(
                key,
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
            )
        {
            return Some(self.radio_key(id, node.parent.unwrap(), key));
        }
        // A date picker opens with Alt+Down, which is no key of its own.
        if matches!(node.kind, Kind::ComboBox | Kind::MenuButton)
            && !node.free_popup()
            && matches!(key, Key::ArrowDown | Key::ArrowUp)
        {
            return Some(self.open_popup(id));
        }
        None
    }

    /// An arrow key on a radio button focuses and selects its previous or next
    /// enabled sibling, wrapping around.
    fn radio_key(&mut self, id: NodeId, parent: NodeId, key: Key) -> bool {
        let siblings: Vec<_> = self.nodes[&parent]
            .children
            .iter()
            .copied()
            .filter(|id| self.nodes[id].kind == Kind::Radio && self.nodes[id].enabled)
            .collect();
        let position = siblings
            .iter()
            .position(|candidate| *candidate == id)
            .unwrap();
        let next = if matches!(key, Key::ArrowLeft | Key::ArrowUp) {
            (position + siblings.len() - 1) % siblings.len()
        } else {
            (position + 1) % siblings.len()
        };
        self.focus_control(siblings[next]);
        self.activate(siblings[next]);
        true
    }

    /// Right opens a section and Left closes it, whichever way the text
    /// runs, as they do on a tree row.
    fn disclosure_key(&mut self, id: NodeId, key: Key) -> Option<bool> {
        let node = &self.nodes[&id];
        if node.kind != Kind::Disclosure {
            return None;
        }
        let open = node.expanded()?;
        match (key, open) {
            (Key::ArrowRight, false) | (Key::ArrowLeft, true) => Some(self.activate(id)),
            _ => None,
        }
    }

    pub(super) fn control_action(&mut self, target: NodeId, action: &Action) -> Option<bool> {
        let node = self.nodes.get(&target)?;
        if !node.enabled {
            return Some(false);
        }
        match action {
            // Selectable text has an editor to select with, and no text of
            // its own to replace.
            Action::SetText(text)
                if node.editor.is_some() && !matches!(node.control, Control::SelectableText) =>
            {
                let selected = self.edit(target, TextEdit::SelectAll);
                Some(self.edit(target, TextEdit::Insert(text.clone())) || selected)
            }
            Action::SetNumber(value) if matches!(node.control, Control::Sizer { .. }) => {
                Some(self.set_size(target, *value as f32))
            }
            Action::SetNumber(value) if node.kind == Kind::Divider => {
                Some(self.widget_take_number(target, *value).unwrap_or(false))
            }
            // A number field takes the value as text and commits it like Enter.
            Action::SetNumber(value)
                if matches!(
                    node.control,
                    Control::TextInput {
                        number: Some(_),
                        ..
                    }
                ) =>
            {
                self.edit(target, TextEdit::SelectAll);
                self.edit(target, TextEdit::Insert(value.to_string()));
                self.queue_submit(target);
                Some(true)
            }
            Action::SetNumber(_) | Action::Increment | Action::Decrement
                if node.custom.is_some() =>
            {
                Some(self.custom_number(target, action))
            }
            Action::SetNumber(value) => Some(self.set_number(target, *value)),
            Action::Increment | Action::Decrement => {
                let up = matches!(action, Action::Increment);
                if self.step_number(target, if up { 1.0 } else { -1.0 }) {
                    return Some(true);
                }
                let node = self.nodes.get(&target)?;
                let Some((NumericValue { value, step, .. }, _)) = node.slider() else {
                    return Some(false);
                };
                Some(self.set_number(target, value + if up { step } else { -step }))
            }
            Action::SetSelection { anchor, focus } => {
                Some(self.set_selection(target, *anchor, *focus))
            }
            Action::Expand | Action::Collapse if node.kind == Kind::Disclosure => {
                let opens = matches!(action, Action::Expand);
                let changes = node.expanded().is_some_and(|open| open != opens);
                Some(changes && self.activate(target))
            }
            Action::Expand => Some(self.open_popup(target)),
            Action::Collapse => Some(self.popup_of(target).is_some() && self.close_popup()),
            Action::Focus => {
                if node.focusable() {
                    self.focus_control(target);
                    Some(true)
                } else {
                    Some(false)
                }
            }
            _ => None,
        }
    }
}
