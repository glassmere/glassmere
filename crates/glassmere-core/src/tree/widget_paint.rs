//! What a [`WidgetKind`](crate::widget_kind::WidgetKind) sees of the kernel
//! while it paints: its node's box and state, and the window's clock and
//! theme, read through methods so that the widget never holds `Context`.

use super::*;

/// The view of one node, and of the window it is in, that a widget paints
/// from.
pub(crate) struct PaintCx<'a> {
    context: &'a Context,
    node: &'a Node,
}

impl<'a> PaintCx<'a> {
    pub(super) fn new(context: &'a Context, node: &'a Node) -> Self {
        Self { context, node }
    }

    /// The node's box, in window coordinates.
    pub(crate) fn bounds(&self) -> Rect {
        self.node.bounds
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
