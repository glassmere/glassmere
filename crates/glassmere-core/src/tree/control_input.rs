//! Input for the built-in controls: text fields and selectable text,
//! sliders, number fields, and the popups of combo boxes, menus, menu bars
//! and autocomplete fields. `control_event` and `control_action` are tried
//! after the more specific handlers in `handle_event` and `handle_action`.

use super::*;
use crate::TextMove;
use crate::controls::slider_track;
use crate::editor::{paragraph_around, word_around};
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use glassmere_scene::Affinity;

/// What a text field holds between declarations.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct FieldState {
    pub text: String,
    /// The text is the user's typing rather than what the field wrote itself.
    pub draft: bool,
    pub number: Option<NumericValue>,
    pub focused: bool,
    /// A password field showing its text.
    pub revealed: bool,
}

impl Context {
    /// Drops the composition of every editor but `keep`, and of `keep` too
    /// when it can no longer take a commit.
    pub(super) fn cancel_compositions_except(&mut self, keep: Option<NodeId>) {
        if self.touch.may_pan {
            return;
        }
        let mut changed = Vec::new();
        for (id, node) in &mut self.nodes {
            let read_only = matches!(
                node.control,
                Control::TextArea {
                    read_only: true,
                    ..
                } | Control::RichEditor {
                    read_only: true,
                    ..
                }
            );
            if Some(*id) == keep && node.enabled && !read_only {
                continue;
            }
            let mut cancelled = node
                .editor
                .as_mut()
                .is_some_and(|editor| editor.cancel_composition());
            cancelled |= node.area.as_mut().is_some_and(|area| area.drop_preedit());
            cancelled |= node
                .rich_editor
                .as_mut()
                .is_some_and(|rich| rich.drop_preedit());
            if cancelled {
                changed.push(*id);
            }
        }
        for id in changed {
            self.invalidate_paint(id);
        }
    }

    pub(super) fn edit(&mut self, id: NodeId, edit: TextEdit) -> bool {
        let Some(node) = self.nodes.get_mut(&id).filter(|node| node.enabled) else {
            return false;
        };
        // Selected and copied, never edited.
        if node.read_only()
            && !matches!(
                edit,
                TextEdit::Move { .. } | TextEdit::Select { .. } | TextEdit::SelectAll
            )
        {
            return false;
        }
        let Some(editor) = &mut node.editor else {
            return false;
        };
        editor.visual = self.config.caret_movement == crate::CaretMovement::Visual;
        let old_text = editor.text.clone();
        if !editor.apply(edit) {
            return false;
        }
        if old_text != editor.text {
            let text = editor.text.clone();
            // Typing offers suggestions; nothing is highlighted, so Enter
            // still submits what was typed.
            let suggests = matches!(
                node.control,
                Control::TextInput {
                    suggestions: Some(_),
                    ..
                }
            );
            self.queue_update(id, ControlUpdate::Text(text));
            if suggests {
                self.overlays.popup_parents.clear();
                self.overlays.popup = Some(PopupState {
                    owner: id,
                    highlighted: usize::MAX,
                    reveal_highlight: false,
                    anchor: None,
                    return_focus: None,
                });
            }
        }
        self.pending |= Dirty::ACCESSIBILITY;
        self.invalidate_paint(id);
        true
    }

    /// A number asked of a widget of the application's own, which hears it as
    /// `UiEvent::SetNumber`. A step is the number the widget declared, moved
    /// by its step; either way it stays in the widget's range.
    fn custom_number(&mut self, id: NodeId, action: &Action) -> bool {
        let numeric = self.nodes[&id]
            .custom
            .as_ref()
            .and_then(|widget| widget.semantics.numeric);
        let number = match (action, numeric) {
            (Action::SetNumber(number), _) if !number.is_finite() => return false,
            (Action::SetNumber(number), Some(range)) => number.max(range.min).min(range.max),
            (Action::SetNumber(number), None) => *number,
            (Action::Increment, Some(range)) => (range.value + range.step).min(range.max),
            (Action::Decrement, Some(range)) => (range.value - range.step).max(range.min),
            _ => return false,
        };
        // A widget with nothing to answer with has no handler to take it.
        if self.nodes[&id].handler.is_none() {
            return false;
        }
        self.send_to_area(id, crate::UiEvent::SetNumber(number));
        true
    }

    fn set_number(&mut self, id: NodeId, number: f64) -> bool {
        let Some(node) = self.nodes.get_mut(&id).filter(|node| node.enabled) else {
            return false;
        };
        if node.kind != Kind::Slider || !number.is_finite() {
            return false;
        }
        let Control::Widget(widget) = &mut node.control else {
            return false;
        };
        let Some(next) = widget.set_number(number) else {
            return false;
        };
        self.queue_update(id, ControlUpdate::Number(next));
        self.pending |= Dirty::ACCESSIBILITY;
        self.invalidate_paint(id);
        true
    }

    fn slider_pointer(&mut self, id: NodeId, position: Point) -> bool {
        let node = &self.nodes[&id];
        let Some((_, (low, high))) = node.slider() else {
            return false;
        };
        let track = slider_track(node.bounds);
        let fraction = ((position.x - track.x) / track.width).clamp(0.0, 1.0);
        // A right-to-left slider has its minimum on the right.
        let fraction = if node.resolved.rtl() {
            1.0 - fraction
        } else {
            fraction
        };
        self.set_number(id, low + f64::from(fraction) * (high - low))
    }

    /// The thumb of a range slider that a press at `position` takes: the
    /// nearer of its two, and of two on top of each other the one that can
    /// move toward the press. Anything else is taken as it is.
    fn range_thumb_at(&self, id: NodeId, position: Point) -> NodeId {
        let Some(owner) = self.nodes[&id]
            .parent
            .filter(|parent| self.nodes[parent].kind == Kind::RangeSlider)
        else {
            return id;
        };
        let [low, high] = self.nodes[&owner].children[..] else {
            return id;
        };
        let x = |thumb: NodeId| {
            let node = &self.nodes[&thumb];
            let Some((value, (from, to))) = node.range_thumb() else {
                return node.bounds.x;
            };
            let fraction = ((value - from) / (to - from)) as f32;
            let track = slider_track(node.bounds);
            track.x
                + track.width
                    * if node.resolved.rtl() {
                        1.0 - fraction
                    } else {
                        fraction
                    }
        };
        let (near, far) = (x(low) - position.x, x(high) - position.x);
        match near.abs().total_cmp(&far.abs()) {
            core::cmp::Ordering::Less => low,
            core::cmp::Ordering::Greater => high,
            // On the thumbs or midway between them: toward the greater value.
            core::cmp::Ordering::Equal => {
                let greater_is_right = !self.nodes[&low].resolved.rtl();
                if (position.x > x(low)) == greater_is_right {
                    high
                } else {
                    low
                }
            }
        }
    }

    pub(super) fn editor_pointer(&mut self, id: NodeId, position: Point, extend: bool) -> bool {
        let node = &self.nodes[&id];
        let Some(editor) = &node.editor else {
            return false;
        };
        // A label's text is where it is drawn; a field's is its scrolled content box.
        let origin = if node.read_only() {
            let text = self.text_place(node).0;
            Point {
                x: text.x,
                y: text.y,
            }
        } else {
            Point {
                x: node.bounds.x + node.style.inset() - editor.scroll_x + editor.align_x,
                y: node.bounds.y + node.style.inset(),
            }
        };
        let local = Point {
            x: position.x - origin.x,
            y: position.y - origin.y,
        };
        let (cursor, affinity) = editor.geometry.hit_affinity(local);
        let cursor = editor.display_offset(cursor);
        // A word or paragraph taken by a double or triple press stays selected
        // while the pointer moves; the selection grows from it by character.
        let taken = self
            .input
            .taken_range
            .as_ref()
            .filter(|(taken, _)| extend && *taken == id)
            .map(|(_, range)| range.clone());
        let (anchor, cursor, affinity) = match taken {
            Some(range) if cursor < range.start => (range.end, cursor, affinity),
            Some(range) if cursor > range.end => (range.start, cursor, affinity),
            Some(range) => (range.start, range.end, Affinity::Upstream),
            None if extend => (editor.selection.anchor, cursor, affinity),
            None => (cursor, cursor, affinity),
        };
        let changed = self.edit(id, TextEdit::Select { anchor, cursor });
        // The caret shows on the side of the character that was clicked.
        if let Some(editor) = self
            .nodes
            .get_mut(&id)
            .and_then(|node| node.editor.as_mut())
            && editor.affinity != affinity
        {
            editor.affinity = affinity;
            self.invalidate_paint(id);
            return true;
        }
        changed
    }

    /// A double click (a word) or a triple click (a paragraph) in a selectable
    /// label or a text field. A password field gives no word boundaries away,
    /// so either takes all of it.
    fn select_around(&mut self, id: NodeId, position: Point, paragraph: bool) {
        // The press places the caret where the pointer is, on the side of the
        // character it hit.
        self.editor_pointer(id, position, false);
        let Some(editor) = self.nodes.get(&id).and_then(|node| node.editor.as_ref()) else {
            return;
        };
        let (at, hit) = (editor.selection.cursor, editor.affinity);
        let range = if paragraph || editor.masked {
            paragraph_around(&editor.text, at)
        } else {
            word_around(&editor.text, at, hit == Affinity::Upstream)
        };
        self.edit(
            id,
            TextEdit::Select {
                anchor: range.start,
                cursor: range.end,
            },
        );
        // Kept while the press is held, for the drag that may follow.
        self.input.taken_range = Some((id, range));
        // The end of a word that ends a wrapped line stays on that line, so
        // Home, End and Shift + Up and Down start from where the word is. The
        // range is empty only in text of nothing but line breaks, which has no
        // character for the caret to be on a side of.
        if let Some(editor) = self
            .nodes
            .get_mut(&id)
            .and_then(|node| node.editor.as_mut())
        {
            editor.affinity = Affinity::Upstream;
        }
    }

    /// Shift + Up or Down in a selectable label: the end of the selection one
    /// line on. False when there is no line there, so that the key goes on to
    /// scroll the view as before.
    fn select_by_line(&mut self, id: NodeId, down: bool) -> bool {
        let Some(editor) = self
            .nodes
            .get_mut(&id)
            .and_then(|node| node.editor.as_mut())
        else {
            return false;
        };
        if !editor.move_vertically(down, true) {
            return false;
        }
        self.pending |= Dirty::ACCESSIBILITY;
        self.invalidate_paint(id);
        true
    }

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
        if self.nodes.get(&popup.owner).is_some_and(Node::focusable) {
            self.focus_control(popup.owner);
        } else if let Some(previous) = popup
            .return_focus
            .filter(|id| self.nodes.get(id).is_some_and(Node::focusable))
        {
            self.focus_control(previous);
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
            Control::Combo { selected, .. } => *selected,
            _ => 0,
        };
        let highlighted = if calendar {
            0
        } else {
            let Some(items) = self.popup_items(owner) else {
                return false;
            };
            if items.get(selected).is_some_and(|item| item.enabled) {
                selected
            } else if let Some(index) = items.iter().position(|item| item.enabled) {
                index
            } else {
                return false;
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
        if self.nodes[&owner].focusable() {
            self.focus_control(owner);
        } else {
            self.invalidate_paint(owner);
            self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        }
        true
    }

    fn choose(&mut self, owner: NodeId, index: usize) -> bool {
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

    /// Where a slider's thumb is now: the value it was declared with, or
    /// the one the user moved it to since.
    pub(crate) fn slider_number(&self, id: NodeId) -> Option<f64> {
        Some(self.nodes.get(&id)?.slider()?.0.value)
    }

    /// A text field's current text, its declared number and whether it has focus.
    pub(crate) fn field_state(&self, id: NodeId) -> Option<FieldState> {
        let node = self.nodes.get(&id)?;
        let Control::TextInput {
            value,
            number,
            draft,
            ..
        } = &node.control
        else {
            return None;
        };
        let editor = node.editor.as_ref()?;
        let (text, revealed) = (editor.text.clone(), editor.revealed);
        Some(FieldState {
            revealed,
            // Typed since the field last declared its text, or still being typed.
            draft: *draft || text != *value,
            text,
            number: *number,
            focused: self.focus.current == Some(id),
        })
    }

    /// Queues steps for a number field; several between two frames add up.
    pub(super) fn step_number(&mut self, id: NodeId, steps: f64) -> bool {
        let numeric = self.nodes.get(&id).is_some_and(|node| {
            node.enabled
                && matches!(
                    node.control,
                    Control::TextInput {
                        number: Some(_),
                        ..
                    }
                )
        });
        if !numeric {
            return false;
        }
        let queued = match self.dispatch.updates.get(&id) {
            Some(ControlUpdate::Number(queued)) => *queued,
            _ => 0.0,
        };
        self.queue_update(id, ControlUpdate::Number(queued + steps));
        true
    }

    /// The password field beside the reveal button `id`.
    pub(super) fn reveal_field(&self, id: NodeId) -> Option<NodeId> {
        let node = self.nodes.get(&id)?;
        if !matches!(node.control, Control::Reveal { .. }) {
            return None;
        }
        self.nodes
            .get(&node.parent?)?
            .children_by_key
            .get(&WidgetKey::named("$field"))
            .copied()
    }

    /// Shows or hides the text of the password field beside the reveal
    /// button `id`. The button has no handler, so its click makes the view
    /// stale and the next declaration names the button for what it now does.
    fn toggle_reveal(&mut self, id: NodeId) {
        let Some(field) = self.reveal_field(id) else {
            return;
        };
        if let Some(editor) = self
            .nodes
            .get_mut(&field)
            .and_then(|node| node.editor.as_mut())
        {
            editor.revealed = !editor.revealed;
            editor.masked = !editor.revealed;
            self.invalidate_paint(field);
        }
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

    fn popup_key(&mut self, key: Key) -> Option<bool> {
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

    /// A key for the focused control that has an editor: a text field or
    /// selectable text.
    fn editor_key(&mut self, id: NodeId, key: Key, shift: bool) -> Option<bool> {
        let node = &self.nodes[&id];
        let read_only = node.read_only();
        let composing = node
            .editor
            .as_ref()
            .is_some_and(|editor| editor.composing());
        let steps = match key {
            Key::ArrowUp => 1.0,
            Key::ArrowDown => -1.0,
            Key::PageUp => 10.0,
            Key::PageDown => -10.0,
            _ => 0.0,
        };
        if steps != 0.0 && self.step_number(id, steps) {
            return Some(true);
        }
        // Down reopens the suggestions of an autocomplete field.
        if key == Key::ArrowDown && self.open_popup(id) {
            return Some(true);
        }
        // A label draws no caret, so Up and Down alone have nothing
        // to move and keep scrolling. With Shift they extend the
        // selection by a line, and where they cannot (the first or
        // last line, a label of one line) they scroll as they did.
        if read_only && shift && matches!(key, Key::ArrowUp | Key::ArrowDown) {
            return self
                .select_by_line(id, key == Key::ArrowDown)
                .then_some(true);
        }
        let edit = match key {
            Key::ArrowLeft => TextEdit::Move {
                direction: TextMove::Left,
                select: shift,
                word: false,
            },
            Key::ArrowRight => TextEdit::Move {
                direction: TextMove::Right,
                select: shift,
                word: false,
            },
            Key::Home => TextEdit::Move {
                direction: TextMove::Start,
                select: shift,
                word: false,
            },
            Key::End => TextEdit::Move {
                direction: TextMove::End,
                select: shift,
                word: false,
            },
            Key::Backspace if !read_only => TextEdit::Backspace { word: false },
            Key::Delete if !read_only => TextEdit::Delete { word: false },
            // Otherwise a dialog or popup around the field takes it.
            Key::Escape if composing => TextEdit::CancelComposition,
            Key::Enter if !read_only => {
                self.queue_submit(id);
                return Some(true);
            }
            _ => return None,
        };
        Some(self.edit(id, edit))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MonospaceMeasurer;
    use glassmere_scene::{Affinity, Size};

    fn declare(context: &mut Context) {
        context.run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
            for key in ["a", "b", "c", "d"] {
                ui.keyed(key, |ui| {
                    ui.text_input("Name", "text", |_| ());
                });
            }
        });
    }

    fn painted(context: &Context, id: NodeId) -> bool {
        context.nodes[&id].paint_cache.is_some()
    }

    fn editor(context: &mut Context, id: NodeId) -> &mut Editor {
        live_mut(&mut context.nodes, id).editor.as_mut().unwrap()
    }

    fn preedit(editor: &mut Editor) {
        editor.apply(TextEdit::Preedit {
            text: "\u{306b}".into(),
            selection: None,
        });
    }

    #[test]
    fn the_sweep_cancels_the_other_fields_and_repaints_those_that_changed() {
        let mut context = Context::new();
        declare(&mut context);
        let [a, b, c, d] = ["a", "b", "c", "d"].map(|key| context.find(&[key]).unwrap());
        context.focus.current = Some(b);
        declare(&mut context);
        for id in [a, b, c, d] {
            assert!(painted(&context, id));
        }

        // A composes; B, the focused field, composes and sits at a boundary;
        // C only sits at one; D has nothing to lose.
        preedit(editor(&mut context, a));
        preedit(editor(&mut context, b));
        editor(&mut context, b).affinity = Affinity::Upstream;
        editor(&mut context, c).affinity = Affinity::Upstream;
        context.cancel_compositions_except(Some(b));

        assert!(!editor(&mut context, a).composing());
        assert_eq!(editor(&mut context, a).affinity, Affinity::Downstream);
        assert_eq!(editor(&mut context, c).affinity, Affinity::Downstream);
        assert!(!painted(&context, a) && !painted(&context, c));
        assert!(editor(&mut context, b).composing());
        assert_eq!(editor(&mut context, b).affinity, Affinity::Upstream);
        assert!(painted(&context, b) && painted(&context, d));

        // Nothing is left to cancel, so nothing is painted again.
        declare(&mut context);
        for id in [a, b, c, d] {
            assert!(painted(&context, id));
        }
        context.cancel_compositions_except(Some(b));
        for id in [a, b, c, d] {
            assert!(painted(&context, id));
        }
        assert!(editor(&mut context, b).composing());

        // With no field kept, the focused one goes too.
        context.cancel_compositions_except(None);
        assert!(!editor(&mut context, b).composing());
        assert_eq!(editor(&mut context, b).affinity, Affinity::Downstream);
        assert!(!painted(&context, b));
        assert!(painted(&context, a) && painted(&context, c) && painted(&context, d));
    }

    #[test]
    fn a_press_on_nothing_takes_the_focus_and_the_composition_with_it() {
        let mut context = Context::new();
        declare(&mut context);
        let a = context.find(&["a"]).unwrap();
        context.focus_control(a);
        preedit(editor(&mut context, a));

        assert!(context.event(Event::pointer_down()));
        assert_eq!(context.focus.current, None);
        assert!(!editor(&mut context, a).composing());
    }

    #[test]
    fn the_window_losing_the_focus_cancels_every_composition() {
        let mut context = Context::new();
        declare(&mut context);
        let [a, b] = ["a", "b"].map(|key| context.find(&[key]).unwrap());
        // No field has the focus, so nothing moves it away.
        context.focus.current = None;
        preedit(editor(&mut context, a));
        preedit(editor(&mut context, b));

        context.event(Event::FocusLost);
        assert!(!editor(&mut context, a).composing());
        assert!(!editor(&mut context, b).composing());
    }

    #[test]
    fn a_field_holds_the_text_it_was_declared_with_less_its_control_characters() {
        for (value, held) in [
            ("", ""),
            ("plain", "plain"),
            ("a\tb\r\nc\u{7}d", "a b  cd"),
            ("x\u{85}y\u{7f}", "xy"),
            ("é£©¡ end", "é£©¡ end"),
        ] {
            let mut context = Context::new();
            context.run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
                ui.keyed("field", |ui| {
                    ui.text_input("Field", value, |_| ());
                });
            });
            let id = context.find(&["field"]).unwrap();
            let Control::TextInput {
                value: declared, ..
            } = &context.nodes[&id].control
            else {
                panic!("not a text field");
            };
            assert_eq!(declared, held);
            let state = context.field_state(id).unwrap();
            assert_eq!(state.text, held);
            assert!(!state.draft, "{value:?} reads as typed");
        }
    }
}
