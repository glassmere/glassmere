//! The `Context` a host starts from and what it sets and reads on it: the
//! defaults, theme, stylesheet, direction and bindings, and the accessors for
//! focus, hover, the scene and statistics. The struct itself is in `tree`.

use super::*;

impl Default for Context {
    fn default() -> Self {
        let mut layout = taffy::TaffyTree::new();
        layout.disable_rounding();
        let config = Config::default();
        let style = Style::default();
        let layout_id = layout
            .new_leaf(style.layout(Flow::Column))
            .expect("new root layout");
        let root = NodeId(1);
        let node = Node::new(
            WidgetKey::Named("$root".into()),
            Kind::Column,
            None,
            style,
            layout_id,
            ResolvedText::from_theme(&config.theme),
        );
        Self {
            nodes: crate::collections::FastMap::from_iter([(root, node)]),
            layout,
            root,
            frame: 0,
            cuts: core::cell::RefCell::default(),
            layout_run: 0,
            next_id: 2,
            focus: focus_state::FocusState::default(),
            pending: Dirty::all(),
            stats: FrameStats::default(),
            pointer: pointer::PointerState::default(),
            diagnostic: diagnostics::DiagnosticState::new(),
            toast: toasts::ToastState::default(),
            state_graph: Vec::new(),
            now: Duration::ZERO,
            widget_states: HashMap::new(),
            paint: PaintState::default(),
            census: Census::default(),
            declaration: Declaration::default(),
            dispatch: Dispatch::default(),
            overlays: Overlays::default(),
            input: InputState::default(),
            touch: TouchState::default(),
            host: HostLink::default(),
            #[cfg(feature = "std")]
            files: FileState::default(),
            window: WindowState::default(),
            config,
            animation: AnimationState::default(),
            collections: CollectionState::default(),
            redeclare: Redeclare::default(),
            watch: Watch::default(),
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
        self.window.zoom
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
        if self.window.zoom == zoom {
            return false;
        }
        self.window.zoom = zoom;
        true
    }

    /// The design tokens in use, after any installed style sheet has been
    /// applied to them. See [`Context::set_theme`].
    pub fn theme(&self) -> &Theme {
        &self.config.theme
    }
    /// The design tokens before a style sheet's are applied to them: what
    /// [`Context::set_theme`] was given last. A host that shows another theme
    /// for a while keeps this one to put back, not [`Context::theme`], which
    /// would carry the sheet's tokens into the theme.
    pub fn base_theme(&self) -> &Theme {
        &self.config.base_theme
    }
    /// Switches design tokens at runtime. Paint is regenerated; layout only
    /// when the resolved fonts change.
    pub fn set_theme(&mut self, theme: Theme) {
        let base = self.base_of(theme);
        let theme = self.config.stylesheet.apply_tokens_to(&base);
        self.config.base_theme = base;
        if self.config.theme == theme {
            return;
        }
        // A colour from the theme, the one the window is cleared to among
        // them, changes no node that a renderer would be told about, so the
        // whole window is damaged, unless only the name differs.
        let renamed = Theme {
            name: self.config.theme.name.clone(),
            ..theme.clone()
        } == self.config.theme;
        if !renamed {
            self.damage_scene();
        }
        self.config.theme = theme;
        self.repaint_all();
    }

    /// `theme`, or the installed style sheet's base theme in its place: what
    /// the sheet's tokens apply to. While high contrast is on the sheet's
    /// tokens apply but its base theme does not, which would put the
    /// application's own colours back.
    fn base_of(&self, theme: Theme) -> Theme {
        match &self.config.stylesheet.theme {
            Some(base) if !self.config.high_contrast => base.clone(),
            _ => theme,
        }
    }

    /// Whether the system asks for high contrast and the host follows it:
    /// the host shows a high-contrast theme then, and controls have a border.
    /// A widget that paints itself reads it as `PaintCx::high_contrast`.
    #[must_use]
    pub fn high_contrast(&self) -> bool {
        self.config.high_contrast
    }

    /// Turns the high-contrast look on or off: a border round every control
    /// that has none of its own, and, while it is on, `Effects::set_theme` and
    /// a style sheet's base theme leave the theme alone. The host sets it
    /// together with `Theme::high_contrast`, as it sets
    /// [`Context::set_reduced_motion`].
    pub fn set_high_contrast(&mut self, on: bool) {
        if self.config.high_contrast != on {
            self.config.high_contrast = on;
            // Borders come and go on nodes that nothing else changes.
            self.damage_scene();
            self.repaint_all();
        }
    }

    /// Everything repaints and the accessibility tree is rebuilt: what a new
    /// theme or a new language needs.
    pub(crate) fn repaint_all(&mut self) {
        for node in self.nodes.values_mut() {
            node.paint_cache = None;
        }
        // A kept row was declared from the theme and the language.
        self.declaration.row_hashes.clear();
        self.pending |= Dirty::STYLE | Dirty::PAINT | Dirty::ACCESSIBILITY;
        self.redeclare.view_stale = true;
        self.redeclare.looks += 1;
    }
    /// The style sheet installed with [`Context::set_stylesheet`]: the named
    /// classes that `Style` can refer to, and the base theme and theme tokens
    /// it declares.
    pub fn stylesheet(&self) -> &StyleSheet {
        &self.config.stylesheet
    }
    /// Whether Left and Right move on screen (the default) or in reading
    /// order inside bidirectional text. Applies to every text editor.
    pub fn set_caret_movement(&mut self, movement: crate::CaretMovement) {
        self.config.caret_movement = movement;
    }

    /// The pointer shown over a widget that takes a press (a button, a
    /// check box, a tab, a link) when no `Style::cursor` says otherwise: a
    /// hand (`Cursor::Pointer`) by default. `Cursor::Default` is what a
    /// browser shows over a button, for an application that wants the
    /// web's behaviour everywhere without styling every node. Text fields keep
    /// their I-beam and dividers their resize pointers.
    pub fn set_pressable_cursor(&mut self, cursor: crate::Cursor) {
        self.config.pressable_cursor = cursor;
    }

    /// The pointer shown over widgets that take a press; see
    /// [`Context::set_pressable_cursor`].
    pub fn pressable_cursor(&self) -> crate::Cursor {
        self.config.pressable_cursor
    }

    /// Whether Left and Right move on screen or in reading order inside
    /// bidirectional text; see [`Context::set_caret_movement`].
    pub fn caret_movement(&self) -> crate::CaretMovement {
        self.config.caret_movement
    }

    /// The direction of the whole window; subtrees override it with
    /// `Style::direction`. Layout, text alignment and widget internals follow.
    ///
    /// # Panics
    ///
    /// Panics if the root has no layout node, which would be a bug in this
    /// crate.
    pub fn set_direction(&mut self, direction: crate::Direction) {
        if self.config.direction == direction {
            return;
        }
        self.config.direction = direction;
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
        self.declaration.row_hashes.clear();
        // A node can mirror what it draws without moving.
        self.damage_scene();
        self.pending |= Dirty::all();
        self.redeclare.view_stale = true;
    }

    /// The direction of the whole window; see [`Context::set_direction`].
    pub fn direction(&self) -> crate::Direction {
        self.config.direction
    }

    /// The text the theme gives a view that sets nothing: what `Ui::text_style`
    /// starts from.
    pub(crate) fn base_text(&self) -> ResolvedText {
        self.root_text()
    }

    pub(super) fn root_text(&self) -> ResolvedText {
        ResolvedText {
            direction: self.config.direction,
            ..ResolvedText::from_theme(&self.config.theme)
        }
    }

    /// Installs named classes and, if the sheet declares one, its theme.
    pub fn set_stylesheet(&mut self, sheet: StyleSheet) {
        self.config.stylesheet = sheet;
        self.set_theme(self.config.base_theme.clone());
        // The classes may differ under the same theme, and what was kept was
        // declared from the old ones.
        self.repaint_all();
        self.config.style_warnings.clear();
        self.pending |= Dirty::PAINT;
        self.redeclare.view_stale = true;
    }
    /// What this window's tree, scene and caches occupy. Walks every node,
    /// so ask for it when an inspector is open rather than every frame.
    pub fn memory(&self) -> MemoryReport {
        let mut report = MemoryReport {
            nodes: self.nodes.len(),
            node_bytes: self.nodes.len() * core::mem::size_of::<Node>(),
            scene_primitives: self.paint.scene.primitives.len(),
            scene_bytes: self.paint.scene.primitives.len() * core::mem::size_of::<Primitive>(),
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
        for loaded in self.files.images.values() {
            report.images += 1;
            report.image_bytes += loaded.bytes();
        }
        report
    }

    /// Unknown class names requested, and what `Ui::style_warning` was given,
    /// since the stylesheet was installed.
    pub fn style_warnings(&self) -> &[String] {
        &self.config.style_warnings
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
                .input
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
        &self.paint.scene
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
        &self.paint.damage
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
        let id = id.into();
        if self.config.bindings.get(&id) != Some(&shortcut) {
            self.config.bindings.insert(id, shortcut);
            // A kept row or memo shows the shortcut it was declared with.
            self.repaint_all();
        }
    }

    /// Forgets every binding set with [`Context::set_binding`], so each command
    /// uses the shortcut it was declared with again.
    pub fn clear_bindings(&mut self) {
        if !self.config.bindings.is_empty() {
            self.config.bindings.clear();
            self.repaint_all();
        }
    }

    /// What the user bound a command to, when anything.
    pub fn binding(&self, id: &str) -> Option<&Option<Shortcut>> {
        self.config.bindings.get(id)
    }
}
