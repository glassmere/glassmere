//! Input for the built-in controls. `control_event` and `control_action` are
//! tried after the more specific handlers in `handle_event` and `handle_action`;
//! they hand a control to `field_input` (text fields and selectable text),
//! `slider_input` or `popup_input` (combo boxes, menus and autocomplete lists), and
//! keep here what concerns no one of them: focus, pressing a control, radio
//! buttons, and the press, drag, key and number that a `Kind::Widget` node
//! hands to its `WidgetKind`.

use super::slider_input::slider_step;
use super::*;
use alloc::string::ToString;
use alloc::vec::Vec;

impl Context {
    /// Focuses a widget and scrolls what is around it until it shows. A node
    /// the pending layout has not placed yet, such as one just declared, is
    /// revealed after that layout: its bounds are stale until then.
    pub(super) fn focus_control(&mut self, id: NodeId) {
        self.focus_in_place(id);
        self.reveal_focus(id);
    }

    pub(super) fn reveal_focus(&mut self, id: NodeId) {
        if self.pending.contains(Dirty::LAYOUT) || self.paint.geometry_dirty {
            self.focus.reveal = Some(id);
        } else {
            self.scroll_into_view(id);
        }
    }

    /// Focus given by a press. What was pressed is on screen already, and
    /// scrolling it into view would move it from under the pointer before the
    /// release, which loses the click.
    pub(super) fn focus_in_place(&mut self, id: NodeId) {
        if let Some(old) = self.focus.current {
            self.invalidate_paint(old);
        }
        self.focus.current = Some(id);
        // A key held down on `id` itself still clicks it when it comes up.
        self.input.keyboard_pressed = self.input.keyboard_pressed.filter(|held| held.0 == id);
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
            _ if node.radio() => {
                let siblings = self.nodes[&node.parent.unwrap()].children.clone();
                for sibling in siblings {
                    if self.nodes[&sibling].radio() {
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
            Event::KeyDown {
                key,
                modifiers,
                repeat,
            } => {
                return self.control_key_down(*key, *modifiers, *repeat);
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
            if self.nodes[&id].kind == Kind::Divider || self.nodes[&id].handle() {
                // A finger repeats its place as it lifts, and a mouse may:
                // nothing was dragged, so nothing is sent.
                if self.pointer.position.replace(position) != Some(position)
                    && self.widget_drag(id, position).is_none()
                {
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

    /// A press: focuses and captures a divider, slider or text field under the
    /// pointer. `shift` extends a text selection.
    fn control_pointer_down(&mut self, shift: bool) -> Option<bool> {
        self.input.taken_range = None;
        let position = self.pointer.position?;
        let target = self
            .hit_test(position)
            .map(|id| self.range_thumb_at(id, position));
        if let Some(id) = target.filter(|id| self.nodes[id].enabled) {
            if let Some(handled) = self.widget_press(id, position) {
                self.focus_in_place(id);
                self.pointer.captured = Some(id);
                return Some(handled);
            }
            let kind = self.nodes[&id].kind;
            if kind == Kind::Divider {
                // A column sizer is dragged without taking focus.
                self.pointer.captured = Some(id);
                // Handled here, so the press repaints it here.
                self.invalidate_paint(id);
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
    fn control_key_down(&mut self, key: Key, modifiers: Modifiers, repeat: bool) -> Option<bool> {
        let shift = modifiers.shift;
        if let Some(handled) = self.popup_key(key) {
            return Some(handled);
        }
        if key == Key::Enter
            && !(modifiers.control || modifiers.alt || modifiers.super_key)
            && let Some(handled) = self.field_enter(shift, repeat)
        {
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
            Kind::Widget | Kind::Tab => {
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
        if let Some((numeric, _)) = node.slider() {
            // Left and Right follow the slider's direction on screen.
            let forward = if node.resolved.rtl() { -1.0 } else { 1.0 };
            let next = match key {
                Key::ArrowLeft => slider_step(numeric, -forward),
                Key::ArrowRight => slider_step(numeric, forward),
                Key::ArrowDown => slider_step(numeric, -1.0),
                Key::ArrowUp => slider_step(numeric, 1.0),
                Key::PageDown => slider_step(numeric, -10.0),
                Key::PageUp => slider_step(numeric, 10.0),
                Key::Home => numeric.min,
                Key::End => numeric.max,
                _ => return None,
            };
            return Some(self.set_number(id, next));
        }
        if node.radio()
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
            .filter(|id| self.nodes[id].radio() && self.nodes[id].enabled)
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

    pub(super) fn control_action(&mut self, target: NodeId, action: &Action) -> Option<bool> {
        let node = self.nodes.get(&target)?;
        if !node.enabled {
            // What is disabled still scrolls, as it does with the wheel.
            let scrolls = matches!(
                action,
                Action::ScrollBy(_)
                    | Action::ScrollTo(_)
                    | Action::ScrollByX(_)
                    | Action::ScrollToX(_)
                    | Action::ScrollIntoView
            );
            return (!scrolls).then_some(false);
        }
        match action {
            // Selectable text has an editor to select with, and no text of
            // its own to replace.
            Action::SetText(text)
                if node.editor.is_some() && !matches!(node.control, Control::SelectableText) =>
            {
                let selected = self.edit(target, TextEdit::SelectAll);
                let changed = self.edit(target, TextEdit::Insert(text.clone())) || selected;
                // Assistive technology sets the whole text: a field that
                // commits takes it as Enter does.
                if self.commits_text(target) {
                    self.queue_submit(target);
                }
                Some(changed)
            }
            Action::SetNumber(value) if matches!(node.control, Control::Sizer { .. }) => {
                Some(self.set_size(target, *value as f32))
            }
            Action::SetNumber(value) if node.kind == Kind::Widget => {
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
                let steps = if up { 1.0 } else { -1.0 };
                if self.step_number(target, steps) {
                    return Some(true);
                }
                let node = self.nodes.get(&target)?;
                let Some((numeric, _)) = node.slider() else {
                    return Some(false);
                };
                Some(self.set_number(target, slider_step(numeric, steps)))
            }
            Action::SetSelection { anchor, focus } => {
                Some(self.set_selection(target, *anchor, *focus))
            }
            Action::Expand | Action::Collapse if node.expanded().is_some() => {
                let opens = matches!(action, Action::Expand);
                let changes = node.expanded().is_some_and(|open| open != opens);
                Some(changes && self.activate(target))
            }
            Action::Expand => Some(self.open_popup(target)),
            Action::Collapse => Some(self.popup_of(target).is_some() && self.close_popup()),
            Action::Focus if !node.focusable() => Some(false),
            Action::Focus => {
                // The focus stays with the owner of an open menu or list.
                if let Some((owner, index)) = self.row_place(target) {
                    return Some(self.highlight_row(owner, index, true));
                }
                self.focus_control(target);
                Some(true)
            }
            _ => None,
        }
    }
}
