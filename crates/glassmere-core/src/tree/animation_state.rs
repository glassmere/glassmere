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
    /// The layers its ancestors drew it in, outermost first.
    around: Vec<(Rect, f32, Affine)>,
    effect: Effect,
    start: Duration,
    /// For the scrim of a dialog layer: the layer's key, and how far in the
    /// scrim was when it was closed.
    scrim: Option<(WidgetKey, f32)>,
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
            self.capture_ghosts(id);
        }
        self.remove(id);
    }

    /// Ghosts the topmost nodes of the subtree that declare an exit effect, so
    /// a dialog panel fades even though its layer node is what gets removed.
    fn capture_ghosts(&mut self, id: NodeId) {
        let Some(node) = self.nodes.get(&id) else {
            return;
        };
        let exit = node.style.exit.as_deref().copied();
        // The exit of a dialog layer is its scrim's: what is inside it goes
        // by its own.
        let scrim = node.kind == Kind::Dialog;
        if let Some(effect) = exit.filter(|_| scrim) {
            self.capture_scrim(id, effect);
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
                self.capture_ghosts(child);
                place += 1;
            }
            return;
        };
        self.capture_ghost(id, effect);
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
                    self.capture_ghost(inner, effect);
                }
            }
        }
    }

    /// Keeps what node `id` draws, without the popups opened from it.
    fn capture_ghost(&mut self, id: NodeId, effect: Effect) {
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
        let around = self.layers_around(node);
        self.animation.ghosts.push(Ghost {
            primitives,
            bounds: node.bounds,
            clip,
            area,
            around,
            effect,
            start: self.now,
            scrim: None,
        });
        self.pending |= Dirty::PAINT;
    }

    /// Keeps what the dialog layer `id` draws itself, which is its scrim.
    fn capture_scrim(&mut self, id: NodeId, effect: Effect) {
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

    /// The layers `node` is drawn inside of, outermost first, each as its
    /// ancestor rests: a ghost is painted outside the tree, and has to bring
    /// them along.
    fn layers_around(&self, node: &Node) -> Vec<(Rect, f32, Affine)> {
        let mut layers = Vec::new();
        let mut inner = node;
        while let Some(id) = inner
            .parent
            .filter(|_| !matches!(inner.kind, Kind::Popup | Kind::Popover))
        {
            inner = &self.nodes[&id];
            let shown = self.appearance(id, inner);
            let affine = shown.transform.to_affine(inner.bounds);
            if let Some((opacity, affine)) = layer_for(shown.opacity, affine) {
                layers.push((self.layer_bounds(inner), opacity, affine));
            }
        }
        layers.reverse();
        layers
    }

    /// Paints ghosts after normal content and drops the finished ones.
    pub(super) fn paint_ghosts(&mut self, scene: &mut Scene) {
        let now = self.now;
        let window = self.nodes[&self.root].bounds;
        let mut drawn = Vec::new();
        self.animation.ghosts.retain(|ghost| {
            let (progress, finished) = ghost
                .effect
                .transition
                .progress(now.saturating_sub(ghost.start));
            if finished {
                return false;
            }
            let opacity = crate::animation::lerp(1.0, ghost.effect.opacity, progress);
            let transform = Transform::IDENTITY.lerp(ghost.effect.transform, progress);
            let transform = transform.to_affine(ghost.bounds);
            let area = moved(transform, ghost.area).map(|area| grown(area, 1.0));
            let mut area = area.map_or(ghost.clip, |area| ghost.clip.intersect(area));
            for &(bounds, opacity, transform) in &ghost.around {
                scene.primitives.push(Primitive::PushLayer {
                    bounds,
                    opacity,
                    transform,
                });
            }
            for &(_, _, transform) in ghost.around.iter().rev() {
                area = moved(transform, area)
                    .map_or(window, |area| window.intersect(grown(area, 1.0)));
            }
            drawn.push(area);
            scene.primitives.push(Primitive::PushClip(ghost.clip));
            // A scrim is not moved, so one whose effect does not fade needs no
            // layer.
            let layered = ghost.scrim.is_none() || opacity < 1.0;
            if layered {
                scene.primitives.push(Primitive::PushLayer {
                    bounds: ghost.area,
                    opacity,
                    transform,
                });
            }
            scene.primitives.extend(ghost.primitives.iter().cloned());
            if layered {
                scene.primitives.push(Primitive::PopLayer);
            }
            scene.primitives.push(Primitive::PopClip);
            let pops = ghost.around.iter().map(|_| Primitive::PopLayer);
            scene.primitives.extend(pops);
            true
        });
        for rect in drawn {
            self.painted_overlay(rect);
        }
    }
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
