//! What nodes send: the queue of what reached them, the typed handler slab
//! of the `App` driving the context, and the frame without a declaration.

use super::*;
use crate::NumberOptions;
use crate::WindowId;
use crate::app::Shared;
use crate::app::{Handler, HandlerSlab, Requests};
use crate::collection::CollectionInput;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

impl Context {
    /// Input for `id` that no handler will answer waits for a declaration
    /// that reads it; input that a handler answers declares only through the
    /// messages it sends.
    pub(super) fn stale_unless_handled(&mut self, id: NodeId) {
        if self
            .nodes
            .get(&id)
            .is_none_or(|node| node.handler.is_none())
        {
            self.redeclare.view_stale = true;
        }
    }

    /// Input was handled, and may have changed what the view reads, unless
    /// everything it queued has a handler to answer it: `queued` is how many
    /// entries there were before it.
    pub(super) fn note_handled(&mut self, queued: usize) {
        let answered = self.dispatch.queued.len() > queued
            && self.dispatch.queued.iter().skip(queued).all(|(id, _)| {
                self.nodes
                    .get(id)
                    .is_some_and(|node| node.handler.is_some())
            });
        if answered {
            self.redeclare.view_stale_handled = true;
        } else {
            self.redeclare.view_stale = true;
        }
    }

    pub(super) fn queue_click(&mut self, id: NodeId) {
        self.dispatch.clicks.insert(id);
        self.dispatch.queued.push_back((id, Queued::Click));
        self.stale_unless_handled(id);
    }

    pub(super) fn queue_submit(&mut self, id: NodeId) {
        self.dispatch.submitted.insert(id);
        self.dispatch.queued.push_back((id, Queued::Submit));
        self.stale_unless_handled(id);
    }

    /// Has the view run and `id` declared, past a memo and `App::view_state`.
    pub(super) fn declare_again(&mut self, id: NodeId) {
        self.redeclare.view_stale = true;
        self.declaration.popup_owners.push(id);
    }

    pub(super) fn queue_update(&mut self, id: NodeId, update: ControlUpdate) {
        // Typed text in a number field that sends messages waits for Enter or
        // for leaving the field; it is not a change the view reads.
        let typing = matches!(update, ControlUpdate::Text(_)) && self.sends_numbers(id);
        self.dispatch.updates.insert(id, update);
        if typing {
            if !self.dispatch.queued.contains(&(id, Queued::Update)) {
                self.dispatch.queued.push_back((id, Queued::Update));
            }
        } else {
            // The widget shows what input made of it until it is declared
            // again, also when the application keeps its state as it was.
            self.declare_again(id);
            self.note_update(id);
        }
    }

    /// Whether `id` is a number field that sends messages, whose typed text
    /// is a draft until it is committed.
    pub(super) fn sends_numbers(&self, id: NodeId) -> bool {
        self.nodes.get(&id).is_some_and(|node| {
            node.handler.is_some()
                && matches!(
                    node.control,
                    Control::TextInput {
                        number: Some(_),
                        ..
                    }
                )
        })
    }

    /// Whether `id` is a text field that holds what is typed until Enter or
    /// leaving, and sends it to its handler then.
    pub(super) fn commits_text(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|node| matches!(node.control, Control::TextInput { commit: true, .. }))
    }

    /// Leaving a number field commits its draft, as Enter does, and so does
    /// leaving a field that commits its text. A number field does not make
    /// the view stale: a draft that does not parse reverts silently, and one
    /// that does sends its message, which runs the view anyway.
    ///
    /// What was typed was typed for what the view shows still, so it is sent
    /// before the rest of the batch: the press that left the field may have
    /// selected what it shows next.
    pub(crate) fn queue_blur(&mut self, id: NodeId) {
        let drafting = self.nodes.get(&id).is_some_and(|node| {
            matches!(
                node.control,
                Control::TextInput {
                    number: Some(_),
                    ..
                } | Control::TextInput { commit: true, .. }
            )
        });
        if drafting {
            let queued = &mut self.dispatch.queued;
            let own = queued.iter().rposition(|(other, _)| *other == id);
            queued.insert(own.map_or(0, |own| own + 1), (id, Queued::Submit));
            self.dispatch.submitted.insert(id);
        }
    }

    /// Takes the text now in the field `id` as the text it shows and ends
    /// its draft; the view declares again, so that the field shows what the
    /// application made of the text.
    fn settle_text(&mut self, id: NodeId) -> Option<String> {
        let node = self.nodes.get_mut(&id)?;
        let text = node.editor.as_ref()?.text.clone();
        let Control::TextInput { value, draft, .. } = &mut node.control else {
            return None;
        };
        value.clone_from(&text);
        *draft = false;
        self.declare_again(id);
        Some(text)
    }

    /// An update for `id` is waiting. Updates to one node merge into one
    /// entry, so it is queued once, where the first arrived.
    pub(super) fn note_update(&mut self, id: NodeId) {
        if !self.dispatch.queued.contains(&(id, Queued::Update)) {
            self.dispatch.queued.push_back((id, Queued::Update));
        }
        self.stale_unless_handled(id);
    }

    /// The slab of the `App` driving this context, taken out so that the
    /// nodes can be changed beside it. Put it back with `self.handlers`.
    fn take_slab<M: 'static>(&mut self) -> Box<dyn core::any::Any> {
        let slab = self
            .dispatch
            .handlers
            .take()
            .unwrap_or_else(|| Box::new(HandlerSlab::<M>::default()));
        assert!(
            slab.is::<HandlerSlab<M>>(),
            "a context is driven by one message type"
        );
        slab
    }

    /// Turns what reached the nodes since the last frame into messages, in
    /// the order it arrived, through each node's handler. What reached a
    /// node without one stays where the declaration reads it.
    pub(crate) fn resolve<M: Clone + 'static>(&mut self, out: &mut Vec<M>) {
        self.dispatch.text_typed.clear();
        // Grid filter delays that have passed: queued before anything else, so
        // the declaration that follows the batch does not drop them.
        for rows in self.due_grid_filters() {
            self.collection_queue(rows, CollectionInput::FiltersDue);
        }
        if self.dispatch.queued.is_empty() {
            return;
        }
        let mut boxed = self.take_slab::<M>();
        let slab = boxed.downcast_mut::<HandlerSlab<M>>().unwrap();
        // One can queue another: a toolbar's button gives the focus to its
        // text, and the field that had it sends what was typed there.
        while let Some((id, kind)) = self.dispatch.queued.pop_front() {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            let Some(handler) = node
                .handler
                .and_then(|slot| slab.slots[slot as usize].as_ref())
            else {
                continue;
            };
            let enabled = node.enabled;
            match (kind, handler) {
                (Queued::Click, Handler::Message(message)) => {
                    if enabled && self.dispatch.clicks.contains(&id) {
                        out.push(message.clone());
                    }
                }
                (Queued::Click, Handler::Widget { click, .. }) => {
                    if enabled && self.dispatch.clicks.contains(&id) {
                        out.push(click.clone());
                    }
                }
                (Queued::Click, Handler::Refocus(message)) => {
                    if enabled && self.dispatch.clicks.contains(&id) {
                        out.push(message.clone());
                        self.refocus_editor(id);
                    }
                }
                (Queued::Click, Handler::Window(command)) => {
                    if enabled && self.dispatch.clicks.contains(&id) {
                        self.window.window_commands.push(*command);
                    }
                }
                (Queued::Click, Handler::Step(steps)) => {
                    let row = node.parent.and_then(|row| self.nodes.get(&row));
                    let field = row.and_then(|row| {
                        row.child_by_key(&self.nodes, &WidgetKey::named("$field"))
                            .copied()
                    });
                    if let (true, Some(field)) =
                        (enabled && self.dispatch.clicks.contains(&id), field)
                        && let Some(Handler::Number { on, options, mixed }) = self
                            .nodes
                            .get(&field)
                            .and_then(|node| node.handler)
                            .and_then(|slot| slab.slots[slot as usize].as_ref())
                    {
                        self.commit_number(field, *steps, on.as_ref(), options, *mixed, out);
                    }
                }
                (Queued::Update, _) => self.resolve_update(id, enabled, handler, out),
                (Queued::Submit, _) => self.resolve_submit(id, enabled, handler, out),
                (Queued::Declared, _) => self.resolve_declared(id, enabled, handler, out),
                // A pointer click already reached the widget as pointer events.
                (Queued::Click, Handler::Event(map) | Handler::Area { event: map, .. }) => {
                    if enabled
                        && self.dispatch.clicks.contains(&id)
                        && !self.dispatch.pointer_clicks.contains(&id)
                    {
                        out.extend(map(crate::UiEvent::Activate));
                    }
                }
                (Queued::Area, Handler::Event(map) | Handler::Area { event: map, .. }) => {
                    let (bounds, zoom) = (node.bounds, node.zoom);
                    // Taken even when disabled, so that nothing waits for a
                    // declaration that will not come.
                    if let Some(event) = self.take_area_event(id)
                        && enabled
                    {
                        out.extend(map(crate::WidgetInput::local(event, bounds, zoom)));
                    }
                }
                // Disabled too, so that a leave is not lost and the
                // application left believing the pointer is still there.
                (Queued::Hover(inside), Handler::Area { hover, .. }) => out.push(hover(inside)),
                (Queued::Area, Handler::Widget { event, .. }) => {
                    let (bounds, zoom) = (node.bounds, node.zoom);
                    if let (Some(event_in), true, Some(map)) =
                        (self.take_area_event(id), enabled, event)
                    {
                        out.extend(map(crate::WidgetInput::local(event_in, bounds, zoom)));
                    }
                }
                _ => {}
            }
        }
        self.dispatch.declared.clear();
        // A node with a handler has been answered; the rest wait for the
        // declaration that reads them.
        let nodes = &self.nodes;
        let handled = |id: &NodeId| nodes.get(id).is_none_or(|node| node.handler.is_none());
        self.dispatch.clicks.retain(handled);
        self.dispatch
            .pointer_clicks
            .retain(|id| self.dispatch.clicks.contains(id));
        self.dispatch.submitted.retain(handled);
        self.dispatch.handlers = Some(boxed);
    }

    /// Sends the first thing a declaration found about the rows `id`.
    fn resolve_declared<M>(
        &mut self,
        id: NodeId,
        enabled: bool,
        handler: &Handler<M>,
        out: &mut Vec<M>,
    ) {
        let declared = &mut self.dispatch.declared;
        let Some(at) = declared.iter().position(|(rows, _)| *rows == id) else {
            return;
        };
        let (_, input) = declared.remove(at);
        if let (true, Handler::Each(each)) = (enabled, handler) {
            each(ControlUpdate::Collection(alloc::vec![input]), out);
        }
    }

    /// Sends what the user changed in the node `id`, through its handler.
    fn resolve_update<M>(
        &mut self,
        id: NodeId,
        enabled: bool,
        handler: &Handler<M>,
        out: &mut Vec<M>,
    ) {
        if self.commits_text(id) {
            // Typed text waits for Enter or leaving; a pick is sent now, and
            // ends the draft.
            match self.dispatch.updates.get(&id) {
                Some(ControlUpdate::Text(_)) => {
                    self.dispatch.updates.remove(&id);
                    return;
                }
                Some(_) if enabled => {
                    self.settle_text(id);
                }
                _ => {}
            }
        }
        match handler {
            Handler::Number { on, options, mixed } => {
                // Only steps commit; typed text waits for Enter or leaving.
                if let Some(ControlUpdate::Number(steps)) = self.dispatch.updates.remove(&id)
                    && enabled
                {
                    self.commit_number(id, steps, on.as_ref(), options, *mixed, out);
                }
            }
            Handler::Autocomplete { change, .. } => {
                if let Some(update) = self.dispatch.updates.remove(&id)
                    && enabled
                {
                    if matches!(update, ControlUpdate::Text(_)) {
                        self.dispatch.text_typed.insert(id);
                    }
                    change(update, out);
                }
            }
            Handler::Map(map)
            | Handler::Field {
                change: Some(map), ..
            } => {
                if let Some(mut update) = self.dispatch.updates.remove(&id)
                    && enabled
                {
                    if matches!(update, ControlUpdate::Text(_)) {
                        self.dispatch.text_typed.insert(id);
                    }
                    // Fingers down and pressure are read when the message is
                    // made, as a declaration would read them.
                    if let ControlUpdate::Gesture(gesture) = &mut update {
                        (gesture.active, gesture.pressure) = self.gesture_contacts(id);
                    }
                    out.extend(map(update));
                }
            }
            Handler::Each(each) => {
                if let Some(update) = self.dispatch.updates.remove(&id)
                    && enabled
                {
                    each(update, out);
                }
            }
            _ => {}
        }
    }

    /// Sends what Enter submitted in the node `id`, through its handler.
    fn resolve_submit<M: Clone>(
        &mut self,
        id: NodeId,
        enabled: bool,
        handler: &Handler<M>,
        out: &mut Vec<M>,
    ) {
        if enabled && self.dispatch.submitted.contains(&id) && self.commits_text(id) {
            let drafting = self.field_state(id).is_some_and(|state| state.draft);
            if drafting && let Some(text) = self.settle_text(id) {
                match handler {
                    Handler::Autocomplete { change, .. } => {
                        change(ControlUpdate::Text(text), out);
                    }
                    Handler::Field {
                        change: Some(change),
                        ..
                    } => out.extend(change(ControlUpdate::Text(text))),
                    _ => {}
                }
            }
        }
        match handler {
            Handler::Number { on, options, mixed } => {
                if enabled && self.dispatch.submitted.contains(&id) {
                    self.commit_number(id, 0.0, on.as_ref(), options, *mixed, out);
                }
            }
            Handler::Field {
                submit: Some(message),
                ..
            } if enabled && self.dispatch.submitted.contains(&id) => {
                out.push(message.clone());
            }
            Handler::Autocomplete {
                submit: Some(message),
                ..
            } if enabled && self.dispatch.submitted.contains(&id) => {
                out.push(message.clone());
            }
            _ => {}
        }
    }

    /// Gives the focus to the text of the editor that the button `id` is part
    /// of, as a toolbar press does: the text is ready for typing again.
    fn refocus_editor(&mut self, id: NodeId) {
        let area = WidgetKey::named("$area");
        let mut next = self.nodes.get(&id).and_then(|node| node.parent);
        while let Some(group) = next {
            let Some(node) = self.nodes.get(&group) else {
                return;
            };
            if let Some(target) = node.child_by_key(&self.nodes, &area).copied() {
                self.focus_control(target);
                self.note_focus();
                return;
            }
            next = node.parent;
        }
    }

    /// The text of the rich editor whose toolbar holds the button `id`. A
    /// press there leaves the keyboard with it, so a press dragged off the
    /// button does not strand the focus on the toolbar.
    pub(super) fn toolbar_editor(&self, id: NodeId) -> Option<NodeId> {
        let node = self
            .nodes
            .get(&id)
            .filter(|node| node.kind == Kind::Button)?;
        let row = node.parent?;
        let group = self.nodes.get(&self.nodes.get(&row)?.parent?)?;
        if group.child_by_key(&self.nodes, &WidgetKey::named("$toolbar")) != Some(&row) {
            return None;
        }
        let area = *group.child_by_key(&self.nodes, &WidgetKey::named("$area"))?;
        matches!(self.nodes[&area].control, Control::RichEditor { .. }).then_some(area)
    }

    /// Commits the number field `id`: `steps` steps from its draft, or from
    /// its declared number when it has none. `on` of the result is sent when
    /// it differs from the declared number. Either way the field then shows
    /// the committed number and forgets the draft, so text that does not
    /// parse reverts without a message. A `mixed` field has no declared
    /// number to differ from or to show: a parsed number or a step always
    /// sends, and anything else leaves it empty.
    fn commit_number<M>(
        &mut self,
        id: NodeId,
        steps: f64,
        on: &dyn Fn(f64) -> M,
        options: &NumberOptions,
        mixed: bool,
        out: &mut Vec<M>,
    ) {
        let Some(node) = self.nodes.get(&id).filter(|node| node.enabled) else {
            return;
        };
        let Control::TextInput {
            value,
            number: Some(declared),
            draft,
            ..
        } = &node.control
        else {
            return;
        };
        let declared = declared.value;
        let text = node
            .editor
            .as_ref()
            .map_or_else(String::new, |editor| editor.text.clone());
        let drafting = *draft || text != *value;
        let typed = drafting.then(|| options.parse_in(self, &text)).flatten();
        let base = typed.unwrap_or(declared);
        let next = if steps == 0.0 {
            base
        } else {
            options.constrain(base + steps * options.step)
        };
        let sends = next != declared || (mixed && (typed.is_some() || steps != 0.0));
        if sends {
            out.push(on(next));
            // The field shows what was sent, which may be refused.
            self.declare_again(id);
        }
        let shown = if mixed && !sends {
            String::new()
        } else {
            options.format_in(self, next)
        };
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        if let Control::TextInput {
            value,
            number: Some(number),
            draft,
            ..
        } = &mut node.control
        {
            value.clone_from(&shown);
            number.value = next;
            *draft = false;
        }
        if let Some(editor) = &mut node.editor {
            editor.synchronize(&shown);
            self.census.editors_due = true;
        }
        self.invalidate_paint(id);
        self.pending |= Dirty::ACCESSIBILITY;
    }

    /// Declares with the handlers kept in this context's slab: what the
    /// `App` driver runs. `asked` is whether the application or input asked
    /// for it.
    pub(crate) fn run_app<M: 'static>(
        &mut self,
        size: Size,
        measurer: &mut impl TextMeasurer,
        asked: bool,
        view: impl Fn(&mut Ui<'_, M>),
    ) -> FrameStats {
        self.redeclare.view_stale |= asked;
        for again in [true, false] {
            let mut boxed = self.take_slab::<M>();
            let mut frame =
                core::mem::take(&mut boxed.downcast_mut::<HandlerSlab<M>>().unwrap().frame);
            self.dispatch.handlers = Some(boxed);
            let misfits = self.declare(size, measurer, &mut frame, again, &view);
            let mut boxed = self.take_slab::<M>();
            let slab = boxed.downcast_mut::<HandlerSlab<M>>().unwrap();
            self.store_handlers(slab, &mut frame);
            slab.frame = frame;
            self.dispatch.handlers = Some(boxed);
            if !misfits {
                break;
            }
        }
        // Ahead of the input that comes from here on.
        self.flush_grid_pending();
        self.stats
    }

    /// Moves what the declaration declared into the slots of the nodes it
    /// went to, and frees the slots of nodes that no longer send anything.
    fn store_handlers<M>(&mut self, slab: &mut HandlerSlab<M>, frame: &mut Vec<Handler<M>>) {
        for slot in self.dispatch.freed_handlers.drain(..) {
            slab.slots[slot as usize] = None;
            slab.free.push(slot);
        }
        slab.targets.clear();
        slab.targets.resize(frame.len(), None);
        for (id, index) in self.dispatch.handler_moves.drain(..) {
            match index {
                Some(index) => slab.targets[index as usize] = Some(id),
                None => {
                    if let Some(slot) = self.nodes.get_mut(&id).and_then(|node| node.handler.take())
                    {
                        slab.slots[slot as usize] = None;
                        slab.free.push(slot);
                    }
                }
            }
        }
        for (index, handler) in frame.drain(..).enumerate() {
            let Some(node) = slab.targets[index].and_then(|id| self.nodes.get_mut(&id)) else {
                continue;
            };
            let slot = *node.handler.get_or_insert_with(|| {
                slab.free.pop().unwrap_or_else(|| {
                    slab.slots.push(None);
                    (slab.slots.len() - 1) as u32
                })
            });
            node.submits = matches!(
                handler,
                Handler::Field {
                    submit: Some(_),
                    ..
                } | Handler::Autocomplete {
                    submit: Some(_),
                    ..
                }
            );
            slab.slots[slot as usize] = Some(handler);
        }
    }

    /// A frame without a declaration: time moves on, and layout and paint
    /// run over the tree as it is, where something is dirty.
    pub(crate) fn refresh(&mut self, size: Size, measurer: &mut impl TextMeasurer) -> FrameStats {
        let measurer = &mut Timed {
            inner: measurer,
            spent: Duration::ZERO,
        };
        let hovered = self.pointer.hovered;
        let inside = self.watch.inside.clone();
        self.begin_frame(size);
        self.resize_root(size);
        self.update_tooltip();
        self.refresh_bound(measurer);
        self.layout_pass(size, measurer);
        self.repair_hidden();
        self.prepare_controls(measurer);
        self.update_hover();
        if self.read_moved(hovered.as_slice(), self.pointer.hovered.as_slice())
            || self.read_moved(&inside, &self.watch.inside)
        {
            self.host.redraw_requested = true;
        }
        self.paint_and_finish(size, measurer);
        self.stats
    }

    /// Before a batch decides whether to declare: what time changed.
    pub(crate) fn prepare_batch(&mut self) {
        self.update_toasts();
        self.start_grid_timers();
        self.update_track_hold();
        self.update_menu_dwell();
    }

    /// Whether something the view reads changed since it last declared,
    /// apart from messages: kernel state it reads, host-set state, its own
    /// request for another frame, or the window's size.
    ///
    /// `covered` is whether the application says the view reads nothing that
    /// the messages of this batch changed, which is all that input answered
    /// by handlers does.
    pub(crate) fn view_wanted(&self, size: Size, covered: bool) -> bool {
        self.redeclare.view_stale
            || (self.redeclare.view_stale_handled && !covered)
            || self.host.redraw_requested
            || size != self.window.size
    }

    /// Whether input has moved a hover, focus or press that the view observed
    /// since the frame that left them as `before`.
    pub(crate) fn interaction_moved(&self, before: &Interaction) -> bool {
        let now = self.interaction();
        let mut kinds = before.each().into_iter().zip(now.each());
        kinds.any(|(was, is)| self.read_moved(was, is))
            || self.redeclare.view_reads_modality && before.keyboard != now.keyboard
    }

    pub(crate) fn interaction(&self) -> Interaction {
        let fingers = self.touch.touches.values().map(|touch| &touch.pointer);
        let pointers = core::iter::once(&self.pointer).chain(fingers);
        let held = pointers
            .filter_map(|pointer| pointer.captured.filter(|id| pointer.hovered == Some(*id)));
        let region = |id: &NodeId| {
            let node = self.nodes.get(id);
            node.is_some_and(|node| node.control == Control::Region)
        };
        let mut focus_inside = Vec::new();
        let mut next = self.focus.current;
        while let Some(id) = next {
            if region(&id) {
                focus_inside.push(id);
            }
            next = self.nodes.get(&id).and_then(|node| node.parent);
        }
        Interaction {
            // A region is read by what is inside it, not by being what the
            // pointer is on, which moves between it and its children.
            hovered: self.pointer.hovered.filter(|id| !region(id)),
            focused: self.focus.current,
            pressed: held
                .chain(self.input.keyboard_pressed.map(|(id, _)| id))
                .collect(),
            inside: self.watch.inside.clone(),
            focus_inside,
            keyboard: self.focus.keyboard_modality,
        }
    }

    /// Records what the batch did in the frame's statistics.
    pub(crate) fn note_batch(&mut self, declared: bool, messages: usize) -> FrameStats {
        self.stats.declared = declared;
        self.stats.messages = messages;
        self.stats
    }

    /// Applies what `update` asked for. Returns whether the view reads any
    /// of it, and so has to declare.
    pub(crate) fn apply_requests(&mut self, window: WindowId, requests: &mut Requests) -> bool {
        let mut changed = false;
        if self.config.settings.0 != requests.theme.0 {
            self.config.settings.0 = requests.theme.0;
            if let Some(theme) = requests.theme.1.clone()
                && !self.config.high_contrast
            {
                self.set_theme(theme);
            }
            changed = true;
        }
        if self.window.zoom_applied != requests.zoom.0 {
            self.window.zoom_applied = requests.zoom.0;
            changed |= self.set_zoom(requests.zoom.1);
        }
        if self.config.settings.1 != requests.messages.0 {
            self.config.settings.1 = requests.messages.0;
            self.set_messages(
                requests
                    .messages
                    .1
                    .clone()
                    .map(|m| Box::new(Shared(m)) as _),
            );
            changed = true;
        }
        if self.config.settings.2 != requests.format.0 {
            self.config.settings.2 = requests.format.0;
            self.set_format(requests.format.1.clone().map(|f| Box::new(Shared(f)) as _));
            changed = true;
        }
        if self.config.settings.3 != requests.bindings.0 {
            self.config.settings.3 = requests.bindings.0;
            for (id, shortcut) in &requests.bindings.1 {
                self.set_binding(id.clone(), shortcut.clone());
            }
            changed = true;
        }
        if let Some(clip) = requests.clip.take() {
            self.host.clip_out = Some(clip);
        }
        if requests.paste.contains(&window) {
            requests.paste.retain(|target| *target != window);
            self.host.clip_in = None;
            self.host.paste_requested = true;
        }
        // One dialog at a time: the next waits for the answer to this one.
        #[cfg(feature = "std")]
        if !requests.file_busy.contains(&window)
            && let Some(first) = requests
                .files
                .iter()
                .position(|(target, _)| *target == window)
        {
            let (_, files) = requests.files.remove(first);
            requests.file_busy.push(window);
            self.files.chosen_files = None;
            self.files.file_request = Some(files);
        }
        self.host.notifications.append(&mut requests.notifications);
        self.window.window_commands.extend(
            requests
                .window_commands
                .extract_if(.., |(target, _)| *target == window)
                .map(|(_, command)| command),
        );
        for (_, number, toast) in requests
            .toasts
            .extract_if(.., |(target, ..)| *target == window)
        {
            requests
                .toast_ids
                .push((number, window, self.push_toast(toast)));
            changed = true;
        }
        changed
    }

    pub(crate) fn take_pasted(&mut self) -> Option<crate::Clip> {
        self.host.clip_in.take()
    }

    #[cfg(feature = "std")]
    pub(crate) fn take_chosen_files(&mut self) -> Option<Vec<std::path::PathBuf>> {
        self.files.chosen_files.take()
    }

    /// The nodes declared with this key, in the order they are declared.
    fn named_nodes(&self, key: &str) -> Vec<NodeId> {
        let mut named = Vec::new();
        let mut left = alloc::vec![self.root];
        while let Some(id) = left.pop() {
            let node = &self.nodes[&id];
            if matches!(&node.key, WidgetKey::Named(name) if name == key) {
                named.push(id);
            }
            left.extend(node.children.iter().rev());
        }
        named
    }

    /// Focuses the widget declared with this key, wherever it is: the widget
    /// itself when it takes focus, or else what it holds. That is the text of
    /// a code or rich editor or a text area, or the first widget inside that
    /// Tab reaches. A focusable widget with the key wins over a container.
    pub(crate) fn focus_named(&mut self, key: &str) {
        let named = self.named_nodes(key);
        let held = |id: &NodeId| {
            let area = self.nodes[id].child_by_key(&self.nodes, &WidgetKey::named("$area"));
            area.copied()
                .filter(|area| self.nodes[area].focusable())
                .or_else(|| self.tab_candidates(*id).first().copied())
        };
        let target = named
            .iter()
            .copied()
            .find(|id| self.nodes[id].focusable())
            .or_else(|| named.iter().find_map(held));
        if let Some(target) = target {
            let shown = |this: &Self| (this.focus.current, this.nodes[&target].bounds);
            let before = shown(self);
            self.request_focus(target);
            self.enforce_modal();
            self.note_focus();
            // This frame is painted already, and no input need follow that
            // would paint what has moved.
            self.host.redraw_requested |= shown(self) != before;
        }
    }

    /// Whether the hover, focus or press went from or to a widget whose
    /// response the view reads.
    pub(super) fn read_moved(&self, from: &[NodeId], to: &[NodeId]) -> bool {
        Interaction::moved(from, to)
            .any(|id| self.nodes.get(&id).is_some_and(|node| node.observed.get()))
    }

    /// Asks for another frame when a declaration itself moved the keyboard or
    /// the pointer from or to a widget whose focus or hover the view reads, or
    /// ended a press there: no input follows that would have the view declared
    /// again. `before` is what the declaration before this one saw.
    pub(super) fn follow_interaction(&mut self, before: &Interaction) {
        let (seen, now) = (&self.declaration.interaction, self.interaction());
        let mut kinds = before.each().into_iter().zip(seen.each()).zip(now.each());
        // What the view shows for a widget may take the hover or the focus from
        // it, and a view that hears of that takes it away again, without end.
        // So a declaration that came with such a move is not followed.
        let follows = kinds.any(|((before, seen), now)| {
            !self.read_moved(before, seen) && self.read_moved(seen, now)
        });
        self.host.redraw_requested |= follows;
    }
}
