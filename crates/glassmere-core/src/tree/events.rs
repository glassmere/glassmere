//! Hit testing, routing an event to the nodes on its path, and the input
//! events themselves.

use super::*;
use alloc::vec;
use alloc::vec::Vec;

/// How far an arrow key scrolls a scroll view, in logical pixels.
const KEY_SCROLL_STEP: f32 = 40.0;
/// How much of its height Page Up and Page Down scroll a scroll view by.
pub(super) const PAGE_FRACTION: f32 = 0.9;

impl Context {
    /// The first of what has reached an event area and is not answered yet.
    /// Each has an entry of its own in the queue.
    pub(super) fn take_area_event(&self, id: NodeId) -> Option<crate::UiEvent> {
        let mut pending = self.dispatch.pending_area_events.borrow_mut();
        let events = pending.get_mut(&id)?;
        let event = events.pop_front();
        if events.is_empty() {
            pending.remove(&id);
        }
        event
    }

    /// Whether the area on this node may keep pointer events from what is
    /// under it. A widget of the application's own may not: it is what is
    /// under it, and focus, hover and press are services to it rather than
    /// competitors for the event.
    pub(super) fn may_consume_pointer(&self, id: NodeId) -> bool {
        !self
            .nodes
            .get(&id)
            .is_some_and(|node| node.custom.is_some())
    }

    /// What a finger there drives, as it does a slider, rather than panning:
    /// a widget of the application's own that hears the pointer and is not
    /// pressed like a button, or an area that keeps the pointer from all
    /// inside it.
    pub(super) fn takes_finger(&self, at: Point) -> Option<NodeId> {
        self.deepest_at(at)
            .filter(|_| !self.dispatch.areas.is_empty())
            .and_then(|deepest| {
                self.path_to(deepest).into_iter().find(|id| {
                    let node = &self.nodes[id];
                    node.enabled
                        && self.dispatch.areas.get(id).is_some_and(|area| {
                            area.pointer
                                && match &node.custom {
                                    Some(widget) => !widget.semantics.role.is_pressed(),
                                    None => area.capture && area.consume,
                                }
                        })
                })
            })
    }

    /// The path from the root down to `id`.
    pub(super) fn path_to(&self, id: NodeId) -> Vec<NodeId> {
        let mut path = Vec::new();
        let mut next = Some(id);
        while let Some(current) = next {
            path.push(current);
            next = self.nodes.get(&current).and_then(|node| node.parent);
        }
        path.reverse();
        path
    }

    /// Offers an event to the areas along a path, first going down to the
    /// node it concerns and then coming back up. Which ones heard it, and
    /// whether one consumed it, so that the widgets under it must not see it.
    fn travel(&mut self, event: &crate::UiEvent, path: &[NodeId]) -> (Vec<NodeId>, bool) {
        let mut arrived = Vec::new();
        let mut consumed = false;
        let consumable = |context: &Self, id: NodeId| match event {
            // The frame keeps these two, so nothing can trap the keyboard.
            crate::UiEvent::Key {
                key: Key::Tab | Key::Escape,
                ..
            } => false,
            event if event.pointer() => context.may_consume_pointer(id),
            _ => true,
        };
        // Down first: an area that captures may take the event away from the
        // widgets inside it.
        for id in path {
            let Some(area) = self.dispatch.areas.get(id).copied() else {
                continue;
            };
            if area.capture && area.watches(event) {
                arrived.push(*id);
                if area.consume && consumable(self, *id) {
                    consumed = true;
                    break;
                }
            }
        }
        if !consumed {
            // Then up, innermost first, over what the widgets left.
            for id in path.iter().rev() {
                let Some(area) = self.dispatch.areas.get(id).copied() else {
                    continue;
                };
                // Consuming here keeps the event from the areas further out,
                // not from the widgets: they have not acted yet.
                if !area.capture && area.watches(event) {
                    arrived.push(*id);
                    if area.consume {
                        break;
                    }
                }
            }
        }
        for id in &arrived {
            self.send_to_area(*id, event.clone());
        }
        (arrived, consumed)
    }

    /// Hands `event` to the area or widget `id`, to be answered by its
    /// handler as if it had reached it.
    pub(super) fn send_to_area(&mut self, id: NodeId, event: crate::UiEvent) {
        self.dispatch
            .pending_area_events
            .borrow_mut()
            .entry(id)
            .or_default()
            .push_back(event);
        self.dispatch.queued.push_back((id, Queued::Area));
        self.stale_unless_handled(id);
    }

    /// The innermost node a point is inside, whatever it is. Areas contain
    /// things rather than taking the pointer themselves, so this is not the
    /// hit test.
    pub(super) fn deepest_at(&self, point: Point) -> Option<NodeId> {
        self.topmost_at(point, |node| !self.only_places(node))
    }

    /// Whether the node lies over the window only to place what is in it: the
    /// grips of `Ui::resize_frame`, the toasts, the panel of a dialog that is
    /// not modal. Only those are something to be over; beside them is what the
    /// window shows.
    fn only_places(&self, node: &Node) -> bool {
        match node.kind {
            Kind::Toasts => true,
            Kind::Dialog => !self.covers(node),
            _ => node
                .children
                .first()
                .is_some_and(|child| self.nodes[child].resize_grip()),
        }
    }

    /// Where an event goes: what it is over, or what has the focus.
    pub(super) fn travelled(&mut self, event: &Event) -> bool {
        let primary = !event.other_button();
        if self.dispatch.areas.is_empty() {
            // The press ends here too: an area may be back later.
            if primary && matches!(event, Event::PointerUp { .. }) {
                self.pointer.pressed_on = None;
            }
            return false;
        }
        let pointer = self.pointer.position;
        if primary && matches!(event, Event::PointerDown { .. }) {
            self.pointer.pressed_on = pointer.and_then(|at| self.deepest_at(at));
        }
        // Where the press started, while that keeps it: something around it
        // holds the pointer, or nothing does and it was a finger's press or
        // one on a widget of the application's own. Plain content keeps none.
        let started = self.pointer.pressed_on.filter(|id| {
            self.attached(*id)
                && match self.pointer.captured {
                    Some(held) => self.path_to(*id).contains(&held),
                    None => {
                        self.touch.touching
                            || self.nodes[id]
                                .custom
                                .as_ref()
                                .is_some_and(|widget| widget.input.pointer)
                    }
                }
        });
        // A modal dialog leaves a caption button beneath it to be pressed, of
        // which nothing else down there hears.
        let captured = self.pointer.captured.filter(|id| !self.under_dialog(*id));
        let (carried, target) = match event {
            // Only the primary button holds anything: another one goes to
            // what is under the pointer and leaves the held press alone.
            Event::PointerDown { button, modifiers } => (
                pointer.map(|position| crate::UiEvent::PointerDown {
                    position,
                    button: *button,
                    modifiers: *modifiers,
                }),
                if primary {
                    self.pointer.pressed_on
                } else {
                    pointer.and_then(|at| self.deepest_at(at))
                },
            ),
            // A press that is held goes on reaching what it started on however
            // far it wanders.
            Event::PointerUp { button, modifiers } => {
                let held = if primary {
                    self.pointer.pressed_on = None;
                    started.or(captured)
                } else {
                    None
                };
                (
                    pointer.map(|position| crate::UiEvent::PointerUp {
                        position,
                        button: *button,
                        modifiers: *modifiers,
                    }),
                    held.or_else(|| pointer.and_then(|at| self.deepest_at(at))),
                )
            }
            Event::PointerMoved {
                position,
                modifiers,
            } => (
                Some(crate::UiEvent::PointerMoved {
                    position: *position,
                    modifiers: *modifiers,
                }),
                started.or(captured).or_else(|| self.deepest_at(*position)),
            ),
            Event::Scroll {
                delta_x,
                delta_y,
                modifiers,
            } => (
                Some(crate::UiEvent::Scroll {
                    delta_x: *delta_x,
                    delta_y: *delta_y,
                    modifiers: *modifiers,
                }),
                // A grip is there to be pressed. The wheel goes to what lies
                // under it, which is also what it scrolls.
                pointer.and_then(|at| {
                    self.topmost_at(at, |node| !self.only_places(node) && !node.resize_grip())
                }),
            ),
            Event::KeyDown { key, modifiers, .. } => (
                Some(crate::UiEvent::Key {
                    key: *key,
                    modifiers: *modifiers,
                }),
                self.focus.current,
            ),
            Event::Text(TextEdit::Insert(text) | TextEdit::Paste(text)) => {
                (Some(crate::UiEvent::Text(text.clone())), self.focus.current)
            }
            _ => (None, None),
        };
        let Some(carried) = carried else {
            return false;
        };
        // Without a node under it, an event still belongs to the window.
        let path = target.map_or_else(|| vec![self.root], |id| self.path_to(id));
        let (heard, consumed) = self.travel(&carried, &path);
        self.press_heard(event, heard);
        // Where the pointer is remains the window's business: an area may
        // keep a move from the widgets, but not from the context.
        if consumed && let Event::PointerMoved { position: at, .. } = event {
            self.pointer.position = Some(*at);
        }
        consumed
    }

    /// The node that receives a pointer at `position`, in logical window
    /// pixels, or `None` if nothing there takes it. The search follows reverse
    /// paint order and the clips of the ancestors: open popup panels and
    /// popovers come first, then the rest of the tree. A modal dialog is hit
    /// itself instead of what lies behind it, but for a title bar that the
    /// view draws and its caption buttons, and nothing inside a capturing
    /// area that consumes pointer events is hit at all, unless the area is on
    /// a widget of the application's own.
    pub fn hit_test(&self, position: Point) -> Option<NodeId> {
        // A capturing area that consumes pointer events stands between the
        // pointer and everything under it, like a scrim: nothing there is
        // hovered, pressed or dragged while it is up.
        if !self.dispatch.areas.is_empty()
            && let Some(deepest) = self.deepest_at(position)
            && self.path_to(deepest).iter().any(|id| {
                matches!(self.dispatch.areas.get(id), Some(area) if area.capture && area.consume && area.pointer)
                    && self.may_consume_pointer(*id)
            })
        {
            return None;
        }
        let hit = self.topmost_at(position, |node| node.takes_pointer() || self.covers(node))?;
        Some(self.caption_under(hit, position).unwrap_or(hit))
    }

    /// The title bar, or the button of it, that lies at `point` under `scrim`,
    /// the layer of a modal dialog: a dialog leaves the one a view draws as
    /// usable as the system's. What else the bar holds is blocked, so there
    /// it is the bar that is pressed.
    fn caption_under(&self, scrim: NodeId, point: Point) -> Option<NodeId> {
        let modal = |node: &Node| matches!(node.control, Control::Dialog { modal: true, .. });
        if self.window.captions.is_empty() || !modal(&self.nodes[&scrim]) {
            return None;
        }
        let under = self.topmost_at(point, |node| {
            !modal(node) && (node.takes_pointer() || self.covers(node))
        })?;
        // What a widget of the bar opened, such as a popover, is in the bar
        // only by its place in the tree.
        let at = |id: &NodeId| self.nodes[id].caption() && self.nodes[id].clip.contains(point);
        self.path_to(under).into_iter().rev().find(at)
    }

    /// The last node, in painting order, whose clip holds `point` and that
    /// `wanted` accepts.
    pub(super) fn topmost_at(
        &self,
        point: Point,
        wanted: impl Fn(&Node) -> bool,
    ) -> Option<NodeId> {
        let popovers = self.top_popovers();
        let panels = self.popup_panels();
        // Without popups and popovers there are no panels to search, and the
        // clips of the tree rule out whole subtrees.
        let prune = self.can_prune_at();
        // Popovers are over the root, but for those beneath a modal dialog,
        // whose scrim is found first there; and a submenu is over the menu it
        // opened from: the last panel is searched first.
        panels
            .iter()
            .rev()
            .chain(popovers.iter().rev())
            .chain(core::iter::once(&self.root))
            .find_map(|top| self.last_at(*top, point, prune, &mut |_, node| wanted(node)))
    }

    /// Whether `node` is a layer that blocks the pointer and the wheel from
    /// what lies under it: a popup, a popover, a floating group, a toast, the
    /// scrim of a modal dialog or the panel of a dialog. The census counts the
    /// kinds this holds for, which `layer_at` goes by: change them together.
    pub(super) fn covers(&self, node: &Node) -> bool {
        match node.kind {
            Kind::Popup | Kind::Popover | Kind::DockFloat | Kind::Toast => true,
            Kind::Dialog => matches!(node.control, Control::Dialog { modal: true, .. }),
            Kind::Container => node
                .parent
                .is_some_and(|parent| self.nodes[&parent].kind == Kind::Dialog),
            _ => false,
        }
    }

    /// Returns true if a declaration/redraw is needed. Pointer capture survives
    /// leaving the window, but activation requires release over the same button.
    pub fn event(&mut self, event: Event) -> bool {
        if self.event_waits(&event) {
            // A held key does not go on after its release, however slow the
            // frames are.
            let repeat = matches!(event, Event::KeyDown { repeat: true, .. });
            if !repeat {
                self.dispatch.early.push((self.now, event));
                self.redeclare.view_stale = true;
            }
            return !repeat;
        }
        // A distance that is no number scrolls nowhere, and steps nothing.
        let mut event = event;
        if let Event::Scroll {
            delta_x, delta_y, ..
        } = &mut event
        {
            for delta in [delta_x, delta_y] {
                if !delta.is_finite() {
                    *delta = 0.0;
                }
            }
        }
        if event.other_button() {
            return self.other_button_event(&event);
        }
        // Which input this is, for the focus ring of a widget that takes no
        // typed text: a press hides it, a key that did something shows it. A
        // key nothing took changes nothing on screen, so it does not, and
        // the return value stays what the widgets said.
        // A press says so before it is delivered, so a menu it opens knows
        // the pointer opened it.
        let pointer = matches!(
            event,
            Event::PointerDown { .. }
                | Event::ContextMenu(_)
                | Event::Touch {
                    phase: TouchPhase::Started,
                    ..
                }
        );
        let keyboard = matches!(
            event,
            Event::KeyDown { .. } | Event::Text(_) | Event::Shortcut(_)
        );
        let modality_before = self.focus.keyboard_modality;
        if pointer {
            self.set_keyboard_modality(false);
        }
        // A key is the input while it is delivered, so a menu it opens
        // lights its first row, and only stays so if something took it.
        let before = self.focus.keyboard_modality;
        if keyboard {
            self.focus.keyboard_modality = true;
        }
        let handled = self.deliver_event(event);
        if keyboard {
            self.focus.keyboard_modality = before;
        }
        if keyboard && handled {
            self.set_keyboard_modality(true);
        }
        // A frame is wanted for what only a region or the view's reading of
        // the modality tells apart.
        let entered_or_left = self.sync_inside();
        let modality =
            self.redeclare.view_reads_modality && self.focus.keyboard_modality != modality_before;
        handled || entered_or_left || modality
    }

    /// Looks again at which watched nodes the pointer is inside, and queues
    /// the enter or leave of an area with an `on_hover`. Whether one of those,
    /// or one the view reads, was entered or left.
    pub(super) fn sync_inside(&mut self) -> bool {
        if self.watch.watched.is_empty() && self.watch.inside.is_empty() {
            return false;
        }
        let now: Vec<NodeId> = self
            .watch
            .watched
            .iter()
            .copied()
            .filter(|id| self.pointer_inside(*id))
            .collect();
        let before = core::mem::replace(&mut self.watch.inside, now);
        let mut queued = false;
        for id in Interaction::moved(&before, &self.watch.inside).collect::<Vec<_>>() {
            let area = self.nodes.get(&id);
            if area.is_some_and(|node| matches!(node.control, Control::HoverArea(_))) {
                let inside = self.watch.inside.contains(&id);
                self.dispatch.queued.push_back((id, Queued::Hover(inside)));
                self.stale_unless_handled(id);
                queued = true;
            }
        }
        queued || self.read_moved(&before, &self.watch.inside)
    }

    /// Whether the pointer is over `id` or anything inside it, what floats
    /// over the page from there included, and not through something that
    /// covers it.
    fn pointer_inside(&self, id: NodeId) -> bool {
        let (Some(point), Some(node)) = (self.pointer.position, self.nodes.get(&id)) else {
            return false;
        };
        if !node.enabled || node.hidden {
            return false;
        }
        let over = self.pointer.hovered.filter(|over| {
            self.nodes
                .get(over)
                .is_some_and(|over| over.clip.contains(point))
        });
        match over {
            Some(over) if self.within(over, id) => true,
            // Nothing takes the pointer here, or what does is around the node:
            // it is over the node where the node is and nothing covers it.
            over => {
                node.clip.contains(point)
                    && over.is_none_or(|over| self.within(id, over))
                    && self.within(id, self.layer_at(point))
            }
        }
    }

    /// Whether [`Self::event`] would keep `event` for a later turn: it comes
    /// ahead of what it is for, as the text typed after the Enter of a field
    /// does, or after input that waits. `event` answers true then, and the
    /// context delivers what waits by itself, in order. The repeats of a held
    /// key are dropped instead, and `event` answers false.
    ///
    /// Whether a key is a shortcut, text or a command of an editor depends on
    /// what has the keyboard, which the input before it may change. So a host
    /// asks this before it reads a key, with an [`Event::KeyDown`], or an
    /// [`Event::Text`] of any text for a key that types, and runs turns
    /// without drawing while the answer is true.
    pub fn event_waits(&self, event: &Event) -> bool {
        (!self.dispatch.early.is_empty()
            || self.ahead_of_grid(event)
            || self.ahead_of_focus(event)
            || self.ahead_of_press(event)
            || self.ahead_of_command(event))
            && match event {
                // A host goes on with a key or a gesture that nothing takes.
                Event::Shortcut(shortcut) => {
                    !self.popup_takes(shortcut) && self.shortcut_target(shortcut).is_some()
                }
                Event::Command(command) => self.command_target(command).is_some(),
                Event::Zoom(_) | Event::Rotate(_) => false,
                _ => true,
            }
    }

    /// Whether `event` presses a field that was typed into since the last
    /// frame, which has yet to find where the characters are, or a calendar
    /// whose pick is yet to be sent, which the next one would replace.
    fn ahead_of_press(&self, event: &Event) -> bool {
        let position = match event {
            Event::PointerDown { .. } => self.pointer.position,
            Event::Touch {
                phase: TouchPhase::Started,
                position,
                ..
            } => Some(*position),
            _ => None,
        };
        let Some(pressed) = position.and_then(|position| self.hit_test(position)) else {
            return false;
        };
        let waiting = |id| self.dispatch.updates.get(&id);
        let calendar = || waiting(self.widget_keyboard_owner(pressed)?);
        matches!(waiting(pressed), Some(ControlUpdate::Text(_)))
            || matches!(
                calendar(),
                Some(ControlUpdate::Date(_) | ControlUpdate::Range(_))
            )
    }

    /// Whether `event` is a key or a press that comes before the declaration
    /// which runs the command that was picked from a menu.
    fn ahead_of_command(&self, event: &Event) -> bool {
        matches!(
            event,
            Event::KeyDown { .. }
                | Event::Text(_)
                | Event::PointerDown { .. }
                | Event::Touch {
                    phase: TouchPhase::Started,
                    ..
                }
        ) && self.dispatch.updates.iter().any(|(id, update)| {
            // A menu that has a handler sends what was picked in its turn.
            matches!(update, ControlUpdate::Choice(_) | ControlUpdate::Path(_))
                && (self.nodes.get(id)).is_some_and(|node| node.handler.is_none())
        })
    }

    /// Whether the key `event` is for what the next declaration makes of the
    /// input before it. Until then the field that has the keyboard does not
    /// show what Enter or a step made of it, nor the matches of what was
    /// typed; a list knows only the rows around the one that was selected;
    /// what a menu that was just opened holds is not there; a second pick from
    /// a menu, a list or a calendar would take the place of the first; the tab
    /// that an arrow key moved to is not in the Tab order yet; and a dialog or
    /// a find bar that was closed, or the toolbar of an editor that is about
    /// to have it, still has the keyboard.
    fn ahead_of_focus(&self, event: &Event) -> bool {
        let key = match event {
            Event::KeyDown { key, .. } => Some(*key),
            Event::Text(_) => None,
            _ => return false,
        };
        if key.is_some_and(|key| self.ahead_of_popup(key)) {
            return true;
        }
        let updates = &self.dispatch.updates;
        let menu = self.popup_levels().next().map(|popup| popup.owner);
        if (menu.or(self.focus.current).and_then(|id| updates.get(&id))).is_some_and(|update| {
            matches!(update, ControlUpdate::Choice(_) | ControlUpdate::Path(_))
        }) {
            return true;
        }
        let Some(focused) = self.focus.current else {
            return false;
        };
        // A step button and one of a toolbar act on what has the keyboard after
        // the click.
        let queued = |&(id, what): &(NodeId, Queued)| match what {
            Queued::Submit => id == focused,
            Queued::Click => match self.toolbar_editor(id) {
                Some(editor) => id == focused || editor == focused,
                None => self.reveal_field(id) == Some(focused),
            },
            _ => false,
        };
        if self.dispatch.queued.iter().any(queued)
            || self.find_bar_changes()
            || (self.path_to(focused).iter()).any(|id| match updates.get(id) {
                // A calendar asks for the month that its grid is to show.
                Some(ControlUpdate::Dismiss | ControlUpdate::Month(_)) => true,
                Some(ControlUpdate::Choice(_)) => key == Some(Key::Tab),
                _ => false,
            })
        {
            return true;
        }
        match (updates.get(&focused), key) {
            // A slider goes on from its number at once. The steps of a field
            // add up, but the end of its range may stop those before one back.
            (Some(ControlUpdate::Number(steps)), key) => {
                self.nodes[&focused].editor.is_some()
                    && !match key {
                        Some(Key::ArrowUp | Key::PageUp) => *steps > 0.0,
                        Some(Key::ArrowDown | Key::PageDown) => *steps < 0.0,
                        _ => false,
                    }
            }
            (Some(ControlUpdate::Text(_)), Some(key)) => self.matches_key(focused, key),
            (Some(ControlUpdate::Collection(inputs)), Some(key)) => {
                self.ahead_of_rows(focused, inputs, key)
            }
            (Some(ControlUpdate::Date(_) | ControlUpdate::Range(_)), _) => true,
            (None, Some(Key::ArrowDown)) => self.ahead_of_suggestions(focused),
            _ => false,
        }
    }

    /// Delivers the events that waited for a declaration, as of when they
    /// came. One that has to wait for another one keeps those after it.
    pub(crate) fn deliver_early(&mut self) {
        let now = self.now;
        for (came, event) in core::mem::take(&mut self.dispatch.early) {
            self.now = came;
            // Space is text to an editor and a key to anything else. The host
            // went by what had the keyboard when it came.
            let event = match event {
                Event::KeyDown {
                    key: Key::Space,
                    modifiers,
                    ..
                } if !modifiers.control && !modifiers.super_key && self.accepts_text() => {
                    Event::Text(crate::TextEdit::Insert(" ".into()))
                }
                Event::Text(crate::TextEdit::Insert(text))
                    if text == " " && !self.accepts_text() =>
                {
                    Event::KeyDown {
                        key: Key::Space,
                        modifiers: Modifiers::default(),
                        repeat: false,
                    }
                }
                // It was a command's when it came, and the popup that what
                // came before it opened has it now: the host, told that it was
                // taken, sends no key press.
                Event::Shortcut(
                    ref shortcut @ crate::Shortcut {
                        key: crate::ShortcutKey::Named(key),
                        control,
                        alt,
                        shift,
                        super_key,
                    },
                ) if self.popup_takes(shortcut) => Event::KeyDown {
                    key,
                    modifiers: Modifiers {
                        control,
                        alt,
                        shift,
                        super_key,
                    },
                    repeat: false,
                },
                event => event,
            };
            self.event(event);
        }
        self.now = now;
    }

    /// A press or release of a button other than the primary one. Nothing
    /// acts on it but event areas and widgets of the application's own, which
    /// are handed it at the next declaration.
    fn other_button_event(&mut self, event: &Event) -> bool {
        let waited = self.areas_waiting();
        self.travelled(event) || self.areas_waiting() > waited
    }

    /// How many events wait for an area or a widget to answer them.
    fn areas_waiting(&self) -> usize {
        let pending = self.dispatch.pending_area_events.borrow();
        pending.values().map(VecDeque::len).sum()
    }

    /// Repaints the focused widget when the ring it shows changes with it, and
    /// the part its keys act on, which has one of its own in a calendar.
    fn set_keyboard_modality(&mut self, keyboard: bool) {
        if keyboard != self.focus.keyboard_modality {
            self.focus.keyboard_modality = keyboard;
            if let Some(id) = self.focus.current {
                self.invalidate_paint(id);
                if let Some(part) = self.widget_active_descendant(id) {
                    self.invalidate_paint(part);
                }
            }
        }
    }

    /// The mouse's release will not come: an area that heard the press must
    /// hear that it ended.
    pub(super) fn end_press_for_areas(&mut self) {
        if self.pointer.pressed_on.is_some() {
            self.travelled(&Event::pointer_up());
            self.pointer.pressed_on = None;
        }
        self.input.heard_press = None;
    }

    pub(super) fn deliver_event(&mut self, event: Event) -> bool {
        if self.escape_tooltip(&event) {
            return true;
        }
        // Areas see an event before and after the widgets, and may keep it
        // from them.
        let waited = self.areas_waiting();
        if self.travelled(&event) {
            self.kept_by_area(&event);
            self.double_clicked(&event);
            return true;
        }
        match event {
            Event::Touch {
                id,
                phase,
                position,
                force,
                pen,
            } => {
                let queued = self.dispatch.queued.len();
                let menus = self.popup_levels().count();
                let lifted_pan = phase == TouchPhase::Ended && self.panning(id);
                self.take_plain_scroll();
                let handled = self.touch_event(id, phase, position, force, pen);
                let arrived = self.areas_waiting() > waited;
                let plain = self.take_plain_scroll();
                self.note_focus();
                // As for the mouse, a press that only takes hold of a button
                // and a scroll of plain areas change nothing the view reads,
                // and neither does lifting the finger after a pan.
                let unchanged = !arrived
                    && self.dispatch.queued.len() == queued
                    && self.popup_levels().count() == menus
                    && match phase {
                        TouchPhase::Started => self.holds_handler_button(self.pressed_by(id)),
                        TouchPhase::Moved => plain,
                        TouchPhase::Ended => lifted_pan,
                        TouchPhase::Cancelled => false,
                    };
                if handled && !unchanged {
                    self.note_handled(queued);
                }
                return handled || arrived;
            }
            Event::Zoom(factor) => {
                let handled = self.pointer_gesture(factor, 0.0);
                self.redeclare.view_stale |= handled;
                return handled;
            }
            Event::Rotate(radians) => {
                let handled = self.pointer_gesture(1.0, radians);
                self.redeclare.view_stale |= handled;
                return handled;
            }
            Event::FocusLost => {
                self.stop_touches();
                self.end_press_for_areas();
            }
            // Any other way of scrolling or pressing ends a fling.
            Event::PointerDown { .. } => {
                self.touch.fling = None;
                // Which press of a quick row this is, for a selectable label.
                // A press that an area kept from the widgets is not counted,
                // and neither is one without a pointer.
                if let Some(point) = self.pointer.position {
                    let node = self.hit_test(point);
                    let count = press_count::next(self.input.last_press, self.now, point, node);
                    self.input.last_press = Some(press_count::Press {
                        when: self.now,
                        point,
                        node,
                        count,
                    });
                    self.input.press_count = count;
                }
            }
            // And its release, for a row.
            Event::PointerUp { .. } => {
                self.input.press_count = self.input.last_press.map_or(1, |press| press.count);
            }
            Event::Scroll { .. } => self.touch.fling = None,
            _ => {}
        }
        // What reached an area is handed over at the next declaration, so
        // there has to be one even when no widget made anything of the event.
        let arrived = self.areas_waiting() > waited;
        // A gesture area that the mouse pans takes the wheel from the page.
        let panned = self.mouse_pan(&event);
        if panned && matches!(event, Event::Scroll { .. }) {
            return true;
        }
        let queued = self.dispatch.queued.len();
        let focus = self.focus.noted;
        let menus = self.popup_levels().count();
        // The mouse only: a tap goes on to press the heading, which would
        // close the menu this had just opened.
        let followed =
            matches!(event, Event::PointerMoved { position, .. } if self.follow_menu_bar(position));
        let mut handled = self.handle_event(event.clone()) || followed || panned;
        // Only a press from here is counted: touch calls `handle_event` itself.
        self.input.press_count = 1;
        self.double_clicked(&event);
        // The range goes with the press that took it, however that ends.
        if let Some((id, _)) = &self.input.taken_range
            && self.pointer.captured != Some(*id)
        {
            self.input.taken_range = None;
        }
        // A press outside a menu closes it and still goes on to what is under
        // it, which may change nothing else, and the menu has to be redrawn.
        handled |= self.popup_levels().count() < menus;
        self.track_hover(&event);
        self.note_focus();
        self.track_focus(&event, focus, queued);
        let unchanged = self.leaves_view_unchanged(&event, queued, menus, arrived);
        if handled && !unchanged {
            self.note_handled(queued);
        }
        handled || arrived
    }

    /// Whether the event just handled changed nothing the view reads, so that the
    /// view need not be declared again: a pointer that only moved, a draft
    /// number, a wheel step over plain areas or a press that only holds a button.
    /// It takes the plain-scroll flag, so call it once per event, always.
    fn leaves_view_unchanged(
        &mut self,
        event: &Event,
        queued: usize,
        menus: usize,
        arrived: bool,
    ) -> bool {
        // Moving the pointer changes what is hovered, which only repaints
        // unless the view observed it; holding something while moving it
        // (a scrollbar, a drag) changes what the view reads.
        let moved = matches!(event, Event::PointerMoved { .. } | Event::PointerLeft)
            && self.dispatch.queued.len() == queued
            && self.pointer.captured.is_none()
            && self.pointer.scrollbar_grab.is_none()
            && self.pointer.drag.is_none()
            && self.pointer.dock_drag.is_none();
        // Typing a draft into a number field that sends messages is not a
        // change the view reads: the draft waits for Enter or for leaving.
        let draft = matches!(event, Event::Text(_))
            && self.focus.current.is_some_and(|id| self.sends_numbers(id));
        // A wheel step that moved only plain scroll areas changed nothing the
        // view reads, unless the last declaration read a scroll offset.
        let plain = self.take_plain_scroll();
        let wheel_alone = matches!(event, Event::Scroll { .. }) && plain;
        // A press only takes hold of a button: nothing the view reads changes
        // until the release queues what its handler answers, and a pressed or
        // focused state the view observed is compared by `view_wanted`.
        let held = match event {
            Event::PointerDown { .. } => self.pointer.captured,
            Event::KeyDown {
                key: Key::Enter | Key::Space,
                ..
            } => self.focus.current,
            _ => None,
        };
        let press_alone = !arrived
            && self.dispatch.queued.len() == queued
            && self.popup_levels().count() == menus
            && self.holds_handler_button(held);
        moved || draft || wheel_alone || press_alone
    }

    pub(super) fn handle_event(&mut self, event: Event) -> bool {
        // Before the handlers below, which take a press for their own widget.
        if matches!(event, Event::PointerDown { .. }) {
            self.dismiss_outside_popovers(self.pointer.hovered);
            self.dismiss_outside_popup();
        }
        if let Some(handled) = self.widget_event(&event) {
            return handled;
        }
        let before = (
            self.pointer.hovered,
            self.focus.current,
            self.pointer.captured,
            self.input.keyboard_pressed,
        );
        let mut activated = false;
        // What was pressed is on screen already, see `focus_in_place`.
        let pressed = matches!(event, Event::PointerDown { .. });
        match event {
            Event::PointerMoved { position, .. } => {
                self.pointer.position = Some(position);
                self.pointer.hovered = self.hit_test(position);
            }
            Event::PointerLeft => {
                self.pointer.position = None;
                self.pointer.hovered = None;
                // On no row of a menu, so none is waited for.
                self.overlays.menu_dwell = None;
            }
            Event::PointerDown { .. } => self.press_at_pointer(),
            Event::PointerUp { .. } => activated = self.release_pointer(),
            Event::KeyDown {
                key: Key::Escape, ..
            } => {
                self.pointer.captured = None;
                self.input.keyboard_pressed = None;
            }
            Event::KeyDown {
                key: key @ (Key::Enter | Key::Space),
                repeat: false,
                ..
            } => self.press_key(key),
            Event::KeyDown { key, .. }
                if matches!(
                    key,
                    Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::PageUp
                        | Key::PageDown
                        | Key::Home
                        | Key::End
                ) =>
            {
                if self.scroll_by_key(key) {
                    return true;
                }
            }
            Event::KeyDown { .. } => {}
            Event::KeyUp(key) => activated = self.release_key(key),
            Event::FocusLost => {
                self.pointer.captured = None;
                self.input.keyboard_pressed = None;
                self.pointer.hovered = None;
                self.pointer.position = None;
                self.focus.current = None;
                self.dispatch.clicks.clear();
                self.dispatch.pointer_clicks.clear();
            }
            Event::Scroll { .. } => unreachable!(),
            Event::Text(_)
            | Event::Shortcut(_)
            | Event::Command(_)
            | Event::DropAt { .. }
            | Event::ContextMenu(_)
            | Event::Editor(_)
            // Handled in `event`: contacts as pointer events, the others by
            // the gesture area under the pointer.
            | Event::Touch { .. }
            | Event::Zoom(_)
            | Event::Rotate(_) => {}
        }
        let after = (
            self.pointer.hovered,
            self.focus.current,
            self.pointer.captured,
            self.input.keyboard_pressed,
        );
        self.interaction_changed(before, after, activated, pressed)
    }

    /// Offers the event to the engines and widgets that take their own events,
    /// one after the other. `None` leaves it to the plain pointer and keyboard
    /// handling.
    fn widget_event(&mut self, event: &Event) -> Option<bool> {
        if let Some(handled) = self.scrollbar_event(event) {
            return Some(handled);
        }
        if let Some(handled) = self.drag_event(event) {
            return Some(handled);
        }
        if let Some(handled) = self.dock_event(event) {
            return Some(handled);
        }
        // An open popup has the keys it uses, ahead of the text or the rows
        // that kept the focus under it, as under a context menu.
        if let Event::KeyDown { key, .. } = *event
            && let Some(handled) = self.popup_key(key)
        {
            return Some(handled);
        }
        // Nor does what an open menu has no use for reach them. The key for
        // another context menu may still open that one.
        let typed = match event {
            Event::KeyDown { key, .. } => *key != Key::ContextMenu,
            Event::Text(_) | Event::Editor(_) => true,
            _ => false,
        };
        if typed && self.menu_has_keyboard() {
            return Some(false);
        }
        if let Some(handled) = self.rich_editor_event(event) {
            return Some(handled);
        }
        if let Some(handled) = self.text_area_event(event) {
            return Some(handled);
        }
        if let Some(handled) = self.rich_text_event(event) {
            return Some(handled);
        }
        if let Event::Command(wanted) = event {
            return Some(
                self.command_target(wanted)
                    .is_some_and(|id| self.activate(id)),
            );
        }
        if let Event::Shortcut(shortcut) = event {
            if self.popup_takes(shortcut) {
                return Some(false);
            }
            return Some(match self.shortcut_target(shortcut) {
                Some(id) => self.activate(id),
                None => self.widget_shortcut(shortcut),
            });
        }
        if let Some(handled) = self.collection_event(event) {
            return Some(handled);
        }
        if let Some(handled) = self.control_event(event) {
            return Some(handled);
        }
        if let Some(handled) = self.navigation_event(event) {
            return Some(handled);
        }
        if let Event::Scroll {
            delta_x, delta_y, ..
        } = *event
        {
            return Some(self.wheel(delta_x, delta_y));
        }
        None
    }

    /// A press captures and focuses what is under the pointer. One in an open
    /// menu leaves the focus where it is: the menu has the keyboard. So does
    /// one on the frame of the window, as on the system's.
    fn press_at_pointer(&mut self) {
        self.pointer.captured = self.pointer.hovered;
        if !self.pointer.hovered.is_some_and(|id| {
            let node = &self.nodes[&id];
            node.caption() || node.resize_grip() || self.in_menu(id)
        }) {
            self.focus.current = self
                .pointer
                .hovered
                // A press on a reveal button leaves the keyboard with
                // its password field, so typing goes on, and one on a stepper
                // with its number field; so does one on a rich
                // editor's toolbar button with the editor's text.
                .map(|id| {
                    self.reveal_field(id)
                        .or_else(|| self.toolbar_editor(id))
                        .or_else(|| self.widget_keyboard_owner(id))
                        .unwrap_or(id)
                })
                .filter(|id| self.nodes[id].focusable());
        }
        self.focus.quiet = self.focus.current.filter(|&id| self.in_title_bar(id));
        self.input.keyboard_pressed = None;
        self.press_window_frame();
    }

    /// A release activates what the press captured when the pointer is still
    /// over it. Returns whether it did.
    fn release_pointer(&mut self) -> bool {
        let mut activated = false;
        if let Some(id) = self
            .pointer
            .captured
            .take()
            .filter(|id| self.pointer.hovered == Some(*id) && self.nodes[id].activatable())
        {
            activated = self.activate(id);
            if activated {
                self.dispatch.pointer_clicks.insert(id);
            }
        }
        activated
    }

    /// Enter or Space presses the focused control until the key is released.
    fn press_key(&mut self, key: Key) {
        if self.input.keyboard_pressed.is_none() {
            self.input.keyboard_pressed = self
                .focus
                .current
                // A link answers Enter, as one on a page does, and not Space.
                .filter(|id| {
                    self.nodes[id].activatable()
                        && !(key == Key::Space && self.nodes[id].kind == Kind::Link)
                })
                .map(|id| (id, key));
        }
    }

    /// The release of the key that pressed a control activates it. Returns
    /// whether it did.
    fn release_key(&mut self, key: Key) -> bool {
        let mut activated = false;
        if let Some((id, pressed_key)) = self.input.keyboard_pressed
            && pressed_key == key
        {
            self.input.keyboard_pressed = None;
            if self.focus.current == Some(id) {
                activated = self.activate(id);
            }
        }
        activated
    }

    /// The innermost enabled command with that id, wherever the focus is: a
    /// menu belongs to the window, not to what has the keyboard. A command
    /// beneath the top modal dialog does not take part.
    fn command_target(&self, wanted: &str) -> Option<NodeId> {
        let modal = self.top_modal();
        let mut best: Option<(usize, NodeId)> = None;
        for (id, node) in &self.nodes {
            let Control::Command { id: declared, .. } = &node.control else {
                continue;
            };
            if !node.enabled
                || declared != wanted
                || !self.attached(*id)
                || modal.is_some_and(|modal| self.beneath(*id, modal))
            {
                continue;
            }
            let depth = self.depth(*id);
            if best.is_none_or(|(deepest, _)| depth > deepest) {
                best = Some((depth, *id));
            }
        }
        best.map(|(_, id)| id)
    }

    /// The command a shortcut activates. The innermost scope that holds the
    /// focus wins, so a panel may take a shortcut the window also has. A command
    /// beneath the top modal dialog does not take part.
    fn shortcut_target(&self, shortcut: &Shortcut) -> Option<NodeId> {
        let modal = self.top_modal();
        let mut best: Option<(usize, NodeId)> = None;
        for (id, node) in &self.nodes {
            let Control::Command {
                shortcut: Some(binding),
                while_editing,
                scoped,
                ..
            } = &node.control
            else {
                continue;
            };
            if !node.enabled
                || binding != shortcut
                || !(*while_editing || !self.accepts_text())
                || !self.attached(*id)
                || modal.is_some_and(|modal| self.beneath(*id, modal))
            {
                continue;
            }
            let scope = self.scope_of(*id);
            let inside = match (scope, self.focus.current) {
                (Some(scope), Some(focused)) => self.within(focused, scope),
                // A command outside every scope belongs to the window.
                (None, _) => true,
                (Some(_), None) => false,
            };
            if *scoped && !inside {
                continue;
            }
            let depth = if inside { self.depth(*id) } else { 0 };
            if best.is_none_or(|(deepest, _)| depth > deepest) {
                best = Some((depth, *id));
            }
        }
        best.map(|(_, id)| id)
    }

    /// Steps a number field or scrolls what is under the pointer.
    fn wheel(&mut self, delta_x: f32, delta_y: f32) -> bool {
        // The wheel steps a number field or a slider only while it has the
        // keyboard and the pointer, so scrolling a page never edits values
        // in passing. The thumbs of a range slider each cover all of it.
        if let Some(id) = self.focus.current.filter(|id| {
            self.pointer.hovered.is_some_and(|hovered| {
                hovered == *id
                    || (self.nodes[id].range_thumb().is_some()
                        && self.nodes[&hovered].parent == self.nodes[id].parent)
            })
        }) && delta_y != 0.0
        {
            let up = delta_y < 0.0;
            let steps = if up { 1.0 } else { -1.0 };
            if self.step_number(id, steps) {
                return true;
            }
            if let Some((numeric, _)) = self.nodes[&id].slider() {
                // At its end a slider keeps the wheel all the same, rather
                // than scroll the page from under the pointer.
                return self.set_number(id, slider_input::slider_step(numeric, steps));
            }
        }
        // A wheel that only turns up and down moves a tab strip sideways.
        if delta_x == 0.0 && delta_y != 0.0 && self.scroll_strip_at_pointer(delta_y) {
            return true;
        }
        let vertical = delta_y != 0.0 && self.scroll_at_pointer(delta_y);
        let horizontal = delta_x != 0.0 && self.scroll_x_at_pointer(delta_x);
        vertical || horizontal
    }

    /// Scrolls the nearest scrolling ancestor of the focus by a navigation
    /// key. Returns whether anything moved.
    fn scroll_by_key(&mut self, key: Key) -> bool {
        let mut target = self.focus.current;
        while let Some(id) = target {
            let node = &self.nodes[&id];
            let step = node.px(KEY_SCROLL_STEP);
            if node.kind == Kind::Scroll && matches!(key, Key::ArrowLeft | Key::ArrowRight) {
                let step = if key == Key::ArrowRight { step } else { -step };
                if self.scroll_x_by(id, step) {
                    return true;
                }
            } else if node.kind == Kind::Scroll
                && matches!(key, Key::Home | Key::End)
                && node.scroll.maximum == 0.0
                && node.scroll.maximum_x > 0.0
            {
                // No vertical range to go to the ends of: take the horizontal one.
                let end = node.scroll.maximum_x;
                if self.set_scroll_x(id, if key == Key::Home { 0.0 } else { end }) {
                    return true;
                }
            } else if node.kind == Kind::Scroll {
                let offset = match key {
                    Key::ArrowUp => node.scroll.offset - step,
                    Key::ArrowDown => node.scroll.offset + step,
                    Key::PageUp => node.scroll.offset - node.bounds.height * PAGE_FRACTION,
                    Key::PageDown => node.scroll.offset + node.bounds.height * PAGE_FRACTION,
                    Key::Home => 0.0,
                    Key::End => node.scroll.maximum,
                    _ => unreachable!(),
                };
                if self.set_scroll(id, offset) {
                    return true;
                }
            }
            target = self.nodes[&id].parent;
        }
        false
    }

    /// Whether `held` is a button, checkbox, switch or radio button that
    /// answers through a handler.
    fn holds_handler_button(&self, held: Option<NodeId>) -> bool {
        held.and_then(|id| self.nodes.get(&id)).is_some_and(|node| {
            node.handler.is_some()
                && match (node.kind, &node.control) {
                    (Kind::Button, _) => true,
                    (Kind::Widget, Control::Widget(widget)) => {
                        widget.checked().is_some() || widget.selected().is_some()
                    }
                    _ => false,
                }
        })
    }

    /// Repaints whatever gained or lost hover, focus, capture or a keyboard
    /// press, and says whether the event changed anything.
    fn interaction_changed(
        &mut self,
        before: EventState,
        after: EventState,
        activated: bool,
        pressed: bool,
    ) -> bool {
        if before.1 != after.1 {
            self.cancel_compositions_except(self.focus.current);
            self.pending |= Dirty::ACCESSIBILITY;
            if let Some(id) = self.focus.current.filter(|_| !pressed) {
                self.scroll_into_view(id);
            }
        }
        if before != after || activated {
            for id in [
                before.0,
                before.1,
                before.2,
                before.3.map(|(id, _)| id),
                after.0,
                after.1,
                after.2,
                after.3.map(|(id, _)| id),
            ]
            .into_iter()
            .flatten()
            {
                self.invalidate_paint(id);
            }
            if before.0 != after.0 {
                for id in [before.0, after.0].into_iter().flatten() {
                    self.invalidate_pointer_follower(id);
                }
            }
            self.pending |= Dirty::PAINT;
            true
        } else {
            false
        }
    }
}

/// Hovered, focused, captured, and pressed from the keyboard.
type EventState = (
    Option<NodeId>,
    Option<NodeId>,
    Option<NodeId>,
    Option<(NodeId, Key)>,
);

#[cfg(test)]
mod tests;
