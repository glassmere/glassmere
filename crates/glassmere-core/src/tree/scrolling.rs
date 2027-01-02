//! Scroll offsets on both axes, wheel routing and revealing a node.

use super::*;
use alloc::format;
use alloc::vec::Vec;

/// Whether `node` is the rows of a data grid.
pub(super) fn is_grid(node: &Node) -> bool {
    matches!(
        node.control,
        Control::Collection {
            kind: crate::collection::CollectionKind::Grid,
            ..
        }
    )
}

impl Context {
    /// A call that returns false changes nothing: wheel routing tries one
    /// node after another and relies on it.
    pub(super) fn set_scroll(&mut self, id: NodeId, offset: f32) -> bool {
        if !offset.is_finite() {
            return false;
        }
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        if !matches!(
            node.kind,
            Kind::Scroll | Kind::Popup | Kind::Collection | Kind::TextArea | Kind::RichEditor
        ) {
            return false;
        }
        let offset = offset.clamp(0.0, node.scroll.maximum);
        if node.scroll.offset == offset {
            return false;
        }
        node.scroll.offset = offset;
        self.scrolled(id);
        true
    }

    /// The offsets of `node` as others are told them. A grid's rows stay put
    /// and the grid scrolls its own columns, so how far across it is comes
    /// from where the thumb of its sideways bar is.
    pub(super) fn scroll_of(&self, node: &Node) -> ScrollState {
        let mut scroll = node.scroll;
        if let Some((offset, maximum)) = self.grid_across(node) {
            (scroll.offset_x, scroll.maximum_x) = (offset, maximum);
        }
        scroll
    }

    /// The sideways offset and range of a grid's rows; `None` for any other
    /// node, and for a grid whose columns all fit.
    fn grid_across(&self, node: &Node) -> Option<(f32, f32)> {
        if !is_grid(node) {
            return None;
        }
        let grid = &self.nodes[&node.parent?];
        let (track, ratio) = grid
            .children
            .iter()
            .flat_map(|line| &self.nodes[line].children)
            .find_map(|id| match self.nodes[id].control {
                Control::GridScrollbar { ratio } => Some((&self.nodes[id], ratio)),
                _ => None,
            })?;
        let thumb = self.nodes[track.children.first()?].bounds;
        let travelled = if node.scrolls_x_from_end() {
            track.bounds.x + track.bounds.width - thumb.x - thumb.width
        } else {
            thumb.x - track.bounds.x
        };
        Some((
            travelled * ratio,
            (track.bounds.width - thumb.width) * ratio,
        ))
    }

    /// Horizontal offset from the start side.
    pub(super) fn set_scroll_x(&mut self, id: NodeId, offset: f32) -> bool {
        if !offset.is_finite() {
            return false;
        }
        if let Some(node) = self.nodes.get(&id)
            && let Some((at, maximum)) = self.grid_across(node)
        {
            let delta = offset.clamp(0.0, maximum) - at;
            let sign = if node.scrolls_x_from_end() { -1.0 } else { 1.0 };
            // Less than the bar can tell apart.
            return delta.abs() >= 0.5 && self.grid_scroll_x(id, sign * delta);
        }
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        if !matches!(
            node.kind,
            Kind::Scroll | Kind::Collection | Kind::TextArea | Kind::TabList
        ) {
            return false;
        }
        let offset = offset.clamp(0.0, node.scroll.maximum_x);
        if node.scroll.offset_x == offset {
            return false;
        }
        node.scroll.offset_x = offset;
        self.scrolled(id);
        true
    }

    /// Moves the view by physical pixels: positive is to the right, which in a
    /// right-to-left container is back toward the start.
    pub(super) fn scroll_x_by(&mut self, id: NodeId, delta: f32) -> bool {
        let Some(node) = self.nodes.get(&id) else {
            return false;
        };
        if delta == 0.0 {
            return false;
        }
        // A grid scrolls its own columns, so that frozen ones stay put and
        // only the ones in view exist; it is told instead of being moved.
        if is_grid(node) {
            return self.grid_scroll_x(id, delta);
        }
        let delta = if node.scrolls_x_from_end() {
            -delta
        } else {
            delta
        };
        self.set_scroll_x(id, node.scroll.offset_x + delta)
    }

    /// Whether everything scrolled since the last call was plain scroll areas
    /// whose offsets the view does not read.
    pub(super) fn take_plain_scroll(&mut self) -> bool {
        let plain = core::mem::take(&mut self.redeclare.wheel_moved_plain);
        let other = core::mem::take(&mut self.redeclare.wheel_moved_other);
        plain && !other && !self.redeclare.view_reads_scroll
    }

    /// After an offset changed: children move, and the pointer may be over
    /// something else now.
    pub(super) fn scrolled(&mut self, id: NodeId) {
        // A scroll area's offset is the kernel's alone; a list, an editor or a
        // text area gives it back to the view.
        if self.nodes[&id].kind == Kind::Scroll {
            self.redeclare.wheel_moved_plain = true;
        } else {
            self.redeclare.wheel_moved_other = true;
        }
        // With every node where the last walk put it, only what is inside
        // this one moves.
        let placed = !self.paint.geometry_dirty && !self.pending.contains(Dirty::LAYOUT);
        self.invalidate_paint(id);
        self.paint.geometry_dirty = true;
        self.pending |= Dirty::PAINT | Dirty::ACCESSIBILITY;
        if placed {
            self.refresh_bounds_inside(id);
        } else {
            self.refresh_bounds(self.window.size);
        }
        let hovered = self
            .pointer
            .position
            .and_then(|position| self.hit_test(position));
        for id in [self.pointer.hovered, hovered].into_iter().flatten() {
            self.invalidate_paint(id);
            self.invalidate_pointer_follower(id);
        }
        self.pointer.hovered = hovered;
    }

    /// The topmost layer at `point` that [`covers`](Self::covers) what lies
    /// under it, or the root. A wheel turned there scrolls inside it or
    /// nothing.
    pub(super) fn layer_at(&self, point: Point) -> NodeId {
        // Without a node that covers there is nothing to find over the root.
        if self.census.popup_count + self.census.popover_count + self.census.layer_count == 0 {
            return self.root;
        }
        self.topmost_at(point, |node| self.covers(node))
            .unwrap_or(self.root)
    }

    /// The node on top at `point` that `wanted` accepts: one in the layer
    /// there, or else one around that layer. Nothing under a layer is found.
    pub(super) fn node_at(&self, point: Point, wanted: impl Fn(&Node) -> bool) -> Option<NodeId> {
        let layer = self.layer_at(point);
        self.last_at(layer, point, self.can_prune_at(), &mut |_, node| {
            wanted(node)
        })
        .or_else(|| {
            self.path_to(layer).into_iter().rev().find(|id| {
                let node = &self.nodes[id];
                node.clip.contains(point) && wanted(node)
            })
        })
    }

    /// Everything at `point` that may scroll either way, innermost first.
    pub(super) fn scrolling_at(&self, point: Point) -> Vec<NodeId> {
        let mut found = Vec::new();
        let layer = self.layer_at(point);
        self.last_at(layer, point, self.can_prune_at(), &mut |id, node| {
            if matches!(
                node.kind,
                Kind::Scroll
                    | Kind::Popup
                    | Kind::Collection
                    | Kind::TextArea
                    | Kind::RichEditor
                    | Kind::TabList
            ) {
                found.push(id);
            }
            false
        });
        found
    }

    /// Moves the first of `nodes` that can still move sideways. Trying one
    /// changes nothing unless it moves.
    pub(super) fn scroll_x_first(&mut self, nodes: &[NodeId], delta: f32) -> bool {
        nodes.iter().any(|id| self.scroll_x_by(*id, delta))
    }

    /// Moves the first of `nodes` that can still move up or down.
    pub(super) fn scroll_first(&mut self, nodes: &[NodeId], delta: f32) -> bool {
        nodes.iter().any(|id| {
            let offset = self.nodes[id].scroll.offset;
            self.set_scroll(*id, offset + delta)
        })
    }

    pub(super) fn scroll_x_at_pointer(&mut self, delta: f32) -> bool {
        self.pointer.position.is_some_and(|pointer| {
            let nodes = self.scrolling_at(pointer);
            self.scroll_x_first(&nodes, delta)
        })
    }

    pub(super) fn scroll_at_pointer(&mut self, delta: f32) -> bool {
        self.pointer.position.is_some_and(|pointer| {
            let nodes = self.scrolling_at(pointer);
            self.scroll_first(&nodes, delta)
        })
    }

    pub(super) fn scroll_into_view(&mut self, target: NodeId) -> bool {
        let mut parent = self.nodes.get(&target).and_then(|node| node.parent);
        let mut changed = false;
        while let Some(id) = parent {
            if self.nodes[&id].kind == Kind::TabList {
                changed |= self.reveal_in_strip(id, target);
            }
            let node = &self.nodes[&id];
            if matches!(node.kind, Kind::Scroll | Kind::Popup | Kind::Collection) {
                let bounds = self.nodes[&target].bounds;
                let padding = node.clear_of_edges(node.bounds.height);
                let top = node.bounds.y + padding;
                let bottom = node.bounds.y + node.bounds.height - padding;
                // The start edge wins when the target is taller than the view.
                let delta = if bounds.y < top {
                    bounds.y - top
                } else if bounds.y + bounds.height > bottom {
                    (bounds.y + bounds.height - bottom).min(bounds.y - top)
                } else {
                    0.0
                };
                changed |= self.set_scroll(id, node.scroll.offset + delta);
                // The same for the other axis; the start edge wins when the
                // target is wider than the view.
                let node = &self.nodes[&id];
                let bounds = self.nodes[&target].bounds;
                let padding = node.clear_of_edges(node.bounds.width);
                let (left, right) = (
                    node.bounds.x + padding,
                    node.bounds.x + node.bounds.width - padding,
                );
                let (before, after) = (bounds.x - left, bounds.x + bounds.width - right);
                let sideways = if node.resolved.rtl() {
                    if after > 0.0 {
                        after
                    } else {
                        before.min(0.0).max(after)
                    }
                } else if before < 0.0 {
                    before
                } else {
                    after.max(0.0).min(before)
                };
                changed |= self.scroll_x_by(id, sideways);
            }
            // A layer floats over what is around it: scrolling that does not
            // bring the target any closer.
            if self.covers(&self.nodes[&id]) {
                break;
            }
            parent = self.nodes[&id].parent;
        }
        changed
    }

    /// The tab strip under the pointer, when its tabs do not fit and it can
    /// still move by `delta`: a wheel turned up or down over it moves it
    /// sideways.
    pub(super) fn scroll_strip_at_pointer(&mut self, delta: f32) -> bool {
        // With no tab strip in the tree there is none to find.
        if self.census.tab_list_count == 0 {
            return false;
        }
        let Some(pointer) = self.pointer.position else {
            return false;
        };
        let layer = self.layer_at(pointer);
        let strip = self.last_at(layer, pointer, self.can_prune_at(), &mut |_, node| {
            node.kind == Kind::TabList && node.scroll.maximum_x > 0.0
        });
        strip.is_some_and(|strip| {
            let node = &self.nodes[&strip];
            let offset = node.scroll.offset_x;
            self.set_scroll_x(strip, offset + delta)
        })
    }

    /// The left and right edges of the part of the tab strip `strip` that
    /// shows tabs: its box, less the panel menu pinned at its end.
    pub(super) fn strip_area(&self, strip: NodeId) -> (f32, f32) {
        let node = &self.nodes[&strip];
        let pinned = node
            .child_by_key(&self.nodes, &WidgetKey::named(STRIP_MENU))
            .map_or(0.0, |menu| self.nodes[menu].bounds.width);
        if node.resolved.rtl() {
            (node.bounds.x + pinned, node.bounds.x + node.bounds.width)
        } else {
            (node.bounds.x, node.bounds.x + node.bounds.width - pinned)
        }
    }

    /// A child of the tab strip `strip`; a tab comes with its close button.
    fn strip_extent(&self, strip: NodeId, target: NodeId) -> Rect {
        let mut shown = self.nodes[&target].bounds;
        if let Some((index, _)) = self.nodes[&target].control.tab()
            && let Some(close) = self.nodes[&strip]
                .child_by_key(&self.nodes, &WidgetKey::named(format!("$close-{index}")))
        {
            shown = shown.union(self.nodes[close].bounds);
        }
        shown
    }

    /// Scrolls the tab strip `strip` by about a tab, toward its end or its
    /// start: the nearest tab that is not whole between the scroll buttons on
    /// that side is brought in, or a strip's width more of it when it is
    /// wider than that.
    pub(super) fn scroll_strip_step(&mut self, strip: NodeId, toward_end: bool) -> bool {
        let node = &self.nodes[&strip];
        let (left, right) = self.strip_area(strip);
        let button = node.px(STRIP_BUTTON);
        let (left, right) = (left + button, right - button);
        // The start side is on the right in a right-to-left strip.
        let past_right = toward_end != node.resolved.rtl();
        let cut = |tab: &NodeId| {
            let shown = self.strip_extent(strip, *tab);
            if past_right {
                shown.x + shown.width > right + 0.5
            } else {
                shown.x < left - 0.5
            }
        };
        let mut tabs = node
            .children
            .iter()
            .copied()
            .filter(|id| self.nodes[id].kind == Kind::Tab);
        let target = if toward_end {
            tabs.find(cut)
        } else {
            tabs.filter(cut).last()
        };
        // Its hidden edge is brought to the button, at most a strip's width
        // on: a tab wider than the strip is shown a part at a time, and a
        // step always moves toward the side pressed.
        let page = (right - left).max(button);
        target.is_some_and(|tab| {
            let shown = self.strip_extent(strip, tab);
            let sideways = if past_right {
                (shown.x + shown.width - right).min(page)
            } else {
                -(left - shown.x).min(page)
            };
            self.scroll_x_by(strip, sideways)
        })
    }

    /// Scrolls the tab strip `strip` until `target`, one of its children, is
    /// in the part that shows tabs, clear of the scroll buttons. A tab comes
    /// with its close button.
    pub(super) fn reveal_in_strip(&mut self, strip: NodeId, target: NodeId) -> bool {
        let node = &self.nodes[&strip];
        if node.scroll.maximum_x <= 0.0 {
            return false;
        }
        let menu = node
            .child_by_key(&self.nodes, &WidgetKey::named(STRIP_MENU))
            .copied();
        if menu == Some(target)
            || matches!(self.nodes[&target].control, Control::StripScroll { .. })
        {
            return false;
        }
        let rtl = node.resolved.rtl();
        let (left, right) = self.strip_area(strip);
        let button = node.px(STRIP_BUTTON);
        let (left, right) = (left + button, right - button);
        let shown = self.strip_extent(strip, target);
        // The start edge wins when the tab is wider than the strip: its label
        // shows from the first character, cut at the end.
        let (before, after) = (shown.x - left, shown.x + shown.width - right);
        let sideways = if shown.width > right - left {
            if rtl { after } else { before }
        } else if rtl {
            if after > 0.0 { after } else { before.min(0.0) }
        } else if before < 0.0 {
            before
        } else {
            after.max(0.0)
        };
        self.scroll_x_by(strip, sideways)
    }
}
