//! Damage and the paint chunks the scene is assembled from.

use super::rich_text::selection_boxes;
use super::*;
use alloc::borrow::ToOwned;
use alloc::vec;
use alloc::vec::Vec;
use glassmere_scene::{Brush, Fill, FillRule, Path};

/// How many primitives the chunk of a node has room for from the start. Most
/// nodes draw fewer, the pops that close them included. A vector that starts
/// empty has room for four, and its fifth primitive moves it to a new
/// allocation.
const CHUNK_PRIMITIVES: usize = 8;

/// The width of the accent bar of a selected row.
const ROW_BAR_WIDTH: f32 = 2.0;
/// How far the bar stands from the row's start edge: clear of the 2 px focus
/// ring a focused list draws over its rows, which is the accent's colour in
/// the built-in themes.
const ROW_BAR_OFFSET: f32 = 3.0;
/// The most the bar stops short of the row's top and bottom.
const ROW_BAR_INSET: f32 = 6.0;

impl Context {
    /// An overlay painted into the scene rather than declared as a node:
    /// its rectangle is damaged now and again on the frame it goes.
    pub(super) fn painted_overlay(&mut self, rect: Rect) {
        self.add_damage(rect);
        self.paint.painted_overlays.push(rect);
    }

    /// The drop shadow a node casts: its style's, or, for a drop-down list,
    /// a menu or a popover that sets none, the theme's popup shadow.
    pub(super) fn shadow_of(&self, node: &Node) -> Option<crate::Shadow> {
        node_shadow(&self.config.theme, node)
    }

    /// What repainting `node` can change: its clip, and as far past it as
    /// its shadow reaches.
    pub(super) fn painted_area(&self, node: &Node) -> Rect {
        let area = match self.shadow_of(node) {
            Some(shadow) => grown(node.clip, shadow_reach(&shadow)),
            None => node.clip,
        };
        // A scroll area's focus ring is drawn around it.
        match self.ring_around(node) {
            Some(around) => area.union(around),
            None => area,
        }
    }

    /// The box of the layer `node` is drawn in. A layer cuts at its box, so
    /// it takes in the shadow and the ring drawn around the node's own. What
    /// an unclipped node draws past its box belongs to the layer too, and how
    /// far that reaches is not known, so its layer is the window.
    pub(super) fn layer_bounds(&self, node: &Node) -> Rect {
        if node.unclipped() {
            return self.nodes[&self.root].bounds;
        }
        let area = match self.shadow_of(node) {
            Some(shadow) => grown(node.bounds, shadow_reach(&shadow)),
            None => node.bounds,
        };
        match self.ring_around(node) {
            Some(around) => area.union(around),
            None => area,
        }
    }

    /// Damages where a transform drew node `id` last time, which is not where
    /// its clip says, and forgets it. Nothing is looked up while no node is
    /// transformed.
    pub(super) fn forget_transformed(&mut self, id: NodeId) {
        if !self.paint.transformed.is_empty()
            && let Some(drawn) = self.paint.transformed.remove(&id)
        {
            self.add_damage(drawn);
        }
    }

    /// Checks the layer node `id` is drawn in, when it has one, and damages
    /// where its transform draws it now, kept for the next time the node is
    /// painted or removed.
    fn note_layer(&mut self, id: NodeId, layer: Option<(f32, glassmere_scene::Affine)>) {
        let Some((_, transform)) = layer else {
            return;
        };
        let bounds = self.nodes[&id].bounds;
        self.diagnose_layer(id, bounds);
        // The renderers draw a layer larger than the window at a lower
        // resolution when it is more than twice as large or past 8192 pixels,
        // so a change in it smears past its own pixels. The display's scale is
        // not known here: at one of 5, 8192 pixels are 1638 logical ones.
        let window = self.nodes[&self.root].bounds;
        let area = self.layer_bounds(&self.nodes[&id]);
        let large = 1638.0 / self.window.zoom;
        let past = |side: f32, window: f32| side + 2.0 > 2.0 * window || side > window.max(large);
        let resampled = past(area.width, window.width) || past(area.height, window.height);
        if !transform.is_identity() || resampled {
            let drawn = self.transformed_area(id, transform);
            self.add_damage(drawn);
            self.paint.transformed.insert(id, drawn);
        }
    }

    /// What painting node `id` under `transform` can change: the box around
    /// its painted area moved by the transform, cut by the clip its
    /// ancestors put around it. An unclipped node's layer is the window.
    fn transformed_area(&self, id: NodeId, transform: glassmere_scene::Affine) -> Rect {
        let node = &self.nodes[&id];
        let area = self.layer_bounds(node);
        let clip = self.clip_around(node);
        // A transform that does not resolve to a box damages the whole clip.
        // Edges one leaves between pixels are smoothed a pixel out.
        moved(transform, area).map_or(clip, |area| clip.intersect(grown(area, 1.0)))
    }

    /// What cuts `node` from outside: a child is cut by its parent's clip, or
    /// by what cuts an unclipped parent; a popup or popover only by the
    /// window.
    pub(super) fn clip_around(&self, node: &Node) -> Rect {
        let mut clip = self.nodes[&self.root].bounds;
        let mut parent = node
            .parent
            .filter(|_| !matches!(node.kind, Kind::Popup | Kind::Popover));
        while let Some(id) = parent {
            let ancestor = &self.nodes[&id];
            if !ancestor.unclipped() {
                clip = ancestor.clip;
                break;
            }
            parent = ancestor
                .parent
                .filter(|_| !matches!(ancestor.kind, Kind::Popup | Kind::Popover));
        }
        clip
    }

    /// Records `rect` as changed. One with no area changes nothing, and is
    /// told apart here: most of what a scroll moves is out of view.
    pub(super) fn add_damage(&mut self, rect: Rect) {
        // What a scroll moves is inside what the scroller damaged just
        // before it: hundreds of rectangles that add nothing to the last
        // region, which adding one would take out and put back.
        let inside = |region: &Rect| {
            region.x <= rect.x
                && region.y <= rect.y
                && rect.x + rect.width <= region.x + region.width
                && rect.y + rect.height <= region.y + region.height
        };
        if rect.width > 0.0
            && rect.height > 0.0
            && !self.paint.pending_damage.last().is_some_and(inside)
        {
            glassmere_scene::add_damage(&mut self.paint.pending_damage, rect);
        }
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
        let node = live_mut(&mut self.nodes, id);
        let (cached, parent) = (node.paint_cache.take(), node.parent);
        self.drop_paint_caches(id, cached, parent);
    }

    /// Notes where the title bar and the caption buttons a view draws are, and
    /// paints the dialogs again when that is not where their scrims were
    /// painted around.
    pub(super) fn follow_captions(&mut self) {
        let places = self.window.captions.iter();
        let places = places.filter_map(|id| self.nodes.get(id).map(|node| node.clip));
        if places.clone().eq(self.paint.captions.iter().copied()) {
            return;
        }
        self.paint.captions = places.collect();
        for layer in self.nodes[&self.root].children.clone() {
            if self.nodes[&layer].kind == Kind::Dialog {
                self.invalidate_paint(layer);
            }
        }
    }

    /// Drops the paint of everything inside the node `id`.
    fn drop_content_paint(&mut self, id: NodeId) {
        let mut inside = self.nodes[&id].children.clone();
        while let Some(id) = inside.pop() {
            let node = live_mut(&mut self.nodes, id);
            inside.extend_from_slice(&node.children);
            if let Some(chunk) = node.paint_cache.take() {
                self.paint.spare_chunks.insert(id, chunk);
            }
        }
    }

    /// Paints the widget around `id` that follows the pointer again, for the
    /// pointer arriving at `id` or leaving it; see
    /// [`WidgetKind::follows_pointer`](crate::widget_kind::WidgetKind::follows_pointer).
    pub(super) fn invalidate_pointer_follower(&mut self, id: NodeId) {
        let mut at = self.nodes.get(&id).and_then(|node| node.parent);
        while let Some(parent) = at {
            let Some(node) = self.nodes.get(&parent) else {
                return;
            };
            if matches!(&node.control, Control::Widget(widget) if widget.follows_pointer()) {
                self.invalidate_paint(parent);
                return;
            }
            at = node.parent;
        }
    }

    /// Drops the paint of node `id`, whose cache `cached` the caller has taken
    /// from it, and of its ancestors, which it was drawn into: each chunk is
    /// kept to be written over. `parent` is the parent of `id`. A caller that
    /// holds the node saves looking it up again.
    pub(super) fn drop_paint_caches(
        &mut self,
        id: NodeId,
        cached: Option<Rc<PaintChunk>>,
        parent: Option<NodeId>,
    ) {
        if let Some(chunk) = cached {
            self.paint.spare_chunks.insert(id, chunk);
            let mut next = parent;
            while let Some(id) = next {
                let node = live_mut(&mut self.nodes, id);
                next = node.parent;
                let Some(chunk) = node.paint_cache.take() else {
                    break;
                };
                self.paint.spare_chunks.insert(id, chunk);
            }
        }
        self.pending |= Dirty::PAINT;
    }

    /// Keeps the chunk of a node that is being removed for a node that is
    /// painted without one, up to as many as the rows of a long table leave.
    pub(super) fn keep_chunk(&mut self, chunk: Option<Rc<PaintChunk>>) {
        const KEEP: usize = 1024;
        if let Some(chunk) = chunk
            && self.paint.loose_chunks.len() < KEEP
        {
            self.paint.loose_chunks.push(chunk);
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one node's chunk: its parts share the scene being painted"
    )]
    pub(super) fn paint(&mut self, id: NodeId) -> Rc<PaintChunk> {
        if let Some(chunk) = &self.nodes[&id].paint_cache {
            self.stats.paint_cache_hits += 1;
            return chunk.clone();
        }
        self.stats.paint_nodes += 1;
        live_mut(&mut self.nodes, id).painted_frame = self.frame;
        self.forget_transformed(id);
        // What the chunk of this node was before its paint was invalidated.
        // The new chunk is written over it when nothing else holds it, which
        // saves the allocations of the chunk, its primitives and its text.
        let spare = self.paint.spare_chunks.remove(&id);
        // A child of a tab strip is drawn only where the strip shows tabs,
        // which stops short of a pinned panel menu.
        let node = &self.nodes[&id];
        let strip_clip = node
            .parent
            .filter(|parent| self.nodes[parent].kind == Kind::TabList)
            .map(|_| node.clip)
            .filter(|clip| *clip != node.bounds);
        let culled = self.clipped_away(node);
        let from_corner = strip_clip.is_none() && self.paints_from_corner(node);
        if culled
            || node.hidden
            || strip_clip.is_some_and(|clip| clip.width <= 0.0 || clip.height <= 0.0)
        {
            // Nothing is the same wherever the node is, so this stands too
            // while the node only moves and stays out of sight.
            let corner = from_corner.then_some(Point {
                x: node.bounds.x,
                y: node.bounds.y,
            });
            let chunk = PaintChunk::new(Vec::new(), 0, Vec::new(), corner).put_in(spare);
            live_mut(&mut self.nodes, id).paint_cache = Some(chunk.clone());
            return chunk;
        }
        let target = self.appearance(id, &self.nodes[&id]);
        let animation_state::Displayed { shown, layer } = self.displayed(id, target);
        self.keep_busy(id);
        let frame = self.image_frame(id);
        let crate::animation::Shown { radius, .. } = shown;
        self.note_layer(id, layer);
        let mut spare = spare.or_else(|| self.paint.loose_chunks.pop());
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
        // What is in a row is painted with the node's corner at the origin,
        // and the node is put back before its children are painted.
        let corner = (from_corner && layer.is_none()).then(|| {
            let bounds = &mut live_mut(&mut self.nodes, id).bounds;
            let corner = Point {
                x: bounds.x,
                y: bounds.y,
            };
            (bounds.x, bounds.y) = (0.0, 0.0);
            corner
        });
        self.paint_own(id, shown, layer, frame, text, &mut scene);
        let node = &self.nodes[&id];
        let is_row = node.kind == Kind::CollectionRow;
        let children = node
            .children
            .iter()
            .copied()
            .filter(|child| !matches!(self.nodes[child].kind, Kind::Popup | Kind::Popover))
            .collect::<Vec<_>>();
        let split = close_clip_for_children(node, &mut scene);
        // A range slider's thumb rings itself: its box is the whole slider.
        let focused = self.ring_shown(id) && node.range_thumb().is_none();
        self.paint_scroll_fade(node, radius, &mut scene);
        self.paint_scrollbars(id, &mut scene);
        self.paint_strip_edges(id, &mut scene);
        self.paint_selected_row_bar(id, node, &mut scene);
        // A form field's control is outlined while its value is invalid,
        // and the focus ring, drawn in the same colour, takes its place
        // while it shows.
        if !self.ring_shown(id)
            && node
                .field
                .as_ref()
                .is_some_and(|field| field.error.is_some())
        {
            stroke_corners(
                node.bounds,
                radius,
                node.px(1.5),
                self.config.theme.danger,
                0.0,
                &mut scene,
            );
        }
        // After the node and its children, so that neither hides it; what a
        // calendar marks its days with stays on top.
        if focused {
            self.paint_focus_ring(id, node, radius, shown.background, &mut scene);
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
        if id == self.root && self.top_modal().is_some() {
            self.add_covered_popovers(&mut children);
        }
        if let Some(corner) = corner {
            let bounds = &mut live_mut(&mut self.nodes, id).bounds;
            (bounds.x, bounds.y) = (corner.x, corner.y);
        }
        let in_row = self.paint.in_row;
        self.paint.in_row |= is_row;
        // What a button holds is drawn in the ink the button is shown in,
        // which a hover or a press changes without declaring the content
        // again, so what was painted of it before is painted again.
        let content_ink = self.paint.content_ink;
        let node = &self.nodes[&id];
        if node.control.holds_content() {
            self.paint.content_ink = Some((node.resolved.foreground, shown.foreground));
            self.drop_content_paint(id);
        }
        let children = children
            .into_iter()
            .map(|child| self.paint(child))
            .collect();
        self.paint.in_row = in_row;
        self.paint.content_ink = content_ink;
        // A node that drew a great many primitives once does not keep the
        // room for them.
        let room = scene.primitives.len().max(CHUNK_PRIMITIVES);
        if scene.primitives.capacity() > room.saturating_mul(4) {
            scene.primitives.shrink_to(room);
        }
        let chunk = PaintChunk::new(scene.primitives, split, children, corner).put_in(spare);
        live_mut(&mut self.nodes, id).paint_cache = Some(chunk.clone());
        chunk
    }

    /// Whether `node` is painted as if its corner were at the origin, to
    /// be moved to where the node is as its chunk is put into the scene. The
    /// chunk then stands when the node only moves, so a row that a scroll
    /// moved is not painted again, and what a paint and a move leave in the
    /// scene is the same: the corner is added last either way.
    ///
    /// Only what is in a row of a list, tree or grid is painted so, and of
    /// that only the kinds a row of those is made of, whose painting reads
    /// no place but the node's own. A widget's `paint` can read any node, a
    /// selected row's bar looks for the focused field, and a layer and a tab
    /// are drawn by where they are in the window.
    fn paints_from_corner(&self, node: &Node) -> bool {
        #[cfg(test)]
        if self.paint.in_place {
            return false;
        }
        (self.paint.in_row || node.kind == Kind::CollectionRow)
            && matches!(
                node.kind,
                Kind::CollectionRow
                    | Kind::Row
                    | Kind::Column
                    | Kind::Container
                    | Kind::Label
                    | Kind::Image
            )
            && match &node.control {
                Control::CollectionRow { selected, .. } => !selected,
                Control::Widget(widget) => crate::ui::is_grid_cell(&**widget),
                _ => true,
            }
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
            scene.primitives.push(Primitive::PushLayer {
                bounds: self.layer_bounds(node),
                opacity,
                transform,
            });
        }
        // A shadow is behind the node, so it is drawn before the clip that
        // bounds the node's own painting.
        // A shadow and an image have one radius, the smallest of the corners.
        let round = radius.smallest();
        paint_shadow(node, self.shadow_of(node).as_ref(), round, false, scene);
        scene.primitives.push(Primitive::PushClip(node.bounds));
        self.paint_fill(node, background, radius, scene);
        self.paint_background_image(node, scene, foreground, round);
        if node.kind == Kind::RichText {
            self.paint_rich_text(id, scene, foreground);
        } else if node.kind == Kind::Image {
            self.paint_image(id, scene, foreground, round, frame);
        } else if matches!(
            node.control,
            Control::MinimizeButton | Control::MaximizeButton | Control::CloseButton
        ) {
            crate::window::caption::paint(&node.text, node.bounds, foreground, scene);
        } else if !node.text.is_empty() {
            self.paint_selection(id, node, scene);
            self.paint_text(node, foreground, text.take(), scene);
        }
        let fill = background.filter(|fill| fill.3 > 0);
        self.paint_hint(node, fill.map(|_| foreground), scene);
        self.paint_lead(node, foreground, scene);
        paint_shadow(node, node.style.shadow.as_deref(), round, true, scene);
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
    fn paint_fill(
        &self,
        node: &Node,
        background: Option<Color>,
        radius: Corners,
        scene: &mut Scene,
    ) {
        if let Some(background) = background
            && background.3 > 0
        {
            let quad = |rect| corner_quad(rect, background, radius);
            if node.kind == Kind::Dialog {
                // The scrim keeps off a title bar, as it would off the
                // system's. Square quads that abut leave no seam.
                let mut parts = vec![node.bounds];
                for caption in &self.paint.captions {
                    parts = parts
                        .iter()
                        .flat_map(|part| without(*part, *caption))
                        .collect();
                }
                scene.primitives.extend(parts.into_iter().map(quad));
            } else {
                scene.primitives.push(quad(node.bounds));
            }
        }
        // A ramp fills the node over whatever flat colour it has.
        if let Some(gradient) = &node.style.gradient
            && gradient.stops.len() >= 2
        {
            push_ramp(node.bounds, radius, (**gradient).clone(), scene);
        }
        if node.style.border_sides.is_some() && node.has_sides() {
            self.paint_border_sides(node, scene);
        } else if node.style.border > 0.0 {
            self.paint_border(node, radius, scene);
        } else if matches!(node.kind, Kind::Popup | Kind::Popover)
            && node.style.border_color.is_none()
            && !node.bare()
        {
            // Drawn over the edge of the padding, so it takes no room.
            stroke_corners(
                node.bounds,
                radius,
                node.px(1.0),
                self.config.theme.popup_border,
                0.0,
                scene,
            );
        } else if node.style.border_color.is_none()
            && (node.kind.is_field()
                || (self.config.high_contrast
                    && matches!(node.kind, Kind::Button | Kind::MenuButton)))
        {
            // Over the edge of the padding, as a popup's: a control with no
            // border of its own is set apart from the window by its edge. A
            // field has one at rest too, where its fill is 1.15:1 on the
            // light window; the focus ring and an error outline cover it.
            let theme = &self.config.theme;
            // A disabled field's edge is half way to its fill.
            let color = if node.enabled || !node.kind.is_field() {
                theme.track
            } else {
                crate::animation::lerp_color(theme.track, theme.control_disabled, 0.5)
            };
            let width = node.px(if self.config.high_contrast { 2.0 } else { 1.0 });
            stroke_corners(node.bounds, radius, width, color, 0.0, scene);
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
    /// box and inside its border, over whatever the node shows, in the
    /// danger colour while the node's value is invalid. `fill` is the
    /// background it shows.
    fn paint_focus_ring(
        &self,
        id: NodeId,
        node: &Node,
        radius: Corners,
        fill: Option<Color>,
        scene: &mut Scene,
    ) {
        let ring = node.focus_ring();
        let invalid = node
            .field
            .as_ref()
            .is_some_and(|field| field.error.is_some());
        let color = ring.color.unwrap_or(if invalid {
            self.config.theme.danger
        } else {
            self.config.theme.focus
        });
        if let Some(around) = self.ring_around(node) {
            // Out of the node's own clip for the ring, and back into it.
            scene.primitives.push(Primitive::PopClip);
            // A corner that is square stays square.
            let grow = |radius: f32| {
                if radius > 0.0 {
                    radius + ring.width
                } else {
                    0.0
                }
            };
            let radius = Corners::new(
                grow(radius.top_left),
                grow(radius.top_right),
                grow(radius.bottom_right),
                grow(radius.bottom_left),
            );
            stroke_corners(around, radius, ring.width, color, 0.0, scene);
            scene.primitives.push(Primitive::PushClip(node.bounds));
            return;
        }
        let inset = ring.inset.max(0.0) + node.style.border.max(0.0) + self.drop_ring_inset(id);
        stroke_corners(node.bounds, radius, ring.width, color, inset, scene);
        // A custom widget may have painted the ring's own colour under it, and
        // an opaque fill may be it (a button in the accent, which is the ring's
        // colour in the dark and light themes) or too near it to stand out: a
        // line in the window's colour sets the two apart.
        let blends = fill.is_some_and(|fill| {
            fill.3 == u8::MAX && fill.contrast_ratio(color) < crate::MIN_NON_TEXT_CONTRAST
        });
        if (node.custom.is_some() || blends) && ring.width > 0.0 {
            let inside = inset + ring.width;
            let window = self.config.theme.window;
            let gap = node.px(if blends { 2.0 } else { 1.0 });
            stroke_corners(node.bounds, radius, gap, window, inside, scene);
        }
    }

    /// The box a scroll area's focus ring is drawn inside of, around the
    /// area: what it scrolls reaches its edge, and a ring inside would cover
    /// it. `None` where its parent has no room around it (a page as big as
    /// the window), or while it is drawn in a layer, which clips to its box:
    /// the ring is then inside, as every other node's is. A ring given an
    /// inset of its own stays where it was put.
    pub(super) fn ring_around(&self, node: &Node) -> Option<Rect> {
        let ring = node.focus_ring();
        if node.kind != Kind::Scroll
            || ring.inset != 0.0
            || node.anim.is_some()
            || node.style.opacity < 1.0
            || node.style.transform != crate::animation::Transform::IDENTITY
        {
            return None;
        }
        let around = grown(node.bounds, ring.width.max(0.0));
        let room = self.nodes.get(&node.parent?)?.clip;
        (room.intersect(around) == around).then_some(around)
    }

    /// The node's border: a stroke along its rounded edge, inside its box.
    fn paint_border(&self, node: &Node, radius: Corners, scene: &mut Scene) {
        let color = node.style.border_color.unwrap_or(self.config.theme.track);
        stroke_corners(node.bounds, radius, node.style.border, color, 0.0, scene);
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
        let range = editor.shown_range(editor.selection.range());
        for rect in selection_boxes(&editor.geometry, range) {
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
            .text_leaf(&node.control)
            .then(|| self.layout.get_node_context(node.layout_id))
            .flatten()
            .map(|measured| measured.size);
        // What the control draws before its text, and the room a menu keeps
        // for icons and check marks, takes the start edge.
        let lead = node.lead();
        rect.width = (rect.width - lead).max(0.0);
        if !node.resolved.rtl() {
            rect.x += lead;
        }
        let width = measured.map_or(node.label_width, |size| size.width - lead);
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
            rect.y += node.line_share((rect.height - size.height).max(0.0));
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
                crate::TextDecoration::LineThrough => rect.y + size.height / 2.0 - node.px(0.5),
                _ => rect.y + size.height - node.px(3.0),
            };
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: rect.x,
                    y,
                    width: width.min(rect.width),
                    height: node.px(1.0),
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
        // The room a widget keeps for what its own `paint` draws is not drawn here.
        if icon.is_none() && checked != Some(true) {
            return;
        }
        if node.lead() <= 0.0 {
            return;
        }
        let side = node.px(crate::ui::ICON);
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
                    width: node.px(2.0),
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
                    y: self.text_place(node).0.y,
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

    /// `Style::scroll_fade`, over what the node scrolls and under its bars.
    fn paint_scroll_fade(&self, node: &Node, radius: Corners, scene: &mut Scene) {
        let Some(fade) = node.style.scroll_fade.as_deref() else {
            return;
        };
        if node.kind == Kind::TabList {
            return;
        }
        let border = node.border_edges();
        let inner = Rect {
            x: node.bounds.x + border.left,
            y: node.bounds.y + border.top,
            width: node.bounds.width - border.left - border.right,
            height: node.bounds.height - border.top - border.bottom,
        };
        let edge = border.left.max(border.right);
        let edge = edge.max(border.top).max(border.bottom);
        let radius = Corners::new(
            (radius.top_left - edge).max(0.0),
            (radius.top_right - edge).max(0.0),
            (radius.bottom_right - edge).max(0.0),
            (radius.bottom_left - edge).max(0.0),
        );
        let scroll = self.scroll_of(node);
        let (before, after) = (scroll.offset_x, scroll.maximum_x - scroll.offset_x);
        let (left, right) = if node.scrolls_x_from_end() {
            (after, before)
        } else {
            (before, after)
        };
        // What is hidden past each edge, and the ramp to that edge from a
        // part of the way to it, in the units of a gradient.
        let (tall, wide) = (inner.height, inner.width);
        let edges = [
            (scroll.offset, tall, [(0.0, 1.0), (0.0, 0.0)]),
            (
                scroll.maximum - scroll.offset,
                tall,
                [(0.0, 0.0), (0.0, 1.0)],
            ),
            (left, wide, [(1.0, 0.0), (0.0, 0.0)]),
            (right, wide, [(0.0, 0.0), (1.0, 0.0)]),
        ];
        for (hidden, room, [far, to]) in edges {
            let length = fade.within(room);
            if length <= 0.0 || hidden <= 0.0 {
                continue;
            }
            // It comes with the first pixels that are hidden and goes with the
            // last, instead of all at once.
            let shown = (hidden / (length / 2.0)).min(1.0);
            let start = 1.0 - length / room;
            let from = (
                far.0 + (to.0 - far.0) * start,
                far.1 + (to.1 - far.1) * start,
            );
            // Over the whole of the node, so that its corners hold it in.
            let ramp = crate::Gradient {
                from,
                to,
                stops: fade.stops(shown),
                radial: false,
            };
            push_ramp(inner, radius, ramp, scene);
        }
    }

    /// Thumbs for the axes a node scrolls on.
    fn paint_scrollbars(&self, id: NodeId, scene: &mut Scene) {
        let node = &self.nodes[&id];
        let width = self.bar_width(id);
        for bar in self.bars(id, width).into_iter().flatten() {
            scene.primitives.push(Primitive::Quad {
                rect: bar.thumb,
                color: self.config.theme.scrollbar,
                radius: node.px(width) / 2.0,
            });
        }
    }

    /// The accent bar near the start edge of a selected row of a list, tree or
    /// grid, in the `accent_color` the collection gave its rows and not drawn
    /// when that is transparent, inside its box and over its content, so that
    /// a child with a fill of its own, such as a grid's current cell, does not
    /// hide it. The selection's fill is under 3:1 against the other rows, so
    /// this is what shows which one is selected; a hovered or current row has
    /// none. Content
    /// that starts within 5 px of the start edge is under the bar, except a
    /// text field, text area, rich editor or combo box in the row that has the
    /// keyboard and whose box covers it, such as the cell editor of the first
    /// column, which has a fill and a ring of its own there.
    fn paint_selected_row_bar(&self, id: NodeId, node: &Node, scene: &mut Scene) {
        if !matches!(node.control, Control::CollectionRow { selected: true, .. }) {
            return;
        }
        let color = self.accent_of(node);
        if color.3 == 0 {
            return;
        }
        let Rect {
            x,
            y,
            width,
            height,
        } = node.bounds;
        let bar = node.px(ROW_BAR_WIDTH).min(width / 4.0);
        let offset = node.px(ROW_BAR_OFFSET).min(width / 4.0);
        let inset = node.px(ROW_BAR_INSET).min(height / 4.0);
        let rect = Rect {
            x: if node.resolved.rtl() {
                x + width - offset - bar
            } else {
                x + offset
            },
            y: y + inset,
            width: bar,
            height: height - inset * 2.0,
        };
        // The field's box, not its clip: a row scrolled partly out of view is
        // still under the field, and what is in view of the bar is inside the
        // clip that a repaint of the field damages.
        let under_field = self.focus.current.is_some_and(|focused| {
            focused != id
                && self.nodes.get(&focused).is_some_and(|field| {
                    matches!(
                        field.kind,
                        Kind::TextInput | Kind::TextArea | Kind::RichEditor | Kind::ComboBox
                    ) && covers(field.bounds, rect)
                })
                && self.within(focused, id)
        });
        if under_field {
            return;
        }
        scene.primitives.push(Primitive::Quad {
            rect,
            color,
            radius: bar / 2.0,
        });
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
        let (button, width) = (node.px(STRIP_BUTTON), node.px(STRIP_SHADE));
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
                (left + button, shade, Color::TRANSPARENT)
            } else {
                (right - button - width, Color::TRANSPARENT, shade)
            };
            scene.primitives.push(Primitive::Gradient {
                rect: Rect {
                    x,
                    y: node.bounds.y,
                    width,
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

/// The box around what `area` moved by `transform` can cover, or `None` when
/// the transform does not resolve to one. A renderer that cannot scale or turn
/// a layer draws it where it is, so then `area` counts too.
pub(super) fn moved(transform: glassmere_scene::Affine, area: Rect) -> Option<Rect> {
    let corners = [
        (area.x, area.y),
        (area.x + area.width, area.y),
        (area.x, area.y + area.height),
        (area.x + area.width, area.y + area.height),
    ]
    .map(|(x, y)| transform.apply(Point { x, y }));
    let (mut left, mut top) = (f32::INFINITY, f32::INFINITY);
    let (mut right, mut bottom) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    if [transform.a, transform.b, transform.c, transform.d] != [1.0, 0.0, 0.0, 1.0] {
        (left, top) = (area.x, area.y);
        (right, bottom) = (area.x + area.width, area.y + area.height);
    }
    for corner in corners {
        (left, top) = (left.min(corner.x), top.min(corner.y));
        (right, bottom) = (right.max(corner.x), bottom.max(corner.y));
    }
    (left.is_finite() && top.is_finite() && right.is_finite() && bottom.is_finite()).then_some(
        Rect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        },
    )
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

/// Whether `inner` is inside `outer`, edges included.
fn covers(outer: Rect, inner: Rect) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.x + outer.width >= inner.x + inner.width
        && outer.y + outer.height >= inner.y + inner.height
}

/// Closes the clip of an unclipped node, and clips what a scrolling node scrolls
/// inside its border, so that the children are cut as they should be. Returns
/// where what is drawn after the children starts.
fn close_clip_for_children(node: &Node, scene: &mut Scene) -> usize {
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
    // What is drawn after the children starts here: only pushes follow, so the
    // length now is where it starts.
    let split = scene.primitives.len();
    if inside_border.is_some() {
        scene.primitives.push(Primitive::PopClip);
    }
    if unclipped {
        scene.primitives.push(Primitive::PushClip(node.bounds));
    }
    split
}

/// A filled rectangle with `corners`: a `Quad` where they are equal, which
/// every renderer draws, and a `RoundedQuad` where they differ.
pub(super) fn corner_quad(rect: Rect, color: Color, corners: Corners) -> Primitive {
    if corners == Corners::all(corners.top_left) {
        Primitive::Quad {
            rect,
            color,
            radius: corners.top_left,
        }
    } else {
        Primitive::RoundedQuad {
            rect,
            color,
            corners,
        }
    }
}

/// `rect` filled with a ramp: a `Gradient`, which has one radius, where the
/// `corners` are equal, and a path, which has as many as it needs, where they
/// differ.
fn push_ramp(rect: Rect, corners: Corners, ramp: crate::Gradient, scene: &mut Scene) {
    let point = |(x, y)| Point { x, y };
    let (from, to) = (point(ramp.from), point(ramp.to));
    let (stops, radial) = (ramp.stops, ramp.radial);
    if corners == Corners::all(corners.top_left) {
        scene.primitives.push(Primitive::Gradient {
            rect,
            radius: corners.top_left,
            from,
            to,
            stops,
            radial,
        });
    } else if rect.width > 0.0 && rect.height > 0.0 {
        let brush = if radial {
            Brush::Radial { from, to, stops }
        } else {
            Brush::Linear { from, to, stops }
        };
        scene.primitives.push(Primitive::Path {
            path: Path::rounded_rect_corners(rect, corners),
            fill: Some(Fill {
                brush,
                rule: FillRule::default(),
            }),
            stroke: None,
        });
    }
}

/// `stroke_corners` with the same radius on every corner.
pub(super) fn stroke_inside(
    bounds: Rect,
    radius: f32,
    width: f32,
    color: Color,
    inset: f32,
    scene: &mut Scene,
) {
    stroke_corners(bounds, Corners::all(radius), width, color, inset, scene);
}

/// A stroke `width` thick along the rounded edge of `bounds`, `inset` in from
/// it and inside it. Square corners are drawn as four bars, which land exactly
/// on pixels; round ones as a stroked path.
pub(super) fn stroke_corners(
    bounds: Rect,
    corners: Corners,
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
    let corners = corners.limited(box_width, box_height);
    if corners
        .top_left
        .max(corners.top_right)
        .max(corners.bottom_right)
        .max(corners.bottom_left)
        <= inset
    {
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
    let inward = inset + half;
    let corners = Corners::new(
        corners.top_left - inward,
        corners.top_right - inward,
        corners.bottom_right - inward,
        corners.bottom_left - inward,
    );
    scene.primitives.push(Primitive::Path {
        path: glassmere_scene::Path::rounded_rect_corners(rect, corners),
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

/// What `shadow_of` finds, for a caller that holds a node and so cannot borrow
/// the whole context.
pub(super) fn node_shadow(theme: &Theme, node: &Node) -> Option<crate::Shadow> {
    node.style.shadow.as_deref().copied().or_else(|| {
        let floats = matches!(node.kind, Kind::Popup | Kind::Popover);
        (floats && !node.bare()).then(|| zoom::scaled_shadow(theme.popup_shadow(), node.zoom))
    })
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

/// `rect` without `hole`: the band above the hole, what is beside it, and the
/// band below it, as far as there is any.
fn without(rect: Rect, hole: Rect) -> impl Iterator<Item = Rect> {
    let hole = rect.intersect(hole);
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    let (hole_right, hole_bottom) = (hole.x + hole.width, hole.y + hole.height);
    let part = |x: f32, y: f32, right: f32, bottom: f32| Rect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    };
    let parts = if hole.width > 0.0 && hole.height > 0.0 {
        [
            part(rect.x, rect.y, right, hole.y),
            part(rect.x, hole.y, hole.x, hole_bottom),
            part(hole_right, hole.y, right, hole_bottom),
            part(rect.x, hole_bottom, right, bottom),
        ]
    } else {
        [rect, Rect::default(), Rect::default(), Rect::default()]
    };
    let some = |part: &Rect| part.width > 0.0 && part.height > 0.0;
    parts.into_iter().filter(some)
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
