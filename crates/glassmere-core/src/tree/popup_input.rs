//! The popups of combo boxes, menus, menu bars, context menus and autocomplete
//! fields: which are open, opening and closing them, their keys and what a pick does.

use super::*;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

/// How many items a popup can have and still declare a row for every one.
const WHOLE_POPUP: usize = 100;

/// What a key does to the innermost open popup.
enum PopupAction {
    /// The widget whose panel it is answers the key.
    Widget,
    /// A list that showed nothing for the key is closed, and the key goes on.
    Forget,
    /// Opens the submenu of this row.
    Open(NodeId),
    /// Closes the innermost menu.
    Back,
    /// Opens the menu of this heading of the menu bar.
    Heading(NodeId),
    /// Closes the popup, and the key goes on to move the focus.
    Leave,
    Choose,
    /// Moves the highlight.
    Move,
}

impl Context {
    /// Whether only the rows in view of the popup over `items` are declared.
    /// A short one has them all, so that whatever reads the tree finds each.
    pub(crate) fn shows_part_of(&self, items: &[crate::MenuItem]) -> bool {
        #[cfg(test)]
        if self.overlays.whole_popups {
            return false;
        }
        items.len() > WHOLE_POPUP
    }

    /// The items of the popup that `owner` opens.
    pub(super) fn popup_items(&self, owner: NodeId) -> Option<&[crate::MenuItem]> {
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

    /// The style of plain text inside `id`, on one line, or `None` once it is
    /// gone.
    pub(crate) fn text_inside(&self, id: NodeId) -> Option<TextStyle> {
        let node = self.nodes.get(&id)?;
        Some(node.resolved.text_style(glassmere_scene::TextWrap::None))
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

    /// The heading before or after the one whose menu is open, round at the
    /// ends. None where there is no menu bar to move along.
    fn menu_bar_neighbour(&self, forward: bool) -> Option<NodeId> {
        let open = self.popup_levels().next()?.owner;
        let headings = self.menu_headings(open);
        let index = headings.iter().position(|id| *id == open)?;
        let step = if forward { 1 } else { headings.len() - 1 };
        let next = headings[(index + step) % headings.len()];
        (next != open).then_some(next)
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

    /// Whether `key` is for what the innermost open popup holds once it is
    /// declared, and it was opened since the last declaration: a row of a
    /// menu, which may open one of its own, or a date picker's calendar. So is
    /// a row that a key went to outside what was in view. The items of a list
    /// are known without its rows. A calendar that was closed is there until
    /// the next declaration, and one that a key opened before then would go on
    /// from the day that one was on.
    pub(super) fn ahead_of_popup(&self, key: Key) -> bool {
        let calendar = |id| {
            let mut children = self.nodes[&id].children.iter();
            self.nodes[&id].free_popup()
                && children.any(|child| self.nodes[child].kind == Kind::Popup)
        };
        if self.overlays.popup.is_none() && self.focus.current.is_some_and(calendar) {
            return true;
        }
        self.overlays.popup.is_some_and(|popup| {
            let items = self.popup_items(popup.owner).map_or(0, <[_]>::len);
            let missing = popup.highlighted < items && self.highlighted_row(popup).is_none();
            (missing || !self.declaration.popup_owners.contains(&popup.owner))
                && self.nodes.get(&popup.owner).is_some_and(|owner| {
                    if owner.free_popup() {
                        return !matches!(key, Key::Escape | Key::Tab);
                    }
                    matches!(
                        owner.control,
                        Control::Menu { .. }
                            | Control::Submenu { .. }
                            | Control::ContextMenu { .. }
                    ) && matches!(
                        key,
                        Key::Enter | Key::Space | Key::ArrowLeft | Key::ArrowRight
                    )
                })
        })
    }

    /// Whether `key` goes to the suggestions of the field `id` or to the
    /// matches of the palette whose query it is. Enter in a field with
    /// suggestions submits what was just typed.
    pub(super) fn matches_key(&self, id: NodeId, key: Key) -> bool {
        match key {
            Key::ArrowUp | Key::ArrowDown => {
                self.popup_items(id).is_some() || self.palette_query(id)
            }
            Key::Escape => self.popup_items(id).is_some(),
            Key::Enter => self.palette_query(id),
            _ => false,
        }
    }

    /// Whether the field `id` has only just been given the focus and has its
    /// suggestions once it is declared with it, as a time field does.
    pub(super) fn ahead_of_suggestions(&self, id: NodeId) -> bool {
        self.commits_text(id)
            && self.popup_items(id).is_some_and(<[_]>::is_empty)
            && self.declaration.interaction.focused != Some(id)
    }

    /// The owner of the popup `row` is a row of, and the index of its item.
    pub(super) fn row_place(&self, row: NodeId) -> Option<(NodeId, usize)> {
        let node = self.nodes.get(&row)?;
        let (Control::Choice { index, .. } | Control::Submenu { index, .. }) = node.control else {
            return None;
        };
        let panel = self.nodes.get(&node.parent?)?;
        if panel.kind != Kind::Popup {
            return None;
        }
        Some((panel.parent?, index))
    }

    /// Whether `id` is part of an open menu or list, rather than of a panel
    /// that has widgets of its own to focus.
    pub(super) fn in_menu(&self, id: NodeId) -> bool {
        self.path_to(id).iter().any(|id| {
            let node = &self.nodes[id];
            let free = |owner: NodeId| self.nodes[&owner].free_popup();
            node.kind == Kind::Popup && !node.parent.is_some_and(free)
        })
    }

    pub(super) fn is_submenu(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|node| matches!(node.control, Control::Submenu { .. }))
    }

    /// The row a popup has highlighted.
    pub(super) fn highlighted_row(&self, popup: PopupState) -> Option<NodeId> {
        let panel = self
            .nodes
            .get(&popup.owner)?
            .children
            .iter()
            .find(|child| self.nodes[*child].kind == Kind::Popup)?;
        let key = WidgetKey::Named(popup.highlighted.to_string());
        self.nodes[panel].child_by_key(&self.nodes, &key).copied()
    }

    /// Has the keyboard go on from row `index` of the open menu `owner` owns.
    /// False when that menu is not open.
    pub(super) fn highlight_row(&mut self, owner: NodeId, index: usize, reveal: bool) -> bool {
        if self.popup_of(owner).is_none() {
            return false;
        }
        self.overlays.menu_dwell = None;
        self.close_levels_below(owner);
        let popup = self.overlays.popup.as_mut().unwrap();
        popup.highlighted = index;
        popup.reveal_highlight = reveal;
        self.invalidate_paint(owner);
        self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        self.redeclare.view_stale = true;
        true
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

    /// Closes the open menus on a press outside their panels and the owner of
    /// the outermost, which toggles by itself.
    pub(super) fn dismiss_outside_popup(&mut self) {
        let Some(position) = self.pointer.position else {
            return;
        };
        let Some(outermost) = self.popup_levels().next() else {
            return;
        };
        let inside = self
            .popup_panels()
            .iter()
            .any(|panel| self.nodes[panel].clip.contains(position));
        if !inside && self.hit_test(position) != Some(outermost.owner) {
            self.close_popup();
        }
    }

    pub(super) fn close_popup(&mut self) -> bool {
        self.overlays.menu_dwell = None;
        let innermost = self.overlays.popup.take();
        // Focus goes back to where the outermost menu took it from.
        let Some(popup) = self.overlays.popup_parents.drain(..).next().or(innermost) else {
            return false;
        };
        // The view declares the list, so it has to run to take it away, even
        // when the pick sends no message.
        self.redeclare.view_stale = true;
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

    /// The keyboard is an open menu's while the focus is where opening it put
    /// it. One that the focus leaves for `to` without a press outside or a
    /// key, as the application and assistive technology can move it, closes.
    pub(super) fn leave_popup(&mut self, to: Option<NodeId>) {
        let Some(popup) = self.popup_levels().next() else {
            return;
        };
        let focusable = self.nodes.get(&popup.owner).is_some_and(Node::focusable);
        let stayed = to.is_some_and(|to| self.within(to, popup.owner))
            || !focusable && (to.is_none() || to == popup.return_focus);
        if !stayed {
            self.forget_popups(popup.owner);
        }
    }

    /// Closes the open menus, the outermost of them `owner`'s, and leaves the
    /// focus where it is.
    pub(super) fn forget_popups(&mut self, owner: NodeId) {
        self.overlays.popup = None;
        self.overlays.popup_parents.clear();
        self.overlays.menu_dwell = None;
        self.invalidate_paint(owner);
        self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        // The view declares the rows, so it has to run to take them away.
        self.redeclare.view_stale = true;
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
        // What asks for this menu may have the focus by now, as a tab does,
        // and then the menu that was open has none to give back.
        let elsewhere = |open: &NodeId| {
            let panels = self.popup_panels();
            let inside = |id| id == *open || panels.iter().any(|panel| self.within(id, *panel));
            self.focus.current.is_some_and(|id| !inside(id))
        };
        let open = self.popup_levels().next().map(|popup| popup.owner);
        if let Some(open) = open.filter(elsewhere) {
            self.forget_popups(open);
        } else {
            self.close_popup();
        }
        self.overlays.popup = Some(PopupState {
            owner,
            highlighted,
            reveal_highlight: !calendar,
            anchor,
            return_focus: self.focus.current,
        });
        // The view declares the rows, so it has to run, also when the same
        // input left a field that sends nothing. A menu that was open here
        // moves to the new `anchor`.
        self.redeclare.view_stale = true;
        self.paint.geometry_dirty = true;
        // The menu is what is looked at now: no help comes up over it, and
        // none already up takes the Escape that is meant for the menu.
        self.blur_tooltip();
        if self.nodes[&owner].focusable() {
            // A key that is held on the owner would close the menu.
            self.input.keyboard_pressed = None;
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

    /// What `key` does to the open popup, `None` with none open or for a key
    /// it has nothing to do with. [`popup_key`](Self::popup_key) does what
    /// this answers and [`popup_takes`](Self::popup_takes) asks it, so that
    /// the two cannot differ.
    fn popup_action(&self, key: Key) -> Option<PopupAction> {
        let popup = self.overlays.popup?;
        let owner = self.nodes.get(&popup.owner)?;
        if owner.free_popup() {
            return Some(PopupAction::Widget);
        }
        // An autocomplete field keeps typing while its list is open: only the
        // arrows and Escape belong to the list, and Enter only with a highlight.
        let field = owner.editor.is_some();
        if field {
            let items = self.popup_items(popup.owner).map_or(0, <[_]>::len);
            match key {
                // An empty list shows nothing: forget it when the field is left.
                Key::Escape | Key::Tab if items == 0 => return Some(PopupAction::Forget),
                // The field sends what was typed. An empty list is forgotten
                // too: what is suggested after that was not asked for.
                Key::Enter if popup.highlighted >= items => return Some(PopupAction::Forget),
                _ if items == 0 => return None,
                Key::Enter | Key::Escape | Key::Tab | Key::ArrowUp | Key::ArrowDown => {}
                _ => return None,
            }
        }
        // The arrow that points the reading way opens the submenu of the
        // highlighted row, and the other one goes back out of a submenu. Where
        // there is neither, a menu bar moves to its next or previous menu.
        if matches!(key, Key::ArrowLeft | Key::ArrowRight)
            && self.popup_items(popup.owner).is_some()
            && !field
        {
            let inward = (key == Key::ArrowRight) != owner.resolved.rtl();
            if inward {
                let row = self
                    .highlighted_row(popup)
                    .filter(|row| self.is_submenu(*row) && self.nodes[row].enabled);
                if let Some(row) = row {
                    return Some(PopupAction::Open(row));
                }
            } else if !self.overlays.popup_parents.is_empty() {
                return Some(PopupAction::Back);
            }
            return (self.menu_bar_neighbour(inward)).map(PopupAction::Heading);
        }
        match key {
            Key::Escape => Some(PopupAction::Back),
            Key::Tab => Some(PopupAction::Leave),
            Key::Enter | Key::Space => Some(PopupAction::Choose),
            Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End => Some(PopupAction::Move),
            _ => None,
        }
    }

    /// Whether `shortcut` is a plain key that the open popup uses, which no
    /// command and no widget is then offered: the host goes on to the key
    /// press, and the popup answers that.
    pub(super) fn popup_takes(&self, shortcut: &crate::Shortcut) -> bool {
        let crate::ShortcutKey::Named(key) = shortcut.key else {
            return false;
        };
        // Shift+Tab leaves a popup as Tab does.
        if shortcut.control
            || shortcut.alt
            || shortcut.super_key
            || (shortcut.shift && key != Key::Tab)
        {
            return false;
        }
        match self.popup_action(key) {
            Some(PopupAction::Forget) => false,
            Some(PopupAction::Widget) => self.overlays.popup.is_some_and(|popup| {
                matches!(&self.nodes[&popup.owner].control,
                    Control::Widget(widget) if widget.popup_claims(key))
            }),
            Some(_) => true,
            // The rows of a menu that was only just opened are not declared,
            // so which of them has a submenu is not known yet.
            None => {
                matches!(key, Key::ArrowLeft | Key::ArrowRight)
                    && self.overlays.popup.is_some()
                    && self.ahead_of_popup(key)
            }
        }
    }

    pub(super) fn popup_key(&mut self, key: Key) -> Option<bool> {
        let popup = self.overlays.popup?;
        // The keyboard has the menu now, wherever the pointer rests.
        self.overlays.menu_dwell = None;
        match self.popup_action(key)? {
            PopupAction::Widget => self.widget_popup_key(popup.owner, key),
            PopupAction::Forget => {
                self.close_popup();
                None
            }
            PopupAction::Open(row) => Some(self.open_popup(row)),
            PopupAction::Back => Some(self.close_submenu()),
            PopupAction::Heading(next) => Some(self.open_popup(next)),
            PopupAction::Leave => {
                self.close_popup();
                None
            }
            PopupAction::Choose => Some(self.choose(popup.owner, popup.highlighted)),
            PopupAction::Move => {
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
        }
    }
}

#[cfg(test)]
mod tests;
