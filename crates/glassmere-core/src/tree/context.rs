//! The `Context` a host starts from and what it sets and reads on it: the
//! defaults, theme, stylesheet, direction and bindings, and the accessors for
//! focus, hover, the scene and statistics. The struct itself is in `tree`.

use super::*;

impl Default for Context {
    #[expect(
        clippy::too_many_lines,
        reason = "one field per line; grouped with the Context split"
    )]
    fn default() -> Self {
        let mut layout = taffy::TaffyTree::new();
        layout.disable_rounding();
        let theme = Theme::dark();
        let style = Style::default();
        let layout_id = layout
            .new_leaf(style.layout(Flow::Column))
            .expect("new root layout");
        let root = NodeId(1);
        let node = Node {
            key: WidgetKey::Named("$root".into()),
            kind: Kind::Column,
            parent: None,
            children: Vec::new(),
            children_by_key: HashMap::default(),
            text: String::new(),
            style,
            enabled: true,
            layout_id,
            bounds: Rect::default(),
            clip: Rect::default(),
            scroll: ScrollState::default(),
            custom: None,
            paint_cache: None,
            anim: None,
            area: None,
            rich: None,
            rich_editor: None,
            label_width: 0.0,
            hint_width: 0.0,
            ellipsis: None,
            churn: 0,
            layout_rect: Rect::default(),
            handler: None,
            observed: core::cell::Cell::new(false),
            observing: core::cell::Cell::new(false),
            bound: None,
            control: Control::None,
            editor: None,
            changed: Dirty::all(),
            changed_frame: 0,
            painted_frame: 0,
            resolved: ResolvedText::from_theme(&theme),
            hidden: false,
            scope: None,
            tooltip: None,
            field: None,
        };
        Self {
            nodes: crate::collections::FastMap::from_iter([(root, node)]),
            layout,
            root,
            frame: 0,
            layout_run: 0,
            next_id: 2,
            focus: focus_state::FocusState::default(),
            taken_range: None,
            keyboard_pressed: None,
            clicks: HashSet::new(),
            pointer_clicks: HashSet::new(),
            pending: Dirty::all(),
            scene: Scene::default(),
            assembly: 1,
            spare_chunks: HashMap::default(),
            stats: FrameStats::default(),
            geometry_dirty: false,
            hidden_changed: false,
            has_unclipped: false,
            #[cfg(test)]
            reference_walk: false,
            clips_valid: false,
            popover_count: 0,
            popup_count: 0,
            z_count: 0,
            text_area_count: 0,
            rich_editor_count: 0,
            preparing: Preparing::default(),
            reveal_tabs: Vec::new(),
            pending_damage: Vec::new(),
            damage: Vec::new(),
            updates: HashMap::new(),
            bindings: HashMap::new(),
            areas: HashMap::new(),
            pending_area_events: core::cell::RefCell::new(HashMap::new()),
            awaiting: HashSet::new(),
            skipped: core::cell::Cell::new(0),
            declared: core::cell::Cell::new(0),
            declared_bytes: core::cell::Cell::new(0),
            families: core::cell::RefCell::new(alloc::collections::BTreeSet::new()),
            spare: core::cell::RefCell::new(Vec::new()),
            id_spare: Vec::new(),
            submitted: HashSet::new(),
            popup: None,
            popup_parents: Vec::new(),
            menu_dwell: None,
            pointer: pointer::PointerState::default(),
            exported_drag: None,
            touching: false,
            may_pan: false,
            bar_hovered: None,
            clip_out: None,
            paste_requested: false,
            clip_in: None,
            #[cfg(feature = "std")]
            file_request: None,
            #[cfg(feature = "std")]
            chosen_files: None,
            #[cfg(feature = "std")]
            opened_files: Vec::new(),
            notifications: Vec::new(),
            menu_out: None,
            tray_out: None,
            menu_shown: None,
            menu_drawn: false,
            frameless: false,
            window_title: String::new(),
            tray_shown: None,
            window_commands: Vec::new(),
            window_info: crate::WindowInfo::default(),
            size: Size::default(),
            last_title_press: None,
            caption_buttons: [None; 3],
            painted_overlays: Vec::new(),
            redraw_requested: false,
            caret_movement: crate::CaretMovement::Visual,
            pressable_cursor: crate::Cursor::Pointer,
            direction: crate::Direction::Ltr,
            #[cfg(feature = "std")]
            watched: HashMap::new(),
            #[cfg(feature = "std")]
            images: HashMap::new(),
            #[cfg(feature = "std")]
            image_requests: Vec::new(),
            image_plays: HashMap::new(),
            #[cfg(feature = "std")]
            watch_requests: Vec::new(),
            hot_save: false,
            settings: (0, 0, 0),
            zoom: 1.0,
            zoom_applied: 0,
            hot_state: None,
            diagnostic: diagnostics::DiagnosticState::new(),
            toast: toasts::ToastState::default(),
            touches: HashMap::new(),
            last_tap: None,
            last_press: None,
            press_count: 1,
            fling: None,
            edge_scroll_at: None,
            messages: None,
            format: None,
            missing_messages: core::cell::RefCell::new(Vec::new()),
            theme,
            stylesheet: StyleSheet::default(),
            style_warnings: Vec::new(),
            state_graph: Vec::new(),
            now: Duration::ZERO,
            hover_since: None,
            tooltip: None,
            tooltip_left: None,
            new_popovers: Vec::new(),
            find_query_wanted: None,
            reduced_motion: false,
            high_contrast: false,
            resizing: false,
            animating_nodes: Vec::new(),
            ghosts: Vec::new(),
            progress_memo: None,
            handlers: None,
            handler_moves: Vec::new(),
            freed_handlers: Vec::new(),
            grid_filters: core::cell::RefCell::default(),
            grid_timers: HashMap::new(),
            grid_nodes: core::cell::RefCell::default(),
            grid_pending: core::cell::RefCell::default(),
            text_typed: HashSet::new(),
            revealed: core::cell::RefCell::default(),
            list_anchors: core::cell::RefCell::default(),
            lost_selections: core::cell::RefCell::default(),
            queued: Vec::new(),
            observed_new: core::cell::RefCell::new(Vec::new()),
            bound_new: core::cell::RefCell::new(Vec::new()),
            bound_nodes: Vec::new(),
            view_stale: true,
            view_stale_handled: false,
            reading_scroll: core::cell::Cell::new(false),
            view_reads_scroll: false,
            viewports: core::cell::RefCell::default(),
            last_viewports: Vec::new(),
            wheel_moved_plain: false,
            wheel_moved_other: false,
            dock: core::cell::Cell::new(None),
            panels: HashMap::new(),
            widget_states: HashMap::new(),
        }
    }
}

impl Context {
    /// An empty context with the dark theme and one root node.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// How much bigger than the system's scale the host draws this window:
    /// 1.0 unless the application or the user's zoom keys changed it. A zoom
    /// of 1.25 lays the window out at four fifths of its logical size and
    /// draws everything a quarter bigger, as a browser's zoom does.
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Sets the zoom, held between [`MIN_ZOOM`](crate::MIN_ZOOM) and
    /// [`MAX_ZOOM`](crate::MAX_ZOOM); a value that is not finite is 1.0.
    /// Returns whether it changed. The host lays the window out again at the
    /// new size; an application sets it for every window with
    /// `Effects::set_zoom`.
    pub fn set_zoom(&mut self, zoom: f32) -> bool {
        let zoom = if zoom.is_finite() {
            zoom.clamp(crate::MIN_ZOOM, crate::MAX_ZOOM)
        } else {
            1.0
        };
        if self.zoom == zoom {
            return false;
        }
        self.zoom = zoom;
        true
    }

    /// The design tokens in use, after any installed style sheet has been
    /// applied to them. See [`Context::set_theme`].
    pub fn theme(&self) -> &Theme {
        &self.theme
    }
    /// Switches design tokens at runtime. Paint is regenerated; layout only
    /// when the resolved fonts change.
    pub fn set_theme(&mut self, theme: Theme) {
        let theme = self.styled(&theme);
        if self.theme == theme {
            return;
        }
        // A colour from the theme, the one the window is cleared to among
        // them, changes no node that a renderer would be told about, so the
        // whole window is damaged, unless only the name differs.
        let renamed = Theme {
            name: self.theme.name.clone(),
            ..theme.clone()
        } == self.theme;
        if !renamed {
            self.damage_scene();
        }
        self.theme = theme;
        self.repaint_all();
    }

    /// `theme` with the installed style sheet applied. While high contrast is
    /// on the sheet's tokens apply but its base theme does not, which would
    /// put the application's own colours back.
    fn styled(&self, theme: &Theme) -> Theme {
        if self.high_contrast {
            self.stylesheet.apply_tokens_to(theme)
        } else {
            self.stylesheet.apply_to(theme)
        }
    }

    /// Whether the system asks for high contrast and the host follows it:
    /// the host shows a high-contrast theme then, and controls have a border.
    /// A widget that paints itself reads it as `PaintCx::high_contrast`.
    #[must_use]
    pub fn high_contrast(&self) -> bool {
        self.high_contrast
    }

    /// Turns the high-contrast look on or off: a border round every control
    /// that has none of its own, and, while it is on, `Effects::set_theme` and
    /// a style sheet's base theme leave the theme alone. The host sets it
    /// together with `Theme::high_contrast`, as it sets
    /// [`Context::set_reduced_motion`].
    pub fn set_high_contrast(&mut self, on: bool) {
        if self.high_contrast != on {
            self.high_contrast = on;
            self.repaint_all();
        }
    }

    /// Everything repaints and the accessibility tree is rebuilt: what a new
    /// theme or a new language needs.
    pub(crate) fn repaint_all(&mut self) {
        for node in self.nodes.values_mut() {
            node.paint_cache = None;
        }
        self.pending |= Dirty::STYLE | Dirty::PAINT | Dirty::ACCESSIBILITY;
        self.view_stale = true;
    }
    /// The style sheet installed with [`Context::set_stylesheet`]: the named
    /// classes that `Style` can refer to, and the base theme and theme tokens
    /// it declares.
    pub fn stylesheet(&self) -> &StyleSheet {
        &self.stylesheet
    }
    /// Whether Left and Right move on screen (the default) or in reading
    /// order inside bidirectional text. Applies to every text editor.
    pub fn set_caret_movement(&mut self, movement: crate::CaretMovement) {
        self.caret_movement = movement;
    }

    /// The pointer shown over a widget that takes a press (a button, a
    /// check box, a tab, a link) when no `Style::cursor` says otherwise: a
    /// hand (`Cursor::Pointer`) by default. `Cursor::Default` is what a
    /// browser shows over a button, for an application that wants the
    /// web's behaviour everywhere without styling every node. Text fields keep
    /// their I-beam and dividers their resize pointers.
    pub fn set_pressable_cursor(&mut self, cursor: crate::Cursor) {
        self.pressable_cursor = cursor;
    }

    /// The pointer shown over widgets that take a press; see
    /// [`Context::set_pressable_cursor`].
    pub fn pressable_cursor(&self) -> crate::Cursor {
        self.pressable_cursor
    }

    /// Whether Left and Right move on screen or in reading order inside
    /// bidirectional text; see [`Context::set_caret_movement`].
    pub fn caret_movement(&self) -> crate::CaretMovement {
        self.caret_movement
    }

    /// The direction of the whole window; subtrees override it with
    /// `Style::direction`. Layout, text alignment and widget internals follow.
    ///
    /// # Panics
    ///
    /// Panics if the root has no layout node, which would be a bug in this
    /// crate.
    pub fn set_direction(&mut self, direction: crate::Direction) {
        if self.direction == direction {
            return;
        }
        self.direction = direction;
        let root = self.nodes[&self.root].layout_id;
        let mut style = self.layout.style(root).expect(TAFFY_NODE).clone();
        style.direction = match direction {
            crate::Direction::Ltr => taffy::Direction::Ltr,
            crate::Direction::Rtl => taffy::Direction::Rtl,
        };
        self.layout.set_style(root, style).expect(TAFFY_NODE);
        for node in self.nodes.values_mut() {
            node.paint_cache = None;
        }
        // A node can mirror what it draws without moving.
        self.damage_scene();
        self.pending |= Dirty::all();
        self.view_stale = true;
    }

    /// The direction of the whole window; see [`Context::set_direction`].
    pub fn direction(&self) -> crate::Direction {
        self.direction
    }

    /// The text the theme gives a view that sets nothing: what `Ui::text_style`
    /// starts from.
    pub(crate) fn base_text(&self) -> ResolvedText {
        self.root_text()
    }

    pub(super) fn root_text(&self) -> ResolvedText {
        ResolvedText {
            direction: self.direction,
            ..ResolvedText::from_theme(&self.theme)
        }
    }

    /// Installs named classes and, if the sheet declares one, its theme.
    pub fn set_stylesheet(&mut self, sheet: StyleSheet) {
        self.stylesheet = sheet;
        let theme = self.styled(&self.theme);
        self.set_theme(theme);
        self.style_warnings.clear();
        self.pending |= Dirty::PAINT;
        self.view_stale = true;
    }
    /// What this window's tree, scene and caches occupy. Walks every node,
    /// so ask for it when an inspector is open rather than every frame.
    pub fn memory(&self) -> MemoryReport {
        let mut report = MemoryReport {
            nodes: self.nodes.len(),
            node_bytes: self.nodes.len() * core::mem::size_of::<Node>(),
            scene_primitives: self.scene.primitives.len(),
            scene_bytes: self.scene.primitives.len() * core::mem::size_of::<Primitive>(),
            ..MemoryReport::default()
        };
        for node in self.nodes.values() {
            report.text_bytes += node.text.len()
                + match &node.key {
                    crate::ui::WidgetKey::Named(key) | crate::ui::WidgetKey::Panel(key) => {
                        key.len()
                    }
                    crate::ui::WidgetKey::Site(..) => 0,
                };
            if let Some(chunk) = &node.paint_cache {
                report.cached_nodes += 1;
                report.cached_primitives += chunk.count();
            }
        }
        #[cfg(feature = "std")]
        for loaded in self.images.values() {
            report.images += 1;
            report.image_bytes += loaded
                .pixels()
                .map_or(0, |(_, _, pixels): (u32, u32, &[u8])| pixels.len());
        }
        report
    }

    /// Unknown class names requested, and what `Ui::style_warning` was given,
    /// since the stylesheet was installed.
    pub fn style_warnings(&self) -> &[String] {
        &self.style_warnings
    }

    /// What `Ui::observe` last saw of a reactive store, for the inspector.
    pub fn state_graph(&self) -> &[crate::GraphNode] {
        &self.state_graph
    }
    /// The node that has keyboard focus, if any.
    pub fn focused(&self) -> Option<NodeId> {
        self.focus.current
    }

    /// Whether the node is being held down, by pointer, touch or keyboard.
    pub fn pressed(&self, id: NodeId) -> bool {
        (self.pointer.captured == Some(id) && self.pointer.hovered == Some(id))
            || self.touch_pressed(id)
            || self
                .keyboard_pressed
                .is_some_and(|(pressed, _)| pressed == id)
    }

    /// The node the pointer is over, as [`Context::hit_test`] finds it, if any.
    /// It follows pointer events, and is worked out again after a frame's layout
    /// and after scrolling. Cleared when the pointer leaves the window.
    pub fn hovered(&self) -> Option<NodeId> {
        self.pointer.hovered
    }
    /// The node that took the pointer press that is still held, if any. A
    /// slider, a divider or a text selection goes on following the pointer
    /// outside the node's bounds; a button is activated only if the release is
    /// over it. Cleared by the release and by the window losing focus.
    pub fn captured(&self) -> Option<NodeId> {
        self.pointer.captured
    }
    /// The ordered primitives of the last painted frame, in painter order, for a
    /// renderer to draw.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }
    /// What the latest frame did and how long its phases took; see
    /// [`FrameStats`].
    pub fn stats(&self) -> FrameStats {
        self.stats
    }
    /// How many nodes the tree holds, the root included.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// The root node, which fills the window and is never removed.
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// Conservative logical damage from the most recent declaration, which the
    /// renderers use to limit what they redraw. Changes that overlap or nearly
    /// touch share a rectangle, and there are never more than eight.
    pub fn damage_regions(&self) -> &[Rect] {
        &self.damage
    }

    /// How many parents a node has, for choosing the innermost of two.
    pub(crate) fn depth(&self, id: NodeId) -> usize {
        let mut depth = 0;
        let mut next = self.nodes.get(&id).and_then(|node| node.parent);
        while let Some(current) = next {
            depth += 1;
            next = self.nodes.get(&current).and_then(|node| node.parent);
        }
        depth
    }

    /// Bindings the user changed, by command id. `None` unbinds a command.
    pub fn set_binding(&mut self, id: impl Into<String>, shortcut: Option<Shortcut>) {
        self.bindings.insert(id.into(), shortcut);
        self.pending |= Dirty::PAINT;
        self.view_stale = true;
    }

    /// Forgets every binding set with [`Context::set_binding`], so each command
    /// uses the shortcut it was declared with again.
    pub fn clear_bindings(&mut self) {
        self.bindings.clear();
        self.view_stale = true;
    }

    /// What the user bound a command to, when anything.
    pub fn binding(&self, id: &str) -> Option<&Option<Shortcut>> {
        self.bindings.get(id)
    }
}
