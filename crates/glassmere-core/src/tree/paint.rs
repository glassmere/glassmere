//! Bounds, damage and the paint chunks the scene is assembled from.

use super::rich_text::selection_boxes;
use super::*;
use crate::FocusRing;
use alloc::borrow::ToOwned;
use alloc::vec;
use alloc::vec::Vec;

/// How far a submenu's panel laps the row it opens beside.
const LAP: f32 = 2.0;
/// How many primitives the chunk of a node has room for from the start. Most
/// nodes draw fewer, the pops that close them included. A vector that starts
/// empty has room for four, and its fifth primitive moves it to a new
/// allocation.
const CHUNK_PRIMITIVES: usize = 8;

/// The row a submenu's panel opens beside, and the menu that row is in.
#[derive(Clone, Copy)]
struct Opener {
    row: Rect,
    /// The row's own padding, inside which a panel may lie.
    padding: f32,
    menu: Rect,
    rtl: bool,
}

impl Opener {
    /// Where a panel of `size` goes inside `viewport`: at the end side of the
    /// row, or at the other side when the window ends first, `level` with the
    /// row. With room at neither side it keeps inside the window over the
    /// least of the menu, and clear of the row's content, below the row or
    /// else above it, when it can.
    fn place(self, size: Size, level: f32, viewport: Rect) -> Point {
        let Self {
            row,
            padding,
            menu,
            rtl,
        } = self;
        let after = row.x + row.width - LAP;
        let before = row.x - size.width + LAP;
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
        );
        self.paint.geometry_dirty = false;
        self.paint.clips_valid = true;
        self.pending |= Dirty::ACCESSIBILITY;
    }

    pub(super) fn update_bounds(&mut self, id: NodeId, origin: Point, clip: Rect) {
        #[cfg(test)]
        if self.paint.reference_walk {
            return self.update_bounds_reference(id, origin, clip);
        }
        let node = &self.nodes[&id];
        let hidden =
            node.style.hidden || node.parent.is_some_and(|parent| self.nodes[&parent].hidden);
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
        // The window a popup or popover keeps inside of. It is read when the
        // node is reached, after the walk has updated the root.
        let viewport = if matches!(node.kind, Kind::Popup | Kind::Popover) {
            self.nodes[&self.root].bounds
        } else {
            Rect::default()
        };
        // How far the children reach past the node's own box, per side.
        let (content_left, content_right, content_bottom) = if scrolls_down || scrolls_across {
            self.children_reach(node)
        } else {
            (0.0, 0.0, 0.0)
        };
        let beside = self.submenu_opener(node);
        let anchored = self.popup_anchor(node);
        let node = live_mut(&mut self.nodes, id);
        let layout = self.layout.layout(node.layout_id).expect(TAFFY_NODE);
        node.bounds = Rect {
            x: origin.x + layout.location.x,
            y: origin.y + layout.location.y,
            width: layout.size.width,
            height: layout.size.height,
        };
        let layout_rect = Rect {
            x: layout.location.x,
            y: layout.location.y,
            width: layout.size.width,
            height: layout.size.height,
        };
        let old_layout_rect = core::mem::replace(&mut node.layout_rect, layout_rect);
        let clip = if matches!(node.kind, Kind::Popup | Kind::Popover) {
            place_popup(node, anchored, beside, viewport, origin);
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
        let rtl = node.resolved.rtl();
        let origin = Point {
            x: node.bounds.x
                + if rtl {
                    node.scroll.offset_x
                } else {
                    -node.scroll.offset_x
                },
            y: node.bounds.y - node.scroll.offset,
        };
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
        if moved {
            self.diagnostic.bounds_changed = true;
        }
        if changed {
            // Where its shadow fell before is repainted too.
            let reach = self
                .shadow_of(&self.nodes[&id])
                .map_or(0.0, |shadow| shadow_reach(&shadow));
            self.add_damage(grown(old_clip, reach));
            self.invalidate_paint(id);
        }
        self.note_layout_change(id, old_layout_rect, layout_rect);
        self.place_children(id, &children, origin, clip);
        self.give_ids(children);
    }

    /// Places the children of node `id`, which is placed. `origin` is where their
    /// own origin is, and `clip` the clip they are cut by. A tab strip that
    /// scrolls has its menu and scroll buttons placed too.
    #[inline]
    fn place_children(&mut self, id: NodeId, children: &[NodeId], origin: Point, clip: Rect) {
        let node = &self.nodes[&id];
        let bounds = node.bounds;
        let rtl = node.resolved.rtl();
        // A tab strip that scrolls keeps its panel menu at the end edge, and
        // the tabs stop where the menu starts.
        let (offset_x, maximum_x) = (node.scroll.offset_x, node.scroll.maximum_x);
        let strip = node.kind == Kind::TabList;
        let pinned = (node.kind == Kind::TabList && node.scroll.maximum_x > 0.0)
            .then(|| {
                node.children_by_key
                    .get(&WidgetKey::named(STRIP_MENU))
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
            strip_tabs_rect(bounds, rtl, offset_x, maximum_x, menu)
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
                let x = if end == rtl {
                    left
                } else {
                    right - STRIP_BUTTON
                };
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
                self.update_bounds(child, origin, shown);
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
                    self.update_bounds(child, origin, clip);
                }
                (_, Some(tabs)) => self.update_bounds(child, origin, clip.intersect(tabs)),
                _ => self.update_bounds(child, origin, clip),
            }
        }
    }

    /// An overlay painted into the scene rather than declared as a node:
    /// its rectangle is damaged now and again on the frame it goes.
    pub(super) fn painted_overlay(&mut self, rect: Rect) {
        self.add_damage(rect);
        self.paint.painted_overlays.push(rect);
    }

    /// The drop shadow a node casts: its style's, or, for a drop-down list,
    /// a menu or a popover that sets none, the theme's popup shadow.
    pub(super) fn shadow_of(&self, node: &Node) -> Option<crate::Shadow> {
        node.style.shadow.as_deref().copied().or_else(|| {
            matches!(node.kind, Kind::Popup | Kind::Popover)
                .then(|| self.config.theme.popup_shadow())
        })
    }

    /// What repainting `node` can change: its clip, and as far past it as
    /// its shadow reaches.
    pub(super) fn painted_area(&self, node: &Node) -> Rect {
        match self.shadow_of(node) {
            Some(shadow) => grown(node.clip, shadow_reach(&shadow)),
            None => node.clip,
        }
    }

    /// Records `rect` as changed.
    pub(super) fn add_damage(&mut self, rect: Rect) {
        glassmere_scene::add_damage(&mut self.paint.pending_damage, rect);
    }

    /// Damages everything the last scene covered.
    pub(super) fn damage_scene(&mut self) {
        self.add_damage(Rect {
            x: 0.0,
            y: 0.0,
            width: self.paint.scene.size.width,
            height: self.paint.scene.size.height,
        });
    }

    pub(super) fn invalidate_paint(&mut self, id: NodeId) {
        let Some(node) = self.nodes.get(&id) else {
            return;
        };
        self.add_damage(self.painted_area(node));
        let mut next = Some(id);
        while let Some(id) = next {
            let node = live_mut(&mut self.nodes, id);
            next = node.parent;
            match node.paint_cache.take() {
                Some(chunk) => {
                    self.paint.spare_chunks.insert(id, chunk);
                }
                None => break,
            }
        }
        self.pending |= Dirty::PAINT;
    }

    /// Background, text color and radius for the node's current interaction
    /// state: theme defaults for the widget kind, then the style's overrides.
    pub(super) fn appearance(&self, id: NodeId, node: &Node) -> crate::animation::Shown {
        let theme = &self.config.theme;
        // A menu is held down while its dropdown is open.
        let pressed = self.pressed(id)
            || (node.kind == Kind::MenuButton
                && self.overlays.popup.is_some_and(|popup| popup.owner == id));
        let hovered = self.pointer.hovered == Some(id);
        let focused = self.focus.current == Some(id);
        let mut background = node
            .style
            .background
            .or(self.default_background(node, hovered, pressed));
        let mut foreground = node.resolved.foreground;
        let mut radius = node.style.radius;
        // A drop-down list or menu is rounded unless its style says.
        if node.kind == Kind::Popup && radius == 0.0 {
            radius = 6.0;
        }
        let mut opacity = node.style.opacity;
        let mut transform = node.style.transform;
        if node.kind == Kind::Button {
            if !node.enabled {
                background = Some(theme.control_disabled);
            } else if pressed || hovered {
                // An opaque background of the style's own is shaded rather
                // than replaced: the text colour was chosen to be read on it.
                background = Some(match node.style.background.filter(|own| own.3 == u8::MAX) {
                    Some(own) => shade(own, foreground, if pressed { 0.3 } else { 0.15 }),
                    None if pressed => theme.control_pressed,
                    None => theme.control_hover,
                });
            }
        }
        if node.kind == Kind::Link && node.style.foreground.is_none() && node.enabled {
            foreground = theme.accent;
        }
        if node.kind == Kind::Disclosure && node.enabled && node.style.background.is_none() {
            if pressed {
                background = Some(theme.control_pressed);
            } else if hovered {
                background = Some(theme.control_hover);
            }
        }
        // A date picker with no value dims its placeholder here and not in its
        // style, which the calendar in its popup would inherit.
        if matches!(&node.control, Control::Widget(widget) if widget.shows_placeholder())
            && node.style.foreground.is_none()
        {
            foreground = theme.text_muted;
        }
        // Muted ink is too faint on the fill under the pointer.
        if node.kind == Kind::Button && (hovered || pressed) && foreground == theme.text_muted {
            foreground = theme.text;
        }
        if !node.enabled {
            foreground = theme.text_disabled;
        }
        if let Some(states) = &node.style.states {
            let mut apply = |paint: &Paint| {
                if let Some(color) = paint.background {
                    background = Some(color);
                }
                if let Some(color) = paint.foreground {
                    foreground = color;
                }
                if let Some(value) = paint.radius {
                    radius = value;
                }
                if let Some(value) = paint.opacity {
                    opacity = value;
                }
                if let Some(value) = paint.transform {
                    transform = value;
                }
            };
            if focused {
                apply(&states.focused);
            }
            if hovered && node.enabled {
                apply(&states.hover);
            }
            if pressed && node.enabled {
                apply(&states.pressed);
            }
            if !node.enabled {
                apply(&states.disabled);
            }
        }
        crate::animation::Shown {
            background,
            foreground,
            radius,
            opacity,
            transform,
            knob: match &node.control {
                Control::Widget(widget) => widget.knob(),
                _ => 0.0,
            },
        }
    }

    /// The theme's background for the kind of widget `node` is, in the state it
    /// is in.
    fn default_background(&self, node: &Node, hovered: bool, pressed: bool) -> Option<Color> {
        let theme = &self.config.theme;
        match node.kind {
            Kind::Button
            | Kind::TextInput
            | Kind::TextArea
            | Kind::RichEditor
            | Kind::ComboBox
            | Kind::MenuButton => Some(theme.control),
            Kind::Popup | Kind::Popover => Some(theme.popup),
            // A disabled bar is filled in `text_disabled`, which is lighter
            // than the light theme's `track`.
            Kind::Progress => Some(if node.enabled {
                theme.track
            } else {
                theme.control
            }),
            Kind::Divider | Kind::DockHandle => Some(if hovered || pressed {
                theme.accent
            } else {
                theme.track
            }),
            Kind::Dialog => {
                matches!(node.control, Control::Dialog { modal: true, .. }).then_some(theme.scrim)
            }
            _ => None,
        }
    }

    pub(super) fn paint(&mut self, id: NodeId) -> Rc<PaintChunk> {
        if let Some(chunk) = &self.nodes[&id].paint_cache {
            self.stats.paint_cache_hits += 1;
            return chunk.clone();
        }
        self.stats.paint_nodes += 1;
        live_mut(&mut self.nodes, id).painted_frame = self.frame;
        // What the chunk of this node was before its paint was invalidated.
        // The new chunk is written over it when nothing else holds it, which
        // saves the allocations of the chunk, its primitives and its text.
        let mut spare = self.paint.spare_chunks.remove(&id);
        // A child of a tab strip is drawn only where the strip shows tabs,
        // which stops short of a pinned panel menu.
        let node = &self.nodes[&id];
        let strip_clip = node
            .parent
            .filter(|parent| self.nodes[parent].kind == Kind::TabList)
            .map(|_| node.clip)
            .filter(|clip| *clip != node.bounds);
        let culled = self.clipped_away(node);
        if culled
            || node.hidden
            || strip_clip.is_some_and(|clip| clip.width <= 0.0 || clip.height <= 0.0)
        {
            let chunk = PaintChunk::new(Vec::new(), 0, Vec::new()).put_in(spare);
            live_mut(&mut self.nodes, id).paint_cache = Some(chunk.clone());
            return chunk;
        }
        let target = self.appearance(id, &self.nodes[&id]);
        let animation_state::Displayed { shown, layer } = self.displayed(id, target);
        self.keep_busy(id);
        let frame = self.image_frame(id);
        let crate::animation::Shown { radius, .. } = shown;
        if layer.is_some() {
            let bounds = self.nodes[&id].bounds;
            self.diagnose_layer(id, bounds);
        }
        let (mut primitives, text) = match spare.as_mut().and_then(Rc::get_mut) {
            Some(old) => old.take_room(),
            None => {
                // Another chunk holds it too, so it is left as it is.
                spare = None;
                (Vec::new(), None)
            }
        };
        // The room the chunk had is kept, and this is the least a node has.
        primitives.reserve_exact(CHUNK_PRIMITIVES);
        let mut scene = Scene {
            primitives,
            ..Scene::default()
        };
        if let Some(clip) = strip_clip {
            scene.primitives.push(Primitive::PushClip(clip));
        }
        self.paint_own(id, shown, layer, frame, text, &mut scene);
        let node = &self.nodes[&id];
        let children = node
            .children
            .iter()
            .copied()
            .filter(|child| !matches!(self.nodes[child].kind, Kind::Popup | Kind::Popover))
            .collect::<Vec<_>>();
        let split = close_clip_for_children(node, &mut scene);
        // A range slider's thumb rings itself: its box is the whole slider.
        let focused = self.ring_shown(id) && node.range_thumb().is_none();
        self.paint_scrollbars(id, &mut scene);
        self.paint_strip_edges(id, &mut scene);
        // A form field's control is outlined while its value is invalid,
        // and the focus ring takes its place while it shows.
        if !self.ring_shown(id)
            && node
                .field
                .as_ref()
                .is_some_and(|field| field.error.is_some())
        {
            stroke_inside(
                node.bounds,
                radius,
                1.5,
                self.config.theme.danger,
                0.0,
                &mut scene,
            );
        }
        // After the node and its children, so that neither hides it; what a
        // calendar marks its days with stays on top.
        if focused {
            self.paint_focus_ring(node, radius, &mut scene);
        }
        self.paint_widget_over(id, shown, &mut scene);
        scene.primitives.push(Primitive::PopClip);
        if layer.is_some() {
            scene.primitives.push(Primitive::PopLayer);
        }
        if strip_clip.is_some() {
            scene.primitives.push(Primitive::PopClip);
        }
        let mut children = children;
        if self.census.z_count > 0 {
            // Stable: siblings that tie keep the order they were declared in.
            children.sort_by_key(|child| self.nodes[child].style.z_index);
        }
        let children = children
            .into_iter()
            .map(|child| self.paint(child))
            .collect();
        // A node that drew a great many primitives once does not keep the
        // room for them.
        let room = scene.primitives.len().max(CHUNK_PRIMITIVES);
        if scene.primitives.capacity() > room.saturating_mul(4) {
            scene.primitives.shrink_to(room);
        }
        let chunk = PaintChunk::new(scene.primitives, split, children).put_in(spare);
        live_mut(&mut self.nodes, id).paint_cache = Some(chunk.clone());
        chunk
    }

    /// Nothing of a node shows where its clip is empty, and every node
    /// clips its children to its own box, so nothing of what is inside it
    /// does either: a row scrolled out of a long list is not painted. What
    /// can draw outside its clip is kept: a popup, which is clipped to the
    /// window, a node that is animating or has a transform, which can move
    /// into view, and a shadow, which reaches past its box.
    fn clipped_away(&self, node: &Node) -> bool {
        (node.clip.width <= 0.0 || node.clip.height <= 0.0)
            // Clipped away by an ancestor, not empty of its own accord.
            && node.bounds.width > 0.0
            && node.bounds.height > 0.0
            && !matches!(node.kind, Kind::Popup | Kind::Popover)
            && node.anim.is_none()
            && node.style.transform == crate::animation::Transform::IDENTITY
            && self.shadow_of(node).is_none()
            && node.style.opacity >= 1.0
            // What is inside an unclipped node can hang over its box into view.
            && !node.unclipped()
    }

    /// What a node draws in its own box, before its children: its layer, shadow,
    /// fill, content and what its control adds to them.
    fn paint_own(
        &self,
        id: NodeId,
        shown: crate::animation::Shown,
        layer: Option<(f32, glassmere_scene::Affine)>,
        frame: Option<glassmere_scene::Image>,
        mut text: Option<String>,
        scene: &mut Scene,
    ) {
        let crate::animation::Shown {
            background,
            foreground,
            radius,
            ..
        } = shown;
        let node = &self.nodes[&id];
        if let Some((opacity, transform)) = layer {
            // What an unclipped node draws past its box belongs to the layer
            // too, and how far that reaches is not known here, so the layer
            // is as big as the window; the clips above cut it as usual.
            let bounds = if node.unclipped() {
                self.nodes[&self.root].bounds
            } else {
                node.bounds
            };
            scene.primitives.push(Primitive::PushLayer {
                bounds,
                opacity,
                transform,
            });
        }
        // A shadow is behind the node, so it is drawn before the clip that
        // bounds the node's own painting.
        paint_shadow(node, self.shadow_of(node).as_ref(), radius, false, scene);
        scene.primitives.push(Primitive::PushClip(node.bounds));
        self.paint_fill(node, background, radius, scene);
        self.paint_background_image(node, scene, foreground, radius);
        if node.kind == Kind::RichText {
            self.paint_rich_text(id, scene, foreground);
        } else if node.kind == Kind::Image {
            self.paint_image(id, scene, foreground, radius, frame);
        } else if node.kind == Kind::Choice
            && !node.enabled
            && node.text == crate::platform::SEPARATOR
        {
            // A rule from edge to edge of the menu, whatever its width.
            let inner = node.content_box();
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    y: node.bounds.y + (node.bounds.height - 1.0) / 2.0,
                    height: 1.0,
                    ..inner
                },
                color: self.config.theme.track,
                radius: 0.0,
            });
        } else if !node.text.is_empty() {
            self.paint_selection(id, node, scene);
            self.paint_text(node, foreground, text.take(), scene);
        }
        let fill = background.filter(|fill| fill.3 > 0);
        self.paint_hint(node, fill.map(|_| foreground), scene);
        self.paint_lead(node, foreground, scene);
        paint_shadow(node, node.style.shadow.as_deref(), radius, true, scene);
        if let Some(widget) = &node.custom {
            let offset = Point {
                x: node.bounds.x,
                y: node.bounds.y,
            };
            // Room for the pops that close the node, which are pushed after
            // these. Extending alone makes the vector just big enough for
            // these, and the first pop would move all of them to one twice as
            // big.
            let pops = 1 + usize::from(layer.is_some());
            let hole = widget
                .hole
                .filter(|_| node.bounds.width > 0.0 && node.bounds.height > 0.0);
            let room = widget.primitives.len() + usize::from(hole.is_some()) + pops;
            scene.primitives.reserve_exact(room);
            scene.primitives.extend(
                widget
                    .primitives
                    .iter()
                    .map(|primitive| primitive.translated(offset)),
            );
            if let Some(id) = hole {
                scene.primitives.push(Primitive::Custom {
                    rect: node.bounds,
                    id,
                });
            }
        }
        self.paint_control(id, shown, scene);
    }

    /// The node's flat colour and gradient, with the border over them.
    fn paint_fill(&self, node: &Node, background: Option<Color>, radius: f32, scene: &mut Scene) {
        if let Some(background) = background
            && background.3 > 0
        {
            scene.primitives.push(Primitive::Quad {
                rect: node.bounds,
                color: background,
                radius,
            });
        }
        // A ramp fills the node over whatever flat colour it has.
        if let Some(gradient) = &node.style.gradient
            && gradient.stops.len() >= 2
        {
            scene.primitives.push(Primitive::Gradient {
                rect: node.bounds,
                radius,
                from: Point {
                    x: gradient.from.0,
                    y: gradient.from.1,
                },
                to: Point {
                    x: gradient.to.0,
                    y: gradient.to.1,
                },
                stops: gradient.stops.clone(),
                radial: gradient.radial,
            });
        }
        if node.style.border_sides.is_some() && node.kind.holds_nodes() {
            self.paint_border_sides(node, scene);
        } else if node.style.border > 0.0 {
            self.paint_border(node, radius, scene);
        } else if matches!(node.kind, Kind::Popup | Kind::Popover)
            && node.style.border_color.is_none()
        {
            // Drawn over the edge of the padding, so it takes no room.
            stroke_inside(
                node.bounds,
                radius,
                1.0,
                self.config.theme.popup_border,
                0.0,
                scene,
            );
        } else if self.config.high_contrast
            && node.style.border_color.is_none()
            && matches!(
                node.kind,
                Kind::Button
                    | Kind::TextInput
                    | Kind::TextArea
                    | Kind::RichEditor
                    | Kind::ComboBox
                    | Kind::MenuButton
            )
        {
            // Over the edge of the padding, as a popup's: a control with no
            // border of its own is set apart from the window by its edge.
            stroke_inside(
                node.bounds,
                radius,
                2.0,
                self.config.theme.track,
                0.0,
                scene,
            );
        }
    }

    /// Whether the focus ring of `id` is drawn: it has focus, did not get
    /// it from a press on the title bar, and the last input was the
    /// keyboard or the widget takes typed text, which shows focus whatever
    /// moved it there.
    pub(super) fn ring_shown(&self, id: NodeId) -> bool {
        self.focus.current == Some(id)
            && self.focus.quiet != Some(id)
            && (self.focus.keyboard_modality || self.accepts_text())
    }

    /// The node's focus ring: a stroke along its rounded edge, inside its
    /// box and inside its border, over whatever the node shows.
    fn paint_focus_ring(&self, node: &Node, radius: f32, scene: &mut Scene) {
        let ring = node.style.focus_ring.unwrap_or(FocusRing::new(2.0));
        let color = ring.color.unwrap_or(self.config.theme.focus);
        let inset = ring.inset.max(0.0) + node.style.border.max(0.0);
        stroke_inside(node.bounds, radius, ring.width, color, inset, scene);
        // A custom widget may have painted the ring's own colour under it: a
        // line in the window's colour sets the two apart.
        if node.custom.is_some() && ring.width > 0.0 {
            let inside = inset + ring.width;
            let window = self.config.theme.window;
            stroke_inside(node.bounds, radius, 1.0, window, inside, scene);
        }
    }

    /// The node's border: a stroke along its rounded edge, inside its box.
    fn paint_border(&self, node: &Node, radius: f32, scene: &mut Scene) {
        let color = node.style.border_color.unwrap_or(self.config.theme.track);
        stroke_inside(node.bounds, radius, node.style.border, color, 0.0, scene);
    }

    /// The border of a node that holds nodes, each side as wide as it says,
    /// drawn straight along the inside of the box.
    fn paint_border_sides(&self, node: &Node, scene: &mut Scene) {
        let Some(sides) = node.style.border_sides else {
            return;
        };
        let color = node.style.border_color.unwrap_or(self.config.theme.track);
        let Rect {
            x,
            y,
            width,
            height,
        } = node.bounds;
        let (top, bottom) = (sides.top.max(0.0), sides.bottom.max(0.0));
        let (left, right) = (sides.left.max(0.0), sides.right.max(0.0));
        let middle = (height - top - bottom).max(0.0);
        for rect in [
            Rect {
                x,
                y,
                width,
                height: top.min(height),
            },
            Rect {
                x,
                y: y + height - bottom.min(height),
                width,
                height: bottom.min(height),
            },
            Rect {
                x,
                y: y + top,
                width: left.min(width),
                height: middle,
            },
            Rect {
                x: x + width - right.min(width),
                y: y + top,
                width: right.min(width),
                height: middle,
            },
        ] {
            if rect.width > 0.0 && rect.height > 0.0 {
                scene.primitives.push(Primitive::Quad {
                    rect,
                    color,
                    radius: 0.0,
                });
            }
        }
    }

    /// The node's own text, placed in its box.
    /// What is selected of a label's text, behind the text.
    fn paint_selection(&self, id: NodeId, node: &Node, scene: &mut Scene) {
        let Some(editor) = node.editor.as_ref().filter(|_| node.read_only()) else {
            return;
        };
        let text = self.text_place(node).0;
        let color = if self.focus.current == Some(id) {
            self.config.theme.highlight
        } else {
            self.config.theme.selection_inactive
        };
        for rect in selection_boxes(&editor.geometry, editor.selection.range()) {
            scene.primitives.push(Primitive::Quad {
                rect: rect.translated(Point {
                    x: text.x,
                    y: text.y,
                }),
                color,
                radius: 0.0,
            });
        }
    }

    /// Where the text of a node is drawn, how big the layout measured it
    /// (for the leaves that were) and how wide it is.
    pub(super) fn text_place(&self, node: &Node) -> (Rect, Option<Size>, f32) {
        let mut rect = node.content_box();
        // Where the text sits in a box wider or taller than it is. A
        // wrapped block is aligned line by line by the shaper; this
        // places the block itself, which is what centres a glyph in a
        // caption button.
        //
        // Text leaves were measured for layout; other labelled controls
        // (sliders) are measured while controls are prepared.
        let measured = node
            .kind
            .text_leaf()
            .then(|| self.layout.get_node_context(node.layout_id))
            .flatten()
            .map(|measured| measured.size);
        // What the control draws before its text takes the start edge.
        let indicator = node.kind.indicator_width();
        // And the room a menu keeps for icons and check marks.
        let lead = node.lead();
        rect.width = (rect.width - indicator - lead).max(0.0);
        if !node.resolved.rtl() {
            rect.x += indicator + lead;
        }
        let width = measured.map_or(node.label_width, |size| size.width - indicator - lead);
        if width > 0.0 && node.style.wrap == TextWrap::None {
            let spare = (rect.width - width).max(0.0);
            let rtl = node.resolved.rtl();
            rect.x += match node.resolved.align {
                // `text_align` is where the line sits when it is set; it
                // follows the reading direction, as the lines of a
                // wrapped block do.
                TextAlign::Center => spare / 2.0,
                TextAlign::End if rtl => 0.0,
                TextAlign::End => spare,
                TextAlign::Justify if rtl => spare,
                TextAlign::Justify => 0.0,
                TextAlign::Start => match node.style.justify_content {
                    crate::Justify::Center => spare / 2.0,
                    crate::Justify::End => spare,
                    // Right-to-left text without an opinion goes to the end.
                    _ if rtl => spare,
                    _ => 0.0,
                },
            };
        }
        if let Some(size) = measured.filter(|size| size.height > rect.height)
            && node.style.wrap == TextWrap::None
        {
            // A line taller than the room its padding leaves takes the
            // padding, as far as the box goes, rather than lose its
            // descenders: a cell of a dense grid is such a box.
            let height = size.height.min(node.bounds.height);
            let top = rect.y - (height - rect.height) / 2.0;
            rect.y = within_box(top, node.bounds.y, node.bounds.height, height);
            rect.height = height;
        }
        if let Some(size) = measured.filter(|size| size.height > 0.0) {
            let spare = (rect.height - size.height).max(0.0);
            rect.y += match node.style.align_items {
                crate::Align::Center => spare / 2.0,
                crate::Align::End => spare,
                _ => 0.0,
            };
        }
        (rect, measured, width)
    }

    /// The text goes in `spare`, a buffer from the chunk this one replaces,
    /// when there is one.
    fn paint_text(&self, node: &Node, foreground: Color, spare: Option<String>, scene: &mut Scene) {
        let (rect, measured, width) = self.text_place(node);
        let decoration = if node.kind == Kind::Link {
            crate::TextDecoration::Underline
        } else {
            node.style.text_decoration
        };
        if decoration != crate::TextDecoration::None
            && node.style.wrap == TextWrap::None
            && let Some(size) = measured.filter(|size| size.width > 0.0)
        {
            // Under the text, as a rich text link's rule is under its run, or
            // through the middle of it.
            let y = match decoration {
                crate::TextDecoration::LineThrough => rect.y + size.height / 2.0 - 0.5,
                _ => rect.y + size.height - 3.0,
            };
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: rect.x,
                    y,
                    width: width.min(rect.width),
                    height: 1.0,
                },
                color: foreground,
                radius: 0.0,
            });
        }
        if let Some((start, end)) = self.suggestion_match(node) {
            // The part of a suggestion that was typed stands out.
            let span = |text: &str, weight| glassmere_scene::TextSpan {
                text: text.to_owned(),
                color: None,
                weight,
                italic: None,
                family: None,
            };
            scene.primitives.push(Primitive::RichText {
                rect,
                spans: vec![
                    span(&node.text[..start], None),
                    span(&node.text[start..end], Some(700)),
                    span(&node.text[end..], None),
                ],
                style: node.text_style(),
                color: foreground,
            });
        } else if node.text_style()
            == (TextStyle {
                font_size: node.resolved.font_size,
                ..TextStyle::default()
            })
        {
            let mut text = spare.unwrap_or_default();
            refill(&mut text, node.shown_text());
            scene.primitives.push(Primitive::Text {
                rect,
                text,
                font_size: node.resolved.font_size,
                color: foreground,
            });
        } else {
            let mut text = spare.unwrap_or_default();
            refill(&mut text, node.shown_text());
            scene.primitives.push(Primitive::StyledText {
                rect,
                text,
                style: node.text_style(),
                color: foreground,
            });
        }
    }

    /// A menu item's check mark or icon, or a tab's icon, in the room at the
    /// start that `Node::lead` keeps.
    fn paint_lead(&self, node: &Node, foreground: Color, scene: &mut Scene) {
        let (icon, checked) = match &node.control {
            Control::Choice { icon, checked, .. } => (icon.as_ref(), *checked),
            Control::Command { icon, .. } => (icon.as_ref(), None),
            Control::Widget(widget) => (widget.icon(), None),
            _ => return,
        };
        if node.lead() <= 0.0 {
            return;
        }
        let side = crate::ui::ICON;
        let content = node.content_box();
        let rect = Rect {
            x: if node.resolved.rtl() {
                content.x + content.width - side
            } else {
                content.x
            },
            y: content.y + (content.height - side) / 2.0,
            width: side,
            height: side,
        };
        if checked == Some(true) {
            let point = |dx: f32, dy: f32| glassmere_scene::Point {
                x: rect.x + side * dx,
                y: rect.y + side * dy,
            };
            let mut path = glassmere_scene::Path::new();
            path.move_to(point(0.18, 0.52))
                .line_to(point(0.40, 0.74))
                .line_to(point(0.84, 0.28));
            scene.primitives.push(Primitive::Path {
                path,
                fill: None,
                stroke: Some(glassmere_scene::Stroke {
                    width: 2.0,
                    color: foreground,
                    ..glassmere_scene::Stroke::default()
                }),
            });
        } else if let Some(icon) = icon
            && let Some((rect, source)) = crate::ImageFit::Contain.place(icon.image().size(), rect)
        {
            scene.primitives.push(Primitive::Image {
                rect,
                image: icon.image().clone(),
                source,
                tint: match icon.tint_mode() {
                    crate::ImageTint::Foreground => Some(foreground),
                    crate::ImageTint::Color(color) => Some(color),
                    _ => None,
                },
                radius: 0.0,
            });
        }
    }

    /// A menu item's shortcut, along the edge the text ends at. `on_fill` is
    /// the item's text colour when it has a fill, such as the highlight, on
    /// which muted ink is too faint.
    fn paint_hint(&self, node: &Node, on_fill: Option<Color>, scene: &mut Scene) {
        if let Control::Choice { hint, .. } | Control::Submenu { hint, .. } | Control::Hint(hint) =
            &node.control
            && !hint.is_empty()
            && node.hint_width > 0.0
        {
            let padding = node.style.inset();
            let inner = (node.bounds.width - 2.0 * padding).max(0.0);
            let offset = if node.resolved.rtl() {
                0.0
            } else {
                (inner - node.hint_width).max(0.0)
            };
            scene.primitives.push(Primitive::StyledText {
                rect: Rect {
                    x: node.bounds.x + padding + offset,
                    y: node.bounds.y + padding,
                    width: node.hint_width,
                    height: (node.bounds.height - 2.0 * padding).max(0.0),
                },
                text: hint.clone(),
                style: node.text_style(),
                color: if node.enabled {
                    on_fill.unwrap_or(self.config.theme.text_muted)
                } else {
                    self.config.theme.text_disabled
                },
            });
        }
    }

    /// Thumbs for the axes a node scrolls on.
    fn paint_scrollbars(&self, id: NodeId, scene: &mut Scene) {
        let width = self.bar_width(id);
        for bar in self.bars(id, width).into_iter().flatten() {
            scene.primitives.push(Primitive::Quad {
                rect: bar.thumb,
                color: self.config.theme.scrollbar,
                radius: width / 2.0,
            });
        }
    }

    /// A shade over each edge of a tab strip that has tabs hidden past it,
    /// beside the button that scrolls there.
    fn paint_strip_edges(&self, id: NodeId, scene: &mut Scene) {
        let node = &self.nodes[&id];
        if node.kind != Kind::TabList {
            return;
        }
        let (left, right) = self.strip_area(id);
        let rtl = node.resolved.rtl();
        let shade = self.config.theme.scrim;
        let scroll = node.scroll;
        // The start side is on the right in a right-to-left strip.
        for (hidden, at_left) in [
            (scroll.offset_x, !rtl),
            (scroll.maximum_x - scroll.offset_x, rtl),
        ] {
            if hidden < 0.5 {
                continue;
            }
            let (x, from, to) = if at_left {
                (left + STRIP_BUTTON, shade, Color::TRANSPARENT)
            } else {
                (
                    right - STRIP_BUTTON - STRIP_SHADE,
                    Color::TRANSPARENT,
                    shade,
                )
            };
            scene.primitives.push(Primitive::Gradient {
                rect: Rect {
                    x,
                    y: node.bounds.y,
                    width: STRIP_SHADE,
                    height: node.bounds.height,
                },
                radius: 0.0,
                from: Point { x: 0.0, y: 0.0 },
                to: Point { x: 1.0, y: 0.0 },
                stops: vec![
                    glassmere_scene::GradientStop {
                        at: 0.0,
                        color: from,
                    },
                    glassmere_scene::GradientStop { at: 1.0, color: to },
                ],
                radial: false,
            });
        }
    }

    pub(super) fn order(&self, id: NodeId, result: &mut Vec<NodeId>) {
        result.push(id);
        for child in &self.nodes[&id].children {
            self.order(*child, result);
        }
    }

    /// Whether a search for nodes whose clip holds a point may skip the
    /// subtrees it can tell hold none. Popups and popovers start their clip
    /// again from the window, so with one in the tree a clip says nothing
    /// about what lies under it. Nor does it between a change of the
    /// links and the next `refresh_bounds`, which a frame that unwinds in
    /// between leaves open.
    pub(super) fn can_prune_at(&self) -> bool {
        self.paint.clips_valid
            && self.census.popover_count == 0
            && self.census.popup_count == 0
            && !self.paint.has_unclipped
    }

    /// What `order` followed by a search from the back returns: the last
    /// node of the subtree at `id`, in the order `order` lists them, whose
    /// clip holds `at` and that `wanted` accepts. Children are tried last to
    /// first, then the node.
    ///
    /// With `prune`, a subtree is left out when its root's clip is empty or
    /// starts past `at` on the left or at the top: no clip under it can hold
    /// `at` either, as a child's clip is its parent's cut down to its own
    /// box. The far edges are not tested, as a baseline shift can put a
    /// child below its parent's clip.
    pub(super) fn last_at(
        &self,
        id: NodeId,
        at: Point,
        prune: bool,
        wanted: &mut impl FnMut(NodeId, &Node) -> bool,
    ) -> Option<NodeId> {
        let node = &self.nodes[&id];
        let clip = node.clip;
        if prune && (clip.width == 0.0 || clip.height == 0.0 || at.x < clip.x || at.y < clip.y) {
            return None;
        }
        if self.census.z_count > 0 {
            let mut stacked = node.children.clone();
            stacked.sort_by_key(|child| self.nodes[child].style.z_index);
            for child in stacked.iter().rev() {
                if let Some(found) = self.last_at(*child, at, prune, wanted) {
                    return Some(found);
                }
            }
        } else {
            for child in node.children.iter().rev() {
                if let Some(found) = self.last_at(*child, at, prune, wanted) {
                    return Some(found);
                }
            }
        }
        (clip.contains(at) && wanted(id, node)).then_some(id)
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

/// `color` taken `amount` of the way to white or black, whichever leads away
/// from the lightness of `text` on it. A colour already about there is taken
/// the other way, or the change would not be seen.
fn shade(color: Color, text: Color, amount: f32) -> Color {
    let luma =
        |c: Color| 0.2126 * f32::from(c.0) + 0.7152 * f32::from(c.1) + 0.0722 * f32::from(c.2);
    let mut to = if luma(text) < luma(color) { 255 } else { 0 };
    if (f32::from(to) - luma(color)).abs() < 40.0 {
        to = 255 - to;
    }
    crate::animation::lerp_color(color, Color(to, to, to, color.3), amount)
}

/// The top of a line `height` tall, moved to `top` as far as a box from `y`,
/// `extent` tall, allows. A line as tall as the box is placed at its top.
///
/// This is not `f32::clamp`: that panics when its lower bound is above its
/// upper one, and `y + extent - height` can round to one step below `y` when
/// `height` equals `extent`. Here the lower bound wins.
fn within_box(top: f32, y: f32, extent: f32, height: f32) -> f32 {
    let highest = y + extent - height;
    top.min(highest).max(y)
}

/// Closes the clip of an unclipped node, and clips what a scrolling node scrolls
/// inside its border, so that the children are cut as they should be. Returns
/// where what is drawn after the children starts.
fn close_clip_for_children(node: &Node, scene: &mut Scene) -> usize {
    // Everything from here on is drawn after the children. It is only
    // ever pushed, never read, moved or removed, so the length now is
    // where it starts.
    // An unclipped node closes its clip here, so that the children are not
    // cut by it, and opens it again for what is drawn after them.
    let unclipped = node.unclipped();
    if unclipped {
        scene.primitives.push(Primitive::PopClip);
    }
    // What a scrolling node scrolls is cut at the inside of its border,
    // as CSS cuts overflow at the padding box, so that it does not slide
    // over the border.
    let inside_border = (!unclipped && (node.scroll.maximum > 0.0 || node.scroll.maximum_x > 0.0))
        .then(|| node.border_edges())
        .filter(|edges| edges.top + edges.right + edges.bottom + edges.left > 0.0);
    if let Some(edges) = inside_border {
        let bounds = node.bounds;
        scene.primitives.push(Primitive::PushClip(Rect {
            x: bounds.x + edges.left,
            y: bounds.y + edges.top,
            width: (bounds.width - edges.left - edges.right).max(0.0),
            height: (bounds.height - edges.top - edges.bottom).max(0.0),
        }));
    }
    let split = scene.primitives.len();
    if inside_border.is_some() {
        scene.primitives.push(Primitive::PopClip);
    }
    if unclipped {
        scene.primitives.push(Primitive::PushClip(node.bounds));
    }
    split
}

/// A stroke `width` thick along the rounded edge of `bounds`, `inset` in from
/// it and inside it. Square corners are drawn as four bars, which land exactly
/// on pixels; round ones as a stroked path.
fn stroke_inside(
    bounds: Rect,
    radius: f32,
    width: f32,
    color: Color,
    inset: f32,
    scene: &mut Scene,
) {
    let Rect {
        x,
        y,
        width: box_width,
        height: box_height,
    } = bounds;
    let (inner_width, inner_height) = (box_width - 2.0 * inset, box_height - 2.0 * inset);
    if width <= 0.0 || inner_width <= 0.0 || inner_height <= 0.0 {
        return;
    }
    let stroke = width.min(inner_width / 2.0).min(inner_height / 2.0);
    let (x, y) = (x + inset, y + inset);
    if radius <= inset {
        for rect in [
            Rect {
                x,
                y,
                width: inner_width,
                height: stroke,
            },
            Rect {
                x,
                y: y + inner_height - stroke,
                width: inner_width,
                height: stroke,
            },
            Rect {
                x,
                y,
                width: stroke,
                height: inner_height,
            },
            Rect {
                x: x + inner_width - stroke,
                y,
                width: stroke,
                height: inner_height,
            },
        ] {
            scene.primitives.push(Primitive::Quad {
                rect,
                color,
                radius: 0.0,
            });
        }
        return;
    }
    // The stroke is centred on the path, so the path runs half a stroke in
    // from the edge it is to fill out to.
    let half = stroke / 2.0;
    let rect = Rect {
        x: x + half,
        y: y + half,
        width: inner_width - stroke,
        height: inner_height - stroke,
    };
    scene.primitives.push(Primitive::Path {
        path: glassmere_scene::Path::rounded_rect(rect, radius - inset - half),
        fill: None,
        stroke: Some(glassmere_scene::Stroke {
            width: stroke,
            color,
            ..glassmere_scene::Stroke::default()
        }),
    });
}

/// A drop shadow behind the node, or an inset one inside it.
fn paint_shadow(
    node: &Node,
    shadow: Option<&crate::Shadow>,
    radius: f32,
    inset: bool,
    scene: &mut Scene,
) {
    if let Some(shadow) = shadow
        && shadow.inset == inset
        && shadow.color.3 > 0
    {
        scene.primitives.push(Primitive::Shadow {
            rect: node.bounds,
            radius,
            color: shadow.color,
            blur: shadow.blur,
            spread: shadow.spread,
            offset: Point {
                x: shadow.offset.0,
                y: shadow.offset.1,
            },
            inset,
        });
    }
}

/// How far past a node's box its drop shadow reaches, on any side: three
/// standard deviations of the blur, where it fades out, and the spread and
/// offset.
pub(super) fn shadow_reach(shadow: &crate::Shadow) -> f32 {
    if shadow.inset || shadow.color.3 == 0 {
        return 0.0;
    }
    3.0 * shadow.blur.max(0.0)
        + shadow.spread.max(0.0)
        + shadow.offset.0.abs().max(shadow.offset.1.abs())
}

/// `rect` grown by `by` on every side.
pub(super) fn grown(rect: Rect, by: f32) -> Rect {
    Rect {
        x: rect.x - by,
        y: rect.y - by,
        width: rect.width + 2.0 * by,
        height: rect.height + 2.0 * by,
    }
}

#[cfg(test)]
mod tests;

impl Context {
    /// How far a scrolling node's children reach from its own origin: the
    /// leftmost start, the rightmost end and the lowest bottom, by their
    /// laid-out boxes. Popups, popovers and a strip's scroll buttons float
    /// over the content and are left out.
    fn children_reach(&self, node: &Node) -> (f32, f32, f32) {
        node.children
            .iter()
            .filter(|child| {
                !matches!(self.nodes[*child].kind, Kind::Popup | Kind::Popover)
                    && !matches!(self.nodes[*child].control, Control::StripScroll { .. })
            })
            .map(|child| {
                *self
                    .layout
                    .layout(self.nodes[child].layout_id)
                    .expect(TAFFY_NODE)
            })
            .fold(
                (0.0_f32, 0.0_f32, 0.0_f32),
                |(left, right, bottom), layout| {
                    (
                        left.min(layout.location.x),
                        right.max(layout.location.x + layout.size.width),
                        bottom.max(layout.location.y + layout.size.height),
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

/// Moves a popup or popover whose box is laid out below its owner to where it
/// opens: at its anchor, beside the submenu row that opened it, or below its
/// owner, and then inside the window, flipping above when there is no room
/// below. `origin` is where its owner's children start.
fn place_popup(
    node: &mut Node,
    anchored: Option<Point>,
    beside: Option<Opener>,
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
    node.bounds.x = node
        .bounds
        .x
        .clamp(0.0, (viewport.width - node.bounds.width).max(0.0));
    if beside.is_none() && node.bounds.y + node.bounds.height > viewport.height {
        let above = anchored.map_or(origin.y, |anchor| anchor.y);
        node.bounds.y = (above - node.bounds.height).max(0.0);
    }
}

/// What a scrolling tab strip shows of its tabs: its box, less the panel menu
/// at the end edge and less the scroll button over each side that has tabs
/// hidden past it, so nothing of a tab is drawn under a button.
fn strip_tabs_rect(bounds: Rect, rtl: bool, offset_x: f32, maximum_x: f32, menu: f32) -> Rect {
    let (start, end) = (offset_x >= 0.5, maximum_x - offset_x >= 0.5);
    // The start side is on the right in a right-to-left strip.
    let (left_button, right_button) = if rtl { (end, start) } else { (start, end) };
    let left =
        bounds.x + if rtl { menu } else { 0.0 } + if left_button { STRIP_BUTTON } else { 0.0 };
    let right = bounds.x + bounds.width
        - if rtl { 0.0 } else { menu }
        - if right_button { STRIP_BUTTON } else { 0.0 };
    Rect {
        x: left,
        width: (right - left).max(0.0),
        ..bounds
    }
}
