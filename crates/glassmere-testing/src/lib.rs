//! Headless harness, semantic finders and text snapshots for UI tests.
#![warn(missing_docs)]

use glassmere_core::{
    Action, App, AppDriver, Context, Event, FrameStats, Key, Modifiers, MonospaceMeasurer, NodeId,
    NodeSnapshot, PointerButton, Shortcut, ShortcutKey, TextEdit,
};
use glassmere_scene::{
    Brush, Cap, Color, Corners, Fill, FillRule, GradientStop, Join, Point, Primitive, Rect, Size,
    Stroke,
};
use std::{
    any::Any,
    path::Path,
    sync::mpsc::{Receiver, TrySendError, sync_channel},
    time::{Duration, Instant},
};

/// How long [`Harness::settle`] waits for a job or a channel before it gives up.
const SETTLE_TIMEOUT: Duration = Duration::from_secs(10);
/// The step of the clock [`Harness::settle`] animates with, a 60 Hz frame.
const FRAME: Duration = Duration::from_millis(16);
/// How many frames [`Harness::settle`] animates before it gives up.
const MAX_FRAMES: u32 = 1_000;

/// Erases the app's message type, so `Harness<S>` needs no bound on `S`.
struct Runner<S> {
    /// An `AppDriver` for the app's message type.
    driver: Box<dyn Any>,
    frame: fn(&mut S, &mut dyn Any, &mut Context, Size) -> FrameStats,
    /// Holds a token when the driver asked its host for a frame, as a job or a
    /// channel does when it delivers.
    woken: Receiver<()>,
}

/// Owns an application, declares through a real `Context` with
/// synthetic text metrics, and drives it through the same input paths as a host.
pub struct Harness<S> {
    state: S,
    runner: Runner<S>,
    context: Context,
    size: Size,
    stats: FrameStats,
}

impl<S> Harness<S> {
    fn start(size: Size, state: S, runner: Runner<S>) -> Self {
        let mut harness = Self {
            state,
            runner,
            context: Context::new(),
            size,
            stats: FrameStats::default(),
        };
        harness.run();
        harness
    }

    /// One batch: the app updates on the batch's messages and declares at
    /// most once. Returns what the batch did.
    pub fn run(&mut self) -> FrameStats {
        let Runner { driver, frame, .. } = &mut self.runner;
        let stats = frame(&mut self.state, &mut **driver, &mut self.context, self.size);
        self.stats = stats;
        stats
    }

    /// What the last batch did.
    pub fn stats(&self) -> FrameStats {
        self.stats
    }

    /// The application under test, for assertions on its plain fields.
    pub fn state(&self) -> &S {
        &self.state
    }
    /// The framework context the app was declared into, for anything the finders do not cover.
    pub fn context(&self) -> &Context {
        &self.context
    }
    /// Moves the host clock the context reads for timed behaviour, such as a
    /// grid's filter delay. It does not run a batch, and the harness never
    /// moves the clock by itself.
    pub fn set_now(&mut self, now: std::time::Duration) {
        self.context.set_now(now);
    }
    /// Moves the clock [`set_now`](Self::set_now) sets forward by `by`, and
    /// runs one batch: a grid's filter delay passes, an animation takes its
    /// next step.
    pub fn advance(&mut self, by: Duration) -> FrameStats {
        self.context.set_now(self.context.now() + by);
        self.run()
    }
    /// Resizes the window the app is declared into, and runs one batch.
    pub fn resize(&mut self, size: Size) -> FrameStats {
        self.size = size;
        self.run()
    }

    /// The node reached from the root by `path`, one key per level; an empty
    /// path is the root. A key is what [`Ui::keyed`](glassmere_core::Ui::keyed)
    /// gave, or the call site `file.rs:line:column` of a node declared without
    /// one, as [`path`](Self::path) shows it.
    ///
    /// # Panics
    ///
    /// Panics when a level has no child with the key, listing the keys that
    /// level does have.
    #[track_caller]
    pub fn find(&self, path: &[&str]) -> NodeId {
        let mut id = self.context.root();
        for (depth, key) in path.iter().enumerate() {
            let children = self
                .context
                .node(id)
                .map(|node| node.children)
                .unwrap_or_default();
            let keys: Vec<String> = children
                .iter()
                .filter_map(|child| self.context.details(*child).map(|details| details.key))
                .collect();
            let Some((child, _)) = children
                .into_iter()
                .zip(&keys)
                .find(|(_, candidate)| *candidate == key)
            else {
                panic!(
                    "no child {key:?} under {:?}; available: {keys:?}",
                    &path[..depth]
                )
            };
            id = child;
        }
        id
    }

    /// The unique node whose semantic label is exactly `label`; the root is
    /// not searched. The label a [`form_field`](glassmere_core::Ui::form_field)
    /// shows does not count when the field's control has the label too: the
    /// control is the node.
    ///
    /// # Panics
    ///
    /// Panics when no node has it, listing the nodes whose label contains
    /// `label`, and when more than one does, listing their paths.
    #[track_caller]
    pub fn by_label(&self, label: &str) -> NodeId {
        let matches = self.labelled(label);
        match matches.as_slice() {
            [(id, _)] => *id,
            [] => {
                let near: Vec<_> = self
                    .snapshots()
                    .filter(|node| node.semantics.label.contains(label))
                    .map(|node| format!("{:?} at {}", node.semantics.label, self.path(node.id)))
                    .collect();
                panic!("no node labelled {label:?}; near matches: {near:?}")
            }
            many => {
                let paths: Vec<_> = many.iter().map(|(_, path)| path.clone()).collect();
                panic!("label {label:?} is ambiguous: {paths:?}")
            }
        }
    }
    /// The unique node whose semantic label is exactly `label`, or `None` when there is not exactly one. [`by_label`](Self::by_label) panics instead.
    pub fn query_label(&self, label: &str) -> Option<NodeId> {
        let matches = self.labelled(label);
        (matches.len() == 1).then(|| matches[0].0)
    }
    /// The nodes labelled `label`, but for a form field's label when the
    /// control it names is one too: the control is the match.
    fn labelled(&self, label: &str) -> Vec<(NodeId, String)> {
        let found: Vec<_> = self
            .snapshots()
            .filter(|node| node.semantics.label == label)
            .collect();
        found
            .iter()
            .filter(|node| !found.iter().any(|named| named.labelled_by == Some(node.id)))
            .map(|node| (node.id, self.path(node.id)))
            .collect()
    }
    fn snapshots(&self) -> impl Iterator<Item = NodeSnapshot> + '_ {
        let root = self.context.root();
        self.context
            .snapshots()
            .into_iter()
            .filter(move |node| node.id != root)
    }
    /// The keys from the root's child down to `id`, joined by `/`, such as
    /// `page/actions/save`; empty for the root. A node declared without an
    /// explicit key contributes its call site, `file.rs:line:column`.
    pub fn path(&self, id: NodeId) -> String {
        let mut keys = Vec::new();
        let mut next = Some(id);
        while let Some(id) = next.filter(|id| *id != self.context.root()) {
            keys.push(self.context.details(id).map(|d| d.key).unwrap_or_default());
            next = self.context.node(id).and_then(|node| node.parent);
        }
        keys.reverse();
        keys.join("/")
    }

    /// Delivers one raw input event to the context and returns what
    /// [`Context::event`] returns. It does not run a batch: the next
    /// [`run`](Self::run), or helper that runs one, handles it.
    pub fn event(&mut self, event: Event) -> bool {
        self.context.event(event)
    }
    /// Performs an accessibility action on a node, as assistive technology
    /// would, and returns what [`Context::action`] returns. Like
    /// [`event`](Self::event), it does not run a batch.
    pub fn action(&mut self, id: NodeId, action: Action) -> bool {
        self.context.action(id, action)
    }
    /// Asks the node to take keyboard focus with `Action::Focus`, and runs one
    /// batch. A node that cannot take focus leaves the focus where it was.
    pub fn focus(&mut self, id: NodeId) -> FrameStats {
        self.context.action(id, Action::Focus);
        self.run()
    }
    /// Moves the pointer to the centre of the node's bounds, and runs one
    /// batch. Panics if `id` is not a live node.
    #[track_caller]
    pub fn hover(&mut self, id: NodeId) -> FrameStats {
        self.context.event(Event::pointer_moved(self.center(id)));
        self.run()
    }
    /// Moves the pointer to the centre of the node's bounds, presses and
    /// releases the primary button, and runs one batch. Panics if `id` is not
    /// a live node.
    #[track_caller]
    pub fn click(&mut self, id: NodeId) -> FrameStats {
        self.click_with(id, PointerButton::Primary, Modifiers::default())
    }
    /// [`click`](Self::click) with `button` and `modifiers`: a middle click,
    /// or Ctrl and a click. Only event areas and widgets of the application's
    /// own hear a button other than the primary one.
    #[track_caller]
    pub fn click_with(
        &mut self,
        id: NodeId,
        button: PointerButton,
        modifiers: Modifiers,
    ) -> FrameStats {
        self.context.event(Event::PointerMoved {
            position: self.center(id),
            modifiers,
        });
        self.context.event(Event::PointerDown { button, modifiers });
        self.context.event(Event::PointerUp { button, modifiers });
        self.run()
    }
    /// Presses and releases `key` as the winit host does, and runs one batch.
    /// The press is offered first as an [`Event::Shortcut`], so a command bound
    /// to the key runs; only if nothing takes it does the focused widget get a
    /// key down (not a repeat, no modifier held). The key up follows either way.
    /// While an input method composes text it has the keys: no command is
    /// offered one, and only Escape and Tab reach the widget.
    pub fn press(&mut self, key: Key) -> FrameStats {
        self.press_with(key, Modifiers::default())
    }
    /// [`press`](Self::press) with Shift held.
    pub fn press_shift(&mut self, key: Key) -> FrameStats {
        self.press_with(
            key,
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        )
    }
    /// [`press`](Self::press) with `modifiers` held: Alt and F4, or a command
    /// bound to Ctrl and an arrow key. Shift and F10 is the context menu key. A
    /// character key, which `Key` does not name, goes through
    /// [`press_shortcut`](Self::press_shortcut).
    ///
    /// The keys that a host turns into an edit of the focused field, such as
    /// Ctrl and an arrow to move by a word, are not translated here: deliver the
    /// [`Event::Text`] or [`Event::Editor`] with [`event`](Self::event).
    pub fn press_with(&mut self, key: Key, modifiers: Modifiers) -> FrameStats {
        self.press_shortcut(&Shortcut {
            key: ShortcutKey::Named(key),
            control: modifiers.control,
            alt: modifiers.alt,
            shift: modifiers.shift,
            super_key: modifiers.super_key,
        })
    }
    /// Presses the key and the modifiers of `shortcut` as
    /// [`press_with`](Self::press_with) does, and runs one batch: pass
    /// `Shortcut::primary('s')` to press Ctrl+S (Command+S on macOS), which no
    /// `Key` names. A character key has no key events, so when no command
    /// takes it nothing else happens; [`type_text`](Self::type_text) types.
    pub fn press_shortcut(&mut self, shortcut: &Shortcut) -> FrameStats {
        let menu = shortcut.shift && shortcut.key == ShortcutKey::Named(Key::F(10));
        let composing = self.context.composing_text();
        let taken = !menu && !composing && self.context.event(Event::Shortcut(shortcut.clone()));
        if let ShortcutKey::Named(key) = shortcut.key {
            if menu || (!taken && (!composing || matches!(key, Key::Escape | Key::Tab))) {
                self.context.event(Event::KeyDown {
                    key: if menu { Key::ContextMenu } else { key },
                    modifiers: Modifiers {
                        control: shortcut.control,
                        alt: shortcut.alt,
                        shift: shortcut.shift,
                        super_key: shortcut.super_key,
                    },
                    repeat: false,
                });
            }
            self.context.event(Event::KeyUp(key));
        }
        self.run()
    }
    /// Delivers `text` as one `TextEdit::Insert` for the focused text field,
    /// and runs one batch.
    pub fn type_text(&mut self, text: &str) -> FrameStats {
        self.context
            .event(Event::Text(TextEdit::Insert(text.into())));
        self.run()
    }
    /// The node's bounds in window coordinates, as the last batch laid them out.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not a live node.
    #[track_caller]
    pub fn bounds(&self, id: NodeId) -> Rect {
        let Some(node) = self.context.node(id) else {
            panic!("{id:?} is not a live node")
        };
        node.bounds
    }
    /// The centre of the node's [`bounds`](Self::bounds), where
    /// [`click`](Self::click) puts the pointer.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not a live node.
    #[track_caller]
    pub fn center(&self, id: NodeId) -> Point {
        let bounds = self.bounds(id);
        Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        }
    }

    /// One line per node below the root, each parent before its children and
    /// indented two spaces per level: `key kind role "label"`, then
    /// ` [disabled]` and ` [focusable]` where they apply. The key is the one
    /// given to `Ui::keyed`, or `#n` for a node without one, `n` being its
    /// place among its siblings, so that a snapshot does not name a source
    /// line.
    pub fn snapshot_tree(&self) -> String {
        self.lines(|prefix, _| prefix.to_owned())
    }
    /// The [`snapshot_tree`](Self::snapshot_tree) lines, each followed by
    /// `@ x,y w×h`, the node's bounds in logical pixels to one decimal, and by
    /// `clip x,y w×h` when the clip, written the same way, differs from the
    /// bounds.
    pub fn snapshot_layout(&self) -> String {
        self.lines(|prefix, node| {
            let mut line = format!("{prefix} @ {}", rect(node.bounds));
            if rect(node.clip) != rect(node.bounds) {
                line += &format!(" clip {}", rect(node.clip));
            }
            line
        })
    }
    /// One line per node, indented as in [`snapshot_tree`](Self::snapshot_tree)
    /// but without the key and kind: `Role "label"`, then `value="…"`,
    /// `checked=`, `selected=`, `expanded=`, `number=` (one decimal), `live=`,
    /// `description="…"`, `shortcut="…"`, `orientation=`, `collection=index/total` (with
    /// `level=` below the top level, `column=`, `columns=` and `sort=`),
    /// `drag=` (`source`, `drop` and `dragging`, joined by `+`) and
    /// `selection=anchor..cursor` for the fields the node has, then
    /// ` [focused]`, ` [disabled]`, ` [modal]`, ` [invalid]` and ` [required]`
    /// where they apply.
    pub fn snapshot_accessibility(&self) -> String {
        self.lines(|_, node| {
            let mut line = format!("{:?} {:?}", node.semantics.role, node.semantics.label);
            if let Some(value) = &node.value {
                line += &format!(" value={value:?}");
            }
            for (name, flag) in [
                ("checked", node.checked),
                ("selected", node.selected),
                ("expanded", node.expanded),
            ] {
                if let Some(flag) = flag {
                    line += &format!(" {name}={flag}");
                }
            }
            if let Some(numeric) = node.numeric {
                line += &format!(" number={:.1}", numeric.value);
            }
            line += &more_fields(node);
            for (name, set) in [
                ("focused", node.focused),
                ("disabled", node.semantics.disabled),
                ("modal", node.modal),
                ("invalid", node.invalid),
                ("required", node.required),
            ] {
                if set {
                    line += &format!(" [{name}]");
                }
            }
            line
        })
    }
    fn lines(&self, format: impl Fn(&str, &NodeSnapshot) -> String) -> String {
        let root = self.context.root();
        let mut out = String::new();
        for node in self.context.snapshots() {
            if node.id == root {
                continue;
            }
            let depth = std::iter::successors(node.parent, |parent| {
                self.context.node(*parent).and_then(|parent| parent.parent)
            })
            .take_while(|ancestor| *ancestor != root)
            .count();
            let details = self.context.details(node.id).unwrap();
            // A call-site key names a source line, which moves whenever the
            // file is edited; the place among siblings keeps snapshots stable.
            let key = if details.explicit {
                details.key
            } else {
                let index = node
                    .parent
                    .and_then(|parent| self.context.node(parent))
                    .and_then(|parent| parent.children.iter().position(|id| *id == node.id))
                    .unwrap_or_default();
                format!("#{index}")
            };
            let mut prefix = format!(
                "{} {} {:?} {:?}",
                key, details.kind, node.semantics.role, node.semantics.label
            );
            if node.semantics.disabled {
                prefix += " [disabled]";
            }
            if node.semantics.focusable {
                prefix += " [focusable]";
            }
            out += &"  ".repeat(depth);
            out += &format(&prefix, &node);
            out.push('\n');
        }
        out
    }
    /// The scene's primitives, one per line in paint order, indented one level
    /// for each enclosing `PushClip` or `PushLayer`.
    pub fn snapshot_scene(&self) -> String {
        let mut out = String::new();
        let mut depth = 0usize;
        for primitive in &self.context.scene().primitives {
            if matches!(primitive, Primitive::PopClip | Primitive::PopLayer) {
                depth = depth.saturating_sub(1);
            }
            out += &"  ".repeat(depth);
            out += &describe(primitive);
            out.push('\n');
            if matches!(
                primitive,
                Primitive::PushClip(_) | Primitive::PushLayer { .. }
            ) {
                depth += 1;
            }
        }
        out
    }
}

/// One line that tells a primitive apart from the others in a snapshot.
#[expect(
    clippy::too_many_lines,
    reason = "one arm for each kind of primitive, and a new kind is one more"
)]
fn describe(primitive: &Primitive) -> String {
    match primitive {
        Primitive::Quad {
            rect: r,
            color,
            radius,
        } => format!("Quad {} {} r={radius:.1}", rect(*r), color.hex()),
        Primitive::RoundedQuad {
            rect: r,
            color,
            corners,
        } => rounded_quad_line(*r, *color, *corners),
        Primitive::Gradient {
            rect: r,
            radius,
            from,
            to,
            stops,
            radial,
        } => gradient_line(*r, *radius, *from, *to, stops, *radial),
        Primitive::Shadow {
            rect: r,
            radius,
            color,
            blur,
            spread,
            offset,
            inset,
        } => format!(
            "Shadow {} r={radius:.1} {} blur={blur:.1} spread={spread:.1} at={:.1},{:.1}{}",
            rect(*r),
            color.hex(),
            offset.x,
            offset.y,
            if *inset { " inset" } else { "" }
        ),
        Primitive::Custom { rect: r, id } => format!("Custom {} #{id}", rect(*r)),
        Primitive::Path { path, fill, stroke } => path_line(path, fill.as_ref(), stroke.as_ref()),
        Primitive::Text {
            rect: r,
            text,
            font_size,
            color,
        } => format!("Text {} {font_size:.1} {text:?} {}", rect(*r), color.hex()),
        Primitive::StyledText {
            rect: r,
            text,
            style,
            color,
        } => format!(
            "StyledText {} {:.1} {:?} {text:?} {}",
            rect(*r),
            style.font_size,
            style.family,
            color.hex()
        ),
        Primitive::RichText {
            rect: r,
            spans,
            style,
            color,
        } => format!(
            "RichText {} {:.1} {:?} {:?} {}",
            rect(*r),
            style.font_size,
            style.family,
            spans
                .iter()
                .map(|span| span.text.as_str())
                .collect::<String>(),
            color.hex()
        ),
        Primitive::Image {
            rect: r,
            image,
            source,
            tint,
            radius,
        } => format!(
            "Image {} {}x{}{} source={} r={radius:.1}{}",
            rect(*r),
            image.size().width,
            image.size().height,
            if image.is_vector() { " vector" } else { "" },
            rect(*source),
            tint.map_or_else(String::new, |tint| format!(" tint={}", tint.hex()))
        ),
        Primitive::PushClip(r) => format!("PushClip {}", rect(*r)),
        Primitive::PopClip => "PopClip".into(),
        Primitive::PushLayer {
            bounds,
            opacity,
            transform: t,
        } => format!(
            "PushLayer {} opacity={opacity:.2} transform=[{:.3} {:.3} {:.3} {:.3} {:.1} {:.1}]",
            rect(*bounds),
            t.a,
            t.b,
            t.c,
            t.d,
            t.e,
            t.f
        ),
        Primitive::PopLayer => "PopLayer".into(),
        other => format!("{other:?}"),
    }
}

/// The fields of a node that only some nodes have, as `snapshot_accessibility`
/// prints them after its number.
fn more_fields(node: &NodeSnapshot) -> String {
    let mut out = String::new();
    if let Some(live) = node.live {
        out += &format!(" live={live:?}");
    }
    if let Some(description) = &node.description {
        out += &format!(" description={description:?}");
    }
    if let Some(shortcut) = &node.shortcut {
        out += &format!(" shortcut={shortcut:?}");
    }
    if let Some(axis) = node.orientation {
        out += &format!(" orientation={axis:?}");
    }
    if let Some(info) = node.collection {
        out += &format!(" collection={}/{}", info.index, info.total);
        if info.level > 1 {
            out += &format!(" level={}", info.level);
        }
        if let Some(column) = info.column {
            out += &format!(" column={column}");
        }
        if let Some(columns) = info.columns {
            out += &format!(" columns={columns}");
        }
        if let Some(sort) = info.sort {
            out += &format!(" sort={sort:?}");
        }
    }
    if let Some(drag) = node.drag {
        let parts: Vec<&str> = [
            ("source", drag.source),
            ("drop", drag.can_drop),
            ("dragging", drag.dragging),
        ]
        .into_iter()
        .filter_map(|(name, set)| set.then_some(name))
        .collect();
        if !parts.is_empty() {
            out += &format!(" drag={}", parts.join("+"));
        }
    }
    if let Some(selection) = node.text_selection {
        out += &format!(" selection={}..{}", selection.anchor, selection.cursor);
    }
    out
}

/// The line for a rounded quad: its four radii, clockwise from the top left.
fn rounded_quad_line(r: Rect, color: Color, corners: Corners) -> String {
    format!(
        "RoundedQuad {} {} r={:.1},{:.1},{:.1},{:.1}",
        rect(r),
        color.hex(),
        corners.top_left,
        corners.top_right,
        corners.bottom_right,
        corners.bottom_left
    )
}

/// The line of a gradient.
fn gradient_line(
    r: Rect,
    radius: f32,
    from: Point,
    to: Point,
    stops: &[GradientStop],
    radial: bool,
) -> String {
    format!(
        "Gradient {} r={radius:.1} {}{:.2},{:.2}..{:.2},{:.2} {}",
        rect(r),
        if radial { "radial " } else { "" },
        from.x,
        from.y,
        to.x,
        to.y,
        stops
            .iter()
            .map(|stop| format!("{:.2}:{}", stop.at, stop.color.hex()))
            .collect::<Vec<_>>()
            .join(" ")
    )
}

/// The line of a path: its shape, fill and stroke.
fn path_line(path: &glassmere_scene::Path, fill: Option<&Fill>, stroke: Option<&Stroke>) -> String {
    format!(
        "Path {} segments={}{}{}",
        rect(path.bounds()),
        path.segments().len(),
        fill.as_ref().map_or_else(String::new, |fill| format!(
            " fill={}{}",
            match &fill.brush {
                Brush::Solid(color) => color.hex(),
                Brush::Linear { .. } => "linear".to_string(),
                Brush::Radial { .. } => "radial".to_string(),
                _ => "unknown".to_string(),
            },
            if fill.rule == FillRule::EvenOdd {
                " even-odd"
            } else {
                ""
            }
        )),
        stroke.as_ref().map_or_else(String::new, |stroke| format!(
            " stroke={:.1} {}{}{}{}",
            stroke.width,
            stroke.color.hex(),
            if stroke.join == Join::Miter {
                String::new()
            } else {
                format!(" join={:?}", stroke.join)
            },
            if stroke.cap == Cap::Butt {
                String::new()
            } else {
                format!(" cap={:?}", stroke.cap)
            },
            stroke
                .dash
                .as_ref()
                .map_or_else(String::new, |dash| format!(" dash={:?}", dash.lengths))
        ))
    )
}

fn rect(r: Rect) -> String {
    format!("{:.1},{:.1} {:.1}×{:.1}", r.x, r.y, r.width, r.height)
}

impl<A: App> Harness<A> {
    /// Runs `app` on a real `Context` with synthetic text metrics, and runs
    /// its first batch. Each input helper is one batch, which updates on its
    /// messages and declares the view at most once.
    ///
    /// ```
    /// use glassmere_core::{App, Button, Effects, Ui};
    /// use glassmere_scene::Size;
    /// use glassmere_testing::Harness;
    ///
    /// #[derive(Default)]
    /// struct Counter {
    ///     clicks: u32,
    /// }
    ///
    /// impl App for Counter {
    ///     type Message = ();
    ///
    ///     fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {
    ///         self.clicks += 1;
    ///     }
    ///
    ///     fn view(&self, ui: &mut Ui<'_, ()>) {
    ///         ui.button(Button::new("Count").on_click(()));
    ///     }
    /// }
    ///
    /// let mut harness = Harness::app(Size::new(200.0, 100.0), Counter::default());
    /// let button = harness.by_label("Count");
    /// harness.click(button);
    /// assert_eq!(harness.state().clicks, 1);
    /// ```
    pub fn app(size: Size, app: A) -> Self {
        let (wake, woken) = sync_channel(1);
        let wake = move || !matches!(wake.try_send(()), Err(TrySendError::Disconnected(())));
        Self::start(
            size,
            app,
            Runner {
                driver: Box::new(AppDriver::<A::Message>::new(wake)),
                frame: app_frame::<A>,
                woken,
            },
        )
    }

    /// Runs `update` with `message`, applies what it asked for, and declares
    /// if the view needs to: one batch.
    pub fn send(&mut self, message: A::Message) -> FrameStats {
        if let Some(driver) = self.driver() {
            driver.send(message);
        }
        self.run()
    }
    /// Runs batches until there is nothing left to deliver or animate, and
    /// returns what the last one did. A job started with `Effects::spawn` has
    /// ended and its results have reached `update`, so have the values already
    /// sent on a channel, and the context asks for no more frames. A job the
    /// batches wait for is waited for as long as it runs, up to ten seconds,
    /// blocking until it delivers or ends, not polling; an animation
    /// takes its steps on the clock of [`advance`](Self::advance), a 60 Hz
    /// frame at a time, so it ends at once in real time.
    ///
    /// It cannot know of a thread that has not sent yet: a test that sends
    /// from its own thread waits for that thread first.
    ///
    /// ```
    /// # use glassmere_core::{App, Effects, Ui};
    /// # use glassmere_scene::Size;
    /// # use glassmere_testing::Harness;
    /// #[derive(Clone, Debug)]
    /// enum Msg {
    ///     Load,
    ///     Loaded(u32),
    /// }
    ///
    /// #[derive(Default)]
    /// struct Page {
    ///     loaded: Option<u32>,
    /// }
    ///
    /// impl App for Page {
    ///     type Message = Msg;
    ///
    ///     fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
    ///         match message {
    ///             Msg::Load => {
    ///                 effects.spawn(
    ///                     "load",
    ///                     |out| {
    ///                         out.send_blocking(7).ok();
    ///                     },
    ///                     Msg::Loaded,
    ///                 );
    ///             }
    ///             Msg::Loaded(value) => self.loaded = Some(value),
    ///         }
    ///     }
    ///
    ///     fn view(&self, ui: &mut Ui<'_, Msg>) {
    ///         ui.label("page");
    ///     }
    /// }
    ///
    /// let mut harness = Harness::app(Size::new(200.0, 100.0), Page::default());
    /// harness.send(Msg::Load);
    /// harness.settle();
    /// assert_eq!(harness.state().loaded, Some(7));
    /// ```
    ///
    /// # Panics
    ///
    /// Panics, saying which, when a job or a channel still has something
    /// pending after ten seconds, or the context still asks for a frame after
    /// a thousand of them.
    #[track_caller]
    pub fn settle(&mut self) -> FrameStats {
        self.settle_within(SETTLE_TIMEOUT)
    }
    #[track_caller]
    fn settle_within(&mut self, timeout: Duration) -> FrameStats {
        let deadline = Instant::now() + timeout;
        let mut stats = self.run();
        let mut frames = 0;
        loop {
            let pending = self.driver().map_or(0, |driver| driver.pending_tasks());
            if pending > 0 {
                let left = deadline.saturating_duration_since(Instant::now());
                assert!(
                    !left.is_zero() && self.runner.woken.recv_timeout(left).is_ok(),
                    "{pending} job(s) or channel value(s) still pending after {timeout:?}"
                );
                stats = self.run();
            } else if self.context.animating() {
                frames += 1;
                assert!(
                    frames <= MAX_FRAMES,
                    "still animating after {MAX_FRAMES} frames of {FRAME:?}"
                );
                stats = self.advance(FRAME);
            } else {
                return stats;
            }
        }
    }
    /// Mutable access to the app, for changing it outside `update`. The next
    /// batch declares the view whatever else happened; [`state`](Self::state)
    /// reads it.
    pub fn app_mut(&mut self) -> &mut A {
        if let Some(driver) = self.driver() {
            driver.invalidate();
        }
        &mut self.state
    }
    fn driver(&mut self) -> Option<&mut AppDriver<A::Message>> {
        self.runner.driver.downcast_mut()
    }
}

fn app_frame<A: App>(
    app: &mut A,
    driver: &mut dyn Any,
    context: &mut Context,
    size: Size,
) -> FrameStats {
    let driver = driver
        .downcast_mut::<AppDriver<A::Message>>()
        .expect("the driver of the app's message");
    driver.frame(app, context, size, &mut MonospaceMeasurer)
}

/// Compares `actual` with the file `<dir>/<name>.snap`.
///
/// When the environment variable `UPDATE_SNAPSHOTS` is set to a true value,
/// anything but the empty string, `0` and `false` (in any case), the file is
/// written with `actual` instead, creating `dir` if need be, and nothing is
/// compared. Without it, or with a false value, a missing file is written and
/// then the call panics, so that the test fails until the new snapshot has
/// been reviewed and the test is run again. An existing file is compared line
/// by line after `\r\n` in it becomes `\n`; on a difference the call panics
/// naming the first line that differs, as counted from one, with the expected
/// and actual text of that line (`<end>` where one side has no such line).
/// Texts whose lines are all equal but which differ in their line breaks, such
/// as a final line break one has and the other lacks, or `\r\n` in `actual`,
/// also fail, and the panic says that only the line endings differ.
///
/// # Panics
///
/// Panics when the snapshot differs from `actual` or did not exist yet, and
/// when `dir` or the file cannot be written, naming the path.
#[track_caller]
pub fn assert_snapshot(dir: impl AsRef<Path>, name: &str, actual: &str) {
    let path = dir.as_ref().join(format!("{name}.snap"));
    let write = || {
        std::fs::create_dir_all(dir.as_ref())
            .unwrap_or_else(|error| panic!("{}: {error}", dir.as_ref().display()));
        std::fs::write(&path, actual).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    };
    let updating = std::env::var_os("UPDATE_SNAPSHOTS").is_some_and(|value| {
        !(value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false"))
    });
    if updating {
        return write();
    }
    let expected = match std::fs::read_to_string(&path) {
        Ok(expected) => expected,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            write();
            panic!(
                "snapshot {name} created at {}; review it and rerun",
                path.display()
            );
        }
        Err(error) => panic!("{}: {error}", path.display()),
    };
    let expected = expected.replace("\r\n", "\n");
    if expected == actual {
        return;
    }
    let expected_lines: Vec<&str> = expected.lines().collect();
    let actual_lines: Vec<&str> = actual.lines().collect();
    let first = (0..expected_lines.len().max(actual_lines.len()))
        .find(|&index| expected_lines.get(index) != actual_lines.get(index));
    let Some(index) = first else {
        // Every line is the same, so what differs is how the lines end: the
        // last one, or a carriage return in the text under test.
        panic!(
            "snapshot {name} differs only in line endings or in the newline at the end; set UPDATE_SNAPSHOTS=1 to accept the new output"
        );
    };
    let line = index + 1;
    let old = expected_lines.get(index).copied().unwrap_or("<end>");
    let new = actual_lines.get(index).copied().unwrap_or("<end>");
    panic!(
        "snapshot {name} mismatch at line {line}:\n  expected: {old}\n  actual:   {new}\nset UPDATE_SNAPSHOTS=1 to accept the new output"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere_core::{Effects, MessageSender, Ui};
    use glassmere_scene::{Affine, Dash, Image, Path, TextSpan, TextStyle};

    fn at(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }
    const RED: Color = Color(255, 0, 0, 255);
    const BLUE: Color = Color(0, 0, 255, 128);

    fn triangle() -> Path {
        let mut path = Path::new();
        path.move_to(Point { x: 0.0, y: 0.0 })
            .line_to(Point { x: 10.0, y: 0.0 })
            .line_to(Point { x: 5.0, y: 8.0 })
            .close();
        path
    }

    #[test]
    fn a_rounded_quad_prints_its_four_radii_clockwise_from_the_top_left() {
        let quad = Primitive::RoundedQuad {
            rect: at(1.0, 2.0, 30.0, 40.0),
            color: RED,
            corners: Corners::new(1.0, 2.0, 3.0, 4.0),
        };
        assert_eq!(
            describe(&quad),
            "RoundedQuad 1.0,2.0 30.0×40.0 #ff0000 r=1.0,2.0,3.0,4.0"
        );
    }

    #[test]
    fn a_primitive_prints_on_one_line() {
        let stop = |at, color| GradientStop { at, color };
        let image = Image::from_rgba8(2, 3, vec![255; 24]).unwrap();
        let cases = [
            (
                Primitive::Quad {
                    rect: at(1.0, 2.0, 30.0, 40.0),
                    color: RED,
                    radius: 4.0,
                },
                "Quad 1.0,2.0 30.0×40.0 #ff0000 r=4.0",
            ),
            (
                Primitive::Gradient {
                    rect: at(0.0, 0.0, 8.0, 8.0),
                    radius: 0.0,
                    from: Point { x: 0.0, y: 0.0 },
                    to: Point { x: 1.0, y: 1.0 },
                    stops: vec![stop(0.0, RED), stop(1.0, BLUE)],
                    radial: true,
                },
                "Gradient 0.0,0.0 8.0×8.0 r=0.0 radial 0.00,0.00..1.00,1.00 0.00:#ff0000 1.00:#0000ff80",
            ),
            (
                Primitive::Shadow {
                    rect: at(0.0, 0.0, 8.0, 8.0),
                    radius: 2.0,
                    color: BLUE,
                    blur: 3.0,
                    spread: 1.0,
                    offset: Point { x: 1.0, y: 2.0 },
                    inset: true,
                },
                "Shadow 0.0,0.0 8.0×8.0 r=2.0 #0000ff80 blur=3.0 spread=1.0 at=1.0,2.0 inset",
            ),
            (
                Primitive::Custom {
                    rect: at(0.0, 0.0, 8.0, 8.0),
                    id: 7,
                },
                "Custom 0.0,0.0 8.0×8.0 #7",
            ),
            (
                Primitive::Text {
                    rect: at(0.0, 0.0, 80.0, 20.0),
                    text: "hi".into(),
                    font_size: 14.0,
                    color: RED,
                },
                "Text 0.0,0.0 80.0×20.0 14.0 \"hi\" #ff0000",
            ),
            (
                Primitive::StyledText {
                    rect: at(0.0, 0.0, 80.0, 20.0),
                    text: "hi".into(),
                    style: TextStyle::default(),
                    color: RED,
                },
                "StyledText 0.0,0.0 80.0×20.0 16.0 SansSerif \"hi\" #ff0000",
            ),
            (
                Primitive::RichText {
                    rect: at(0.0, 0.0, 80.0, 20.0),
                    spans: vec![TextSpan::new("a"), TextSpan::new("b").weight(700)],
                    style: TextStyle::default(),
                    color: RED,
                },
                "RichText 0.0,0.0 80.0×20.0 16.0 SansSerif \"ab\" #ff0000",
            ),
            (
                Primitive::Image {
                    rect: at(0.0, 0.0, 4.0, 6.0),
                    image,
                    source: at(0.0, 0.0, 2.0, 3.0),
                    tint: Some(BLUE),
                    radius: 1.0,
                },
                "Image 0.0,0.0 4.0×6.0 2x3 source=0.0,0.0 2.0×3.0 r=1.0 tint=#0000ff80",
            ),
            (
                Primitive::PushClip(at(1.0, 1.0, 5.0, 5.0)),
                "PushClip 1.0,1.0 5.0×5.0",
            ),
            (Primitive::PopClip, "PopClip"),
            (
                Primitive::PushLayer {
                    bounds: at(0.0, 0.0, 9.0, 9.0),
                    opacity: 0.5,
                    transform: Affine::IDENTITY,
                },
                "PushLayer 0.0,0.0 9.0×9.0 opacity=0.50 transform=[1.000 0.000 0.000 1.000 0.0 0.0]",
            ),
            (Primitive::PopLayer, "PopLayer"),
        ];
        for (primitive, line) in cases {
            assert_eq!(describe(&primitive), line);
        }
    }

    #[test]
    fn a_path_prints_its_fill_and_stroke() {
        let fill = Fill {
            rule: FillRule::EvenOdd,
            ..Fill::from(RED)
        };
        let stroke = Stroke {
            width: 2.0,
            color: BLUE,
            join: Join::Round,
            cap: Cap::Square,
            dash: Some(Dash::new([4.0, 2.0])),
            ..Stroke::default()
        };
        assert_eq!(
            path_line(&triangle(), Some(&fill), Some(&stroke)),
            "Path 0.0,0.0 10.0×8.0 segments=4 fill=#ff0000 even-odd \
             stroke=2.0 #0000ff80 join=Round cap=Square dash=[4.0, 2.0]"
        );
        assert_eq!(
            path_line(&triangle(), None, Some(&Stroke::default())),
            "Path 0.0,0.0 10.0×8.0 segments=4 stroke=1.0 #000000"
        );
    }

    /// Answers every value it hears on its channel by sending another.
    #[derive(Default)]
    struct Echo {
        sender: Option<MessageSender<u32>>,
    }

    impl App for Echo {
        type Message = u32;

        fn init(&mut self, effects: &mut Effects<'_, u32>) {
            self.sender = Some(effects.channel(4, |value| value));
        }

        fn update(&mut self, message: u32, _: &mut Effects<'_, u32>) {
            let sender = self.sender.as_ref().expect("opened in init");
            sender.try_send(message + 1).expect("room");
        }

        fn view(&self, _: &mut Ui<'_, u32>) {}
    }

    /// A wake token is always queued while a channel keeps being fed, which
    /// used to let `settle` carry on past its deadline.
    #[test]
    #[should_panic(expected = "1 job(s) or channel value(s) still pending after 50ms")]
    fn settle_gives_up_while_a_channel_keeps_being_fed() {
        let mut harness = Harness::app(Size::new(100.0, 100.0), Echo::default());
        let sender = harness.state().sender.clone().expect("opened in init");
        sender.try_send(0).expect("room");
        harness.settle_within(Duration::from_millis(50));
    }
}
