//! What a [`WidgetKind`](crate::widget_kind::WidgetKind) sees of the tree
//! around it and may do in answer to input: [`NodeRef`] reads a node, and
//! [`InputCx`] sends updates, opens and closes popups, repaints and keeps a
//! widget's state between declarations. Neither hands out `Context`.

use super::*;
use core::any::Any;

/// A node of the tree as a widget may read it: its place, its box and the
/// widget it holds.
#[derive(Clone, Copy)]
pub struct NodeRef<'a> {
    context: &'a Context,
    id: NodeId,
    node: &'a Node,
}

#[expect(
    missing_docs,
    reason = "named only by the widgets crate, through `kernel`"
)]
impl<'a> NodeRef<'a> {
    pub(super) fn new(context: &'a Context, id: NodeId) -> Option<Self> {
        let node = context.nodes.get(&id)?;
        Some(Self { context, id, node })
    }

    #[must_use]
    pub fn id(&self) -> NodeId {
        self.id
    }

    #[must_use]
    pub fn parent(&self) -> Option<NodeRef<'a>> {
        Self::new(self.context, self.node.parent?)
    }

    /// The child declared under the key `name`, such as `"$grid"`.
    #[must_use]
    pub fn child(&self, name: &str) -> Option<NodeRef<'a>> {
        let id = *self
            .node
            .child_by_key(&self.context.nodes, &WidgetKey::named(name))?;
        Self::new(self.context, id)
    }

    /// The child at `index`, in declaration order.
    #[must_use]
    pub fn nth_child(&self, index: usize) -> Option<NodeRef<'a>> {
        Self::new(self.context, *self.node.children.get(index)?)
    }

    /// Its children, in declaration order.
    pub fn children(&self) -> impl Iterator<Item = NodeRef<'a>> + 'a {
        let context = self.context;
        self.node
            .children
            .iter()
            .filter_map(move |id| Self::new(context, *id))
    }

    #[must_use]
    pub fn kind(&self) -> Kind {
        self.node.kind
    }

    #[must_use]
    pub fn enabled(&self) -> bool {
        self.node.enabled
    }

    #[must_use]
    pub fn bounds(&self) -> Rect {
        self.node.local_bounds()
    }

    /// The corner radius its style gives it: the smallest of the four when the
    /// style gives each corner its own.
    #[must_use]
    pub fn radius(&self) -> f32 {
        self.node.style.corners().smallest() / self.node.zoom
    }

    #[must_use]
    pub fn rtl(&self) -> bool {
        self.node.resolved.rtl()
    }

    /// The widget the node holds, when it is a `T`.
    #[must_use]
    pub fn widget<T: 'static>(&self) -> Option<&'a T> {
        match &self.node.control {
            Control::Widget(widget) => (widget.as_ref() as &dyn Any).downcast_ref::<T>(),
            _ => None,
        }
    }

    /// What a widget kept on the node with [`InputCx::set_state`].
    #[must_use]
    pub fn state<T: 'static>(&self) -> Option<&'a T> {
        self.context.widget_state(self.id)
    }

    /// Whether the popup the node owns is open.
    #[must_use]
    pub fn popup_open(&self) -> bool {
        self.context.popup_of(self.id).is_some()
    }

    /// Whether the focus came to the node quietly, from a press that shows
    /// no ring, rather than from the keyboard.
    #[must_use]
    pub fn quiet(&self) -> bool {
        self.context.focus.quiet == Some(self.id)
    }

    /// Whether the node shows the focus ring: it has the focus, and the
    /// keyboard brought it there or was used since the last press.
    #[must_use]
    pub fn focus_ring_shown(&self) -> bool {
        self.context.ring_shown(self.id)
    }

    /// Whether the node holds the focus.
    #[must_use]
    pub fn focused(&self) -> bool {
        self.context.focus.current == Some(self.id)
    }

    /// Whether the pointer is over the node.
    #[must_use]
    pub fn hovered(&self) -> bool {
        self.context.pointer.hovered == Some(self.id)
    }

    /// Where the pointer is in the window, when it is in it, in the
    /// coordinates of [`bounds`](Self::bounds).
    #[must_use]
    pub fn pointer(&self) -> Option<Point> {
        let position = self.context.pointer.position?;
        Some(self.context.local(self.id, position))
    }
}

impl Context {
    /// Asks the widget of `id` about a key; see [`WidgetKind::key`].
    pub(super) fn widget_key(&mut self, id: NodeId, key: Key) -> Option<bool> {
        self.with_widget(id, |widget, cx| widget.key(cx, key))
            .flatten()
    }

    /// Asks the widget that owns the open free popup about a key; see
    /// [`WidgetKind::popup_key`].
    pub(super) fn widget_popup_key(&mut self, id: NodeId, key: Key) -> Option<bool> {
        self.with_widget(id, |widget, cx| widget.popup_key(cx, key))
            .flatten()
    }

    /// Offers a shortcut no command took to the widget with the keyboard; see
    /// [`WidgetKind::shortcut`].
    pub(super) fn widget_shortcut(&mut self, shortcut: &crate::Shortcut) -> bool {
        let Some(id) = self.focus.current else {
            return false;
        };
        self.with_widget(id, |widget, cx| widget.shortcut(cx, shortcut))
            .unwrap_or(false)
    }

    /// Asks the widget of `id` to answer a click; see [`WidgetKind::activate`].
    pub(super) fn widget_activate(&mut self, id: NodeId) -> Option<bool> {
        self.with_widget(id, super::super::widget_kind::WidgetKind::activate)
            .flatten()
    }

    /// See [`WidgetKind::press`].
    pub(super) fn widget_press(&mut self, id: NodeId, position: Point) -> Option<bool> {
        let position = self.local(id, position);
        self.with_widget(id, |widget, cx| widget.press(cx, position))
            .flatten()
    }

    /// See [`WidgetKind::drag`].
    pub(super) fn widget_drag(&mut self, id: NodeId, position: Point) -> Option<bool> {
        let position = self.local(id, position);
        self.with_widget(id, |widget, cx| widget.drag(cx, position))
            .flatten()
    }

    /// See [`WidgetKind::take_number`].
    pub(super) fn widget_take_number(&mut self, id: NodeId, number: f64) -> Option<bool> {
        self.with_widget(id, |widget, cx| widget.take_number(cx, number))
            .flatten()
    }

    /// See [`WidgetKind::active_descendant`].
    pub(super) fn widget_active_descendant(&self, id: NodeId) -> Option<NodeId> {
        let Control::Widget(widget) = &self.nodes.get(&id)?.control else {
            return None;
        };
        widget.active_descendant(NodeRef::new(self, id)?)
    }

    /// Where a press on `id` leaves the keyboard: what the nearest widget at
    /// or above it answers, see [`WidgetKind::keyboard_owner`].
    pub(super) fn widget_keyboard_owner(&self, id: NodeId) -> Option<NodeId> {
        let mut at = Some(id);
        while let Some(id) = at {
            let node = self.nodes.get(&id)?;
            if let Control::Widget(widget) = &node.control
                && let Some(owner) = widget.keyboard_owner(NodeRef::new(self, id)?)
            {
                return Some(owner);
            }
            at = node.parent;
        }
        None
    }

    /// See [`WidgetKind::paint_over`].
    pub(super) fn paint_widget_over(
        &self,
        id: NodeId,
        shown: crate::animation::Shown,
        scene: &mut Scene,
    ) {
        if let Some(Control::Widget(widget)) = self.nodes.get(&id).map(|node| &node.control) {
            let from = scene.primitives.len();
            widget.paint_over(&PaintCx::new(self, id, shown), scene);
            zoom::scale_painted(scene, from, self.nodes[&id].zoom);
        }
    }

    /// The node `id` as a widget reads it.
    pub(crate) fn node_ref(&self, id: NodeId) -> Option<NodeRef<'_>> {
        NodeRef::new(self, id)
    }

    /// What a widget kept on `id` with [`InputCx::set_state`].
    pub(crate) fn widget_state<T: 'static>(&self, id: NodeId) -> Option<&T> {
        self.widget_states.get(&id)?.downcast_ref()
    }

    /// Runs `hook` with the widget of `id` and an [`InputCx`] for it. The
    /// widget is a copy of the one the node holds, so that it can be asked
    /// while the context it changes is lent to it. `None` when the node holds
    /// no widget.
    pub(super) fn with_widget<R>(
        &mut self,
        id: NodeId,
        hook: impl FnOnce(&dyn WidgetKind, &mut InputCx<'_>) -> R,
    ) -> Option<R> {
        let Control::Widget(widget) = &self.nodes.get(&id)?.control else {
            return None;
        };
        let widget = widget.clone();
        Some(hook(widget.as_ref(), &mut InputCx { context: self, id }))
    }
}

/// What a widget may do in answer to input on its node.
pub struct InputCx<'a> {
    context: &'a mut Context,
    id: NodeId,
}

#[expect(
    missing_docs,
    reason = "named only by the widgets crate, through `kernel`"
)]
impl InputCx<'_> {
    /// The node whose widget is answering.
    ///
    /// # Panics
    ///
    /// Panics if the node is no longer in the tree, which cannot happen while
    /// its widget is answering.
    #[must_use]
    pub fn this(&self) -> NodeRef<'_> {
        self.node(self.id)
            .expect("the widget's node is in the tree")
    }

    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<NodeRef<'_>> {
        NodeRef::new(self.context, id)
    }

    /// Keeps `value` on `id` until the node is removed. A declaration builds
    /// a widget again from the application's state; this is what the widget
    /// keeps of its own, such as where a press took hold of a divider.
    pub fn set_state<T: 'static>(&mut self, id: NodeId, value: T) {
        self.context.widget_states.insert(id, Box::new(value));
    }

    /// Tells the application, through the handler of `id`, what input did.
    pub fn update(&mut self, id: NodeId, update: ControlUpdate) {
        self.context.queue_update(id, update);
    }

    /// Paints `id` again on the next frame.
    pub fn repaint(&mut self, id: NodeId) {
        self.context.invalidate_paint(id);
    }

    /// The widget of `id`, when it is a `T`, to change until the node is
    /// declared again, such as a divider moved before the application has
    /// answered. It is painted and reported again.
    pub fn widget_mut<T: 'static>(&mut self, id: NodeId) -> Option<&mut T> {
        self.context.nodes.get(&id)?;
        self.context.pending |= Dirty::ACCESSIBILITY;
        // The room it keeps before its text may be what is changed.
        self.context.census.ellipses_due = true;
        self.context.invalidate_paint(id);
        // The view may read it, as a calendar does for its title, and no
        // message may follow.
        self.context.declare_again(id);
        match &mut live_mut(&mut self.context.nodes, id).control {
            Control::Widget(widget) => (widget.as_mut() as &mut dyn Any).downcast_mut::<T>(),
            _ => None,
        }
    }

    /// Gives `id` the keyboard.
    pub fn focus(&mut self, id: NodeId) {
        self.context.focus_control(id);
        self.context.pending |= Dirty::ACCESSIBILITY;
    }

    /// Presses `id`, as a click on it would.
    pub fn click(&mut self, id: NodeId) {
        self.context.queue_click(id);
        self.context.invalidate_paint(id);
    }

    /// Opens the popup that `id` owns.
    pub fn open_popup(&mut self, id: NodeId) -> bool {
        self.context.open_popup_at(id, None)
    }

    /// Passes `key` to the widget of `id`, as if it had the keyboard.
    pub fn forward_key(&mut self, id: NodeId, key: Key) -> Option<bool> {
        self.context.widget_key(id, key)
    }

    /// Closes the innermost open popup.
    pub fn close_popup(&mut self) -> bool {
        self.context.close_popup()
    }
}
