//! Tooltips, popovers and context menus: when a tooltip is due, where it
//! goes and what takes it away, and opening and dismissing the other two.
//! Also the host's clock (`set_now`, `next_wake`) that the delays run on,
//! and input for tabs, split dividers and sizers.

use super::*;
use crate::{Length, Tooltip, TooltipPlacement, panes::TOOLTIP_DELAY};
use alloc::borrow::Cow;
use alloc::vec::Vec;

/// How soon after a tooltip goes away the next one is shown without its full
/// delay, and the delay it then has at most: someone moving along a row of
/// buttons wants each one's help at once.
const FOLLOW_WINDOW: Duration = Duration::from_millis(300);
const FOLLOW_DELAY: Duration = Duration::from_millis(100);

/// The space between a tooltip and the widget it is for.
const TOOLTIP_GAP: f32 = 6.0;

/// What brought a tooltip up, which decides what takes it away again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dwell {
    /// The pointer rested on the widget.
    Pointer,
    /// The keyboard moved focus to the widget.
    Focus,
}

/// The side of a widget a tooltip is on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Above,
    Below,
    Left,
    Right,
}

impl Side {
    fn opposite(self) -> Self {
        match self {
            Self::Above => Self::Below,
            Self::Below => Self::Above,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// Where a tooltip of `size` goes against `anchor`, inside `window`: on the
/// side `placement` prefers, on the opposite one when that side has no room,
/// and in any case within the window.
fn place_tooltip(
    placement: TooltipPlacement,
    rtl: bool,
    anchor: Rect,
    size: Size,
    gap: f32,
    window: Rect,
) -> Rect {
    let side = match placement {
        TooltipPlacement::Auto | TooltipPlacement::Below => Side::Below,
        TooltipPlacement::Above => Side::Above,
        TooltipPlacement::Before if rtl => Side::Right,
        TooltipPlacement::Before => Side::Left,
        TooltipPlacement::After if rtl => Side::Left,
        TooltipPlacement::After => Side::Right,
    };
    let (right, bottom) = (anchor.x + anchor.width, anchor.y + anchor.height);
    // Above and below line up with the start edge; the sides are centred.
    let start = if rtl { right - size.width } else { anchor.x };
    let middle = anchor.y + (anchor.height - size.height) / 2.0;
    let at = |side: Side| match side {
        Side::Below => (start, bottom + gap),
        Side::Above => (start, anchor.y - size.height - gap),
        Side::Left => (anchor.x - size.width - gap, middle),
        Side::Right => (right + gap, middle),
    };
    let fits = |side: Side| {
        let (x, y) = at(side);
        match side {
            Side::Below => y + size.height <= window.y + window.height,
            Side::Above => y >= window.y,
            Side::Right => x + size.width <= window.x + window.width,
            Side::Left => x >= window.x,
        }
    };
    let (x, y) = at(if fits(side) { side } else { side.opposite() });
    Rect {
        x: x.clamp(window.x, window.x + (window.width - size.width).max(0.0)),
        y: y.clamp(window.y, window.y + (window.height - size.height).max(0.0)),
        width: size.width,
        height: size.height,
    }
}

impl Context {
    /// Supplies the host's monotonic clock. Timed behavior (tooltips) is
    /// evaluated on the next declaration.
    pub fn set_now(&mut self, now: Duration) {
        self.now = now;
    }

    /// The clock the host last supplied through `set_now`.
    pub fn now(&self) -> Duration {
        self.now
    }

    /// When the context next wants to be run without input, on the `set_now` clock.
    pub fn next_wake(&self) -> Option<Duration> {
        let tooltip = [
            self.overlays
                .hover_since
                .map(|dwell| (dwell, Dwell::Pointer)),
            self.focus.since.map(|dwell| (dwell, Dwell::Focus)),
        ]
        .into_iter()
        .flatten()
        .filter_map(|((id, since), by)| self.tooltip_due(id, since, by))
        .min();
        [
            tooltip,
            self.toast_wake(),
            self.touch_wake(),
            self.grid_wake(),
            self.track_wake(),
            self.edge_scroll_wake(),
            self.menu_dwell_wake(),
            self.image_wake(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// The tooltip `by` brings up for the node, or for an editor under the
    /// pointer the diagnostic there. Windows shows its own over a title bar's
    /// buttons, after its own delay, so that it does not come before the snap
    /// layouts.
    fn tooltip_for(&self, id: NodeId, by: Dwell) -> Option<Cow<'_, Tooltip>> {
        let node = self.nodes.get(&id)?;
        if cfg!(windows)
            && matches!(
                node.control,
                Control::MinimizeButton | Control::MaximizeButton | Control::CloseButton
            )
        {
            return None;
        }
        if let Some(tooltip) = node
            .tooltip
            .as_deref()
            .filter(|tooltip| !tooltip.text.trim().is_empty())
        {
            return Some(Cow::Borrowed(tooltip));
        }
        // A spot in the text is something only the pointer can point at.
        let message = self.area_diagnostic(id).filter(|_| by == Dwell::Pointer)?;
        Some(Cow::Owned(Tooltip::new(message)))
    }

    /// When the tooltip a dwell on `id` since `since` waits for is due, if
    /// there is one still to show.
    fn tooltip_due(&self, id: NodeId, since: Duration, by: Dwell) -> Option<Duration> {
        // It is on show already, or the pointer's is.
        if self
            .overlays
            .tooltip
            .is_some_and(|(owner, shown)| owner == id || shown == Dwell::Pointer)
        {
            return None;
        }
        let delay = self.tooltip_for(id, by)?.delay.unwrap_or(TOOLTIP_DELAY);
        let following = self
            .overlays
            .tooltip_left
            .is_some_and(|left| since <= left + FOLLOW_WINDOW);
        // `Duration::MAX` is a tooltip that waits forever.
        Some(since.saturating_add(if following {
            delay.min(FOLLOW_DELAY)
        } else {
            delay
        }))
    }

    /// Tracks hover dwell after input; hides a visible tooltip when the pointer
    /// leaves its owner or any press or key arrives.
    pub(super) fn track_hover(&mut self, event: &Event) {
        // A press, a scroll and losing the window end every tooltip.
        if matches!(
            event,
            Event::PointerDown { .. } | Event::FocusLost | Event::Scroll { .. }
        ) {
            self.overlays.hover_since = None;
            self.focus.since = None;
            self.hide_tooltip(false);
            return;
        }
        // A key, or the pointer leaving the window, ends the pointer's only.
        if matches!(event, Event::KeyDown { .. } | Event::PointerLeft) {
            self.overlays.hover_since = None;
            self.hide_pointer_tooltip(false);
            return;
        }
        // Only movement re-arms the dwell; a release over the same widget does not.
        if !matches!(event, Event::PointerMoved { .. }) {
            return;
        }
        // Inside an editor the text under the pointer changes as it moves.
        let editor = self.pointer.hovered.is_some_and(|id| {
            self.nodes
                .get(&id)
                .is_some_and(|node| node.kind == Kind::TextArea)
        });
        if editor || self.overlays.hover_since.map(|(id, _)| id) != self.pointer.hovered {
            self.overlays.hover_since = self.pointer.hovered.map(|id| (id, self.now));
            if editor
                || self
                    .overlays
                    .tooltip
                    .is_some_and(|(owner, _)| Some(owner) != self.pointer.hovered)
            {
                self.hide_pointer_tooltip(true);
            }
        }
    }

    /// The pointer's tooltip, on show or yet to come, goes once its widget is
    /// not under the pointer any more.
    pub(super) fn repair_tooltip(&mut self) {
        let hovered = self.pointer.hovered;
        self.overlays.hover_since = self
            .overlays
            .hover_since
            .filter(|(id, _)| Some(*id) == hovered);
        if self
            .overlays
            .tooltip
            .is_some_and(|(owner, _)| Some(owner) != hovered)
        {
            self.hide_pointer_tooltip(true);
        }
    }

    /// Takes the tooltip off. `left` when it went because its widget was left,
    /// which makes the next tooltip quick.
    fn hide_tooltip(&mut self, left: bool) {
        if self.overlays.tooltip.take().is_some() {
            if left {
                self.overlays.tooltip_left = Some(self.now);
            }
            self.pending |= Dirty::PAINT;
        }
    }

    fn hide_pointer_tooltip(&mut self, left: bool) {
        if self
            .overlays
            .tooltip
            .is_some_and(|(_, shown)| shown == Dwell::Pointer)
        {
            self.hide_tooltip(left);
        }
    }

    /// Focus moved: the tooltip the keyboard brought up, or was about to, was
    /// for the widget that had it.
    pub(super) fn blur_tooltip(&mut self) {
        self.focus.since = None;
        if self
            .overlays
            .tooltip
            .is_some_and(|(_, shown)| shown == Dwell::Focus)
        {
            self.hide_tooltip(true);
        }
    }

    /// Tooltips for the keyboard, after `event` has been handled: a key that
    /// moved focus starts the delay of the tooltip of the widget it moved to,
    /// unless it also acted on that widget (changed its value, pressed it),
    /// which takes the tooltip away, as a press does. `before` is the focus
    /// before the event and `queued` how much was queued by then.
    pub(super) fn track_focus(&mut self, event: &Event, before: Option<NodeId>, queued: usize) {
        if !matches!(
            event,
            Event::KeyDown { .. } | Event::KeyUp(_) | Event::Text(_)
        ) {
            return;
        }
        let mut new = self.dispatch.queued.iter().skip(queued);
        let acted = new.any(|(id, _)| Some(*id) == self.focus.current);
        if acted {
            self.focus.since = None;
            if self
                .overlays
                .tooltip
                .is_some_and(|(_, shown)| shown == Dwell::Focus)
            {
                self.hide_tooltip(false);
            }
        } else if self.focus.noted != before
            // Escape leaves what it dismissed, and focus goes back to where it was.
            && matches!(event, Event::KeyDown { key, .. } if *key != Key::Escape)
            // A menu the key opened has focus on its owner, and says nothing of it.
            && self.overlays.popup.is_none()
        {
            self.focus.since = self.focus.noted.map(|id| (id, self.now));
        }
    }

    /// Escape takes a tooltip the keyboard brought up away and does nothing
    /// else, as it does for the innermost popup, popover or dialog. True when
    /// it did.
    pub(super) fn escape_tooltip(&mut self, event: &Event) -> bool {
        if !matches!(
            event,
            Event::KeyDown {
                key: Key::Escape,
                ..
            }
        ) {
            return false;
        }
        self.focus.since = None;
        if self
            .overlays
            .tooltip
            .is_none_or(|(_, shown)| shown != Dwell::Focus)
        {
            return false;
        }
        self.hide_tooltip(false);
        true
    }

    /// Shows a due tooltip. Called during declaration, after reconciliation.
    pub(super) fn update_tooltip(&mut self) {
        let due = |context: &Self, dwell: Option<(NodeId, Duration)>, by| {
            dwell
                .and_then(|(id, since)| Some((id, context.tooltip_due(id, since, by)?)))
                .filter(|(_, due)| context.now >= *due)
                .map(|(id, _)| id)
        };
        // The pointer's goes first, and replaces one the keyboard brought up.
        if let Some(id) = due(self, self.overlays.hover_since, Dwell::Pointer) {
            self.overlays.tooltip = Some((id, Dwell::Pointer));
            self.focus.since = None;
        } else if let Some(id) = due(self, self.focus.since, Dwell::Focus) {
            self.overlays.tooltip = Some((id, Dwell::Focus));
        } else {
            return;
        }
        self.pending |= Dirty::PAINT;
    }

    /// Paints the visible tooltip after all content and overlays.
    pub(super) fn paint_tooltip(&mut self, scene: &mut Scene, measurer: &mut impl TextMeasurer) {
        let Some((owner, by)) = self.overlays.tooltip else {
            return;
        };
        let Some(node) = self.nodes.get(&owner) else {
            self.overlays.tooltip = None;
            return;
        };
        let (anchor, rtl, in_editor) = (
            node.bounds,
            node.resolved.rtl(),
            node.kind == Kind::TextArea,
        );
        // Its style and what it has by default are in the pixels of its owner.
        let zoom = node.zoom;
        let Some(mut tooltip) = self.tooltip_for(owner, by).map(Cow::into_owned) else {
            return;
        };
        if zoom != 1.0
            && let Some(style) = &mut tooltip.style
        {
            style.scale(zoom);
        }
        let custom = tooltip.style.as_deref();
        let positive = |value: Option<f32>, default: f32| {
            value.filter(|value| *value > 0.0).unwrap_or(default)
        };
        let padding = positive(custom.map(|style| style.padding), 8.0 * zoom);
        let radius = positive(custom.map(|style| style.radius), 6.0 * zoom);
        let style = TextStyle {
            font_size: custom
                .and_then(|style| style.font_size)
                .unwrap_or(13.0 * zoom),
            family: custom
                .and_then(|style| style.font_family.clone())
                .unwrap_or_else(|| self.config.theme.font_family.clone()),
            weight: custom.and_then(|style| style.font_weight).unwrap_or(400),
            italic: custom.and_then(|style| style.italic).unwrap_or(false),
            wrap: TextWrap::Word,
            ..TextStyle::default()
        };
        let wrap = match custom.map(|style| style.max_width) {
            Some(Length::Px(width)) => (width - padding * 2.0).max(1.0),
            _ => 280.0 * zoom,
        };
        let measured = measurer.measure_styled(&tooltip.text, &style, Some(wrap));
        let window = self.nodes[&self.root].bounds;
        let gap = TOOLTIP_GAP * zoom;
        let size = Size::new(
            (measured.width + padding * 2.0).min(window.width),
            measured.height + padding * 2.0,
        );
        // Editor messages belong to a spot in the text, not to the whole
        // editor, unless a placement was asked for.
        let pointer = self.pointer.position.filter(|_| {
            by == Dwell::Pointer && in_editor && tooltip.placement == TooltipPlacement::Auto
        });
        let rect = match pointer {
            Some(pointer) => {
                let y = pointer.y + 18.0 * zoom;
                Rect {
                    x: pointer.x.clamp(0.0, (window.width - size.width).max(0.0)),
                    y: if y + size.height > window.height {
                        (pointer.y - size.height - gap).max(0.0)
                    } else {
                        y
                    },
                    width: size.width,
                    height: size.height,
                }
            }
            None => place_tooltip(tooltip.placement, rtl, anchor, size, gap, window),
        };
        self.paint_tooltip_bubble(scene, rect, radius, custom, zoom);
        scene.primitives.push(Primitive::StyledText {
            rect: Rect {
                x: rect.x + padding,
                y: rect.y + padding,
                width: measured.width,
                height: measured.height,
            },
            text: tooltip.text,
            style,
            color: custom
                .and_then(|style| style.foreground)
                .unwrap_or(self.config.theme.text),
        });
    }

    /// Paints the shadow, the rim and the fill of a tooltip at `rect`. Its text
    /// goes over them.
    fn paint_tooltip_bubble(
        &mut self,
        scene: &mut Scene,
        rect: Rect,
        radius: f32,
        custom: Option<&Style>,
        zoom: f32,
    ) {
        let shadow = custom
            .and_then(|style| style.shadow.as_deref().copied())
            .unwrap_or_else(|| zoom::scaled_shadow(self.config.theme.tooltip_shadow(), zoom));
        // An edge, so that a tooltip reads apart from a surface of its
        // colour: a rim just outside the bubble, which stays the quad drawn
        // right under the text.
        let border = custom.map_or(0.0, |style| style.border);
        let (width, edge) = if border > 0.0 {
            (
                border,
                custom
                    .and_then(|style| style.border_color)
                    .unwrap_or(self.config.theme.track),
            )
        } else {
            (zoom, self.config.theme.popup_border)
        };
        self.painted_overlay(super::paint::grown(
            rect,
            super::paint::shadow_reach(&shadow).max(width),
        ));
        if !shadow.inset && shadow.color.3 > 0 {
            scene.primitives.push(Primitive::Shadow {
                rect,
                radius,
                color: shadow.color,
                blur: shadow.blur,
                spread: shadow.spread,
                offset: Point {
                    x: shadow.offset.0,
                    y: shadow.offset.1,
                },
                inset: false,
            });
        }
        scene.primitives.push(Primitive::Quad {
            rect: super::paint::grown(rect, width),
            color: edge,
            radius: radius + width,
        });
        scene.primitives.push(Primitive::Quad {
            rect,
            color: custom
                .and_then(|style| style.background)
                .unwrap_or(self.config.theme.popup),
            radius,
        });
    }

    /// All open popovers in tree order.
    pub(super) fn popovers(&self) -> Vec<NodeId> {
        // Asked on every paint and every hit test, and there are usually
        // none: the tree is walked only when there is one to find.
        if self.census.popover_count == 0 {
            return Vec::new();
        }
        let mut order = Vec::new();
        self.order(self.root, &mut order);
        order.retain(|id| self.nodes[id].kind == Kind::Popover);
        order
    }

    /// The open popovers that lie over the whole tree, in tree order: all but
    /// those beneath a modal dialog, which are beneath its scrim as well.
    pub(super) fn top_popovers(&self) -> Vec<NodeId> {
        let mut popovers = self.popovers();
        popovers.retain(|popover| !self.under_dialog(*popover));
        popovers
    }

    /// Puts the other popovers among the `layers` of the window, each right
    /// beneath the first modal dialog that lies over it.
    pub(super) fn add_covered_popovers(&self, layers: &mut Vec<NodeId>) {
        for popover in self.popovers() {
            if let Some(over) = layers.iter().position(|layer| {
                matches!(
                    self.nodes[layer].control,
                    Control::Dialog { modal: true, .. }
                ) && self.beneath(popover, *layer)
            }) {
                layers.insert(over, popover);
            }
        }
    }

    /// Asks the declaration for a new size; the widget that owns the sizer applies it.
    pub(super) fn set_size(&mut self, sizer: NodeId, size: f32) -> bool {
        let Some(node) = self.nodes.get(&sizer).filter(|node| node.enabled) else {
            return false;
        };
        let Control::Sizer {
            size: current,
            min,
            max,
            ..
        } = node.control
        else {
            return false;
        };
        let next = if size.is_finite() { size } else { current }.clamp(min, max.max(min));
        if (next - current).abs() < 0.5 {
            return false;
        }
        self.queue_update(sizer, ControlUpdate::Number(f64::from(next)));
        true
    }

    /// Follows the pointer that a press on a column sizer captured.
    pub(super) fn sizer_pointer(&mut self, sizer: NodeId, position: Point) -> bool {
        let node = &self.nodes[&sizer];
        let Control::Sizer { size, .. } = node.control else {
            return false;
        };
        // The handle sits on the edge it moves, so the distance from its
        // middle to the pointer is how much the size is off.
        let off = (position.x - (node.bounds.x + node.bounds.width / 2.0)) / node.zoom;
        let off = if node.resolved.rtl() { -off } else { off };
        self.set_size(sizer, size + off)
    }

    /// Opens the context menu of the deepest enabled area containing `point`.
    pub(super) fn open_context_menu_at(&mut self, point: Point) -> bool {
        if let Some(opened) = self.open_strip_menu_at(point) {
            return opened;
        }
        let Some(owner) = self.node_at(point, |node| {
            matches!(node.control, Control::ContextMenu { .. }) && node.enabled
        }) else {
            return false;
        };
        self.open_popup_at(owner, Some(point))
    }

    /// Opens the context menu around the focused node from the keyboard.
    pub(super) fn open_context_menu_for_focus(&mut self) -> bool {
        let Some(focused) = self.focus.current else {
            return false;
        };
        if let Some(menu) = self.strip_menu(focused) {
            let anchor = self.nodes[&focused].bounds;
            return self.open_popup_at(
                menu,
                Some(Point {
                    x: anchor.x,
                    y: anchor.y + anchor.height,
                }),
            );
        }
        let mut next = Some(focused);
        while let Some(id) = next {
            let node = &self.nodes[&id];
            if matches!(node.control, Control::ContextMenu { .. }) && node.enabled {
                let anchor = self.nodes[&focused].bounds;
                return self.open_popup_at(
                    id,
                    Some(Point {
                        x: anchor.x,
                        y: anchor.y + anchor.height,
                    }),
                );
            }
            next = node.parent;
        }
        false
    }

    /// Focuses the first control of popovers created by this declaration.
    pub(super) fn focus_new_popovers(&mut self) {
        for popover in core::mem::take(&mut self.overlays.new_popovers) {
            if !self.nodes.contains_key(&popover) {
                continue;
            }
            let inside = self
                .focus
                .current
                .is_some_and(|focused| self.within(focused, popover));
            if inside {
                continue;
            }
            let mut order = Vec::new();
            self.order(popover, &mut order);
            if let Some(target) = order
                .into_iter()
                .find(|id| self.nodes[id].focusable() && self.nodes[id].kind != Kind::Choice)
            {
                self.request_focus(target);
            }
        }
    }

    /// Dismisses popovers on presses outside them (and outside their anchor).
    /// A press in a modal dialog is not one for what lies beneath it, which
    /// may be the popover that declares the dialog.
    pub(super) fn dismiss_outside_popovers(&mut self, hit: Option<NodeId>) {
        for popover in self.top_popovers() {
            let anchor = self.nodes[&popover].parent;
            let inside = hit.is_some_and(|hit| self.within(hit, popover) || Some(hit) == anchor);
            if !inside {
                self.queue_update(popover, ControlUpdate::Dismiss);
                self.invalidate_paint(popover);
                self.pending |= Dirty::ACCESSIBILITY;
            }
        }
    }

    /// The popover around the focus, for Escape.
    pub(super) fn focused_popover(&self) -> Option<NodeId> {
        let mut next = self.focus.current;
        while let Some(id) = next {
            let node = self.nodes.get(&id)?;
            if node.kind == Kind::Popover {
                return Some(id);
            }
            next = node.parent;
        }
        None
    }

    pub(super) fn dismiss_popover(&mut self, popover: NodeId) -> bool {
        if self
            .nodes
            .get(&popover)
            .is_none_or(|node| node.kind != Kind::Popover)
        {
            return false;
        }
        self.queue_update(popover, ControlUpdate::Dismiss);
        self.invalidate_paint(popover);
        self.pending |= Dirty::ACCESSIBILITY;
        true
    }
}
