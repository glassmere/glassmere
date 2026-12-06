//! What a [`WidgetKind`](crate::widget_kind::WidgetKind) sees of the kernel
//! while it paints: its node's box and state, and the window's clock and
//! theme, read through methods so that the widget never holds `Context`.

use super::*;

/// The view of one node, and of the window it is in, that a widget paints
/// from.
pub(crate) struct PaintCx<'a> {
    context: &'a Context,
    id: NodeId,
    node: &'a Node,
    shown: crate::animation::Shown,
}

impl<'a> PaintCx<'a> {
    pub(super) fn new(context: &'a Context, id: NodeId, shown: crate::animation::Shown) -> Self {
        Self {
            context,
            id,
            node: &context.nodes[&id],
            shown,
        }
    }

    /// The node being painted, to read it and the nodes around it.
    pub(crate) fn this(&self) -> NodeRef<'a> {
        NodeRef::new(self.context, self.id).expect("the painted node is in the tree")
    }

    /// The node's box, in window coordinates.
    pub(crate) fn bounds(&self) -> Rect {
        self.node.bounds
    }

    /// The node's box inside its padding.
    pub(crate) fn content_box(&self) -> Rect {
        self.node.content_box()
    }

    /// Whether the node is laid out right to left, so that what sits at its
    /// start edge sits on the right.
    pub(crate) fn rtl(&self) -> bool {
        self.node.resolved.rtl()
    }

    /// Whether the node takes input; a disabled widget is drawn muted.
    pub(crate) fn enabled(&self) -> bool {
        self.node.enabled
    }

    /// Whether the node shows the focus ring: it has the focus, and the
    /// keyboard brought it there.
    pub(crate) fn focus_ring_shown(&self) -> bool {
        self.context.ring_shown(self.id)
    }

    /// Whether the pointer is over the node.
    pub(crate) fn hovered(&self) -> bool {
        self.context.pointer.hovered == Some(self.id)
    }

    /// Whether the node holds the pointer: a press on it is still down,
    /// wherever the pointer has gone since.
    pub(crate) fn captured(&self) -> bool {
        self.context.pointer.captured == Some(self.id)
    }

    /// The window's theme.
    pub(crate) fn theme(&self) -> &crate::Theme {
        &self.context.theme
    }

    /// Whether the window skips animations.
    pub(crate) fn reduced_motion(&self) -> bool {
        self.context.reduced_motion
    }

    /// The corner radius as it is shown, mid-transition included.
    pub(crate) fn radius(&self) -> f32 {
        self.shown.radius
    }

    /// The text colour as it is shown, mid-transition included.
    pub(crate) fn foreground(&self) -> Color {
        self.shown.foreground
    }

    /// How far an animated thumb has travelled toward
    /// [`WidgetKind::knob`](crate::widget_kind::WidgetKind::knob), 0 to 1.
    pub(crate) fn knob(&self) -> f32 {
        self.shown.knob
    }

    /// What a busy indicator is drawn in: the style's foreground or the
    /// theme's accent, or the disabled text colour.
    pub(crate) fn busy_color(&self) -> Color {
        self.context.busy_color(self.node)
    }

    /// How far through a loop of `period` the clock is, from 0 to 1; always
    /// 0 while motion is reduced, so what loops stands still.
    pub(crate) fn busy_phase(&self, period: Duration) -> f32 {
        self.context.busy_phase(period)
    }
}
