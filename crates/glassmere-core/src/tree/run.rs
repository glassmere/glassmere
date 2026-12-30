//! One declaration: running the view, reconciling what it declared with the
//! nodes there were, and removing what it no longer declares.

use super::*;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How many declarations in a row layout alone brings. One that settles does
/// so in a few; a split with labels in a window too small for it took 27.
const ROUNDS: u8 = 64;

fn side(bounds: Rect, vertical: bool) -> f32 {
    if vertical {
        bounds.height
    } else {
        bounds.width
    }
}

impl Context {
    /// Declare once after an event or application update. An unchanged declaration
    /// reuses nodes and skips both layout and scene generation.
    pub fn run(
        &mut self,
        size: Size,
        measurer: &mut impl TextMeasurer,
        view: impl FnOnce(&mut Ui<'_>),
    ) -> FrameStats {
        // A view declared without an `App` has no `update` to send to, so
        // no handler is kept.
        let mut handlers = Vec::new();
        self.deliver_early();
        self.declare(size, measurer, &mut handlers, false, view);
        self.dispatch.handler_moves.clear();
        self.dispatch.freed_handlers.clear();
        // Only a handler takes what reached an event area; kept without one it
        // would grow with every pointer move.
        self.dispatch.pending_area_events.get_mut().clear();
        self.note_batch(true, 0)
    }

    /// Runs the view once and brings the tree, layout and scene up to date
    /// with it. The handlers it declares are left in `handlers`.
    ///
    /// With `again`, the view can be run once more: it is to be when this
    /// returns true, which it does before it paints, as the layout has given
    /// a container that scales its content to fit another size.
    pub(super) fn declare<M: 'static>(
        &mut self,
        size: Size,
        measurer: &mut impl TextMeasurer,
        handlers: &mut Vec<crate::app::Handler<M>>,
        again: bool,
        view: impl FnOnce(&mut Ui<'_, M>),
    ) -> bool {
        let measurer = &mut Timed {
            inner: measurer,
            spent: Duration::ZERO,
        };
        self.begin_frame(size);
        self.census.preparing.valid = false;
        self.census.preparing.epoch += 1;
        let declare_started = Instant::now();
        let declare_span = tracing::trace_span!("glassmere.declare").entered();
        let mut clicks = core::mem::take(&mut self.dispatch.clicks);
        let mut updates = core::mem::take(&mut self.dispatch.updates);
        // A submit is only ever a handler's: nothing declared reads one.
        self.dispatch.submitted.clear();
        let mut warnings = core::mem::take(&mut self.config.style_warnings);
        let mut observed = None;
        let mut redraw = false;
        let mut focus = None;
        let mut host = crate::ui::HostOutbox::default();
        let mut layers = Vec::new();
        self.begin_declaration();
        let mut waiting: Vec<NodeId> = clicks.iter().chain(updates.keys()).copied().collect();
        self.await_popups(&mut waiting);
        let before = self.await_interaction(&mut waiting);
        self.await_sizes(&mut waiting);
        self.mark_awaiting(waiting);
        self.reset_counts();
        live_mut(&mut self.nodes, self.root).resolved = self.root_text();
        let panics = self.misuse_panics();
        // The view measures through the same measurer the layout will use. It
        // is lent for the view alone: reconcile takes it back afterwards.
        let probe = core::cell::RefCell::new(&mut *measurer);
        let measure = |text: &str, style: &glassmere_scene::TextStyle, width: Option<f32>| {
            probe.borrow_mut().measure_styled(text, style, width)
        };
        let mut ui = Ui {
            context: self,
            measure: &measure,
            parent: Some(self.root),
            pending_key: None,
            clicks: &mut clicks,
            elements: self.take_spare(Some(self.root)),
            keys: crate::ui::Keys::default(),
            declared: None,
            sites: crate::ui::Sites::default(),
            updates: &mut updates,
            warnings: &mut warnings,
            observed: &mut observed,
            redraw: &mut redraw,
            focus: &mut focus,
            host: &mut host,
            layers: &mut layers,
            enabled: true,
            text: self.inherited_at_root(),
            zoom: 1.0,
            popup_effects: None,
            handlers,
            handler_base: 0,
        };
        let ((), refused) = crate::reactive::declaring(panics, || {
            view(&mut ui);
            // Over everything the view declared, so a press on an edge is the
            // edge's.
            if ui.host.frameless {
                ui.resize_frame(6.0);
            }
            ui.declare_toasts();
        });
        let mut elements = ui.elements;
        self.give_keys(ui.keys);
        self.cuts.get_mut().sweep(self.frame);
        for message in refused {
            self.misuse(None, message);
        }
        append_layers(&mut elements, layers, &mut host);
        self.config.style_warnings = warnings;
        // After the view, so the graph holds what this frame read.
        self.state_graph = observed
            .as_ref()
            .map(crate::Store::graph)
            .unwrap_or_default();
        self.note_reads(redraw, &host);
        self.apply_outbox(host);
        let size = Size::new(size.width.max(0.0), size.height.max(0.0));
        self.resize_root(size);
        self.declaration.drop_spares();
        self.reconcile(self.root, elements, measurer);
        self.clear_declared();
        self.refresh_bound(measurer);
        self.stats.skipped = self.declaration.skipped.get();
        self.after_reconcile(focus);
        drop(declare_span);
        self.stats.declare = declare_started.elapsed();
        self.layout_pass(size, measurer);
        if again && self.misfits() {
            return true;
        }
        self.repair_hidden();
        self.prepare_controls(measurer);
        self.update_hover();
        self.follow_interaction(&before);
        self.stats.elements = self.declaration.declared.get();
        self.stats.element_bytes = self.declaration.declared_bytes.get();
        self.paint_and_finish(size, measurer);
        false
    }

    fn reset_counts(&self) {
        self.declaration.skipped.set(0);
        self.declaration.declared.set(0);
        self.declaration.declared_bytes.set(0);
        self.declaration.families.borrow_mut().clear();
    }

    /// Keeps what the view that has just run asked for and read: it says when
    /// the next one is due.
    fn note_reads(&mut self, redraw: bool, host: &crate::ui::HostOutbox) {
        self.host.redraw_requested = false;
        self.redeclare.view_stale |= redraw;
        self.redeclare.awaits_layout = host.awaits_layout;
        self.redeclare.fits_new = host.fits_new;
        self.redeclare.view_reads_scroll = self.redeclare.reading_scroll.get();
        self.redeclare.view_reads_modality = self.redeclare.reading_modality.get();
    }

    /// Lets go of what layout has just found to be hidden, or a view that has
    /// the focus to scroll no longer.
    pub(super) fn repair_hidden(&mut self) {
        let focusable = |id| self.nodes.get(&id).is_some_and(Node::focusable);
        let lost = self.focus.current.is_some_and(|id| !focusable(id));
        if core::mem::take(&mut self.paint.hidden_changed) || lost {
            self.repair_interaction();
            self.enforce_modal();
            self.note_focus();
        }
    }

    /// Forgets what the last declaration left in the maps the next one reads.
    fn begin_declaration(&mut self) {
        // What reached the nodes is in the maps the declaration reads, or
        // was resolved into messages already.
        self.dispatch.queued.clear();
        self.dispatch.declared.clear();
        self.clear_declared();
        self.redeclare.view_stale = false;
        self.redeclare.view_stale_handled = false;
        self.redeclare.reading_scroll.set(false);
        self.redeclare.fitted.get_mut().clear();
        self.redeclare.reading_modality.set(false);
    }

    /// Empties the maps a declaration fills for `reconcile` to take.
    fn clear_declared(&mut self) {
        self.declaration.observed_new.borrow_mut().clear();
        self.declaration.placed.get_mut().clear();
        self.declaration.bound_new.borrow_mut().clear();
        self.declaration.rows_new.borrow_mut().clear();
        self.declaration.reveals_new.borrow_mut().clear();
    }

    /// Paints what is dirty and closes the frame's statistics.
    pub(super) fn paint_and_finish(
        &mut self,
        size: Size,
        measurer: &mut Timed<'_, impl TextMeasurer>,
    ) {
        if self.pending.contains(Dirty::PAINT) {
            self.paint_pass(size, measurer);
        }
        self.diagnose_paint();
        self.stats.dirty = self.pending;
        self.stats.shaping = measurer.spent;
        self.pending = Dirty::empty();
    }

    /// Resets the per-frame record and advances the clocks that run before
    /// anything is declared.
    pub(super) fn begin_frame(&mut self, size: Size) {
        self.stats = FrameStats::default();
        self.window.size = size;
        self.frame += 1;
        self.stats.frame = self.frame;
        self.paint.damage.clear();
        self.window.resizing = size != self.paint.scene.size;
        // Whatever else has changed may give everything another size.
        if !self.host.redraw_requested
            || self.redeclare.view_stale
            || self.redeclare.view_stale_handled
            || self.window.resizing
            || self.bound_moved()
        {
            self.redeclare.settling = Settling::default();
        }
        self.begin_animation_frame();
        self.update_images();
        self.update_toasts();
        self.update_touches();
    }

    /// A view that read a hover, focus or press, and a widget that is built
    /// from them, are declared again when they move. Returns what the last
    /// declaration saw of them.
    fn await_interaction(&mut self, waiting: &mut Vec<NodeId>) -> Interaction {
        // Not every event that moves the pointer looks at what is there: a
        // drag does not, and neither does a context menu asked for elsewhere.
        self.update_hover();
        let now = self.interaction();
        let before = core::mem::replace(&mut self.declaration.interaction, now);
        let now = &self.declaration.interaction;
        for (was, is) in before.each().into_iter().zip(now.each()) {
            waiting.extend(Interaction::moved(was, is).filter(|id| {
                self.nodes
                    .get(id)
                    .is_some_and(|node| node.observed.get() || node.kind == Kind::Custom)
            }));
        }
        before
    }

    /// A view declares a menu or list from what is open, so what holds its
    /// owner is declared while it is open, and once after it has closed.
    fn await_popups(&mut self, waiting: &mut Vec<NodeId>) {
        waiting.append(&mut self.declaration.popup_owners);
        let owners: Vec<NodeId> = self.popup_levels().map(|popup| popup.owner).collect();
        waiting.extend_from_slice(&owners);
        self.declaration.popup_owners = owners;
    }

    /// What layout has since given another size than it was built for is
    /// declared again, in a memo too. So is a split in a window of another
    /// size, which it goes by as well.
    fn await_sizes(&mut self, waiting: &mut Vec<NodeId>) {
        for (&(id, vertical), built) in self.redeclare.sizes.get_mut() {
            built.before = built.size;
            let stale = self.nodes.get(&id).is_some_and(|node| {
                built.size != Some(side(node.local_bounds(), vertical))
                    || self.window.resizing && matches!(node.kind, Kind::Split | Kind::SplitRow)
            });
            if stale {
                built.size = None;
                waiting.push(id);
            }
        }
    }

    /// Ancestors of everything with input waiting, so that a memoized
    /// container knows in one lookup whether it must declare again.
    fn mark_awaiting(&mut self, waiting: Vec<NodeId>) {
        self.declaration.awaiting.clear();
        for id in waiting {
            let mut ancestor = Some(id);
            while let Some(node) = ancestor.filter(|id| self.declaration.awaiting.insert(*id)) {
                ancestor = self.nodes.get(&node).and_then(|node| node.parent);
            }
        }
    }

    /// Takes in what the view asked the host for during the declaration.
    fn apply_outbox(&mut self, mut host: crate::ui::HostOutbox) {
        for (node, message) in core::mem::take(&mut host.misuse) {
            self.misuse(node, message);
        }
        for id in core::mem::take(&mut host.commands) {
            // The command's button reports this on the next declaration, and
            // no input follows a menu pick to bring one. What waits came after
            // the pick.
            if self.deliver_event(crate::Event::Command(id)) {
                self.host.redraw_requested = true;
            }
        }
        #[cfg(feature = "std")]
        {
            self.files.watch_requests = host.watched;
        }
        if let Some(menu) = host.menu
            && self.host.menu_shown.as_ref() != Some(&menu)
        {
            self.host.menu_shown = Some(menu.clone());
            self.host.menu_out = Some(menu);
        }
        self.host.menu_drawn = self
            .host
            .menu_shown
            .as_ref()
            .is_some_and(|menu| host.drawn_menus.contains(menu));
        self.window.frameless = host.frameless;
        if let Some(tray) = host.tray
            && !crate::platform::same_tray(self.host.tray_shown.as_ref(), tray.as_ref())
        {
            self.host.tray_shown.clone_from(&tray);
            self.host.tray_out = Some(tray);
        }
        #[cfg(feature = "std")]
        {
            self.files.image_requests = host.images;
            self.trim_images();
        }
        self.apply_toasts(host.toasts);
    }

    /// Gives the root the window's size, when that changed.
    pub(super) fn resize_root(&mut self, size: Size) {
        if self.paint.scene.size == size {
            return;
        }
        let root = live_mut(&mut self.nodes, self.root);
        root.style.width = Length::Px(size.width);
        root.style.height = Length::Px(size.height);
        let direction = self.config.direction;
        self.layout
            .set_style(
                root.layout_id,
                layout_style(&root.style, Kind::Column, false, false, direction),
            )
            .expect(TAFFY_NODE);
        self.pending |= Dirty::LAYOUT | Dirty::PAINT;
    }

    /// What the reconciled tree implies: command shortcuts, event areas,
    /// interaction state that pointed at removed nodes, modality and focus.
    fn after_reconcile(&mut self, focus: Option<(Option<NodeId>, WidgetKey)>) {
        // One walk finds the few nodes that are asked about by what they
        // are: a long table has hundreds that are none of them.
        let mut commands = Vec::new();
        let mut contents = Vec::new();
        let mut caption_buttons = [None; 3];
        let mut captions = Vec::new();
        let mut areas = HashMap::default();
        let mut watched = Vec::new();
        for (id, node) in &self.nodes {
            if node.control.presents_content() {
                contents.push(*id);
            }
            match &node.control {
                Control::Command {
                    shortcut: Some(shortcut),
                    ..
                } if node.enabled && self.attached(*id) => {
                    commands.push((*id, shortcut.clone()));
                }
                Control::MinimizeButton => _ = caption_buttons[0].get_or_insert(*id),
                Control::MaximizeButton => _ = caption_buttons[1].get_or_insert(*id),
                Control::CloseButton => _ = caption_buttons[2].get_or_insert(*id),
                Control::Region | Control::HoverArea(_) if self.attached(*id) => watched.push(*id),
                _ => {}
            }
            if node.caption() && self.attached(*id) {
                captions.push(*id);
            }
            let area = match node.control {
                Control::EventArea(area) | Control::HoverArea(area) => Some(area),
                // A widget of the application's own hears what it asked to.
                _ => node
                    .custom
                    .as_ref()
                    .map(|widget| widget.input)
                    .filter(|input| *input != crate::EventArea::default()),
            };
            if let Some(area) = area.filter(|_| self.attached(*id)) {
                areas.insert(*id, area);
            }
        }
        let mut shortcuts = HashSet::new();
        for (id, shortcut) in commands {
            // Two scopes may bind the same keys; one scope may not.
            let scope = self.scope_of(id);
            if !shortcuts.insert((scope, shortcut.clone())) {
                self.misuse(
                    Some(id),
                    format!("duplicate enabled command shortcut in one scope: {shortcut:?}"),
                );
            }
        }
        for id in contents {
            if let Some(input) = self.input_inside(id) {
                let message = if self.nodes[&id].control.holds_content() {
                    "a button's content takes no input: the button is the one target, \
                     so a widget that takes input inside it is never reached"
                } else {
                    "`named_group`'s content takes no input: it is reported as one node, \
                     so a widget that takes input inside it is left out; use `column` or \
                     `row` for widgets that take input"
                };
                self.misuse(Some(input), String::from(message));
            }
        }
        captions.sort_unstable_by_key(|id| id.0);
        // Ids rise as nodes are created, so a parent comes before what is in it.
        watched.sort_unstable_by_key(|id| id.0);
        self.watch.watched = watched;
        self.window.caption_buttons = caption_buttons;
        self.window.captions = captions;
        self.dispatch.areas = areas;
        self.prune_side_tables();
        self.repair_interaction();
        self.focus_new_popovers();
        self.focus_find_query();
        if let Some((parent, key)) = focus
            && let Some(target) = self
                .nodes
                .get(&parent.unwrap_or(self.root))
                .and_then(|node| node.child_by_key(&self.nodes, &key))
                .copied()
            && self.nodes[&target].focusable()
        {
            self.request_focus(target);
        }
        // After whatever else moves the focus, which may be beneath a dialog.
        self.enforce_modal();
        self.update_tooltip();
        self.note_focus();
    }

    /// A node inside the button `id`, which holds content, that a press
    /// could land on: the button is the one target, so it would hide the
    /// button from the pointer, or never be reached.
    fn input_inside(&self, id: NodeId) -> Option<NodeId> {
        let mut inside = self.nodes[&id].children.clone();
        while let Some(id) = inside.pop() {
            let node = &self.nodes[&id];
            if matches!(node.kind, Kind::Popup | Kind::Popover) {
                continue;
            }
            if node.takes_pointer() {
                return Some(id);
            }
            inside.extend_from_slice(&node.children);
        }
        None
    }

    /// Computes layout when something asked for it, then the bounds that
    /// follow from it.
    pub(super) fn layout_pass(&mut self, size: Size, measurer: &mut Timed<'_, impl TextMeasurer>) {
        let layout_started = Instant::now();
        let layout_span = tracing::trace_span!("glassmere.layout").entered();
        let layout_ran = self.pending.contains(Dirty::LAYOUT);
        self.diagnose_accessibility();
        if self.pending.contains(Dirty::LAYOUT) {
            let root = self.nodes[&self.root].layout_id;
            self.sync_measures();
            self.layout_run += 1;
            let pass = self.layout_run;
            self.layout
                .compute_layout_with_measure(
                    root,
                    taffy::Size {
                        width: taffy::AvailableSpace::Definite(size.width),
                        height: taffy::AvailableSpace::Definite(size.height),
                    },
                    |inputs, _, context, style| {
                        taffy::compute_leaf_layout(
                            inputs,
                            style,
                            |_, _| 0.0,
                            |known, available| {
                                let measured = if let Some(Measurement {
                                    wrapped: Some((text, style)),
                                    spans,
                                    remembered,
                                    ..
                                }) = context
                                {
                                    let width = known.width.or(match available.width {
                                        taffy::AvailableSpace::Definite(width) => Some(width),
                                        taffy::AvailableSpace::MinContent => Some(1.0),
                                        taffy::AvailableSpace::MaxContent => None,
                                    });
                                    self.stats.text_measures += 1;
                                    let bits = width.map(f32::to_bits);
                                    // The measurer gives one answer to identical
                                    // arguments within a pass, so a repeat is
                                    // answered from the leaf.
                                    match remembered.0 {
                                        Some((at, same, size)) if at == pass && same == bits => {
                                            size
                                        }
                                        _ => {
                                            let size = match spans {
                                                Some(spans) => {
                                                    measurer.geometry_rich(spans, style, width).size
                                                }
                                                None => measurer.measure_styled(text, style, width),
                                            };
                                            remembered.0 = Some((pass, bits, size));
                                            size
                                        }
                                    }
                                } else {
                                    context.map(|context| context.size).unwrap_or_default()
                                };
                                taffy::Size {
                                    width: known.width.unwrap_or(measured.width),
                                    height: known.height.unwrap_or(measured.height),
                                }
                            },
                        )
                    },
                )
                .unwrap();
            self.stats.layout_passes = 1;
            self.paint.geometry_dirty = true;
            self.pending |= Dirty::PAINT;
        }
        if self.paint.geometry_dirty {
            self.refresh_bounds(size);
        }
        // A tab that became the selected one is brought into its strip.
        for tab in core::mem::take(&mut self.census.reveal_tabs) {
            if let Some(strip) = self.nodes.get(&tab).and_then(|node| node.parent) {
                self.reveal_in_strip(strip, tab);
            }
        }
        if let Some(id) = self.focus.reveal.take()
            && self.focus.current == Some(id)
            && self.nodes.contains_key(&id)
        {
            self.scroll_into_view(id);
        }
        self.follow_layout(layout_ran);
        drop(layout_span);
        self.stats.layout = layout_started.elapsed();
        self.diagnose_layout(layout_ran);
    }

    /// The width or height `id` was laid out at, for a declaration that builds
    /// something from it, a virtual range for one.
    pub(crate) fn read_viewport(&self, id: NodeId, axis: Axis) -> Option<f32> {
        let vertical = axis == Axis::Vertical;
        let size = Some(side(self.nodes.get(&id)?.local_bounds(), vertical));
        let mut sizes = self.redeclare.sizes.borrow_mut();
        sizes.entry((id, vertical)).or_default().size = size;
        size
    }

    /// Both of them, as [`Self::read_viewport`] gives one.
    pub(crate) fn read_size(&self, id: NodeId) -> Option<Size> {
        let width = self.read_viewport(id, Axis::Horizontal)?;
        Some(Size::new(width, self.read_viewport(id, Axis::Vertical)?))
    }

    /// [`Self::read_size`] for a scale that is chosen by it: when layout
    /// gives the node another size, the view is declared again before
    /// anything is painted.
    pub(crate) fn read_size_to_fit(&self, id: NodeId) -> Option<Size> {
        let size = self.read_size(id);
        self.redeclare.fitted.borrow_mut().push((id, size));
        size
    }

    /// Whether layout has just given a container another size than the scale
    /// of its content was chosen for.
    fn misfits(&self) -> bool {
        let fitted = self.redeclare.fitted.borrow();
        self.redeclare.fits_new
            || fitted.iter().any(|&(id, size)| {
                let node = self.nodes.get(&id).filter(|_| self.attached(id));
                node.is_some_and(|node| {
                    let bounds = node.local_bounds();
                    size != Some(Size::new(bounds.width, bounds.height))
                })
            })
    }

    /// How far `id` is scrolled down, in its own pixels.
    pub(crate) fn scrolled_to(&self, id: NodeId) -> Option<f32> {
        let node = self.nodes.get(&id)?;
        Some(node.scroll.offset / node.zoom)
    }

    /// What was built for a size that layout has since changed, or before
    /// there was a layout, is stale, and no input brings another declaration,
    /// so one is asked for. That has no end where what is built for one size
    /// makes another. When every size is back at what it was before this
    /// declaration, the next one brings this one again: it is asked for once
    /// all the same, for what may have moved meanwhile, as the hover does.
    /// What goes round a longer way is followed [`ROUNDS`] times.
    fn follow_layout(&mut self, layout_ran: bool) {
        let mut sizes = core::mem::take(self.redeclare.sizes.get_mut());
        let (mut fits, mut went_back) = (true, true);
        sizes.retain(|&(id, vertical), built| {
            let Some(node) = self.nodes.get(&id) else {
                return false;
            };
            let now = Some(side(node.local_bounds(), vertical));
            // What is hidden with its tab is of any size.
            if [built.size, built.before] == [now; 2] || !self.attached(id) {
                return true;
            }
            // It was declared again, and nothing went by its size any longer.
            if built.size.is_none() {
                return false;
            }
            fits &= built.size == now;
            went_back &= built.before == now;
            true
        });
        let redeclare = &mut self.redeclare;
        *redeclare.sizes.get_mut() = sizes;
        let new = core::mem::take(&mut redeclare.awaits_layout);
        fits |= !layout_ran;
        if fits && !new {
            redeclare.settling = Settling::default();
            return;
        }
        went_back &= !fits;
        let settling = &mut redeclare.settling;
        if settling.rounds < ROUNDS && !(went_back && settling.went_back) {
            settling.rounds += 1;
            self.host.redraw_requested = true;
        }
        settling.went_back = went_back;
    }

    /// Follows the pointer to whatever is under it after layout moved things.
    pub(super) fn update_hover(&mut self) {
        let hover = self.pointer.position.and_then(|p| self.hit_test(p));
        if hover != self.pointer.hovered {
            for id in [self.pointer.hovered, hover].into_iter().flatten() {
                self.invalidate_paint(id);
                self.invalidate_pointer_follower(id);
            }
            self.pointer.hovered = hover;
            self.pending |= Dirty::PAINT;
        }
        self.sync_inside();
        self.repair_bar_hover();
        self.repair_tooltip();
    }

    /// Assembles the scene: the tree, then everything drawn over it.
    fn paint_pass(&mut self, size: Size, measurer: &mut Timed<'_, impl TextMeasurer>) {
        let paint_started = Instant::now();
        let _paint_span = tracing::trace_span!("glassmere.paint").entered();
        self.follow_captions();
        // The application's measurer is called while the overlays are drawn,
        // and it can unwind. So all the painting is done before the last scene
        // is written over, and a pass that unwinds leaves it as it was. What
        // is drawn over the tree waits in a scene of its own until the tree is
        // in.
        let root = self.paint(self.root);
        let mut above = Vec::new();
        for popover in self.top_popovers() {
            above.push(self.paint(popover));
        }
        let panels = self.popup_panels();
        for panel in &panels {
            above.push(self.paint(*panel));
        }
        // The panel of a menu that has closed since the view ran is still in
        // the tree: it leaves the scene without being removed, and comes back
        // without being made when the menu opens before the view runs again.
        let before = core::mem::take(&mut self.paint.painted_panels);
        for panel in before.iter().chain(&panels) {
            if before.contains(panel) != panels.contains(panel)
                && let Some(node) = self.nodes.get(panel)
            {
                self.add_damage(self.painted_area(node));
            }
        }
        self.paint.painted_panels = panels;
        // The chunks that nothing was written over, a removed node's among
        // them, are let go.
        self.paint.spare_chunks.clear();
        self.paint.loose_chunks.clear();
        let mut over = Scene {
            size,
            primitives: Vec::new(),
        };
        // Whatever the overlays drew last time is repainted whether they
        // draw it again or not, because nothing else knows they were
        // there.
        for rect in core::mem::take(&mut self.paint.painted_overlays) {
            self.add_damage(rect);
        }
        self.paint_dock_drag(&mut over, measurer);
        self.paint_tooltip(&mut over, measurer);
        // Nothing from here on runs the application's code. The chunks are
        // written over the last scene's primitives, and what they do not
        // reach is cut off.
        // A ghost finds its place by where the chunks are put, so then none of
        // them is left where the last assembly put it.
        self.paint.assembly += if self.animation.ghosts.is_empty() {
            1
        } else {
            2
        };
        let assembly = self.paint.assembly;
        let mut primitives = core::mem::take(&mut self.paint.scene.primitives);
        let mut at = 0;
        for chunk in core::iter::once(root).chain(above) {
            #[cfg(debug_assertions)]
            let from = at;
            chunk.place(&mut primitives, &mut at, assembly);
            #[cfg(debug_assertions)]
            assert_eq!(chunk.assert_placed(&primitives, from), at);
        }
        primitives.truncate(at);
        self.paint_ghosts(&mut primitives);
        primitives.append(&mut over.primitives);
        let mut scene = Scene { size, primitives };
        // A scene that has shrunk well below the room it holds gives back
        // some of it.
        let len = scene.primitives.len();
        if scene.primitives.capacity() > len.max(256).saturating_mul(4) {
            scene.primitives.shrink_to(len.saturating_mul(2));
        }
        self.paint.scene = scene;
        self.stats.scene_rebuilt = true;
        self.paint.damage.append(&mut self.paint.pending_damage);
        self.stats.paint = paint_started.elapsed();
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the children: its steps share what is matched so far"
    )]
    pub(super) fn reconcile(
        &mut self,
        parent: NodeId,
        mut elements: Vec<Element>,
        measurer: &mut impl TextMeasurer,
    ) {
        // A dock's panels are found by id while its subtree is reconciled.
        let outer = (self.nodes[&parent].kind == Kind::Dock).then(|| self.enter_dock(Some(parent)));
        let node = &self.nodes[&parent];
        let old_children = self.declaration.copy_ids(&node.children);
        let inherited = node.resolved.clone();
        let outer_zoom = node.zoom;
        let total = elements.len();
        // A child is nearly always where it was last time, so it is looked
        // for there first. Only when one is not is a map of the children
        // not yet matched built, with a copy of each of their keys. Until it
        // is built, the elements before this one all matched in place.
        let mut matched_in_place = 0;
        let mut available: Option<crate::collections::KeyMap<NodeId>> = None;
        // The new children, made only once they differ from the old ones.
        let mut children: Option<Vec<NodeId>> = None;
        let (mut created_here, mut removed_here) = (0usize, 0usize);
        for (place, element) in elements.iter_mut().enumerate() {
            let in_place = available.is_none()
                && old_children
                    .get(place)
                    .is_some_and(|id| self.nodes[id].key == element.key);
            let found = if in_place {
                matched_in_place = place + 1;
                Some(old_children[place])
            } else if available.is_none() && place >= old_children.len() {
                // Every old child matched in place, so there is none left to
                // look among: a new container's children are all met here,
                // and an empty map would still hash each of their keys.
                None
            } else {
                available
                    .get_or_insert_with(|| {
                        let mut map = crate::collections::KeyMap::default();
                        for id in &old_children[matched_in_place.min(old_children.len())..] {
                            map.insert(self.nodes[id].key.clone(), *id);
                        }
                        map
                    })
                    .remove(&element.key)
            };
            let existing = found
                .or_else(|| self.claim_panel(parent, element))
                .filter(|id| {
                    if self.nodes[id].matches(element) {
                        true
                    } else {
                        self.remove(*id);
                        removed_here += 1;
                        false
                    }
                });
            let factor = element.zoom_factor();
            let zoom = outer_zoom * factor;
            if zoom != 1.0 {
                element.scale(zoom);
            }
            let resolved = if factor == 1.0 {
                element.style.resolve_text(&inherited)
            } else {
                let mut inherited = inherited.clone();
                inherited.font_size *= factor;
                inherited.letter_spacing *= factor;
                element.style.resolve_text(&inherited)
            };
            if let Some(id) = existing
                && self.nodes[&id].zoom != zoom
            {
                live_mut(&mut self.nodes, id).set_zoom(zoom);
                self.invalidate_paint(id);
                self.paint.geometry_dirty = true;
            }
            // A memoized container that was not declared again keeps the
            // children it has, so its subtree is never visited.
            let kept = existing.is_some_and(|id| {
                element.children.is_empty()
                    && matches!(element.control, Control::Memo(hash)
                        if self.memo_hash(id) == Some(hash))
            });
            // The text style it inherits is not in the state a subtree was
            // kept by: under another one it is declared by the next frame,
            // which is asked for, as its hash is no longer the one it gives.
            if let (true, Control::Memo(hash), Some(id)) = (kept, &mut element.control, existing)
                && self.nodes[&id].resolved != resolved
            {
                *hash ^= 1;
                self.host.redraw_requested = true;
            }
            // A row whose declaration read what its last one did arrives as
            // its key and that hash, and its node keeps all it has. The text
            // style it inherits is in the hash as `Ui::text` has it, from the
            // styles declared above the row. Should one be kept under
            // another all the same, it is declared in full by the next
            // frame, which is asked for.
            let row = element.kind == Kind::CollectionRow;
            let key_alone = row && matches!(element.control, Control::Memo(_));
            let same_row = match (&element.control, existing) {
                (Control::Memo(hash), Some(id)) if row => {
                    if self.declaration.row_hashes.get(&id) != Some(hash)
                        || self.nodes[&id].resolved != resolved
                    {
                        self.declaration.row_hashes.remove(&id);
                        self.host.redraw_requested = true;
                    }
                    true
                }
                _ => false,
            };
            let handler = element.handler;
            let seq = element.seq;
            let (id, grandchildren) = match existing {
                Some(id) if same_row => {
                    self.stats.reused += 1;
                    (id, Vec::new())
                }
                Some(id) => {
                    self.stats.reused += 1;
                    (id, self.update_node(id, element, resolved, zoom, measurer))
                }
                None => {
                    created_here += 1;
                    let made = self.create_node(parent, element, resolved, zoom, measurer);
                    let reveals = self.declaration.reveals_new.get_mut();
                    if let Some(at) = reveals.iter().position(|(of, _)| *of == seq) {
                        let (_, target) = reveals.swap_remove(at);
                        self.collections.revealed.get_mut().insert(made.0, target);
                    }
                    made
                }
            };
            if row && !same_row {
                let rows = self.declaration.rows_new.get_mut();
                // Declared in order, so the sequence numbers only rise.
                match rows.binary_search_by_key(&seq, |(seq, _)| *seq) {
                    Ok(at) => self.declaration.row_hashes.insert(id, rows[at].1),
                    Err(_) => self.declaration.row_hashes.remove(&id),
                };
                // A key alone always has the node it was compared with; one
                // that did not would show an empty row until it is declared.
                self.host.redraw_requested |= key_alone;
            }
            if !same_row && (handler.is_some() || self.nodes[&id].handler.is_some()) {
                self.dispatch.handler_moves.push((id, handler));
            }
            if !kept && !same_row {
                self.reconcile(id, grandchildren, measurer);
            }
            match &mut children {
                Some(children) => children.push(id),
                None if old_children.get(place) == Some(&id) => {}
                None => {
                    let mut list = Vec::with_capacity(total);
                    list.extend_from_slice(&old_children[..place.min(old_children.len())]);
                    list.push(id);
                    children = Some(list);
                }
            }
        }
        self.give_spare(parent, elements);
        let unmatched = self.unmatched_children(available, &old_children, matched_in_place, total);
        let ghosts = self.lift_ghosts(parent, &unmatched);
        let removes = !unmatched.is_empty();
        for id in unmatched {
            // A dock panel another parent claimed is no longer a child here.
            if self
                .nodes
                .get(&id)
                .is_some_and(|node| node.parent == Some(parent))
            {
                removed_here += 1;
                self.remove_with_exit(id);
            }
        }
        if removes {
            self.settle_ghosts(parent, ghosts, &old_children);
        }
        // With no new list made, the children are those there were, less
        // any that followed.
        // A child that stays began or stopped being placed, which changes
        // the children the layout has here. Whatever a child's own children
        // noted is gone by now, so what is on top is about this node.
        let replaced = self.declaration.replaced_under(parent);
        if children.is_some() || total != old_children.len() || replaced {
            let children = children.unwrap_or_else(|| old_children[..total].to_vec());
            self.adopt_children(parent, children);
        }
        if let Some(outer) = outer {
            self.release_panels(parent);
            self.leave_dock(outer);
        }
        self.diagnose_children(parent, &old_children, created_here, removed_here);
        self.give_ids(old_children);
    }

    /// The old children that nothing declared matched.
    #[inline]
    fn unmatched_children(
        &self,
        available: Option<crate::collections::KeyMap<NodeId>>,
        old_children: &[NodeId],
        matched_in_place: usize,
        total: usize,
    ) -> Vec<NodeId> {
        // Without the map every element matched in place, and the children
        // left over are those that follow them. With it they are the ones it
        // still holds, in the order they had among the old children: the
        // order of a table is not the same from one run to the next.
        match available {
            Some(available) => old_children[matched_in_place.min(old_children.len())..]
                .iter()
                .filter(|id| {
                    self.nodes
                        .get(*id)
                        .is_some_and(|node| available.get(&node.key) == Some(*id))
                })
                .copied()
                .collect(),
            None => old_children[total.min(old_children.len())..].to_vec(),
        }
    }

    /// The content of the panel `element` declares, when the dock being
    /// reconciled has it in another place: it moves under `parent` with its
    /// whole subtree, which is what keeps focus, scroll offsets and editing
    /// history across a change in the dock's structure.
    fn claim_panel(&mut self, parent: NodeId, element: &Element) -> Option<NodeId> {
        let WidgetKey::Panel(panel) = &element.key else {
            return None;
        };
        let id = *self
            .declaration
            .panels
            .get(&self.declaration.dock.get()?)?
            .get(panel)?;
        if let Some(old) = self.nodes[&id].parent {
            let siblings = self.nodes[&old]
                .children
                .iter()
                .copied()
                .filter(|child| *child != id)
                .collect();
            self.adopt_children(old, siblings);
        }
        self.paint.clips_valid = false;
        self.nodes.get_mut(&id)?.parent = Some(parent);
        Some(id)
    }

    /// Whether `id` is panel content that the dock being reconciled keeps
    /// instead of removing it with the place it was in, because the dock may
    /// put it somewhere else. [`Context::release_panels`] removes what no
    /// one took and no group shows.
    fn park_panel(&mut self, id: NodeId) -> bool {
        let Some(dock) = self.declaration.dock.get() else {
            return false;
        };
        let WidgetKey::Panel(panel) = &self.nodes[&id].key else {
            return false;
        };
        let kept = self
            .declaration
            .panels
            .get(&dock)
            .is_some_and(|panels| panels.get(panel) == Some(&id));
        if kept {
            let node = live_mut(&mut self.nodes, id);
            node.parent = None;
            let clip = node.clip;
            self.add_damage(clip);
        }
        kept
    }

    /// Removes the panels of `dock` that no group declared this time and
    /// that no group shows either. A shown panel whose tab is not the
    /// selected one stays parked, detached from the tree with its whole
    /// subtree, so that it comes back as it was when its tab is selected.
    /// The tree never reaches it, and [`Context::attached`] keeps what scans
    /// the nodes from finding it.
    fn release_panels(&mut self, dock: NodeId) {
        let mut shown = Vec::new();
        self.shown_panels(dock, &mut shown);
        let Some(panels) = self.declaration.panels.get_mut(&dock) else {
            return;
        };
        let mut gone = Vec::new();
        panels.retain(|panel, id| {
            let released = self.nodes[id].parent.is_none() && !shown.contains(panel);
            if released {
                gone.push(*id);
            }
            !released
        });
        // Whatever was shown has gone already, with its exit effects, when
        // it left its group.
        for id in gone {
            self.remove(id);
        }
    }

    /// The ids of the panels the groups under `id` show, without looking
    /// into the panels.
    fn shown_panels(&self, id: NodeId, shown: &mut Vec<String>) {
        let node = &self.nodes[&id];
        match &node.control {
            Control::DockGroup { panels, .. } => shown.extend(panels.iter().cloned()),
            _ => {
                for child in &node.children {
                    self.shown_panels(*child, shown);
                }
            }
        }
    }

    /// Brings a node that was declared again up to date with its element,
    /// noting what changed. Returns the element's children. The kind, style
    /// and editor are changed only here and in `create_node`, and only by a
    /// declaration: see `Preparing::valid`.
    #[expect(
        clippy::too_many_lines,
        reason = "one pass over what a declared-again node can change"
    )]
    fn update_node(
        &mut self,
        id: NodeId,
        element: &mut Element,
        resolved: ResolvedText,
        zoom: f32,
        measurer: &mut impl TextMeasurer,
    ) -> Vec<Element> {
        let (style_same, paint_changed) =
            self.compare_and_remeasure(id, element, &resolved, zoom, measurer);
        // A shadow or a focus ring the new style shrinks or drops is gone
        // from a place only the old one says.
        if !style_same {
            self.add_damage(self.painted_area(&self.nodes[&id]));
        }
        let node = live_mut(&mut self.nodes, id);
        self.declaration.attach_bound(id, node, element.seq);
        let placed = self
            .declaration
            .place_of(element.seq, resolved.direction)
            .map(|place| place.scaled(zoom));
        // A placed node has no layout style, so one that is placed no longer
        // is given its own below.
        let unplaced = node.placed && placed.is_none();
        // Nearly every node is not placed and was not.
        if node.placed != placed.is_some() {
            node.placed = placed.is_some();
            // Its parent's reconcile gives the layout other children.
            if let Some(parent) = node.parent {
                self.declaration.replaced.push(parent);
            }
            self.paint.geometry_dirty = true;
        }
        if let Some(rect) = placed
            && node.layout_rect != rect
        {
            node.layout_rect = rect;
            // Where it is is read by the bounds walk.
            self.paint.geometry_dirty = true;
        }
        // The layout style comes from the style, the kind and the direction.
        // With none of those changed it is the one the layout already has.
        let text_leaf = element.kind.text_leaf(&element.control);
        // A text that gains or loses a line break is held to its box or not.
        let lines_changed = node.update_one_line(&element.text) && text_leaf;
        if placed.is_none()
            && (!style_same
                || lines_changed
                || unplaced
                || node.resolved.direction != resolved.direction)
        {
            let layout_style = layout_style(
                &element.style,
                element.kind,
                text_leaf && node.one_line,
                element.control.holds_content(),
                resolved.direction,
            );
            if *self.layout.style(node.layout_id).expect(TAFFY_NODE) != layout_style {
                self.layout
                    .set_style(node.layout_id, layout_style)
                    .expect(TAFFY_NODE);
                self.pending |= Dirty::LAYOUT;
                self.diagnostic.layout_cause.get_or_insert(id);
            }
        }
        if node.enabled != element.enabled {
            self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        }
        // Whether it is hidden is worked out by the bounds walk.
        if node.style.hidden != element.style.hidden {
            self.paint.geometry_dirty = true;
            self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        }
        // Only a tab holds a tab widget, so no other node is asked.
        if element.kind == Kind::Tab
            && element.control.tab().is_some_and(|(_, selected)| selected)
            && !node.control.tab().is_some_and(|(_, selected)| selected)
        {
            self.census.reveal_tabs.push(id);
        }
        // Taking leaves an empty value in the element, so each old value is
        // dropped here, in this order, and not when the declared elements
        // are cleared. The style, the tooltip and the control can hold
        // images of the application's, whose drop it sees; the text and the
        // custom widget, whose images the painted chunk holds until the
        // next paint anyway, are taken the same way to leave nothing
        // behind. The control and the children are taken last because they
        // are read until then; nothing reads the others again. A None over a
        // None is not written: the move would copy a whole widget or control
        // to leave everything as it was. Nor is a style that is the same, which is half a
        // kilobyte copied twice for every node of every frame: the one
        // declared holds nothing the node's does not, so it goes with the
        // elements and nothing is dropped for the last time there.
        node.text = core::mem::take(&mut element.text);
        if !style_same {
            self.pending |= Dirty::STYLE | Dirty::PAINT;
            // What it cuts is worked out by the bounds walk.
            self.paint.geometry_dirty |= node.style.unclipped != element.style.unclipped;
            self.census.z_count -= usize::from(node.style.z_index != 0);
            self.census.z_count += usize::from(element.style.z_index != 0);
            node.style = core::mem::take(&mut element.style);
        }
        node.resolved = resolved;
        node.tooltip = element.tooltip.take();
        if node.field.is_some() || element.field.is_some() {
            node.field = element.field.take();
        }
        node.enabled = element.enabled;
        if node.custom.is_some() || element.custom.is_some() {
            node.hold_custom(element.custom.take());
        }
        if let Control::Collection { offset, .. }
        | Control::TextArea {
            scroll_y: offset, ..
        } = element.control
            && node.scroll.offset != offset
        {
            node.scroll.offset = offset;
            self.paint.geometry_dirty = true;
        }
        // Without an editor, only a text field or a selectable text has any to sync.
        let gained_editor = (node.editor.is_some()
            || matches!(element.control, Control::TextInput { .. })
            || element.control.selectable_text())
            && sync_editor(node, element);
        // The rows of a suggestion list draw what of them was typed.
        let retyped = matches!(
            (&node.control, &element.control),
            (
                Control::TextInput { value: old, .. },
                Control::TextInput { value: new, suggestions: Some(_), .. },
            ) if old != new
        );
        // Which side a popover opens on is not something the layout sees.
        if matches!(element.control, Control::Popover { .. }) && node.control != element.control {
            self.paint.geometry_dirty = true;
        }
        if !(matches!(node.control, Control::None) && matches!(element.control, Control::None)) {
            self.declaration.recycle(&mut node.control);
            node.control = core::mem::take(&mut element.control);
        }
        if gained_editor {
            self.census.editable.insert(id);
        }
        if paint_changed {
            self.invalidate_paint(id);
        }
        if retyped {
            let rows: Vec<NodeId> = self.nodes[&id]
                .children
                .iter()
                .flat_map(|popup| self.nodes[popup].children.iter().copied())
                .collect();
            for row in rows {
                self.invalidate_paint(row);
            }
        }
        core::mem::take(&mut element.children)
    }

    /// Compares what was declared for a node with what it has, notes what
    /// changed, and gives the layout a new measure for a node whose text,
    /// custom widget or image changed. Returns whether the style is the same
    /// and whether what the node paints changed.
    #[inline]
    fn compare_and_remeasure(
        &mut self,
        id: NodeId,
        element: &Element,
        resolved: &ResolvedText,
        zoom: f32,
        measurer: &mut impl TextMeasurer,
    ) -> (bool, bool) {
        let frame = self.frame;
        let node = live_mut(&mut self.nodes, id);
        // Declared again: observed now is what this declaration read.
        node.observed.set(node.observing.take());
        // Most nodes are declared as they were. Each of these comparisons
        // is made once, and what follows from two things being equal is not
        // computed to find that out again: a style that is the same lays
        // out the same, and text resolved the same has the same text style.
        let style_same = node.style.same_as(&element.style);
        let control_same = node.control == element.control;
        let field_same = node.field == element.field;
        let resolved_same = node.resolved == *resolved;
        let text_same = node.text == element.text;
        let paint_changed = !text_same
            || !style_same
            || !resolved_same
            || node.enabled != element.enabled
            || node.custom.as_deref() != element.custom.as_ref()
            // The error outline is painted from it.
            || !field_same
            || !control_same;
        // Colors repaint; only font and wrapping changes re-measure.
        let text_style_same = (resolved_same && node.style.wrap == element.style.wrap)
            || node.text_style() == resolved.text_style(element.style.wrap);
        // An editor shaped with the old text style need not build and compare
        // the new one, which is the same.
        if text_style_same && let Some(editor) = &mut node.editor {
            editor.keep_style(self.census.preparing.epoch);
        }
        let text_changed = !text_same
            || !text_style_same
            // Bold, italic and code runs change advances without changing the text.
            || (element.kind == Kind::RichText && !control_same)
            // Room for an icon is measured with the text.
            || (!control_same && node.control.lead() != element.control.lead());
        let mut changed = Dirty::empty();
        if paint_changed {
            changed |= Dirty::PAINT;
        }
        if text_changed {
            changed |= Dirty::TEXT;
        }
        if !style_same {
            changed |= Dirty::STYLE;
        }
        if !style_same && node.style.layout(Flow::Column) != element.style.layout(Flow::Column) {
            changed |= Dirty::LAYOUT;
        }
        if node.enabled != element.enabled || !control_same || node.tooltip != element.tooltip {
            changed |= Dirty::ACCESSIBILITY;
        }
        if !field_same {
            changed |= Dirty::ACCESSIBILITY | Dirty::PAINT;
        }
        if node.tooltip != element.tooltip {
            self.pending |= Dirty::ACCESSIBILITY;
            // The bubble on show is drawn from it.
            if self.overlays.tooltip.is_some_and(|(owner, _)| owner == id) {
                self.pending |= Dirty::PAINT;
            }
        }
        if !changed.is_empty() {
            node.changed = changed;
            node.changed_frame = frame;
        }
        if text_changed && element.kind.text_leaf(&element.control) {
            let measured = Measurement::leaf(
                element,
                resolved.text_style(element.style.wrap),
                zoom,
                measurer,
            );
            self.stats.text_measures += 1;
            if self.layout.get_node_context(node.layout_id) != Some(&measured) {
                self.layout
                    .set_node_context(node.layout_id, Some(measured))
                    .expect(TAFFY_NODE);
                self.pending |= Dirty::LAYOUT;
                self.diagnostic.layout_cause.get_or_insert(id);
            }
            self.pending |= Dirty::TEXT | Dirty::PAINT | Dirty::ACCESSIBILITY;
        }
        if node.custom.as_deref() != element.custom.as_ref() {
            if let Some(widget) = &element.custom
                && self.layout.get_node_context(node.layout_id)
                    != Some(&Measurement::fixed(widget.size))
            {
                self.layout
                    .set_node_context(node.layout_id, Some(Measurement::fixed(widget.size)))
                    .expect(TAFFY_NODE);
                self.pending |= Dirty::LAYOUT;
            }
            self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        }
        if let Some(measured) = Measurement::image(element, zoom)
            && self.layout.get_node_context(node.layout_id) != Some(&measured)
        {
            self.layout
                .set_node_context(node.layout_id, Some(measured))
                .expect(TAFFY_NODE);
            self.pending |= Dirty::LAYOUT;
        }
        (style_same, paint_changed)
    }

    /// Creates the node for an element declared for the first time, taking
    /// out of the element what the node keeps: the element is a kilobyte,
    /// and is not moved to be taken apart. Returns the node's identity and
    /// the element's children. Only a declaration does this: see
    /// `Preparing::valid`.
    fn create_node(
        &mut self,
        parent: NodeId,
        element: &mut Element,
        resolved: ResolvedText,
        zoom: f32,
        measurer: &mut impl TextMeasurer,
    ) -> (NodeId, Vec<Element>) {
        let placed = self
            .declaration
            .place_of(element.seq, resolved.direction)
            .map(|place| place.scaled(zoom));
        debug_assert!(
            placed.is_some() || !self.nodes[&parent].placed,
            "what is inside a placed element is placed"
        );
        let layout_id = self.new_leaf(element, &resolved, placed.is_some(), zoom, measurer);
        let id = NodeId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("node identity exhausted");
        if let (WidgetKey::Panel(panel), Some(dock)) = (&element.key, self.declaration.dock.get()) {
            self.declaration
                .panels
                .entry(dock)
                .or_default()
                .insert(panel.clone(), id);
        }
        if element.kind == Kind::Tab && element.control.tab().is_some_and(|(_, selected)| selected)
        {
            self.census.reveal_tabs.push(id);
        }
        let editor = new_editor(element);
        let editable = editor.is_some();
        self.count_created(element);
        let mut node = Node::new(
            core::mem::replace(&mut element.key, WidgetKey::Named(String::new())),
            element.kind,
            Some(parent),
            core::mem::take(&mut element.style),
            layout_id,
            resolved,
        );
        node.zoom = zoom;
        let mut enter = node.style.enter.as_deref().copied();
        if element.kind == Kind::Dialog {
            enter = self.take_over_scrim(&node.key, enter);
        }
        node.anim = animation_state::NodeAnim::entering(enter);
        if let Some(rect) = placed {
            node.placed = true;
            node.layout_rect = rect;
        }
        node.observed.set(
            element.seq != 0
                && self
                    .declaration
                    .observed_new
                    .borrow()
                    .contains(&element.seq),
        );
        node.text = core::mem::take(&mut element.text);
        node.one_line = ellipsis::one_line(&node.text);
        node.enabled = element.enabled;
        if let Control::Collection { offset, .. } = element.control {
            node.scroll.offset = offset;
        }
        node.custom = element.custom.take().map(Box::new);
        node.editor = editor;
        node.control = core::mem::take(&mut element.control);
        node.changed_frame = self.frame;
        if matches!(
            element.kind,
            Kind::FocusScope | Kind::Dialog | Kind::Popover
        ) {
            node.scope = Some(Box::new(ScopeState::default()));
        }
        node.tooltip = element.tooltip.take();
        node.field = element.field.take();
        self.nodes.insert(id, node);
        if editable {
            self.census.editable.insert(id);
        }
        // Popovers and autofocus scopes take focus when they appear.
        if element.kind == Kind::Popover
            || matches!(
                self.nodes[&id].control,
                Control::FocusScope {
                    scope: crate::FocusScope {
                        autofocus: true,
                        ..
                    },
                    ..
                }
            )
        {
            self.overlays.new_popovers.push(id);
        }
        let node = live_mut(&mut self.nodes, id);
        self.declaration.attach_bound(id, node, element.seq);
        self.stats.created += 1;
        self.pending |= Dirty::all();
        (id, core::mem::take(&mut element.children))
    }

    /// A leaf in the layout for a new node, measured as its element says. A
    /// `placed` node's is outside the layout and only holds what it measured,
    /// with whatever style it had.
    fn new_leaf(
        &mut self,
        element: &Element,
        resolved: &ResolvedText,
        placed: bool,
        zoom: f32,
        measurer: &mut impl TextMeasurer,
    ) -> taffy::NodeId {
        let measured = if let Some(widget) = &element.custom {
            Measurement::fixed(widget.size)
        } else if element.kind.text_leaf(&element.control) {
            self.stats.text_measures += 1;
            Measurement::leaf(
                element,
                resolved.text_style(element.style.wrap),
                zoom,
                measurer,
            )
        } else {
            Measurement::image(element, zoom).unwrap_or(Measurement::fixed(Size::default()))
        };
        if placed {
            if let Some(id) = self.declaration.layout_spare.pop() {
                self.layout
                    .set_node_context(id, Some(measured))
                    .expect(TAFFY_NODE);
                return id;
            }
            return self
                .layout
                .new_leaf_with_context(taffy::Style::DEFAULT, measured)
                .expect("Taffy adds a leaf without failing");
        }
        let leaf_style = layout_style(
            &element.style,
            element.kind,
            element.kind.text_leaf(&element.control) && ellipsis::one_line(&element.text),
            element.control.holds_content(),
            resolved.direction,
        );
        if let Some(id) = self.declaration.layout_spare.pop() {
            // Both mark it to be laid out, as a new leaf is.
            self.layout.set_style(id, leaf_style).expect(TAFFY_NODE);
            self.layout
                .set_node_context(id, Some(measured))
                .expect(TAFFY_NODE);
            return id;
        }
        self.layout
            .new_leaf_with_context(leaf_style, measured)
            .expect("Taffy adds a leaf without failing")
    }

    /// Counts a new node among what is counted by its kind and its z-index.
    fn count_created(&mut self, element: &Element) {
        self.census.z_count += usize::from(element.style.z_index != 0);
        if element.kind == Kind::Popover {
            self.census.popover_count += 1;
        }
        if element.kind == Kind::Popup {
            self.census.popup_count += 1;
        }
        if element.kind == Kind::TabList {
            self.census.tab_list_count += 1;
        }
        if matches!(element.kind, Kind::DockFloat | Kind::Toast | Kind::Dialog) {
            self.census.layer_count += 1;
        }
        if element.kind == Kind::TextArea {
            self.census.text_area_count += 1;
        }
        if element.kind == Kind::RichEditor {
            self.census.rich_editor_count += 1;
        }
    }

    /// Gives `parent` its new list of children, in the tree and in Taffy.
    /// Only a declaration does this: see `Preparing::valid`.
    fn adopt_children(&mut self, parent: NodeId, children: Vec<NodeId>) {
        self.paint.clips_valid = false;
        // The layout has the children it places: none of a placed node, and
        // otherwise those that are not placed.
        let mut layout_children = core::mem::take(&mut self.declaration.layout_ids);
        layout_children.clear();
        let node = &self.nodes[&parent];
        if !node.placed {
            layout_children.extend(
                children
                    .iter()
                    .map(|id| &self.nodes[id])
                    .filter(|child| !child.placed)
                    .map(|child| child.layout_id),
            );
        }
        self.measure_anchor(parent, &mut layout_children);
        let node = &self.nodes[&parent];
        if !layout_children.is_empty()
            || taffy::TraversePartialTree::child_count(&self.layout, node.layout_id) > 0
        {
            self.layout
                .set_children(node.layout_id, &layout_children)
                .expect(TAFFY_NODE);
        }
        self.declaration.layout_ids = layout_children;
        let node = live_mut(&mut self.nodes, parent);
        node.children = children;
        node.children_by_key = core::cell::OnceCell::new();
        self.invalidate_paint(parent);
        self.pending |= Dirty::TREE | Dirty::LAYOUT | Dirty::PAINT | Dirty::ACCESSIBILITY;
    }

    /// Keeps a node that is sized by measuring sized so while it holds an
    /// overlay. Taffy measures only a node with no children, and an overlay
    /// (a popover, a popup) is one of its children: without this the node
    /// would be as large as its padding, whatever it measures. So the node
    /// is given a leaf of its own that carries the measurement, in flow and
    /// first among its children, and the overlay stays out of flow beside
    /// it; `sync_measures` keeps the measurement current. The node is then
    /// the size it is without the overlay, with the same limits and wrapping.
    /// `layout_children` are the node's children as Taffy has them.
    fn measure_anchor(&mut self, parent: NodeId, layout_children: &mut Vec<taffy::NodeId>) {
        let node = &self.nodes[&parent];
        let owner = node.layout_id;
        // Nearly no node holds an overlay.
        let held = self
            .declaration
            .measures
            .iter()
            .position(|(held, _)| *held == owner);
        let wanted = !layout_children.is_empty() && node.measured();
        match (wanted, held) {
            (true, Some(at)) => layout_children.insert(0, self.declaration.measures[at].1),
            (true, None) => {
                let measured = self.layout.get_node_context(owner).cloned();
                let leaf = self
                    .layout
                    .new_leaf_with_context(
                        taffy::Style::DEFAULT,
                        measured.unwrap_or(Measurement::fixed(Size::default())),
                    )
                    .expect("Taffy adds a leaf without failing");
                self.declaration.measures.push((owner, leaf));
                layout_children.insert(0, leaf);
            }
            (false, Some(at)) => {
                let (_, leaf) = self.declaration.measures.swap_remove(at);
                self.layout.remove(leaf).expect(TAFFY_NODE);
            }
            (false, None) => {}
        }
    }

    /// Gives each leaf that measures in place of a node that holds an overlay
    /// what that node measures as now.
    fn sync_measures(&mut self) {
        for &(owner, leaf) in &self.declaration.measures {
            let measured = self.layout.get_node_context(owner).cloned();
            if self.layout.get_node_context(leaf) != measured.as_ref() {
                self.layout
                    .set_node_context(leaf, measured)
                    .expect(TAFFY_NODE);
            }
        }
    }

    /// Drops what the tables keyed by node hold for nodes that are gone, and
    /// the events waiting for areas that are gone. A table kept per node that
    /// `remove` does not empty is listed here, once. Only a declaration
    /// removes nodes: see `Preparing::valid`.
    fn prune_side_tables(&mut self) {
        let nodes = &self.nodes;
        let collections = &mut self.collections;
        collections
            .grid_timers
            .retain(|id, _| nodes.contains_key(id));
        collections
            .grid_nodes
            .get_mut()
            .retain(|id, _| nodes.contains_key(id));
        collections
            .revealed
            .get_mut()
            .retain(|id, _| nodes.contains_key(id));
        collections
            .list_anchors
            .get_mut()
            .retain(|id, _| nodes.contains_key(id));
        collections
            .lost_selections
            .get_mut()
            .retain(|id, _| nodes.contains_key(id));
        self.animation
            .image_plays
            .retain(|id, _| nodes.contains_key(id));
        self.dispatch
            .pending_area_events
            .borrow_mut()
            .retain(|id, _| self.dispatch.areas.contains_key(id));
    }

    /// Keeps the Taffy node of a node that is being removed for one that is
    /// made later, up to as many as the rows of a long table leave: a table
    /// that jumps makes as many nodes as it drops, and giving one a style and
    /// a measurement costs less than dropping it and adding a leaf. It is
    /// kept with no parent and no child, which is how a new leaf starts.
    fn keep_layout(&mut self, id: taffy::NodeId) {
        const KEEP: usize = 1024;
        if self.declaration.layout_spare.len() >= KEEP {
            self.layout.remove(id).expect(TAFFY_NODE);
            return;
        }
        if let Some(parent) = self.layout.parent(id) {
            self.layout.remove_child(parent, id).expect(TAFFY_NODE);
        }
        // Its children are removed after it and a parked dock panel is not.
        if taffy::TraversePartialTree::child_count(&self.layout, id) > 0 {
            self.layout.set_children(id, &[]).expect(TAFFY_NODE);
        }
        // What it measured, which holds a copy of the text, is freed now.
        if let Some(context) = self.layout.get_node_context_mut(id) {
            context.wrapped = None;
            context.spans = None;
        }
        self.declaration.layout_spare.push(id);
    }

    /// Only a declaration removes nodes: see `Preparing::valid`.
    pub(super) fn remove(&mut self, id: NodeId) {
        self.paint.clips_valid = false;
        if self.park_panel(id) {
            return;
        }
        let mut node = self.nodes.remove(&id).unwrap();
        if node.kind == Kind::CollectionRow {
            self.declaration.row_hashes.remove(&id);
        }
        if self
            .input
            .taken_range
            .as_ref()
            .is_some_and(|(taken, _)| *taken == id)
        {
            self.input.taken_range = None;
        }
        self.census.z_count -= usize::from(node.style.z_index != 0);
        if node.kind == Kind::Popover {
            self.census.popover_count -= 1;
        }
        if node.kind == Kind::Popup {
            self.census.popup_count -= 1;
        }
        if node.kind == Kind::TabList {
            self.census.tab_list_count -= 1;
        }
        if matches!(node.kind, Kind::DockFloat | Kind::Toast | Kind::Dialog) {
            self.census.layer_count -= 1;
        }
        if node.kind == Kind::TextArea {
            self.census.text_area_count -= 1;
        }
        if node.kind == Kind::RichEditor {
            self.census.rich_editor_count -= 1;
        }
        if node.kind == Kind::Dock {
            // The panels parked while their tabs were not selected go with it;
            // the others are children, removed below.
            for panel in self
                .declaration
                .panels
                .remove(&id)
                .into_iter()
                .flatten()
                .map(|(_, id)| id)
            {
                if self.nodes[&panel].parent.is_none() {
                    self.remove(panel);
                }
            }
        }
        self.leave_focus(id, &node);
        self.add_damage(self.painted_area(&node));
        self.forget_transformed(id);
        self.keep_spare(node.spare.take());
        self.declaration.keep_name(&mut node.key);
        // Ahead of its children, which then have no parent to be taken from,
        // one at a time and each with a walk to the root that marks the
        // layout stale.
        if let Some(at) = self
            .declaration
            .measures
            .iter()
            .position(|(held, _)| *held == node.layout_id)
        {
            let (_, leaf) = self.declaration.measures.swap_remove(at);
            self.layout.remove(leaf).expect(TAFFY_NODE);
        }
        self.keep_layout(node.layout_id);
        for child in node.children {
            self.remove(child);
        }
        self.keep_chunk(node.paint_cache);
        if let Some(slot) = node.handler {
            self.dispatch.freed_handlers.push(slot);
        }
        // These tables are nearly always empty, and an empty one still hashes
        // the id it is asked for before it finds that it holds nothing.
        if !self.dispatch.clicks.is_empty() {
            self.dispatch.clicks.remove(&id);
        }
        if !self.dispatch.updates.is_empty() {
            self.dispatch.updates.remove(&id);
        }
        if !self.widget_states.is_empty() {
            self.widget_states.remove(&id);
        }
        if !self.dispatch.submitted.is_empty() {
            self.dispatch.submitted.remove(&id);
        }
        self.stats.removed += 1;
        self.pending |= Dirty::TREE | Dirty::LAYOUT | Dirty::PAINT | Dirty::ACCESSIBILITY;
    }

    /// Notes where the focus goes when `node`, which was `id`, had it.
    fn leave_focus(&mut self, id: NodeId, node: &Node) {
        if let Some(state) = &node.scope
            && matches!(
                node.control,
                Control::Dialog { .. }
                    | Control::Popover { .. }
                    | Control::FocusScope {
                        scope: crate::FocusScope { restore: true, .. },
                        ..
                    }
            )
        {
            // Popovers fall back to their anchor.
            let anchor = node.parent.filter(|_| node.kind == Kind::Popover);
            let targets = state.restore_to.iter().copied().chain(anchor);
            // Of several that close at once, the one that had the focus says
            // where it goes, or the topmost when none had.
            let had = (self.focus.current).is_none_or(|focused| self.within(focused, id));
            let restore = &mut self.focus.pending_restore;
            let at = if had { 0 } else { restore.len() };
            restore.splice(at..at, targets);
        }
        // A closed tab leaves the focus to the one that its strip shows.
        if self.focus.current == Some(id) {
            let strip = self.strip_of(node);
            self.focus.pending_restore.splice(0..0, strip);
        }
    }

    /// The tab strip that `node` is a tab or a button of.
    fn strip_of(&self, node: &Node) -> Option<NodeId> {
        node.parent.filter(|id| {
            self.nodes
                .get(id)
                .is_some_and(|parent| parent.kind == Kind::TabList)
        })
    }

    /// The tab that a strip with these `children` shows.
    pub(super) fn shown_tab(&self, children: &[NodeId]) -> Option<NodeId> {
        children
            .iter()
            .copied()
            .find(|child| self.nodes[child].control.tab().is_some_and(|(_, on)| on))
    }

    pub(super) fn repair_interaction(&mut self) {
        // A menu whose owner went away, was disabled or is hidden closes, and
        // every submenu opened from it with it.
        let gone = self.popup_levels().position(|popup| {
            !self.attached(popup.owner)
                || !self
                    .nodes
                    .get(&popup.owner)
                    .is_some_and(|node| node.enabled && !node.hidden)
        });
        if let Some(depth) = gone {
            self.overlays.popup = (depth > 0).then(|| self.overlays.popup_parents[depth - 1]);
            self.overlays
                .popup_parents
                .truncate(depth.saturating_sub(1));
        }
        // So does one that a modal dialog has opened over, with or without
        // something in the dialog that takes the focus.
        let outermost = self.popup_levels().next().map(|popup| popup.owner);
        if let Some(owner) = outermost.filter(|owner| self.under_dialog(*owner)) {
            self.forget_popups(owner);
        }
        let valid = |this: &Self, id: NodeId| {
            this.attached(id) && this.nodes.get(&id).is_some_and(Node::focusable)
        };
        if let Some(old) = self.focus.current.filter(|id| !valid(self, *id)) {
            self.focus.current = None;
            // So does one that the application was asked for and does not show.
            let strip = self.nodes.get(&old).and_then(|node| self.strip_of(node));
            self.focus.pending_restore.splice(0..0, strip);
            // It may still be there to be seen, with a ring around it.
            self.invalidate_paint(old);
            self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        }
        // The first target still there: one popover may have been opened from
        // inside another that went with it. A strip stands for the tab it shows.
        let restored = core::mem::take(&mut self.focus.pending_restore)
            .into_iter()
            .filter_map(|target| match self.nodes.get(&target) {
                Some(strip) if strip.kind == Kind::TabList => self.shown_tab(&strip.children),
                _ => Some(target),
            })
            .find(|target| self.focus.current.is_none() && valid(self, *target));
        if restored.is_some() {
            self.focus.current = restored;
            self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
            // What opens in this very declaration takes the focus from it.
            self.note_focus();
        }
        if self
            .input
            .keyboard_pressed
            .is_some_and(|(id, _)| !valid(self, id))
        {
            self.input.keyboard_pressed = None;
            self.pending |= Dirty::PAINT;
        }
        if let Some(target) = restored {
            self.invalidate_paint(target);
        }
        self.cancel_compositions_except(self.focus.current);
        self.end_presses_under_dialog();
        self.repair_pointer();
        // Each contact is a pointer of its own, and holds and drags as the
        // mouse does.
        let mut touches = core::mem::take(&mut self.touch.touches);
        for touch in touches.values_mut() {
            self.swap_touch(touch);
            self.repair_pointer();
            self.swap_touch(touch);
        }
        self.touch.touches = touches;
    }

    /// Lets go of what the pointer held or dragged and can no longer.
    fn repair_pointer(&mut self) {
        if self.pointer.captured.is_some_and(|id| {
            !self.attached(id)
                || !self.nodes.get(&id).is_some_and(Node::takes_pointer)
                || self.under_dialog(id) && !self.nodes[&id].caption()
        }) {
            self.pointer.captured = None;
            self.input.taken_range = None;
            self.pending |= Dirty::PAINT;
        }
        if let Some(grab) = self.pointer.scrollbar_grab
            && (!self.attached(grab.node) || self.under_dialog(grab.node))
        {
            self.pointer.scrollbar_grab = None;
            self.invalidate_paint(grab.node);
        }
        if self
            .pointer
            .track_hold
            .is_some_and(|hold| !self.attached(hold.node) || self.under_dialog(hold.node))
        {
            self.pointer.track_hold = None;
        }
        if self.pointer.drag.as_ref().is_some_and(|drag| {
            !self.attached(drag.source)
                || self.under_dialog(drag.source)
                || !self
                    .nodes
                    .get(&drag.source)
                    .is_some_and(|node| node.enabled)
        }) {
            self.cancel_drag();
        }
        self.repair_dock_drag();
    }

    /// Whether a modal dialog lies over `id`. One that opened over a press or
    /// a drag ends it.
    pub(super) fn under_dialog(&self, id: NodeId) -> bool {
        self.top_modal()
            .is_some_and(|modal| self.attached(modal) && self.beneath(id, modal))
    }
}

/// Adds the dialogs the view declared to `elements`, one for each key, and
/// over them the resize frame and the toasts; a dialog whose key is taken is
/// reported as misuse.
fn append_layers(
    elements: &mut Vec<Element>,
    mut layers: Vec<Element>,
    host: &mut crate::ui::HostOutbox,
) {
    // The view may declare a dialog after the frame that goes over it.
    layers.sort_by_key(|layer| layer.kind != Kind::Dialog);
    // As high as whatever the view lifted beside them, so over it as well.
    let lifted = elements.iter().map(|element| element.style.z_index).max();
    let mut keys = HashSet::new();
    for mut layer in layers {
        layer.style.z_index = lifted.unwrap_or(0).max(0);
        if keys.insert(layer.key.clone()) {
            elements.push(layer);
        } else if layer.kind == Kind::Dialog {
            host.misuse
                .push((None, format!("duplicate dialog key: {:?}", layer.key)));
        }
    }
}

/// Brings the editor of a node up to date with the control declared for it: a
/// text field's editor takes the declared value, a selectable text has one,
/// and a label has none. Whether the node was given an editor it had not.
#[inline]
fn sync_editor(node: &mut Node, element: &Element) -> bool {
    let had_editor = node.editor.is_some();
    if let Control::TextInput {
        value, password, ..
    } = &element.control
    {
        let editor = node
            .editor
            .get_or_insert_with(|| Box::new(Editor::new(value)));
        editor.synchronize(value);
        editor.masked = *password && !editor.revealed;
    }
    if element.control.selectable_text() {
        node.editor
            .get_or_insert_with(|| Box::new(Editor::block(&node.text)))
            .synchronize(&node.text);
    } else if node.kind == Kind::Label {
        node.editor = None;
    }
    !had_editor && node.editor.is_some()
}

/// The editor a new node starts with: a text field's, holding its value, or a
/// selectable text's.
fn new_editor(element: &Element) -> Option<Box<Editor>> {
    match &element.control {
        Control::TextInput {
            value, password, ..
        } => {
            let mut editor = Editor::new(value);
            editor.masked = *password;
            Some(Box::new(editor))
        }
        control if control.selectable_text() => Some(Box::new(Editor::block(&element.text))),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
