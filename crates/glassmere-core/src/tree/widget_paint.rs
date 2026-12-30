//! What a [`WidgetKind`](crate::widget_kind::WidgetKind) sees of the kernel
//! while it paints: its node's box and state, and the window's clock and
//! theme, read through methods so that the widget never holds `Context`.

use super::*;

/// The view of one node, and of the window it is in, that a widget paints
/// from.
pub struct PaintCx<'a> {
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
    ///
    /// # Panics
    ///
    /// Panics if the node is no longer in the tree, which cannot happen while
    /// it is painted.
    #[must_use]
    pub fn this(&self) -> NodeRef<'a> {
        NodeRef::new(self.context, self.id).expect("the painted node is in the tree")
    }

    /// The node's box, in window coordinates; in a container with a scale of
    /// its own, those of a window with that scale, which is also how what the
    /// widget paints is taken.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        self.node.local_bounds()
    }

    /// The node's box inside its padding.
    #[must_use]
    pub fn content_box(&self) -> Rect {
        self.node.content_box().scaled(self.node.zoom.recip())
    }

    /// Whether the node is laid out right to left, so that what sits at its
    /// start edge sits on the right.
    #[must_use]
    pub fn rtl(&self) -> bool {
        self.node.resolved.rtl()
    }

    /// Whether the node takes input; a disabled widget is drawn muted.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.node.enabled
    }

    /// Whether the node shows the focus ring: it has the focus, and the
    /// keyboard brought it there.
    #[must_use]
    pub fn focus_ring_shown(&self) -> bool {
        self.context.ring_shown(self.id)
    }

    /// Whether the pointer is over the node.
    #[must_use]
    pub fn hovered(&self) -> bool {
        self.context.pointer.hovered == Some(self.id)
    }

    /// Whether the node holds the pointer: a press on it is still down,
    /// wherever the pointer has gone since.
    #[must_use]
    pub fn captured(&self) -> bool {
        self.context.pointer.captured == Some(self.id)
    }

    /// The window's theme.
    #[must_use]
    pub fn theme(&self) -> &crate::Theme {
        &self.context.config.theme
    }

    /// Whether the window skips animations.
    #[must_use]
    pub fn reduced_motion(&self) -> bool {
        self.context.config.reduced_motion
    }

    /// Whether the system asks for high contrast and the host follows it;
    /// see [`Context::high_contrast`](crate::Context::high_contrast).
    #[must_use]
    pub fn high_contrast(&self) -> bool {
        self.context.config.high_contrast
    }

    /// The corner radius as it is shown, mid-transition included: the smallest
    /// of the four when the style gives each corner its own.
    #[must_use]
    pub fn radius(&self) -> f32 {
        self.shown.radius.smallest() / self.node.zoom
    }

    /// The text colour as it is shown, mid-transition included.
    #[must_use]
    pub fn foreground(&self) -> Color {
        self.shown.foreground
    }

    /// How far an animated thumb has travelled toward
    /// [`WidgetKind::knob`](crate::widget_kind::WidgetKind::knob), 0 to 1.
    #[must_use]
    pub fn knob(&self) -> f32 {
        self.shown.knob
    }

    /// The colour of what shows the widget's state, such as the fill of a
    /// checked box: the style's `accent_color`, else the theme's `accent`.
    #[must_use]
    pub fn accent(&self) -> Color {
        self.context.accent_of(self.node)
    }

    /// The colour of a mark drawn on [`accent`](Self::accent), such as a tick
    /// or a switch's knob: the window's colour, unless that cannot be seen on
    /// the accent (under 3:1) and the text colour can be seen better.
    #[must_use]
    pub fn on_accent(&self) -> Color {
        crate::contrast::on_accent(self.theme(), self.accent())
    }

    /// What a busy indicator is drawn in: the style's foreground, else its
    /// accent, or the disabled text colour.
    #[must_use]
    pub fn busy_color(&self) -> Color {
        self.context.busy_color(self.node)
    }

    /// How far through a loop of `period` the clock is, from 0 to 1; always
    /// 0 while motion is reduced or `period` is zero, so what loops stands
    /// still.
    #[must_use]
    pub fn busy_phase(&self, period: Duration) -> f32 {
        self.context.busy_phase(period)
    }
}
