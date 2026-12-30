//! Input for lists, trees and grids: presses and keys on a collection and
//! its rows become `CollectionInput` that is queued for the collection to
//! resolve. Also the state a grid keeps between declarations and the delay
//! its typed filters wait out.

use super::*;
use crate::collection::{
    CollectionInput, CollectionKind, FILTER_DELAY, FilterNote, FilterTimer, GridNode, ListAnchor,
};
use alloc::vec::Vec;

impl Context {
    /// Records what a grid's view wants of its filters. The next batch
    /// starts or fires their delay.
    pub(crate) fn note_grid_filters(&self, rows: NodeId, note: FilterNote) {
        self.collections
            .grid_filters
            .borrow_mut()
            .push((rows, note));
    }

    /// Starts or restarts the filter delays of the grids that declared
    /// filters since the last batch. Firing is in `due_grid_filters`.
    pub(crate) fn start_grid_timers(&mut self) {
        let now = self.now;
        for (rows, note) in core::mem::take(&mut *self.collections.grid_filters.borrow_mut()) {
            match note {
                FilterNote::Applied => {
                    self.collections.grid_timers.remove(&rows);
                }
                // Sent without a delay: remembered as fired, so a model that
                // stays behind them is not sent them again.
                FilterNote::Sent(filters) => {
                    self.collections.grid_timers.insert(
                        rows,
                        FilterTimer {
                            due: now,
                            filters,
                            fired: true,
                        },
                    );
                }
                // A declaration may still report filters that have just fired;
                // only different filters start a new delay.
                FilterNote::Waiting(filters) => {
                    if self
                        .collections
                        .grid_timers
                        .get(&rows)
                        .is_none_or(|timer| timer.filters != filters)
                    {
                        let due = now + FILTER_DELAY;
                        self.collections.grid_timers.insert(
                            rows,
                            FilterTimer {
                                due,
                                filters,
                                fired: false,
                            },
                        );
                    }
                }
            }
        }
    }

    /// Whether a collection's lost selection is news: `lost` is the selected
    /// id its model no longer has, if any. Each lost id is reported once.
    pub(crate) fn report_lost_selection(&self, rows: NodeId, lost: Option<crate::ItemId>) -> bool {
        let mut reported = self.collections.lost_selections.borrow_mut();
        match lost {
            Some(id) => reported.insert(rows, id) != Some(id),
            None => {
                reported.remove(&rows);
                false
            }
        }
    }

    /// The top row of a message-form list as its last declaration left it.
    pub(crate) fn list_anchor(&self, rows: NodeId) -> Option<ListAnchor> {
        self.collections.list_anchors.borrow().get(&rows).copied()
    }

    pub(crate) fn set_list_anchor(&self, rows: NodeId, anchor: Option<ListAnchor>) {
        let mut anchors = self.collections.list_anchors.borrow_mut();
        if let Some(anchor) = anchor {
            anchors.insert(rows, anchor);
        } else {
            anchors.remove(&rows);
        }
    }

    /// The kernel state of a message-form grid, for the declaration to change.
    /// `put_grid` gives it back.
    pub(crate) fn take_grid(&self, rows: NodeId) -> GridNode {
        self.collections
            .grid_nodes
            .borrow_mut()
            .remove(&rows)
            .unwrap_or_default()
    }

    pub(crate) fn put_grid(&self, rows: NodeId, grid: GridNode) {
        self.collections.grid_nodes.borrow_mut().insert(rows, grid);
    }

    /// Input for a collection that the next batch resolves, as if it came
    /// from the user: what a declaration cannot send itself.
    pub(crate) fn queue_grid_input(&self, rows: NodeId, input: CollectionInput) {
        self.collections
            .grid_pending
            .borrow_mut()
            .push((rows, input));
    }

    /// An update for the handler of `id` that a declaration found: it is
    /// sent with the next batch, as if input had made it.
    #[doc(hidden)]
    pub fn queue_declared_update(&self, id: NodeId, update: crate::controls::ControlUpdate) {
        self.collections
            .declared_updates
            .borrow_mut()
            .push((id, update));
    }

    /// Moves what declarations queued into the collections' input.
    pub(super) fn flush_grid_pending(&mut self) {
        let pending = core::mem::take(self.collections.grid_pending.get_mut());
        for (rows, input) in pending {
            // These say nothing of where the keys after them go on from; the
            // rest, such as the step that ends an edit, do.
            if matches!(
                input,
                CollectionInput::Deselect
                    | CollectionInput::Activated(_)
                    | CollectionInput::FiltersDue
            ) {
                if self.nodes.get(&rows).is_some_and(|node| node.enabled) {
                    self.dispatch.queued.push_back((rows, Queued::Declared));
                    self.dispatch.declared.push((rows, input));
                    self.stale_unless_handled(rows);
                    self.invalidate_paint(rows);
                    self.pending |= Dirty::ACCESSIBILITY;
                }
            } else {
                self.collection_queue(rows, input);
            }
        }
        for (id, update) in core::mem::take(self.collections.declared_updates.get_mut()) {
            self.queue_update(id, update);
        }
    }

    /// Whether the user edited this node's text in the batch just resolved.
    pub(crate) fn text_typed(&self, id: NodeId) -> bool {
        self.dispatch.text_typed.contains(&id)
    }

    /// Whether typed filters of this grid are still waiting out their delay.
    pub(crate) fn grid_filters_waiting(&self, rows: NodeId) -> bool {
        self.collections
            .grid_timers
            .get(&rows)
            .is_some_and(|timer| !timer.fired)
    }

    /// Whether these filters were already sent to the application, which has
    /// not applied them: they are not sent again.
    pub(crate) fn grid_filters_sent(
        &self,
        rows: NodeId,
        filters: &crate::collection::Filters,
    ) -> bool {
        self.collections
            .grid_timers
            .get(&rows)
            .is_some_and(|timer| timer.fired && timer.filters == *filters)
    }

    /// Whether `target` is not what this collection last scrolled to; it
    /// is remembered, so a request is honored once.
    pub(crate) fn reveal_selection(
        &self,
        rows: NodeId,
        target: (Option<crate::ItemId>, u32),
    ) -> bool {
        self.collections.revealed.borrow_mut().insert(rows, target) != Some(target)
    }

    /// The grids whose filter delay has passed since it was started, each once.
    /// Called first in a batch, so `FiltersDue` is resolved in that batch.
    pub(crate) fn due_grid_filters(&mut self) -> Vec<NodeId> {
        let now = self.now;
        let mut due = Vec::new();
        for (id, timer) in &mut self.collections.grid_timers {
            if !timer.fired && timer.due <= now {
                timer.fired = true;
                due.push(*id);
            }
        }
        // The table's order is another in every run, and each sends a message.
        due.sort_unstable_by_key(|id| id.0);
        due
    }

    /// When the earliest filter delay that has not fired is due.
    pub(crate) fn grid_wake(&self) -> Option<Duration> {
        self.collections
            .grid_timers
            .values()
            .filter(|timer| !timer.fired)
            .map(|timer| timer.due)
            .min()
    }

    /// Queues input for the collection `owner`: in its grid's inbox when
    /// only a grid understands it, otherwise as a control update. False
    /// when `owner` is not an enabled collection.
    pub(crate) fn collection_queue(&mut self, owner: NodeId, input: CollectionInput) -> bool {
        if !self
            .nodes
            .get(&owner)
            .is_some_and(|node| node.enabled && node.kind == Kind::Collection)
        {
            return false;
        }
        // What only a grid understands goes to its kernel state, which its
        // next declaration reads, when it keeps one.
        if (input.for_grid()
            || matches!(
                input,
                CollectionInput::Activate | CollectionInput::DoubleClick(_)
            ))
            && let Some(grid) = self.collections.grid_nodes.get_mut().get_mut(&owner)
        {
            grid.inbox.push(input);
            self.redeclare.view_stale = true;
            self.invalidate_paint(owner);
            self.pending |= Dirty::ACCESSIBILITY;
            return true;
        }
        self.note_update(owner);
        let update = self
            .dispatch
            .updates
            .entry(owner)
            .or_insert_with(|| ControlUpdate::Collection(Vec::new()));
        if let ControlUpdate::Collection(queue) = update {
            queue.push(input);
        }
        self.invalidate_paint(owner);
        self.pending |= Dirty::ACCESSIBILITY;
        true
    }

    pub(super) fn grid_scroll_x(&mut self, rows: NodeId, delta: f32) -> bool {
        let delta = delta / self.nodes.get(&rows).map_or(1.0, |node| node.zoom);
        self.collection_queue(rows, CollectionInput::ScrollX(delta))
    }

    /// A press on a grid row also says which cell it landed on.
    fn grid_press(&mut self, row: NodeId, point: Point) {
        let node = &self.nodes[&row];
        if let Control::CollectionRow {
            item,
            kind: CollectionKind::Grid,
            ..
        } = node.control
            && let Some(owner) = node.parent
            && let Some(position) = self.grid_cell_at(row, point)
        {
            self.collection_queue(owner, CollectionInput::Cell { item, position });
        }
    }

    /// Display position of the grid cell of `row` under `point`.
    fn grid_cell_at(&self, row: NodeId, point: Point) -> Option<usize> {
        let mut pending = self.nodes.get(&row)?.children.clone();
        while let Some(id) = pending.pop() {
            let node = &self.nodes[&id];
            if let Some(column) = node.control.grid_cell() {
                // A cell scrolled under the frozen columns still has bounds
                // there; what can be pressed is what shows.
                if node.clip.contains(point) {
                    return Some(column);
                }
            } else {
                pending.extend(node.children.iter().copied());
            }
        }
        None
    }

    /// The grid's row collection when `focused` is an editor inside one of its cells.
    pub(super) fn grid_of_editor(&self, focused: NodeId) -> Option<NodeId> {
        let mut next = self.nodes.get(&focused)?.parent;
        while let Some(id) = next {
            let node = self.nodes.get(&id)?;
            if let Control::CollectionRow { kind, .. } = node.control {
                return (kind == CollectionKind::Grid)
                    .then_some(node.parent)
                    .flatten();
            }
            next = node.parent;
        }
        None
    }

    /// Whether `event` comes ahead of the grid that has the keyboard. A grid
    /// opens and closes its editors as it is declared: until then the key
    /// after one that does so is for an editor or a row that does not have
    /// the keyboard yet, and a press would take the row from the key before.
    pub(super) fn ahead_of_grid(&self, event: &Event) -> bool {
        let key = match event {
            Event::KeyDown { key, .. } => Some(key),
            Event::Text(_)
            | Event::Shortcut(_)
            | Event::Command(_)
            | Event::PointerDown { .. }
            | Event::ContextMenu(_)
            | Event::Touch {
                phase: TouchPhase::Started,
                ..
            } => None,
            _ => return false,
        };
        let Some(focused) = self.focus.current else {
            return false;
        };
        let editor = self.grid_of_editor(focused);
        let rows = editor.unwrap_or(focused);
        let grids = self.collections.grid_nodes.borrow();
        let Some(grid) = grids.get(&rows) else {
            return false;
        };
        let arrow = matches!(
            key,
            Some(Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown)
        );
        // What is typed after the text that opens an editor is more of it.
        let more = grid.takes_text
            && grid.edit.is_none()
            && matches!(
                event,
                Event::Text(crate::TextEdit::Insert(_) | crate::TextEdit::Paste(_))
            );
        // The rows have the keyboard, and the grid has yet to end the edit
        // that it left.
        let left = editor.is_none() && grid.edit.as_ref().is_some_and(|edit| edit.focused);
        let behind = left
            || grid.focus_editor
            || grid.closing
            || grid.inbox.iter().any(|input| match input {
                CollectionInput::ScrollX(_) => false,
                CollectionInput::Column(_) => !arrow,
                CollectionInput::Type(_) => !more,
                _ => true,
            })
            || !arrow && self.dispatch.queued.contains(&(rows, Queued::Declared))
            || matches!(
                self.dispatch.updates.get(&rows),
                Some(ControlUpdate::Collection(inputs))
                    if !arrow
                        || inputs.iter().any(|it| matches!(it, CollectionInput::EditValue { .. }))
            );
        if behind || editor.is_none() {
            return behind;
        }
        // The grid has what the editor holds once it is declared, and a key
        // that ends the edit needs that.
        match (self.dispatch.updates.get(&focused), key) {
            (Some(ControlUpdate::Text(_)), Some(key)) => {
                matches!(key, Key::Enter | Key::Tab | Key::Escape)
            }
            (Some(ControlUpdate::Text(_) | ControlUpdate::Number(_)) | None, _) => false,
            (Some(_), _) => key.is_some() || matches!(event, Event::Text(_)),
        }
    }

    /// Whether `key` comes ahead of the row it is for, behind the `inputs` of
    /// the collection `rows`. That knows the rows within a page of the
    /// selected one until it is declared again: all there are, unless it
    /// scrolls.
    pub(super) fn ahead_of_rows(&self, rows: NodeId, inputs: &[CollectionInput], key: Key) -> bool {
        let node = &self.nodes[&rows];
        let Control::Collection { selected, .. } = node.control else {
            return false;
        };
        let scrolls = node.scroll.maximum > 0.0;
        let page = matches!(key, Key::PageUp | Key::PageDown);
        inputs.iter().any(|input| match *input {
            CollectionInput::Expand(_)
            | CollectionInput::Toggle
            | CollectionInput::SetExpanded { .. } => true,
            // With nothing selected, a step up is one to the last row.
            CollectionInput::Move(1) => scrolls && page,
            CollectionInput::Move(-1) => scrolls && (page || selected.is_none()),
            CollectionInput::Move(_)
            | CollectionInput::First
            | CollectionInput::Last
            | CollectionInput::Select(_) => scrolls,
            _ => false,
        })
    }

    /// Whether the next declaration of the grid that has the keyboard opens
    /// an editor that takes text.
    pub(super) fn grid_opens_editor(&self) -> bool {
        let grids = self.collections.grid_nodes.borrow();
        let grid = self.focus.current.and_then(|id| grids.get(&id));
        grid.is_some_and(|grid| {
            grid.takes_text
                && grid.inbox.iter().any(|input| {
                    matches!(
                        input,
                        CollectionInput::Activate
                            | CollectionInput::Edit
                            | CollectionInput::Type(_)
                    )
                })
        })
    }

    pub(super) fn collection_action(&mut self, target: NodeId, action: &Action) -> Option<bool> {
        let node = self.nodes.get(&target)?;
        let Control::CollectionRow { item, expanded, .. } = node.control else {
            return None;
        };
        if !node.enabled {
            return None;
        }
        let owner = node.parent?;
        match action {
            Action::Activate | Action::Focus => {
                // A click has focused the list in place already, and focusing
                // it again would scroll the page right after the release.
                if self.focus.current != Some(owner) || matches!(action, Action::Focus) {
                    self.focus_control(owner);
                }
                let selected = self.collection_queue(owner, CollectionInput::Select(item));
                if self.input.press_count == 2 {
                    self.collection_queue(owner, CollectionInput::DoubleClick(item));
                }
                Some(selected)
            }
            // The row says which it is: it can be far from the selection,
            // where the list's handler does not know the rows.
            Action::Expand | Action::Collapse => Some(self.collection_queue(
                owner,
                match expanded {
                    Some(_) => CollectionInput::SetExpanded {
                        item,
                        open: matches!(action, Action::Expand),
                    },
                    None => CollectionInput::Select(item),
                },
            )),
            _ => None,
        }
    }

    /// Presses, context menus and keys that belong to a collection or one
    /// of its rows. `None` leaves the event to the handlers after this one
    /// in `handle_event`.
    pub(super) fn collection_event(&mut self, event: &Event) -> Option<bool> {
        match event {
            Event::PointerDown { .. } => {
                let point = self.pointer.position?;
                let id = self.hit_test(point)?;
                let node = &self.nodes[&id];
                if node.kind == Kind::CollectionRow && node.enabled {
                    let owner = node.parent?;
                    // The cell comes into view when chosen, which a finger
                    // that may be starting a pan must not do yet.
                    if !self.touch.touching {
                        self.grid_press(id, point);
                    }
                    self.focus_in_place(owner);
                    self.pointer.captured = Some(id);
                    return Some(true);
                }
            }
            // A context menu acts on the row under the pointer, so that row is
            // selected before the menu opens.
            Event::ContextMenu(point) => {
                let node = &self.nodes[&self.hit_test(*point)?];
                if node.enabled
                    && let Control::CollectionRow { item, .. } = node.control
                {
                    let owner = node.parent?;
                    self.pointer.position = Some(*point);
                    self.focus_in_place(owner);
                    self.collection_queue(owner, CollectionInput::Select(item));
                    self.open_context_menu_at(*point);
                    return Some(true);
                }
            }
            Event::PointerUp { .. } => return self.collection_pointer_up(),
            Event::KeyDown { key, modifiers, .. }
                if matches!(key, Key::Enter | Key::Tab | Key::Escape)
                    && self.overlays.popup.is_none()
                    && self
                        .focus
                        .current
                        .is_some_and(|id| self.grid_of_editor(id).is_some()) =>
            {
                // An editor inside a grid cell: these keys end the edit, and
                // the grid decides where the cursor goes next.
                let owner = self.grid_of_editor(self.focus.current?)?;
                return Some(self.collection_queue(
                    owner,
                    CollectionInput::EditKey {
                        key: *key,
                        shift: modifiers.shift,
                    },
                ));
            }
            Event::Text(crate::TextEdit::Insert(text) | crate::TextEdit::Paste(text))
                if self.overlays.popup.is_none() =>
            {
                let id = self.focus.current?;
                let typed = matches!(
                    self.nodes.get(&id)?.control,
                    Control::Collection {
                        kind: CollectionKind::Grid,
                        ..
                    }
                ) && !text.chars().all(char::is_control);
                return typed
                    .then(|| self.collection_queue(id, CollectionInput::Type(text.clone())));
            }
            Event::KeyDown {
                key,
                modifiers,
                repeat,
            } => {
                return self
                    .palette_key(*key, *modifiers)
                    .or_else(|| self.collection_key_down(key, *repeat));
            }
            _ => {}
        }
        None
    }

    /// A release after a press on a collection row. A tap on a tree row's
    /// expander toggles it.
    fn collection_pointer_up(&mut self) -> Option<bool> {
        let id = self.pointer.captured?;
        // A contact that lifts where it landed was a tap.
        if self.touch.touching
            && self.pointer.hovered == Some(id)
            && let Some(point) = self.pointer.position
        {
            self.grid_press(id, point);
        }
        let node = &self.nodes[&id];
        if let Control::CollectionRow {
            item,
            kind: CollectionKind::Tree,
            depth,
            expanded: Some(expanded),
            ..
        } = node.control
            && self.pointer.hovered == Some(id)
            && self.pointer.position.is_some_and(|point| {
                // The expander sits at the start of the row, after its indent.
                let reach = (depth.min(100) * 18 + 28) as f32;
                if node.resolved.rtl() {
                    point.x > node.bounds.x + node.bounds.width - reach
                } else {
                    point.x < node.bounds.x + reach
                }
            })
        {
            let owner = node.parent?;
            self.pointer.captured = None;
            return Some(self.collection_queue(
                owner,
                CollectionInput::SetExpanded {
                    item,
                    open: !expanded,
                },
            ));
        }
        None
    }

    /// A key press while a collection has focus.
    fn collection_key_down(&mut self, key: &Key, repeat: bool) -> Option<bool> {
        let id = self.focus.current?;
        let node = &self.nodes[&id];
        let Control::Collection {
            kind,
            row_height,
            pages,
            ..
        } = node.control
        else {
            return None;
        };
        if !node.enabled {
            return Some(false);
        }
        let page = (node.bounds.height / row_height).floor().max(1.0) as isize;
        let (up, down) = pages.map_or((page, page), |(up, down)| (up as isize, down as isize));
        let input = match *key {
            Key::ArrowUp => CollectionInput::Move(-1),
            Key::ArrowDown => CollectionInput::Move(1),
            Key::PageUp => CollectionInput::Move(-up),
            Key::PageDown => CollectionInput::Move(down),
            Key::Home => CollectionInput::First,
            Key::End => CollectionInput::Last,
            Key::Enter if !repeat => CollectionInput::Activate,
            Key::Space if !repeat && kind == CollectionKind::Tree => CollectionInput::Toggle,
            // Sideways moves the current cell the way the arrow points.
            Key::ArrowLeft | Key::ArrowRight if kind == CollectionKind::Grid => {
                let forward = (*key == Key::ArrowRight) != node.resolved.rtl();
                CollectionInput::Column(if forward { 1 } else { -1 })
            }
            Key::F2 | Key::Space if !repeat && kind == CollectionKind::Grid => {
                CollectionInput::Edit
            }
            Key::ArrowRight if kind == CollectionKind::Tree => CollectionInput::Expand(true),
            Key::ArrowLeft if kind == CollectionKind::Tree => CollectionInput::Expand(false),
            _ => return None,
        };
        Some(self.collection_queue(id, input))
    }
}
