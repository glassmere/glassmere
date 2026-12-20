//! The popups of combo boxes, menus, menu bars, context menus and autocomplete
//! fields: which are open, opening and closing them, their keys and what a pick does.

use super::*;
use alloc::vec;
use alloc::vec::Vec;

impl Context {
    fn popup_items(&self, owner: NodeId) -> Option<&[crate::MenuItem]> {
        match &self.nodes.get(&owner)?.control {
            Control::Combo { items, .. }
            | Control::Menu { items }
            | Control::Submenu { items, .. }
            | Control::ContextMenu { items }
            | Control::TextInput {
                suggestions: Some(items),
                ..
            } => Some(items),
            _ => None,
        }
    }

    /// The open menus, outermost first.
    pub(super) fn popup_levels(&self) -> impl Iterator<Item = PopupState> + '_ {
        self.overlays
            .popup_parents
            .iter()
            .copied()
            .chain(self.overlays.popup)
    }

    /// Whether a menu or a list is open anywhere.
    pub(crate) fn any_popup(&self) -> bool {
        self.overlays.popup.is_some()
    }

    /// The open popup `owner` owns, at whatever depth.
    pub(crate) fn popup_of(&self, owner: NodeId) -> Option<PopupState> {
        self.popup_levels().find(|popup| popup.owner == owner)
    }

    /// The headings of the menu bar `owner` is one of, less those with
    /// nothing to open. Empty for any other menu.
    fn menu_headings(&self, owner: NodeId) -> Vec<NodeId> {
        self.nodes
            .get(&owner)
            .and_then(|node| self.nodes.get(&node.parent?))
            .filter(|bar| bar.control == Control::MenuBar)
            .map_or_else(Vec::new, |bar| {
                let enabled = |id: &NodeId| self.nodes[id].enabled;
                bar.children.iter().copied().filter(enabled).collect()
            })
    }

    /// Opens the menu of the heading before or after the open one, round at
    /// the ends. None where there is no menu bar to move along.
    fn step_menu_bar(&mut self, forward: bool) -> Option<bool> {
        let open = self.popup_levels().next()?.owner;
        let headings = self.menu_headings(open);
        let index = headings.iter().position(|id| *id == open)?;
        let step = if forward { 1 } else { headings.len() - 1 };
        let next = headings[(index + step) % headings.len()];
        (next != open).then(|| self.open_popup(next))
    }

    /// With a menu of a menu bar open, the pointer opens the menu of another
    /// heading it comes to.
    pub(super) fn follow_menu_bar(&mut self, position: Point) -> bool {
        let Some(open) = self.popup_levels().next().map(|popup| popup.owner) else {
            return false;
        };
        let Some(heading) = self
            .hit_test(position)
            .filter(|id| *id != open && self.menu_headings(open).contains(id))
        else {
            return false;
        };
        self.open_popup(heading);
        // A pointer move alone asks for no declaration, and this one needs it.
        self.redeclare.view_stale = true;
        self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        true
    }

    /// The panel of each open menu, outermost first.
    pub(super) fn popup_panels(&self) -> Vec<NodeId> {
        self.popup_levels()
            .filter_map(|popup| {
                self.nodes
                    .get(&popup.owner)?
                    .children
                    .iter()
                    .copied()
                    .find(|child| self.nodes[child].kind == Kind::Popup)
            })
            .collect()
    }

    /// The owner of the popup `row` is a row of, and its place among the rows.
    pub(super) fn row_place(&self, row: NodeId) -> Option<(NodeId, usize)> {
        let node = self.nodes.get(&row)?;
        if node.kind != Kind::Choice {
            return None;
        }
        let panel = self.nodes.get(&node.parent?)?;
        if panel.kind != Kind::Popup {
            return None;
        }
        let index = panel.children.iter().position(|child| *child == row)?;
        Some((panel.parent?, index))
    }

    pub(super) fn is_submenu(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|node| matches!(node.control, Control::Submenu { .. }))
    }

    /// The row a popup has highlighted.
    fn highlighted_row(&self, popup: PopupState) -> Option<NodeId> {
        let panel = self
            .nodes
            .get(&popup.owner)?
            .children
            .iter()
            .find(|child| self.nodes[*child].kind == Kind::Popup)?;
        self.nodes[panel].children.get(popup.highlighted).copied()
    }

    /// Closes the submenus opened from `owner`'s menu, so that it is the
    /// innermost one. False when `owner` has no open menu.
    pub(super) fn close_levels_below(&mut self, owner: NodeId) -> bool {
        if self.popup_of(owner).is_none() {
            return false;
        }
        let mut changed = false;
        while self
            .overlays
            .popup
            .is_some_and(|popup| popup.owner != owner)
        {
            self.overlays.popup = self.overlays.popup_parents.pop();
            changed = true;
        }
        if changed {
            self.invalidate_paint(owner);
            self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
            self.redeclare.view_stale = true;
        }
        changed
    }

    /// Closes the innermost menu: a submenu gives the keyboard back to the
    /// menu it opened from, and the outermost closes the popup.
    fn close_submenu(&mut self) -> bool {
        let Some(parent) = self.overlays.popup_parents.pop() else {
            return self.close_popup();
        };
        self.overlays.popup = Some(parent);
        self.invalidate_paint(parent.owner);
        self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        self.redeclare.view_stale = true;
        true
    }

    pub(super) fn close_popup(&mut self) -> bool {
        self.overlays.menu_dwell = None;
        let innermost = self.overlays.popup.take();
        // Focus goes back to where the outermost menu took it from.
        let Some(popup) = self.overlays.popup_parents.drain(..).next().or(innermost) else {
            return false;
        };
        let focusable = |id: &NodeId| self.nodes.get(id).is_some_and(Node::focusable);
        let previous = popup.return_focus.filter(focusable);
        // The panel menu of a tab strip is the strip's button, but it is the
        // tab that asked for it that gets focus back.
        let asked = previous.filter(|id| self.strip_menu(*id) == Some(popup.owner));
        if let Some(target) = asked.or(Some(popup.owner).filter(focusable)).or(previous) {
            self.focus_control(target);
        }
        true
    }

    pub(super) fn open_popup(&mut self, owner: NodeId) -> bool {
        self.open_popup_at(owner, None)
    }

    pub(super) fn open_popup_at(&mut self, owner: NodeId, anchor: Option<Point>) -> bool {
        self.overlays.menu_dwell = None;
        let Some(node) = self.nodes.get(&owner).filter(|node| node.enabled) else {
            return false;
        };
        // A calendar has no rows to highlight: its own cursor is the one.
        let calendar = node.free_popup();
        let selected = match &node.control {
            Control::Combo { selected, .. } => Some(*selected),
            _ => None,
        };
        let highlighted = if calendar {
            0
        } else {
            let Some(items) = self.popup_items(owner) else {
                return false;
            };
            let Some(first) = items.iter().position(|item| item.enabled) else {
                return false;
            };
            // A combo shows its value however it opened. A menu the pointer
            // opened starts with no row lit: the pointer lights the one it
            // goes to, and the first arrow key the first row.
            match selected {
                Some(selected) if items.get(selected).is_some_and(|item| item.enabled) => selected,
                _ if self.focus.keyboard_modality => first,
                _ => usize::MAX,
            }
        };
        // A row of an open menu opens its own beside it, and that menu stays.
        if let Some((parent, index)) = self
            .row_place(owner)
            .filter(|(parent, _)| self.is_submenu(owner) && self.popup_of(*parent).is_some())
        {
            self.close_levels_below(parent);
            let mut outer = self.overlays.popup.take().expect("the parent menu is open");
            outer.highlighted = index;
            self.overlays.popup_parents.push(outer);
            self.overlays.popup = Some(PopupState {
                owner,
                highlighted,
                reveal_highlight: true,
                anchor: None,
                return_focus: None,
            });
            self.invalidate_paint(parent);
            self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
            self.redeclare.view_stale = true;
            return true;
        }
        let return_focus = self.focus.current;
        self.close_popup();
        self.overlays.popup = Some(PopupState {
            owner,
            highlighted,
            reveal_highlight: !calendar,
            anchor,
            return_focus,
        });
        // The menu is what is looked at now: no help comes up over it, and
        // none already up takes the Escape that is meant for the menu.
        self.blur_tooltip();
        if self.nodes[&owner].focusable() {
            self.focus_control(owner);
        } else {
            self.invalidate_paint(owner);
            self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        }
        true
    }

    pub(super) fn choose(&mut self, owner: NodeId, index: usize) -> bool {
        if !self
            .popup_items(owner)
            .and_then(|items| items.get(index))
            .is_some_and(|item| item.enabled)
        {
            return false;
        }
        // An autocomplete field takes the suggestion as its text, caret at the end.
        if self.nodes[&owner].editor.is_some() {
            let label = self.popup_items(owner).unwrap()[index].label.clone();
            self.edit(owner, TextEdit::SelectAll);
            self.edit(owner, TextEdit::Insert(label));
        }
        // A row that opens a submenu is not a pick.
        if let Some(row) = self
            .popup_of(owner)
            .map(|popup| PopupState {
                highlighted: index,
                ..popup
            })
            .and_then(|popup| self.highlighted_row(popup))
            .filter(|row| self.is_submenu(*row))
        {
            return self.open_popup(row);
        }
        // A pick in a submenu is told to the menu it all hangs from, as
        // the way down to it.
        let mut path = vec![index];
        let mut top = owner;
        while self.is_submenu(top)
            && let Some((parent, place)) = self.row_place(top)
        {
            path.push(place);
            top = parent;
        }
        if path.len() == 1 {
            self.queue_update(top, ControlUpdate::Choice(index));
        } else {
            path.reverse();
            self.queue_update(top, ControlUpdate::Path(path));
        }
        self.close_popup();
        true
    }

    /// The typed part of an autocomplete suggestion row, as a byte range of
    /// its label: the first match ignoring case.
    pub(super) fn suggestion_match(&self, row: &Node) -> Option<(usize, usize)> {
        let Control::Choice { .. } = row.control else {
            return None;
        };
        let owner = self.nodes.get(&row.parent?)?.parent?;
        let Control::TextInput {
            value,
            suggestions: Some(_),
            ..
        } = &self.nodes.get(&owner)?.control
        else {
            return None;
        };
        let typed: Vec<char> = value.trim().chars().flat_map(char::to_lowercase).collect();
        if typed.is_empty() {
            return None;
        }
        // Lowercasing can change byte lengths, so compare from every start
        // in the label itself instead of searching a lowercased copy.
        row.text.char_indices().find_map(|(start, _)| {
            let mut wanted = typed.iter();
            let mut next = wanted.next();
            for (offset, character) in row.text[start..].char_indices() {
                for lower in character.to_lowercase() {
                    if next != Some(&lower) {
                        return None;
                    }
                    next = wanted.next();
                }
                if next.is_none() {
                    return Some((start, start + offset + character.len_utf8()));
                }
            }
            None
        })
    }

    pub(super) fn popup_key(&mut self, key: Key) -> Option<bool> {
        let popup = self.overlays.popup?;
        // The keyboard has the menu now, wherever the pointer rests.
        self.overlays.menu_dwell = None;
        if self.nodes.get(&popup.owner).is_some_and(Node::free_popup) {
            return self.widget_popup_key(popup.owner, key);
        }
        // An autocomplete field keeps typing while its list is open: only the
        // arrows and Escape belong to the list, and Enter only with a highlight.
        if self
            .nodes
            .get(&popup.owner)
            .is_some_and(|owner| owner.editor.is_some())
        {
            let items = self.popup_items(popup.owner).map_or(0, <[_]>::len);
            match key {
                // An empty list shows nothing: forget it when the field is left.
                Key::Escape | Key::Tab if items == 0 => {
                    self.close_popup();
                    return None;
                }
                _ if items == 0 => return None,
                Key::Enter if popup.highlighted >= items => {
                    self.close_popup();
                    return None;
                }
                Key::Enter | Key::Escape | Key::Tab | Key::ArrowUp | Key::ArrowDown => {}
                _ => return None,
            }
        }
        let popup = self.overlays.popup?;
        // The arrow that points the reading way opens the submenu of the
        // highlighted row, and the other one goes back out of a submenu. Where
        // there is neither, a menu bar moves to its next or previous menu.
        if matches!(key, Key::ArrowLeft | Key::ArrowRight)
            && self.popup_items(popup.owner).is_some()
            && self.nodes[&popup.owner].editor.is_none()
        {
            let rtl = self.nodes[&popup.owner].resolved.rtl();
            let inward = (key == Key::ArrowRight) != rtl;
            if inward {
                let row = self
                    .highlighted_row(popup)
                    .filter(|row| self.is_submenu(*row) && self.nodes[row].enabled);
                if let Some(row) = row {
                    return Some(self.open_popup(row));
                }
            } else if !self.overlays.popup_parents.is_empty() {
                return Some(self.close_submenu());
            }
            return self.step_menu_bar(inward);
        }
        match key {
            Key::Escape => Some(self.close_submenu()),
            Key::Tab => {
                self.close_popup();
                None
            }
            Key::Enter | Key::Space => Some(self.choose(popup.owner, popup.highlighted)),
            Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End => {
                let enabled: Vec<_> = self
                    .popup_items(popup.owner)?
                    .iter()
                    .enumerate()
                    .filter_map(|(i, item)| item.enabled.then_some(i))
                    .collect();
                if enabled.is_empty() {
                    return Some(self.close_popup());
                }
                let current = enabled.iter().position(|index| *index == popup.highlighted);
                let index = match (key, current) {
                    (Key::Home, _) => 0,
                    (Key::End, _) => enabled.len() - 1,
                    // Nothing highlighted yet: Down enters at the top, Up at the bottom.
                    (Key::ArrowUp, None) => enabled.len() - 1,
                    (_, None) => 0,
                    (Key::ArrowUp, Some(current)) => (current + enabled.len() - 1) % enabled.len(),
                    (_, Some(current)) => (current + 1) % enabled.len(),
                };
                self.overlays.popup.as_mut().unwrap().highlighted = enabled[index];
                self.overlays.popup.as_mut().unwrap().reveal_highlight = true;
                self.invalidate_paint(popup.owner);
                Some(true)
            }
            _ => None,
        }
    }
}
