//! Drag and drop between drag sources and drop targets: starting a drag
//! from a press, tracking the target under the pointer, and delivering the
//! payload on release. Also what a host calls to hand a drag to the
//! operating system or carry it between windows.

use super::paint::stroke_corners;
use super::*;
use crate::{DragPayload, DropKind, drag::DragState};
use alloc::boxed::Box;

/// How wide the outline of the drop target a drag would land on is.
const DROP_OUTLINE: f32 = 2.0;
/// The room between that outline and the focus ring of the same node, which
/// is drawn inside it.
const DROP_OUTLINE_GAP: f32 = 1.0;
/// How much of its own a drag source that has been picked up still shows.
const PICKED_UP_OPACITY: f32 = 0.6;

impl Context {
    /// Whether a drag in progress marks `id` as where it would land: the drop
    /// target under the pointer, or the focused one that takes what is dragged.
    pub(super) fn drop_marked(&self, id: NodeId) -> bool {
        self.pointer.drag.as_ref().is_some_and(|drag| {
            drag.active
                && (drag.over == Some(id)
                    || (self.focus.current == Some(id)
                        && self.nodes.get(&id).is_some_and(|node| {
                            matches!(node.control, Control::DropTarget { accepts, .. } if accepts == drag.payload.kind())
                        })))
        })
    }

    /// The outline of a node that a drag marks, along its corners, on the
    /// outermost edge of the node: the focus ring is drawn inside it.
    pub(super) fn paint_drop_outline(
        &self,
        id: NodeId,
        bounds: Rect,
        radius: Corners,
        scene: &mut Scene,
    ) {
        if self.drop_marked(id) {
            let accent = self.config.theme.accent;
            let width = self.nodes[&id].px(DROP_OUTLINE);
            stroke_corners(bounds, radius, width, accent, 0.0, scene);
        }
    }

    /// How far in from the edge the focus ring of `id` is drawn: clear of the
    /// outline that a drag puts there.
    pub(super) fn drop_ring_inset(&self, id: NodeId) -> f32 {
        if self.drop_marked(id) {
            self.nodes[&id].px(DROP_OUTLINE + DROP_OUTLINE_GAP)
        } else {
            0.0
        }
    }

    /// How much of its own a drag source shows: it is dimmed from the moment
    /// it is picked up, with the pointer or the keyboard, to the drop or the
    /// cancel. A drag adopted from another window has no source here.
    pub(super) fn picked_up_opacity(&self, id: NodeId) -> f32 {
        let picked_up = self
            .pointer
            .drag
            .as_ref()
            .is_some_and(|drag| drag.active && drag.source == id)
            && self
                .nodes
                .get(&id)
                .is_some_and(|node| node.kind == Kind::DragSource);
        if picked_up { PICKED_UP_OPACITY } else { 1.0 }
    }

    pub(super) fn cancel_drag(&mut self) -> bool {
        let Some(drag) = self.pointer.drag.take() else {
            return false;
        };
        // The focused drop target was marked, and is not the one under the
        // pointer.
        for id in [Some(drag.source), drag.over, self.focus.current]
            .into_iter()
            .flatten()
        {
            self.invalidate_paint(id);
        }
        self.pending |= Dirty::ACCESSIBILITY;
        true
    }
    /// The payload of the drag in progress, for a host that can hand it to the
    /// operating system once the pointer leaves the window.
    pub fn dragging(&self) -> Option<&DragPayload> {
        self.pointer
            .drag
            .as_ref()
            .filter(|drag| drag.active)
            .map(|drag| &drag.payload)
    }
    /// The host has handed the drag to the operating system: it stops being an
    /// in-app drag, and the pointer is free again because the system swallows
    /// the button release. Follow with `finish_exported_drag`.
    pub fn export_drag(&mut self) -> Option<DragPayload> {
        let drag = self.pointer.drag.as_ref().filter(|drag| drag.active)?;
        let (source, payload) = (drag.source, drag.payload.clone());
        self.cancel_drag();
        self.pointer.captured = None;
        self.input.exported_drag = Some(source);
        Some(payload)
    }
    /// Takes over a drag that started in another window of the same
    /// application. Nothing here is its source, so no node shows as the one
    /// being dragged, but drop targets light up and a release drops it.
    pub fn adopt_drag(&mut self, payload: DragPayload, at: Point) -> bool {
        if self.pointer.drag.is_some() {
            return false;
        }
        self.pointer.position = Some(at);
        let over = self.drop_at(at, payload.kind());
        self.pointer.drag = Some(Box::new(DragState {
            source: self.root,
            payload,
            start: at,
            active: true,
            over,
        }));
        self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        self.invalidate_paint(self.root);
        if let Some(over) = over {
            self.invalidate_paint(over);
        }
        true
    }

    /// Takes an adopted drag back, because the pointer has left this window
    /// for another. Unlike `export_drag` this tells nobody it ended: the
    /// window it started in still owns its source.
    pub fn withdraw_drag(&mut self) -> Option<DragPayload> {
        let payload = self
            .pointer
            .drag
            .as_ref()
            .filter(|drag| drag.active)?
            .payload
            .clone();
        self.cancel_drag();
        Some(payload)
    }

    /// Whether dropping this payload at this point would land on a target
    /// that takes it. A host carrying a drag between windows asks before it
    /// reports the drag as dropped.
    pub fn accepts_drop(&self, at: Point, payload: &DragPayload) -> bool {
        self.drop_at(at, payload.kind()).is_some()
    }

    /// Tells the source of an exported drag how it ended.
    pub fn finish_exported_drag(&mut self, outcome: crate::DragOutcome) {
        if let Some(source) = self.input.exported_drag.take()
            && self.nodes.contains_key(&source)
        {
            self.queue_update(source, ControlUpdate::DragEnded(outcome));
            self.invalidate_paint(source);
        }
    }
    /// Whether a press on `id` drags something of its own, such as a slider's
    /// thumb or a selection in a field, and so does not pick up a drag source
    /// around it.
    fn drags_itself(&self, id: NodeId) -> bool {
        let node = &self.nodes[&id];
        node.enabled
            && (matches!(
                node.kind,
                Kind::Slider | Kind::Divider | Kind::TextArea | Kind::RichEditor
            ) || node.handle()
                || node.editor.is_some()
                || matches!(node.control, Control::GridScrollbar { .. }))
    }

    /// Whether an area at `point` keeps the pointer of a press until its
    /// release, as a widget of the application's own may ask to.
    fn holds_the_press(&self, point: Point) -> bool {
        self.deepest_at(point).is_some_and(|deepest| {
            self.path_to(deepest).iter().any(|id| {
                self.nodes[id].enabled
                    && self
                        .dispatch
                        .areas
                        .get(id)
                        .is_some_and(|area| area.capture && area.consume && area.pointer)
            })
        })
    }

    fn drop_at(&self, point: Point, kind: DropKind) -> Option<NodeId> {
        self.node_at(point, |node| {
            node.enabled
                && matches!(node.control, Control::DropTarget { accepts, .. } if accepts == kind)
        })
    }
    fn deliver_drop(&mut self, target: NodeId, payload: DragPayload) -> bool {
        let Some(node) = self.nodes.get(&target).filter(|node| node.enabled) else {
            return false;
        };
        if !matches!(node.control, Control::DropTarget { accepts, .. } if accepts == payload.kind())
        {
            return false;
        }
        // Hosts report one file per drop event; merge them into one delivery.
        #[cfg_attr(
            not(feature = "std"),
            allow(
                clippy::match_single_binding,
                reason = "the file-merging arm needs the `std` feature"
            )
        )]
        match (self.dispatch.updates.get_mut(&target), payload) {
            #[cfg(feature = "std")]
            (
                Some(ControlUpdate::Drop(DragPayload::Files(existing))),
                DragPayload::Files(paths),
            ) => existing.extend(paths),
            (_, payload) => {
                self.queue_update(target, ControlUpdate::Drop(payload));
            }
        }
        self.invalidate_paint(target);
        true
    }
    fn begin_drag(&mut self, target: NodeId, active: bool) -> bool {
        let Some(node) = self.nodes.get(&target).filter(|node| node.enabled) else {
            return false;
        };
        let Control::DragSource { payload, .. } = &node.control else {
            return false;
        };
        let payload = payload.clone();
        self.cancel_drag();
        self.pointer.drag = Some(Box::new(DragState {
            source: target,
            payload,
            start: self.pointer.position.unwrap_or_default(),
            active,
            over: None,
        }));
        self.invalidate_paint(target);
        if let Some(focused) = self.focus.current {
            self.invalidate_paint(focused);
        }
        self.pending |= Dirty::ACCESSIBILITY;
        true
    }
    pub(super) fn drag_action(&mut self, target: NodeId, action: &Action) -> Option<bool> {
        match action {
            Action::StartDrag => Some(self.begin_drag(target, true)),
            Action::Drop => {
                let payload = self
                    .pointer
                    .drag
                    .as_ref()
                    .filter(|drag| drag.active)
                    .map(|drag| drag.payload.clone());
                let delivered = payload.is_some_and(|payload| self.deliver_drop(target, payload));
                if delivered {
                    self.cancel_drag();
                }
                Some(delivered)
            }
            _ => None,
        }
    }
    pub(super) fn drag_event(&mut self, event: &Event) -> Option<bool> {
        match event {
            Event::FocusLost => {
                self.cancel_drag();
            }
            Event::KeyDown {
                key: Key::Escape, ..
            } if self.pointer.drag.is_some() => {
                self.pointer.captured = None;
                self.input.keyboard_pressed = None;
                return Some(self.cancel_drag());
            }
            Event::PointerDown { .. } => {
                let point = self.pointer.position?;
                if let Some(id) =
                    self.node_at(point, |node| node.kind == Kind::DragSource && node.enabled)
                    && !self
                        .hit_test(point)
                        .is_some_and(|hit| self.drags_itself(hit))
                    && !self.holds_the_press(point)
                {
                    self.begin_drag(id, false);
                }
            }
            Event::PointerMoved {
                position: point, ..
            } => {
                let drag = self.pointer.drag.as_ref()?;
                let dx = point.x - drag.start.x;
                let dy = point.y - drag.start.y;
                if !drag.active && dx * dx + dy * dy < DRAG_SLOP * DRAG_SLOP {
                    return None;
                }
                let target = self.drop_at(*point, drag.payload.kind());
                let source = drag.source;
                let old = drag.over;
                let drag = self.pointer.drag.as_mut().unwrap();
                drag.active = true;
                drag.over = target;
                self.pointer.position = Some(*point);
                self.pointer.captured = None;
                self.input.keyboard_pressed = None;
                for id in [Some(source), old, target, self.focus.current]
                    .into_iter()
                    .flatten()
                {
                    self.invalidate_paint(id);
                }
                self.pending |= Dirty::ACCESSIBILITY;
                return Some(true);
            }
            Event::PointerUp { .. } => {
                let drag = self.pointer.drag.take()?;
                self.invalidate_paint(drag.source);
                self.pending |= Dirty::ACCESSIBILITY;
                if let Some(target) = drag.over {
                    self.invalidate_paint(target);
                }
                if drag.active {
                    self.pointer.captured = None;
                    // What is under the pointer now: the target of the last
                    // move may have scrolled or been declared elsewhere since.
                    let at = self.pointer.position;
                    if let Some(target) = at.and_then(|at| self.drop_at(at, drag.payload.kind())) {
                        self.invalidate_paint(target);
                        self.deliver_drop(target, drag.payload);
                    }
                    return Some(true);
                }
            }
            Event::KeyDown {
                key: Key::Space,
                repeat: false,
                ..
            } if self.pointer.drag.is_none() => {
                let id = self.focus.current?;
                if self.nodes[&id].kind == Kind::DragSource {
                    return Some(self.begin_drag(id, true));
                }
            }
            Event::KeyDown {
                key: Key::Enter,
                repeat: false,
                ..
            } if self.pointer.drag.as_ref().is_some_and(|drag| drag.active) => {
                return self.drag_action(self.focus.current?, &Action::Drop);
            }
            Event::DropAt { position, payload } => {
                return Some(
                    self.drop_at(*position, payload.kind())
                        .is_some_and(|target| self.deliver_drop(target, payload.clone())),
                );
            }
            _ => {}
        }
        None
    }
}
