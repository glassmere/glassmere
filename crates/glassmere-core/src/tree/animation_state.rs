//! What the tree keeps to animate a node: its style transition, enter
//! effect, keyframes and layout move, and the ghosts that paint a removed
//! subtree while its exit effect runs. `displayed` is asked once per node
//! when it is painted and answers with what to draw this frame.

use super::paint::{grown, moved};
use super::*;
use crate::animation::{Shown, lerp_rect};
use crate::{Easing, Effect, Transform, Transition};
use alloc::boxed::Box;
use alloc::vec::Vec;
use glassmere_scene::Affine;

/// One interpolation between two displayed states.
#[derive(Clone, Copy, Debug)]
struct Track {
    from: Shown,
    to: Shown,
    start: Duration,
    transition: Transition,
}

/// The last transition progress worked out, kept because nodes that share a
/// transition and a start ask for the same value in the same frame.
#[derive(Clone, Copy)]
pub(super) struct ProgressMemo {
    transition: Transition,
    elapsed: Duration,
    result: (f32, bool),
}

impl ProgressMemo {
    /// `transition.progress(elapsed)`, reusing the previous call when every
    /// input of it is the same.
    fn progress(
        slot: &mut Option<Self>,
        transition: &Transition,
        elapsed: Duration,
    ) -> (f32, bool) {
        if let Some(memo) = slot
            && memo.elapsed == elapsed
            && same_inputs(&memo.transition, transition)
        {
            return memo.result;
        }
        let result = transition.progress(elapsed);
        *slot = Some(Self {
            transition: *transition,
            elapsed,
            result,
        });
        result
    }
}

/// Whether two transitions give the same progress at the same elapsed time.
/// Curve parameters are compared by bits, and NaN never matches.
fn same_inputs(a: &Transition, b: &Transition) -> bool {
    a.duration == b.duration
        && a.delay == b.delay
        && match (a.easing, b.easing) {
            (Easing::CubicBezier(a1, a2, a3, a4), Easing::CubicBezier(b1, b2, b3, b4)) => {
                [(a1, b1), (a2, b2), (a3, b3), (a4, b4)]
                    .iter()
                    .all(|(x, y)| x.to_bits() == y.to_bits() && !x.is_nan())
            }
            (Easing::Linear, Easing::Linear)
            | (Easing::EaseIn, Easing::EaseIn)
            | (Easing::EaseOut, Easing::EaseOut)
            | (Easing::EaseInOut, Easing::EaseInOut) => true,
            _ => false,
        }
}

/// A layout animation from a previous parent-relative rectangle.
#[derive(Clone, Copy, Debug)]
struct Flip {
    from: Rect,
    start: Duration,
    transition: Transition,
}

/// Retained animation state, allocated only for nodes that animate.
#[derive(Debug, Default)]
pub(super) struct NodeAnim {
    target: Option<Shown>,
    shown: Option<Shown>,
    track: Option<Track>,
    enter: Option<Effect>,
    flip: Option<Flip>,
    keyframes_start: Option<Duration>,
    keyframes: Option<crate::Animation>,
}

impl NodeAnim {
    pub(super) fn entering(effect: Option<Effect>) -> Option<Box<Self>> {
        effect.map(|effect| {
            Box::new(Self {
                enter: Some(effect),
                ..Self::default()
            })
        })
    }

    /// The state track: starts on first paint (enter) or whenever the target
    /// moves, then advances. Returns whether it is still running.
    fn advance_track(
        &mut self,
        memo: &mut Option<ProgressMemo>,
        target: Shown,
        transition: Option<Transition>,
        now: Duration,
        reduced: bool,
    ) -> bool {
        let mut running = false;
        // State track: start on first paint (enter) or whenever the target moves.
        if self.target != Some(target) {
            let first = self.shown.is_none();
            let start = if first {
                self.enter.take().filter(|_| !reduced).map(|effect| {
                    let from = Shown {
                        opacity: target.opacity * effect.opacity,
                        transform: target.transform.combined(effect.transform),
                        ..target
                    };
                    (from, effect.transition)
                })
            } else {
                transition
                    .filter(|_| !reduced)
                    .map(|transition| (self.shown.unwrap_or(target), transition))
            };
            self.track = start.map(|(from, transition)| Track {
                from,
                to: target,
                start: now,
                transition,
            });
            self.target = Some(target);
            if self.track.is_none() {
                self.shown = Some(target);
            }
        }
        if let Some(track) = self.track {
            let elapsed = now.saturating_sub(track.start);
            let (progress, finished) = ProgressMemo::progress(memo, &track.transition, elapsed);
            self.shown = Some(track.from.lerp(track.to, progress));
            // Reduced motion turned on while it runs ends it, as it does a
            // layout transition and keyframes.
            if finished || reduced {
                self.shown = Some(track.to);
                self.track = None;
            } else {
                running = true;
            }
        }
        running
    }

    /// Keyframes overlay the state without feeding back into it. Returns
    /// whether they are still running.
    fn overlay_keyframes(
        &mut self,
        shown: &mut Shown,
        animation: &Option<crate::Animation>,
        now: Duration,
        reduced: bool,
    ) -> bool {
        let mut running = false;
        if self.keyframes != *animation {
            self.keyframes.clone_from(animation);
            self.keyframes_start = animation.as_ref().map(|_| now);
        }
        if let (Some(animation), Some(start)) = (animation, self.keyframes_start) {
            let (frame, active) = if reduced {
                (animation.frozen(), false)
            } else {
                animation.sample(now.saturating_sub(start))
            };
            running |= active;
            if let Some(opacity) = frame.opacity {
                shown.opacity *= opacity;
            }
            if let Some(transform) = frame.transform {
                shown.transform = shown.transform.combined(transform);
            }
            if let Some(color) = frame.background {
                shown.background = Some(color);
            }
            if let Some(color) = frame.foreground {
                shown.foreground = color;
            }
        }
        running
    }

    /// Layout animation: draws at the interpolated old position and size by
    /// adding to `affine`. Returns whether it is still running.
    fn advance_flip(
        &mut self,
        affine: &mut Affine,
        bounds: Rect,
        layout_rect: Rect,
        now: Duration,
        reduced: bool,
    ) -> bool {
        let mut running = false;
        if let Some(flip) = self.flip {
            let (progress, finished) = flip.transition.progress(now.saturating_sub(flip.start));
            if finished || reduced {
                self.flip = None;
            } else {
                running = true;
                let current = lerp_rect(flip.from, layout_rect, progress);
                let scale = |from: f32, to: f32| if to > 0.0 { from / to } else { 1.0 };
                let origin = Point {
                    x: bounds.x,
                    y: bounds.y,
                };
                *affine = affine.then(
                    Affine::scale(
                        scale(current.width, layout_rect.width),
                        scale(current.height, layout_rect.height),
                    )
                    .about(origin)
                    .then(Affine::translate(
                        current.x - layout_rect.x,
                        current.y - layout_rect.y,
                    )),
                );
            }
        }
        running
    }
}

/// Paint of a removed subtree that fades out without being part of the tree.
pub(super) struct Ghost {
    primitives: Vec<Primitive>,
    bounds: Rect,
    /// What cuts the subtree from outside, and what it draws into before the
    /// ghost's own transform.
    clip: Rect,
    area: Rect,
    /// The layers it was drawn in that went with it, outermost first.
    around: Vec<(Rect, f32, Affine)>,
    effect: Effect,
    start: Duration,
    /// For the scrim of a dialog layer: the layer's key, and how far in the
    /// scrim was when it was closed.
    scrim: Option<(WidgetKey, f32)>,
    place: Place,
    /// The frame it was kept in.
    frame: u64,
}

/// Where in the paint order a ghost goes: among the children of `host`, by the
/// order they are painted in, right before `next`.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    host: NodeId,
    /// The child after it that is still there, or none when it was the last.
    /// Until `settle_ghosts` has looked for that one, the child that goes.
    next: Option<NodeId>,
    /// `Context::layer_rank` and the `z_index` of the child that went.
    rank: u8,
    z_index: i32,
    /// For a popup, which is drawn over the whole tree but for the modal
    /// dialogs over it: the child of the root it was opened in.
    popup_in: Option<NodeId>,
}

/// What `paint` needs for one node this frame.
pub(super) struct Displayed {
    pub shown: Shown,
    /// Layer to wrap the node's chunk in, when opacity or transform apply.
    pub layer: Option<(f32, Affine)>,
}

impl Context {
    /// Animations are skipped (transitions jump, keyframes hold their last
    /// frame, enter/exit effects do not run) while set.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        if self.config.reduced_motion != reduced {
            self.config.reduced_motion = reduced;
            self.animation.ghosts.clear();
            // Keyframes hold or leave their last frame, so a node can be
            // drawn somewhere else than where the last frame left it.
            self.damage_scene();
            for node in self.nodes.values_mut() {
                node.paint_cache = None;
            }
            // An animated image changes frame on screen.
            for id in self
                .animation
                .image_plays
                .keys()
                .copied()
                .collect::<Vec<_>>()
            {
                self.invalidate_paint(id);
            }
            self.pending |= Dirty::PAINT;
        }
    }

    /// Whether another frame is needed without input. Hosts redraw while true.
    pub fn animating(&self) -> bool {
        !self.animation.animating_nodes.is_empty()
            || !self.animation.ghosts.is_empty()
            || self.host.redraw_requested
            || self.flinging()
            // Queued by the frame itself, as by a dialog that took the focus
            // from a field: the next batch sends it.
            || !self.dispatch.queued.is_empty()
            // Changed after the view ran, as by the button of a toast.
            || self.redeclare.view_stale
            || !self.dispatch.early.is_empty()
    }

    /// Marks last frame's animated nodes dirty so this frame re-evaluates them.
    pub(super) fn begin_animation_frame(&mut self) {
        for id in core::mem::take(&mut self.animation.animating_nodes) {
            self.invalidate_paint(id);
        }
        if !self.animation.ghosts.is_empty() {
            self.pending |= Dirty::PAINT;
        }
    }

    /// Advances one node's animation state toward `target` and returns what to paint.
    pub(super) fn displayed(&mut self, id: NodeId, target: Shown) -> Displayed {
        let now = self.now;
        let reduced = self.config.reduced_motion;
        let node = live_mut(&mut self.nodes, id);
        let bounds = node.bounds;
        let animated = node.style.transition.is_some() || node.style.animation.is_some();
        if node.anim.is_none() && !animated {
            return Displayed {
                shown: target,
                layer: layer_for(target.opacity, target.transform.to_affine(bounds)),
            };
        }
        let transition = node.style.transition.as_deref().copied();
        let animation = node.style.animation.as_deref().cloned();
        let layout_rect = node.layout_rect;
        let dialog = node.kind == Kind::Dialog;
        let anim = node.anim.get_or_insert_with(Default::default);

        let mut running = anim.advance_track(
            &mut self.animation.progress_memo,
            target,
            transition,
            now,
            reduced,
        );
        let mut shown = anim.shown.unwrap_or(target);
        running |= anim.overlay_keyframes(&mut shown, &animation, now, reduced);
        // What an effect takes from the opacity of a dialog layer it takes
        // from the scrim alone: a layer would take it from the panel as well,
        // which has the effect of its own.
        if dialog && let Some(scrim) = &mut shown.background {
            scrim.3 = (f32::from(scrim.3) * shown.opacity.clamp(0.0, 1.0) + 0.5) as u8;
            shown.opacity = 1.0;
        }
        let mut affine = shown.transform.to_affine(bounds);
        running |= anim.advance_flip(&mut affine, bounds, layout_rect, now, reduced);
        if running {
            self.animation.animating_nodes.push(id);
        }
        Displayed {
            shown,
            layer: layer_for(shown.opacity, affine),
        }
    }

    /// Starts a layout animation when a node's parent-relative rectangle changes.
    pub(super) fn note_layout_change(&mut self, id: NodeId, old: Rect, new: Rect) {
        if old == new
            || (old.width == 0.0 && old.height == 0.0)
            || self.config.reduced_motion
            // Following a window resize live is the point; easing behind it lags.
            || self.window.resizing
        {
            return;
        }
        let now = self.now;
        let node = live_mut(&mut self.nodes, id);
        let Some(transition) = node.style.layout_transition.as_deref().copied() else {
            return;
        };
        let anim = node.anim.get_or_insert_with(Default::default);
        // Interrupting starts from where the node is currently drawn.
        let from = anim.flip.map_or(old, |flip| {
            let (progress, _) = flip.transition.progress(now.saturating_sub(flip.start));
            lerp_rect(flip.from, old, progress)
        });
        anim.flip = Some(Flip {
            from,
            start: now,
            transition,
        });
        self.invalidate_paint(id);
    }

    /// Keeps a removed subtree's paint as a ghost when it declares an exit effect.
    pub(super) fn remove_with_exit(&mut self, id: NodeId) {
        if !self.config.reduced_motion {
            self.capture_ghosts(id, id);
        }
        self.remove(id);
    }

    /// Takes the ghosts out whose place is inside the children `gone` of
    /// `parent`, which are about to be removed, and gives them the place of
    /// the child they are in.
    pub(super) fn lift_ghosts(&mut self, parent: NodeId, gone: &[NodeId]) -> Vec<Ghost> {
        let mut lifted = Vec::new();
        if gone.is_empty() {
            return lifted;
        }
        let mut at = 0;
        while let Some(ghost) = self.animation.ghosts.get(at) {
            // Nothing that was removed in this frame was in what goes now.
            let host = (ghost.frame != self.frame).then_some(ghost.place.host);
            let inside = host.and_then(|host| self.child_holding(parent, host));
            if let (Some(host), Some(child)) = (host, inside.filter(|id| gone.contains(id))) {
                let place = self.ghost_place(host, child);
                let mut around = self.layers_going(host, child);
                let mut ghost = self.animation.ghosts.remove(at);
                around.append(&mut ghost.around);
                ghost.around = around;
                ghost.place = place;
                lifted.push(ghost);
            } else {
                at += 1;
            }
        }
        lifted
    }

    /// Puts the `lifted` ghosts back, over those of what they were in, and
    /// finds each ghost whose next child of `parent` is gone the one after it.
    pub(super) fn settle_ghosts(
        &mut self,
        parent: NodeId,
        lifted: Vec<Ghost>,
        old_children: &[NodeId],
    ) {
        self.animation.ghosts.extend(lifted);
        let mut ghosts = self.animation.ghosts.iter();
        if !ghosts.any(|ghost| ghost.place.host == parent) {
            return;
        }
        let mut next = None;
        for &id in old_children.iter().rev() {
            match self.nodes.get(&id) {
                Some(node) if node.parent == Some(parent) => {
                    if !matches!(node.kind, Kind::Popup | Kind::Popover) {
                        next = Some(id);
                    }
                }
                _ => {
                    for ghost in &mut self.animation.ghosts {
                        if ghost.place.host == parent && ghost.place.next == Some(id) {
                            ghost.place.next = next;
                        }
                    }
                }
            }
        }
    }

    /// The child of `parent` that is `id` or holds it.
    fn child_holding(&self, parent: NodeId, id: NodeId) -> Option<NodeId> {
        let mut at = id;
        loop {
            let above = self.nodes.get(&at)?.parent?;
            if above == parent {
                return Some(at);
            }
            at = above;
        }
    }

    /// The place of a ghost of node `id`, which goes as `gone` is removed:
    /// that of `gone` among its siblings, or over the tree for a popup and
    /// what is in one.
    fn ghost_place(&self, id: NodeId, gone: NodeId) -> Place {
        let mut at = id;
        let mut popup = false;
        loop {
            let node = &self.nodes[&at];
            popup |= matches!(node.kind, Kind::Popup | Kind::Popover);
            if at == gone {
                break;
            }
            at = node.parent.expect("a node inside the one that goes");
        }
        let popup_in = popup.then(|| self.child_holding(self.root, gone)).flatten();
        let child = popup_in.unwrap_or(gone);
        let node = &self.nodes[&child];
        Place {
            host: node.parent.unwrap_or(self.root),
            next: Some(child),
            rank: self.layer_rank(node),
            z_index: node.style.z_index,
            popup_in,
        }
    }

    /// The layers of the window are the last children of the root: its
    /// dialogs, and then the toasts. One that opens as something beside it
    /// goes is over it all the same.
    fn layer_rank(&self, node: &Node) -> u8 {
        match node.kind {
            _ if node.parent != Some(self.root) => 0,
            Kind::Dialog => 1,
            Kind::Toasts => 2,
            _ => 0,
        }
    }

    /// Ghosts the topmost nodes of the subtree that declare an exit effect, so
    /// a dialog panel fades even though its layer node is what gets removed:
    /// `gone`, which `id` is or is inside of.
    fn capture_ghosts(&mut self, id: NodeId, gone: NodeId) {
        let Some(node) = self.nodes.get(&id) else {
            return;
        };
        let exit = node.style.exit.as_deref().copied();
        // The exit of a dialog layer is its scrim's: what is inside it goes
        // by its own.
        let scrim = node.kind == Kind::Dialog;
        if let Some(effect) = exit.filter(|_| scrim) {
            self.capture_scrim(id, effect, gone);
        }
        let Some(effect) = exit.filter(|_| !scrim) else {
            // By place and not over a copy of the list: a table drops
            // hundreds of nodes in a frame, and none of them has an exit.
            let mut place = 0;
            while let Some(&child) = self
                .nodes
                .get(&id)
                .and_then(|node| node.children.get(place))
            {
                self.capture_ghosts(child, gone);
                place += 1;
            }
            return;
        };
        self.capture_ghost(id, effect, gone);
        // A popup is drawn over the window and not in what it opened from, so
        // it is not in the paint just kept.
        if self.census.popup_count + self.census.popover_count > 0 {
            let mut inside = Vec::new();
            self.order(id, &mut inside);
            for inner in inside.into_iter().skip(1) {
                let node = &self.nodes[&inner];
                if matches!(node.kind, Kind::Popup | Kind::Popover)
                    && let Some(effect) = node.style.exit.as_deref().copied()
                {
                    self.capture_ghost(inner, effect, gone);
                }
            }
        }
    }

    /// Keeps what node `id` draws, without the popups opened from it.
    fn capture_ghost(&mut self, id: NodeId, effect: Effect, gone: NodeId) {
        let mut primitives = Vec::new();
        self.paint(id).append_to(&mut primitives);
        let node = &self.nodes[&id];
        let clip = self.clip_around(node);
        let mut area = self.layer_bounds(node);
        // Its own layer, which comes before anything else it draws, moves it
        // off its box; what an unclipped node draws is not bounded by either.
        let layer = match primitives.as_slice() {
            [Primitive::PushLayer { transform, .. }, ..] => Some(*transform),
            [
                Primitive::PushClip(strip),
                Primitive::PushLayer { transform, .. },
                ..,
            ] if *strip != node.bounds => Some(*transform),
            _ => None,
        };
        if let Some(transform) = layer {
            area = moved(transform, area).unwrap_or(clip);
        }
        if node.unclipped() {
            area = clip;
        }
        let around = match node.parent {
            Some(parent) if id != gone && !matches!(node.kind, Kind::Popup | Kind::Popover) => {
                self.layers_going(parent, gone)
            }
            _ => Vec::new(),
        };
        self.animation.ghosts.push(Ghost {
            primitives,
            bounds: node.bounds,
            clip,
            area,
            around,
            effect,
            start: self.now,
            scrim: None,
            place: self.ghost_place(id, gone),
            frame: self.frame,
        });
        self.pending |= Dirty::PAINT;
    }

    /// Keeps what the dialog layer `id` draws itself, which is its scrim.
    fn capture_scrim(&mut self, id: NodeId, effect: Effect, gone: NodeId) {
        let primitives = self.paint(id).primitives.clone();
        let node = &self.nodes[&id];
        let shown = node.anim.as_ref().and_then(|anim| anim.shown);
        let level = shown.map_or(1.0, |shown| shown.opacity);
        let (key, bounds) = (node.key.clone(), node.bounds);
        self.animation.ghosts.push(Ghost {
            primitives,
            bounds,
            clip: bounds,
            area: bounds,
            around: Vec::new(),
            effect,
            start: self.now,
            scrim: Some((key, level)),
            place: self.ghost_place(id, gone),
            frame: self.frame,
        });
        self.pending |= Dirty::PAINT;
    }

    /// What a new dialog layer appears with. A scrim still leaving under its
    /// key is dropped, so that two are never on top of each other, and the new
    /// one goes on from where that was.
    pub(super) fn take_over_scrim(
        &mut self,
        key: &WidgetKey,
        enter: Option<Effect>,
    ) -> Option<Effect> {
        let same = |ghost: &Ghost| ghost.scrim.as_ref().is_some_and(|(held, _)| held == key);
        let Some(at) = self.animation.ghosts.iter().position(same) else {
            return enter;
        };
        let ghost = self.animation.ghosts.remove(at);
        let elapsed = self.now.saturating_sub(ghost.start);
        let (progress, _) = ghost.effect.transition.progress(elapsed);
        let level = ghost.scrim.map_or(1.0, |(_, level)| level);
        let opacity = level * crate::animation::lerp(1.0, ghost.effect.opacity, progress);
        enter.map(|enter| Effect { opacity, ..enter })
    }

    /// The layers of node `id` and of what holds it up to `gone`, outermost
    /// first, each as it rests: they go with `gone`, so a ghost of what is in
    /// `id` has to bring them along.
    fn layers_going(&self, id: NodeId, gone: NodeId) -> Vec<(Rect, f32, Affine)> {
        let mut layers = Vec::new();
        let mut at = id;
        loop {
            let node = &self.nodes[&at];
            let shown = self.appearance(at, node);
            let affine = shown.transform.to_affine(node.bounds);
            if let Some((opacity, affine)) = layer_for(shown.opacity, affine) {
                layers.push((self.layer_bounds(node), opacity, affine));
            }
            // A popup is not drawn in what it was opened from.
            match node.parent {
                Some(parent) if at != gone && !matches!(node.kind, Kind::Popup | Kind::Popover) => {
                    at = parent;
                }
                _ => break,
            }
        }
        layers.reverse();
        layers
    }

    /// Drops the ghosts that are finished and paints the others into the tree
    /// just assembled in `primitives`, each at its place.
    ///
    /// What held a ghost may have shrunk without it, and it brings along what
    /// it was clipped to. So the clips open at its place are closed for it and
    /// opened again after it. A layer cannot be: in two parts, what covers the
    /// ghost would let it through. It is made to reach as far as the ghost.
    pub(super) fn paint_ghosts(&mut self, primitives: &mut Vec<Primitive>) {
        let now = self.now;
        self.animation.ghosts.retain(|ghost| !ghost.progress(now).1);
        if self.animation.ghosts.is_empty() {
            return;
        }
        let mut last = None;
        let mut slots = Vec::new();
        for (index, ghost) in self.animation.ghosts.iter().enumerate() {
            // Those that went together are mostly at one place.
            let slot = match last {
                Some((place, slot)) if place == ghost.place => slot,
                _ => self.ghost_slot(&ghost.place, primitives.len()),
            };
            last = Some((ghost.place, slot));
            slots.extend(slot.map(|slot| (slot, index)));
        }
        slots.sort_by_key(|(slot, _)| *slot);
        let window = self.nodes[&self.root].bounds;
        let mut drawn = Vec::new();
        let mut waiting = slots.into_iter().peekable();
        // A clip that ends after a ghost draws nothing over it.
        let ends = |primitive: &Primitive| matches!(primitive, Primitive::PopClip);
        let first = waiting.peek().map_or(primitives.len(), |(slot, _)| *slot);
        if !primitives[first..].iter().all(ends) {
            let tree = core::mem::take(primitives);
            primitives.reserve_exact(tree.len());
            // Where in `primitives` the clips and layers now open start.
            let mut open: Vec<usize> = Vec::new();
            for (at, primitive) in tree.into_iter().enumerate() {
                if !ends(&primitive) && waiting.peek().is_some_and(|(slot, _)| *slot <= at) {
                    let layer = |at: &usize| matches!(primitives[*at], Primitive::PushLayer { .. });
                    let layers = open.iter().rposition(layer).map_or(0, |last| last + 1);
                    let (outside, clips) = open.split_at(layers);
                    primitives.extend(clips.iter().map(|_| Primitive::PopClip));
                    while let Some((_, index)) = waiting.next_if(|(slot, _)| *slot <= at) {
                        let area = self.animation.ghosts[index].paint(now, window, primitives);
                        drawn.push(reach(primitives, outside, area, window));
                    }
                    for &clip in clips {
                        primitives.push(primitives[clip].clone());
                    }
                }
                match primitive {
                    Primitive::PushClip(_) | Primitive::PushLayer { .. } => {
                        open.push(primitives.len());
                    }
                    Primitive::PopClip | Primitive::PopLayer => {
                        open.pop();
                    }
                    _ => {}
                }
                primitives.push(primitive);
            }
            // No chunk is where it was placed any more.
            self.paint.assembly += 1;
        }
        for (_, index) in waiting {
            drawn.push(self.animation.ghosts[index].paint(now, window, primitives));
        }
        for rect in drawn {
            self.painted_overlay(rect);
        }
    }

    /// The index in the scene just assembled, `end` long, that a ghost at
    /// `place` goes before, or none where what holds it is not shown.
    fn ghost_slot(&self, place: &Place, end: usize) -> Option<usize> {
        let host = self.nodes.get(&place.host)?;
        let children = &host.children;
        let at = place
            .next
            .and_then(|next| children.iter().position(|child| *child == next))
            .unwrap_or(children.len());
        let from = (place.rank, place.z_index, at);
        let after = children
            .iter()
            .enumerate()
            .filter_map(|(at, child)| {
                let node = &self.nodes[child];
                let over = match place.popup_in {
                    Some(layer) => {
                        *child != layer
                            && matches!(node.control, Control::Dialog { modal: true, .. })
                    }
                    None => !matches!(node.kind, Kind::Popup | Kind::Popover),
                };
                let order = (self.layer_rank(node), node.style.z_index, at);
                (over && order >= from).then_some((order, node))
            })
            .min_by_key(|(order, _)| *order);
        let placed = |node: &Node| {
            let chunk = node.paint_cache.as_ref()?;
            let (assembly, at) = chunk.placed.get();
            (assembly == self.paint.assembly).then(|| (at, chunk.clone()))
        };
        if let Some((_, node)) = after
            && let Some((mut slot, _)) = placed(node)
        {
            // The popovers beneath a modal dialog are drawn right before it,
            // over the content.
            if place.rank == 0 && place.popup_in.is_none() && node.kind == Kind::Dialog {
                for popover in self.popovers().iter().rev() {
                    if let Some((at, chunk)) = placed(&self.nodes[popover])
                        && at + chunk.count() == slot
                    {
                        slot = at;
                    }
                }
            }
            return Some(slot);
        }
        if place.popup_in.is_some() {
            return Some(end);
        }
        // Nothing is drawn of what is inside a node that is clipped away.
        let mut node = host;
        loop {
            if node.hidden {
                return None;
            }
            if let Some((at, chunk)) = placed(node) {
                return Some(at + chunk.count() - (chunk.primitives.len() - chunk.split));
            }
            node = self.nodes.get(&node.parent?)?;
        }
    }
}

impl Ghost {
    /// How far its effect is at `now`, and whether it is over.
    fn progress(&self, now: Duration) -> (f32, bool) {
        let elapsed = now.saturating_sub(self.start);
        self.effect.transition.progress(elapsed)
    }

    /// Adds what it draws at `now` to `primitives` and returns where that is.
    fn paint(&self, now: Duration, window: Rect, primitives: &mut Vec<Primitive>) -> Rect {
        let (progress, _) = self.progress(now);
        let opacity = crate::animation::lerp(1.0, self.effect.opacity, progress);
        let transform = Transform::IDENTITY.lerp(self.effect.transform, progress);
        let transform = transform.to_affine(self.bounds);
        let area = moved(transform, self.area).map(|area| grown(area, 1.0));
        let mut area = area.map_or(self.clip, |area| self.clip.intersect(area));
        for &(bounds, opacity, transform) in &self.around {
            primitives.push(Primitive::PushLayer {
                bounds,
                opacity,
                transform,
            });
        }
        for &(_, _, transform) in self.around.iter().rev() {
            area = moved(transform, area).map_or(window, |area| window.intersect(grown(area, 1.0)));
        }
        primitives.push(Primitive::PushClip(self.clip));
        // A scrim is not moved, so one whose effect does not fade needs no
        // layer.
        let layered = self.scrim.is_none() || opacity < 1.0;
        if layered {
            primitives.push(Primitive::PushLayer {
                bounds: self.area,
                opacity,
                transform,
            });
        }
        primitives.extend(self.primitives.iter().cloned());
        if layered {
            primitives.push(Primitive::PopLayer);
        }
        primitives.push(Primitive::PopClip);
        primitives.extend(self.around.iter().map(|_| Primitive::PopLayer));
        area
    }
}

/// Makes the layers among the clips and layers that start at `open` reach as
/// far as `area`, drawn inside them, and returns what that can change.
fn reach(primitives: &mut [Primitive], open: &[usize], area: Rect, window: Rect) -> Rect {
    let mut area = area;
    let mut changed = area;
    for &at in open.iter().rev() {
        if let Primitive::PushLayer {
            bounds, transform, ..
        } = &mut primitives[at]
        {
            *bounds = bounds.union(area);
            area = moved(*transform, area).map_or(window, |area| grown(area, 1.0));
            // A layer that is moved, or reaches further than it did, can be
            // sampled at other points, which shows anywhere in it.
            changed = window;
        }
    }
    changed
}

fn layer_for(opacity: f32, affine: Affine) -> Option<(f32, Affine)> {
    let opacity = opacity.clamp(0.0, 1.0);
    (opacity < 1.0 || !affine.is_identity()).then_some((opacity, affine))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same_result(a: (f32, bool), b: (f32, bool)) -> bool {
        (a.0.to_bits() == b.0.to_bits() || (a.0.is_nan() && b.0.is_nan())) && a.1 == b.1
    }

    fn transitions() -> Vec<Transition> {
        let mut all = Vec::new();
        for easing in [
            Easing::Linear,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
            Easing::CubicBezier(0.2, 0.0, 0.0, 1.0),
            Easing::CubicBezier(0.0, 0.5, 1.0, 0.5),
            Easing::CubicBezier(-0.0, 0.5, 1.0, 0.5),
            Easing::CubicBezier(f32::NAN, 0.5, 1.0, 0.5),
        ] {
            for (duration, delay) in [(300, 0), (301, 0), (300, 16), (0, 0), (0, 16)] {
                all.push(Transition::new(duration).easing(easing).delay(delay));
            }
        }
        all
    }

    fn elapsed_times() -> [Duration; 11] {
        [
            Duration::ZERO,
            Duration::from_nanos(1),
            Duration::from_micros(15_999),
            Duration::from_millis(15),
            Duration::from_millis(16),
            Duration::from_micros(150_000),
            Duration::from_micros(150_001),
            Duration::from_millis(150),
            Duration::from_millis(300),
            Duration::from_millis(316),
            Duration::MAX,
        ]
    }

    #[test]
    fn the_memo_answers_what_a_direct_call_answers_in_any_order() {
        let all = transitions();
        let times = elapsed_times();
        let mut slot = None;
        // Each pair is asked three times in a row and then again after
        // every other pair, so hits, misses and evictions all occur.
        for _ in 0..2 {
            for transition in &all {
                for &elapsed in &times {
                    for _ in 0..3 {
                        let memoised = ProgressMemo::progress(&mut slot, transition, elapsed);
                        assert!(
                            same_result(memoised, transition.progress(elapsed)),
                            "{transition:?} at {elapsed:?}"
                        );
                    }
                }
            }
        }
        for &elapsed in &times {
            for transition in all.iter().rev() {
                let memoised = ProgressMemo::progress(&mut slot, transition, elapsed);
                assert!(
                    same_result(memoised, transition.progress(elapsed)),
                    "{transition:?} at {elapsed:?}"
                );
            }
        }
    }

    #[test]
    fn transitions_that_differ_in_any_input_do_not_share_an_entry() {
        let base = Transition::new(300).easing(Easing::CubicBezier(0.2, 0.0, 0.0, 1.0));
        assert!(same_inputs(&base, &base));
        let others = [
            Transition::new(301).easing(base.easing),
            base.delay(16),
            base.easing(Easing::CubicBezier(0.25, 0.0, 0.0, 1.0)),
            base.easing(Easing::CubicBezier(0.2, 0.1, 0.0, 1.0)),
            base.easing(Easing::CubicBezier(0.2, 0.0, 0.1, 1.0)),
            base.easing(Easing::CubicBezier(0.2, 0.0, 0.0, 0.9)),
            base.easing(Easing::EaseOut),
        ];
        for other in &others {
            assert!(!same_inputs(&base, other), "{other:?}");
            assert!(!same_inputs(other, &base), "{other:?}");
        }
        let easings = [
            Easing::Linear,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
            Easing::CubicBezier(0.2, 0.0, 0.0, 1.0),
        ];
        for (i, &first) in easings.iter().enumerate() {
            for (j, &second) in easings.iter().enumerate() {
                let (a, b) = (
                    Transition::new(300).easing(first),
                    Transition::new(300).easing(second),
                );
                assert_eq!(same_inputs(&a, &b), i == j, "{first:?} and {second:?}");
            }
        }
    }

    #[test]
    fn signed_zeros_and_nan_never_match() {
        let curve = |x1: f32| Transition::new(300).easing(Easing::CubicBezier(x1, 0.5, 1.0, 0.5));
        assert!(same_inputs(&curve(0.0), &curve(0.0)));
        assert!(!same_inputs(&curve(0.0), &curve(-0.0)));
        assert!(!same_inputs(&curve(-0.0), &curve(0.0)));
        assert!(!same_inputs(&curve(f32::NAN), &curve(f32::NAN)));
    }
}
