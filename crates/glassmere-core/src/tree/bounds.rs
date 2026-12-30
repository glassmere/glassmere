//! Where each node is: its bounds, clip and scroll limits as a layout is placed,
//! and where a popup or popover opens.

use super::paint::{grown, node_shadow, shadow_reach};
use super::*;
use crate::TooltipPlacement;

/// How far a submenu's panel laps the row it opens beside.
pub(super) const LAP: f32 = 2.0;

/// The row a submenu's panel opens beside, and the menu that row is in.
#[derive(Clone, Copy)]
pub(super) struct Opener {
    pub(super) row: Rect,
    /// The row's own padding, inside which a panel may lie.
    pub(super) padding: f32,
    pub(super) menu: Rect,
    pub(super) rtl: bool,
    /// How far the panel laps the row.
    pub(super) lap: f32,
}

impl Opener {
    /// Where a panel of `size` goes inside `viewport`: at the end side of the
    /// row, or at the other side when the window ends first, `level` with the
    /// row. With room at neither side it keeps inside the window over the
    /// least of the menu, and clear of the row's content, below the row or
    /// else above it, when it can.
    pub(super) fn place(self, size: Size, level: f32, viewport: Rect) -> Point {
        let Self {
            row,
            padding,
            menu,
            rtl,
            lap,
        } = self;
        let after = row.x + row.width - lap;
        let before = row.x - size.width + lap;
        let fits = |x: f32| x >= 0.0 && x + size.width <= viewport.width;
        let (first, second) = if rtl {
            (before, after)
        } else {
            (after, before)
        };
        if let Some(x) = [first, second].into_iter().find(|x| fits(*x)) {
            return Point { x, y: level };
        }
        // How far a panel at `x` reaches across `over`.
        let across = |x: f32, over: Rect| (x + size.width).min(over.x + over.width) - x.max(over.x);
        let ends = [0.0, viewport.width - size.width];
        let x = if rtl { ends } else { [ends[1], ends[0]] }
            .into_iter()
            .min_by(|a, b| across(*a, menu).total_cmp(&across(*b, menu)))
            .unwrap_or(0.0);
        let content = Rect {
            x: row.x + padding,
            width: (row.width - 2.0 * padding).max(0.0),
            ..row
        };
        let below = row.y + row.height;
        let above = row.y - size.height;
        let y = if across(x, content) <= 0.0 {
            level
        } else if below + size.height <= viewport.height {
            below
        } else if above >= 0.0 {
            above
        } else {
            level
        };
        Point { x, y }
    }
}

/// Where `node` is in its parent: where it was placed, or else where the
/// layout put it.
fn laid_out(layout: &taffy::TaffyTree<Measurement>, node: &Node) -> Rect {
    if node.placed {
        return node.layout_rect;
    }
    let layout = layout.layout(node.layout_id).expect(TAFFY_NODE);
    Rect {
        x: layout.location.x,
        y: layout.location.y,
        width: layout.size.width,
        height: layout.size.height,
    }
}

impl Context {
    pub(super) fn refresh_bounds(&mut self, size: Size) {
        self.paint.has_unclipped = false;
        self.update_bounds(
            self.root,
            Point::default(),
            Rect {
                x: 0.0,
                y: 0.0,
                width: size.width,
                height: size.height,
            },
            false,
        );
        self.paint.geometry_dirty = false;
        self.paint.clips_valid = true;
        self.pending |= Dirty::ACCESSIBILITY;
    }

    /// Places node `id` and what is inside it, after its scroll offset changed
    /// while every node was where the last walk had put it: nothing around
    /// the node moves, so it is handed what its parent handed it then. Where
    /// that cannot be read off the parent the whole tree is walked: at the
    /// root, under a tab strip, which places its children itself, and with a
    /// popup, a popover or an unclipped node in the tree, which their parents
    /// do not cut.
    pub(super) fn refresh_bounds_inside(&mut self, id: NodeId) {
        let parent = self.nodes[&id]
            .parent
            .map(|parent| &self.nodes[&parent])
            .filter(|parent| parent.kind != Kind::TabList && self.can_prune_at());
        #[cfg(test)]
        let parent = parent.filter(|_| !self.paint.reference_walk);
        let Some(parent) = parent else {
            return self.refresh_bounds(self.window.size);
        };
        let (origin, clip, hidden) = (children_origin(parent), parent.clip, parent.hidden);
        self.update_bounds(id, origin, clip, hidden);
        self.paint.geometry_dirty = false;
        self.pending |= Dirty::ACCESSIBILITY;
    }

    /// Places node `id`. `parent_hidden` is whether its parent is hidden,
    /// which the walk already knows and so does not look up again.
    #[expect(
        clippy::too_many_lines,
        reason = "one step of the walk: its parts share where the node was and is"
    )]
    pub(super) fn update_bounds(
        &mut self,
        id: NodeId,
        origin: Point,
        clip: Rect,
        parent_hidden: bool,
    ) {
        #[cfg(test)]
        if self.paint.reference_walk {
            return self.update_bounds_reference(id, origin, clip);
        }
        let mut node = live_mut(&mut self.nodes, id);
        let hidden = node.style.hidden || parent_hidden;
        let unclipped = node.unclipped();
        self.paint.has_unclipped |= unclipped;
        self.paint.hidden_changed |= node.hidden != hidden;
        let old_bounds = node.bounds;
        let old_clip = node.clip;
        let old_scroll = node.scroll;
        // The kinds that scroll down, and those that scroll or overflow across:
        // the only nodes that go by how far their children reach.
        let scrolls_down = matches!(node.kind, Kind::Scroll | Kind::Popup | Kind::Collection);
        let scrolls_across = matches!(node.kind, Kind::Scroll | Kind::Collection | Kind::TabList);
        // Only a tab strip has a menu and scroll buttons among its children.
        let strip = node.kind == Kind::TabList;
        let floats = matches!(node.kind, Kind::Popup | Kind::Popover);
        let mut viewport = Rect::default();
        let (mut content_left, mut content_right, mut content_bottom) = (0.0, 0.0, 0.0);
        let (mut beside, mut anchored, mut owner) = (None, None, None);
        // Only these kinds are placed by what is around them, which is read
        // before the node is taken to be changed. Every other node, which is
        // most of a tree, is looked up once.
        if scrolls_down || scrolls_across || floats {
            let around = &self.nodes[&id];
            // The window a popup or popover keeps inside of. It is read when
            // the node is reached, after the walk has updated the root.
            if floats {
                viewport = self.nodes[&self.root].bounds;
            }
            // How far the children reach past the node's own box, per side.
            if scrolls_down || scrolls_across {
                (content_left, content_right, content_bottom) = self.children_reach(around);
            }
            beside = self.submenu_opener(around);
            anchored = self.popup_anchor(around);
            owner = around.parent.map(|parent| self.nodes[&parent].bounds);
            node = live_mut(&mut self.nodes, id);
        }
        let layout_rect = laid_out(&self.layout, node);
        node.bounds = Rect {
            x: origin.x + layout_rect.x,
            y: origin.y + layout_rect.y,
            ..layout_rect
        };
        let old_layout_rect = core::mem::replace(&mut node.layout_rect, layout_rect);
        let clip = if floats {
            place_popup(node, anchored, beside, owner, viewport, origin);
            viewport
        } else {
            clip
        };
        // Hit tests skip what a clip rules out (`last_at`). Whatever else sets
        // a clip must keep that true of every node but a popup or popover: a
        // non-empty clip of a child starts no further left or up than its
        // parent's, and a clip is empty where its parent's is. The one empty
        // clip that does not start inside its parent's is that of a hidden
        // strip scroll button.
        node.clip = clip.intersect(node.bounds);
        node.hidden = hidden;
        if hidden {
            node.clip.width = 0.0;
            node.clip.height = 0.0;
        }
        fit_scroll(
            node,
            scrolls_down,
            scrolls_across,
            (content_left, content_right, content_bottom),
        );
        let origin = children_origin(node);
        // Children are cut by this box unless it is unclipped, when they
        // are cut by what cuts it.
        let clip = if unclipped { clip } else { node.clip };
        // Placing a child needs the tree mutably, so the children are copied,
        // into a list from an earlier frame when there is one. A node with no
        // children has nothing to copy and takes none.
        let mut children = if node.children.is_empty() {
            Vec::new()
        } else {
            self.declaration.id_spare.pop().unwrap_or_default()
        };
        children.extend_from_slice(&node.children);
        let bounds = node.bounds;
        let moved = old_bounds != bounds;
        let changed = moved || old_clip != node.clip || old_scroll != node.scroll;
        self.diagnostic.bounds_changed |= moved;
        if changed {
            self.census.resized |= old_bounds.width != bounds.width;
            // The node is repainted, and where its shadow fell before.
            let shadow = node_shadow(&self.config.theme, node).map(|shadow| shadow_reach(&shadow));
            // A focused scroll area's ring is drawn around it, outside its clip.
            let ring = (node.kind == Kind::Scroll && self.focus.current == Some(id))
                .then(|| node.focus_ring().width.max(0.0));
            let reach = shadow.unwrap_or(0.0).max(ring.unwrap_or(0.0));
            let painted = grown(node.clip, reach);
            // A node painted from its corner that only moved, in sight or
            // out of it as it was, keeps its paint: its chunk is put into
            // the scene at the new corner. No kind painted so scrolls.
            let shows = |clip: Rect| clip.width > 0.0 && clip.height > 0.0;
            let carried = match &node.paint_cache {
                Some(chunk)
                    if chunk.corner.get().is_some()
                        && old_bounds.width == bounds.width
                        && old_bounds.height == bounds.height
                        && shows(old_clip) == shows(node.clip) =>
                {
                    chunk.carry(Point {
                        x: bounds.x,
                        y: bounds.y,
                    });
                    true
                }
                _ => false,
            };
            let parent = node.parent;
            let cached = if carried {
                None
            } else {
                node.paint_cache.take()
            };
            self.add_damage(grown(old_clip, reach));
            self.add_damage(painted);
            // Most of what a scroll moves is out of view, with nothing
            // painted to drop.
            if cached.is_some() {
                self.drop_paint_caches(id, cached, parent);
            } else if carried {
                self.place_again(parent);
            }
            self.pending |= Dirty::PAINT;
        }
        self.note_layout_change(id, old_layout_rect, layout_rect);
        if strip {
            self.place_children(id, &children, origin, clip, old_bounds.width);
        } else {
            for &child in &children {
                self.update_bounds(child, origin, clip, hidden);
            }
        }
        self.give_ids(children);
    }

    /// Has the chunks of node `next` and of the nodes it is in put into the
    /// scene again, because a chunk under them moved. It stops at one that is
    /// to be put there again already, as everything above that one is, and at
    /// a node with no chunk, above which no node has one.
    fn place_again(&mut self, mut next: Option<NodeId>) {
        while let Some(id) = next {
            let node = &self.nodes[&id];
            match &node.paint_cache {
                Some(chunk) if chunk.placed.get() != (0, 0) => chunk.placed.set((0, 0)),
                _ => break,
            }
            next = node.parent;
        }
    }

    /// Places the children of node `id`, which is placed. `origin` is where their
    /// own origin is, and `clip` the clip they are cut by. A tab strip that
    /// scrolls has its menu and scroll buttons placed too. Its selected tab is
    /// brought into view again when the strip is no longer `old_width` wide or
    /// the tab moved in it: on a window or panel resize, or a new set of tabs,
    /// such as a loaded dock layout.
    #[inline]
    fn place_children(
        &mut self,
        id: NodeId,
        children: &[NodeId],
        origin: Point,
        clip: Rect,
        old_width: f32,
    ) {
        let selected = self.shown_tab(children);
        let before = selected.map(|tab| self.nodes[&tab].layout_rect);
        let node = &self.nodes[&id];
        let bounds = node.bounds;
        let parent_hidden = node.hidden;
        let rtl = node.resolved.rtl();
        // A tab strip that scrolls keeps its panel menu at the end edge, and
        // the tabs stop where the menu starts.
        let (offset_x, maximum_x) = (node.scroll.offset_x, node.scroll.maximum_x);
        let strip = node.kind == Kind::TabList;
        let button = node.px(STRIP_BUTTON);
        let pinned = (node.kind == Kind::TabList && node.scroll.maximum_x > 0.0)
            .then(|| {
                node.child_by_key(&self.nodes, &WidgetKey::named(STRIP_MENU))
                    .copied()
            })
            .flatten()
            .map(|menu| {
                let layout = self
                    .layout
                    .layout(self.nodes[&menu].layout_id)
                    .expect(TAFFY_NODE);
                (menu, layout.location.x, layout.size.width)
            });
        let tabs = (strip && maximum_x > 0.0).then(|| {
            let menu = pinned.map_or(0.0, |(_, _, width)| width);
            strip_tabs_rect(bounds, rtl, (offset_x, maximum_x), menu, button)
        });
        for &child in children {
            // The scroll buttons sit over the edges of the part that shows
            // tabs, and only on a side with tabs hidden past it.
            if let Control::StripScroll { end } = self.nodes[&child].control {
                let hidden = if end { maximum_x - offset_x } else { offset_x };
                let menu = pinned.map_or(0.0, |(_, _, width)| width);
                let (left, right) = if rtl {
                    (bounds.x + menu, bounds.x + bounds.width)
                } else {
                    (bounds.x, bounds.x + bounds.width - menu)
                };
                // The start side is on the right in a right-to-left strip.
                let x = if end == rtl { left } else { right - button };
                let layout_x = self
                    .layout
                    .layout(self.nodes[&child].layout_id)
                    .expect(TAFFY_NODE)
                    .location
                    .x;
                let origin = Point {
                    x: x - layout_x,
                    y: origin.y,
                };
                let shown = if hidden >= 0.5 {
                    clip
                } else {
                    Rect {
                        width: 0.0,
                        height: 0.0,
                        ..bounds
                    }
                };
                self.update_bounds(child, origin, shown, parent_hidden);
                continue;
            }
            match (pinned, tabs) {
                (Some((menu, x, width)), _) if menu == child => {
                    let edge = if rtl {
                        bounds.x
                    } else {
                        bounds.x + bounds.width - width
                    };
                    let origin = Point {
                        x: edge - x,
                        y: origin.y,
                    };
                    self.update_bounds(child, origin, clip, parent_hidden);
                }
                (_, Some(tabs)) => {
                    self.update_bounds(child, origin, clip.intersect(tabs), parent_hidden);
                }
                _ => self.update_bounds(child, origin, clip, parent_hidden),
            }
        }
        if let Some(tab) = selected
            && (old_width != bounds.width || before != Some(self.nodes[&tab].layout_rect))
        {
            self.census.reveal_tabs.push(tab);
        }
    }

    /// How far a scrolling node's children reach from its own origin: the
    /// leftmost start, the rightmost end and the lowest bottom, by their
    /// laid-out boxes. Popups, popovers and a strip's scroll buttons float
    /// over the content and are left out.
    fn children_reach(&self, node: &Node) -> (f32, f32, f32) {
        node.children
            .iter()
            .map(|child| &self.nodes[child])
            .filter(|child| {
                !matches!(child.kind, Kind::Popup | Kind::Popover)
                    && !matches!(child.control, Control::StripScroll { .. })
            })
            .map(|child| laid_out(&self.layout, child))
            .fold(
                (0.0_f32, 0.0_f32, 0.0_f32),
                |(left, right, bottom), rect| {
                    (
                        left.min(rect.x),
                        right.max(rect.x + rect.width),
                        bottom.max(rect.y + rect.height),
                    )
                },
            )
    }

    /// The row a submenu's panel opens beside, when `node` is that panel.
    fn submenu_opener(&self, node: &Node) -> Option<Opener> {
        node.parent
            .filter(|_| node.kind == Kind::Popup)
            .map(|parent| &self.nodes[&parent])
            .filter(|parent| matches!(parent.control, Control::Submenu { .. }))
            .and_then(|row| {
                Some(Opener {
                    row: row.bounds,
                    padding: row.style.inset(),
                    menu: self.nodes[&row.parent?].bounds,
                    rtl: row.resolved.rtl(),
                    lap: row.px(LAP),
                })
            })
    }

    /// Where a context menu was asked for, when `node` is one: it opens at that
    /// point instead of below its owner.
    fn popup_anchor(&self, node: &Node) -> Option<Point> {
        (node.kind == Kind::Popup)
            .then(|| {
                self.overlays
                    .popup_parents
                    .iter()
                    .copied()
                    .chain(self.overlays.popup)
                    .find(|popup| Some(popup.owner) == node.parent)
                    .and_then(|popup| popup.anchor)
            })
            .flatten()
    }
}

/// Where the children of `node` have their origin: its corner, moved back by
/// how far it is scrolled.
#[inline]
fn children_origin(node: &Node) -> Point {
    Point {
        x: node.bounds.x
            + if node.resolved.rtl() {
                node.scroll.offset_x
            } else {
                -node.scroll.offset_x
            },
        y: node.bounds.y - node.scroll.offset,
    }
}

/// Works out how far a node scrolls from how far its children reach past its
/// box, and keeps its offsets inside that.
#[inline]
fn fit_scroll(
    node: &mut Node,
    scrolls_down: bool,
    scrolls_across: bool,
    (content_left, content_right, content_bottom): (f32, f32, f32),
) {
    if scrolls_down {
        node.scroll.maximum = (content_bottom + node.style.inset() - node.bounds.height).max(0.0);
        node.scroll.offset = node.scroll.offset.clamp(0.0, node.scroll.maximum);
    }
    let rtl = node.resolved.rtl();
    if scrolls_across {
        // Content overflows at the end side: past the right edge, or past
        // the left edge in a right-to-left container.
        let padding = node.style.inset();
        let overflow = if rtl {
            padding - content_left
        } else {
            content_right + padding - node.bounds.width
        };
        // A fraction of a pixel from rounding is not worth a scrollbar.
        node.scroll.maximum_x = if overflow >= 0.5 { overflow } else { 0.0 };
        node.scroll.offset_x = node.scroll.offset_x.clamp(0.0, node.scroll.maximum_x);
    }
}

/// Moves a popup or popover whose box is laid out below its owner to where it
/// opens: at its anchor, beside the submenu row that opened it, or below its
/// owner, and then inside the window, flipping above when there is no room
/// below. A popover that prefers a side goes to that side of `owner`, its
/// anchor. `origin` is where its owner's children start.
fn place_popup(
    node: &mut Node,
    anchored: Option<Point>,
    beside: Option<Opener>,
    owner: Option<Rect>,
    viewport: Rect,
    origin: Point,
) {
    if let Some(anchor) = anchored {
        node.bounds.x = if node.resolved.rtl() {
            anchor.x - node.bounds.width
        } else {
            anchor.x
        };
        node.bounds.y = anchor.y;
    }
    node.bounds.width = node.bounds.width.min(viewport.width);
    node.bounds.height = node.bounds.height.min(viewport.height);
    if let Some(opener) = beside {
        let level = (opener.row.y - node.style.inset())
            .min(viewport.height - node.bounds.height)
            .max(0.0);
        let size = Size {
            width: node.bounds.width,
            height: node.bounds.height,
        };
        let at = opener.place(size, level, viewport);
        node.bounds.x = at.x;
        node.bounds.y = at.y;
    }
    let preferred = match (&node.control, owner) {
        (Control::Popover { placement, .. }, Some(owner))
            if *placement != TooltipPlacement::Auto =>
        {
            Some((*placement, owner))
        }
        _ => None,
    };
    if let Some((placement, owner)) = preferred {
        place_beside(node, placement, owner, viewport);
    }
    node.bounds.x = node
        .bounds
        .x
        .clamp(0.0, (viewport.width - node.bounds.width).max(0.0));
    if beside.is_none()
        && preferred.is_none()
        && node.bounds.y + node.bounds.height > viewport.height
    {
        let above = anchored.map_or(origin.y, |anchor| anchor.y);
        node.bounds.y = above - node.bounds.height;
    }
    // An owner can be left outside the window, by a resize for one.
    node.bounds.y = node
        .bounds
        .y
        .clamp(0.0, (viewport.height - node.bounds.height).max(0.0));
}

/// Moves a popover, which is laid out below its anchor `owner`, to the side
/// of it that `placement` prefers, or to the opposite one when there is no
/// room. The caller keeps it inside the window.
fn place_beside(node: &mut Node, placement: TooltipPlacement, owner: Rect, viewport: Rect) {
    let margin = node.style.margin;
    let Rect {
        y: below,
        width,
        height,
        ..
    } = node.bounds;
    let above = owner.y - height - margin.bottom;
    match placement {
        TooltipPlacement::Auto => {}
        TooltipPlacement::Below => {
            if below + height > viewport.height {
                node.bounds.y = above;
            }
        }
        TooltipPlacement::Above => {
            node.bounds.y = if above >= 0.0 { above } else { below };
        }
        TooltipPlacement::Before | TooltipPlacement::After => {
            let left = owner.x - width - margin.right;
            let right = owner.x + owner.width + margin.left;
            let on_left = (placement == TooltipPlacement::Before) != node.resolved.rtl();
            let fits_left = left >= 0.0;
            let fits_right = right + width <= viewport.width;
            let to_left = if on_left { fits_left } else { !fits_right };
            node.bounds.x = if to_left { left } else { right };
            node.bounds.y = owner.y;
        }
    }
}

/// What a scrolling tab strip shows of its tabs: its box, less the panel menu
/// at the end edge and less the scroll button over each side that has tabs
/// hidden past it, so nothing of a tab is drawn under a button.
fn strip_tabs_rect(
    bounds: Rect,
    rtl: bool,
    (offset_x, maximum_x): (f32, f32),
    menu: f32,
    button: f32,
) -> Rect {
    let (start, end) = (offset_x >= 0.5, maximum_x - offset_x >= 0.5);
    // The start side is on the right in a right-to-left strip.
    let (left_button, right_button) = if rtl { (end, start) } else { (start, end) };
    let left = bounds.x + if rtl { menu } else { 0.0 } + if left_button { button } else { 0.0 };
    let right = bounds.x + bounds.width
        - if rtl { 0.0 } else { menu }
        - if right_button { button } else { 0.0 };
    Rect {
        x: left,
        width: (right - left).max(0.0),
        ..bounds
    }
}
