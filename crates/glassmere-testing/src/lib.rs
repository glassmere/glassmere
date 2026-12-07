//! Headless harness, semantic finders and text snapshots for UI tests.
#![warn(missing_docs)]

use glassmere_core::{
    Action, App, AppDriver, Context, Event, FrameStats, Key, Modifiers, MonospaceMeasurer, NodeId,
    NodeSnapshot, PointerButton, TextEdit,
};
use glassmere_scene::{Brush, Cap, FillRule, Join, Point, Primitive, Rect, Size};
use std::{any::Any, path::Path};

/// Erases the app's message type, so `Harness<S>` needs no bound on `S`.
struct Runner<S> {
    /// An `AppDriver` for the app's message type.
    driver: Box<dyn Any>,
    frame: fn(&mut S, &mut dyn Any, &mut Context, Size) -> FrameStats,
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
        let Runner { driver, frame } = &mut self.runner;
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
            id = children
                .into_iter()
                .zip(&keys)
                .find(|(_, candidate)| *candidate == key)
                .map_or_else(
                    || {
                        panic!(
                            "no child {key:?} under {:?}; available: {keys:?}",
                            &path[..depth]
                        )
                    },
                    |(child, _)| child,
                );
        }
        id
    }

    /// The unique node whose semantic label is exactly `label`; the root is
    /// not searched.
    ///
    /// # Panics
    ///
    /// Panics when no node has it, listing the nodes whose label contains
    /// `label`, and when more than one does, listing their paths.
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
    fn labelled(&self, label: &str) -> Vec<(NodeId, String)> {
        self.snapshots()
            .filter(|node| node.semantics.label == label)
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
    pub fn hover(&mut self, id: NodeId) -> FrameStats {
        self.context.event(Event::pointer_moved(self.center(id)));
        self.run()
    }
    /// Moves the pointer to the centre of the node's bounds, presses and
    /// releases the primary button, and runs one batch. Panics if `id` is not
    /// a live node.
    pub fn click(&mut self, id: NodeId) -> FrameStats {
        self.click_with(id, PointerButton::Primary, Modifiers::default())
    }
    /// [`click`](Self::click) with `button` and `modifiers`: a middle click,
    /// or Ctrl and a click. Only event areas and widgets of the application's
    /// own hear a button other than the primary one.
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
    /// Delivers a key down (not a repeat, Shift not held) and a key up for
    /// `key`, and runs one batch.
    pub fn press(&mut self, key: Key) -> FrameStats {
        self.press_with(key, false)
    }
    /// [`press`](Self::press) with Shift held.
    pub fn press_shift(&mut self, key: Key) -> FrameStats {
        self.press_with(key, true)
    }
    fn press_with(&mut self, key: Key, shift: bool) -> FrameStats {
        self.context.event(Event::KeyDown {
            key,
            shift,
            repeat: false,
        });
        self.context.event(Event::KeyUp(key));
        self.run()
    }
    /// Delivers `text` as one `TextEdit::Insert` for the focused text field,
    /// and runs one batch.
    pub fn type_text(&mut self, text: &str) -> FrameStats {
        self.context
            .event(Event::Text(TextEdit::Insert(text.into())));
        self.run()
    }
    fn center(&self, id: NodeId) -> Point {
        let bounds = self
            .context
            .node(id)
            .unwrap_or_else(|| panic!("{id:?} is not a live node"))
            .bounds;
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
    /// `checked=`, `selected=`, `expanded=` and `number=` (one decimal) for the
    /// fields the node has, then ` [focused]` and ` [disabled]` where they
    /// apply.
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
            if node.focused {
                line += " [focused]";
            }
            if node.semantics.disabled {
                line += " [disabled]";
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
            let depth = self.path(node.id).matches('/').count();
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
    #[expect(
        clippy::too_many_lines,
        reason = "to be split, see docs/architecture.md"
    )]
    pub fn snapshot_scene(&self) -> String {
        let mut out = String::new();
        let mut depth = 0usize;
        for primitive in &self.context.scene().primitives {
            if matches!(primitive, Primitive::PopClip | Primitive::PopLayer) {
                depth = depth.saturating_sub(1);
            }
            out += &"  ".repeat(depth);
            out += &match primitive {
                Primitive::Quad {
                    rect: r,
                    color,
                    radius,
                } => format!("Quad {} {} r={radius:.1}", rect(*r), color.hex()),
                Primitive::Gradient {
                    rect: r,
                    radius,
                    from,
                    to,
                    stops,
                    radial,
                } => format!(
                    "Gradient {} r={radius:.1} {}{:.2},{:.2}..{:.2},{:.2} {}",
                    rect(*r),
                    if *radial { "radial " } else { "" },
                    from.x,
                    from.y,
                    to.x,
                    to.y,
                    stops
                        .iter()
                        .map(|stop| format!("{:.2}:{}", stop.at, stop.color.hex()))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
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
                Primitive::Path { path, fill, stroke } => format!(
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
                ),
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
            };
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

fn rect(r: Rect) -> String {
    format!("{:.1},{:.1} {:.1}×{:.1}", r.x, r.y, r.width, r.height)
}

impl<A: App> Harness<A> {
    /// Runs `app` on a real `Context` with synthetic text metrics, and runs
    /// its first batch. Each input helper is one batch, which updates on its
    /// messages and declares the view at most once.
    pub fn app(size: Size, app: A) -> Self {
        Self::start(
            size,
            app,
            Runner {
                driver: Box::new(AppDriver::<A::Message>::new(|| true)),
                frame: app_frame::<A>,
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
/// When the environment variable `UPDATE_SNAPSHOTS` is set, to any value
/// (`0` and the empty string included), the file is written with `actual`
/// instead, creating `dir` if need be, and nothing is compared. Without it, a
/// missing file is written and then the call panics, so that the test fails
/// until the new snapshot has been reviewed and the test is run again. An
/// existing file is compared line by line after `\r\n` in it becomes `\n`;
/// on a difference the call panics naming the first line that differs, as
/// counted from one, with the expected and actual text of that line (`<end>`
/// where one side has no such line). Texts whose lines are all equal but which
/// differ in their line breaks, such as a final line break one has and the
/// other lacks, or `\r\n` in `actual`, also fail, and the panic says that
/// only the line endings differ.
///
/// # Panics
///
/// Panics when the snapshot differs from `actual` or did not exist yet, and
/// when `dir` or the file cannot be written.
pub fn assert_snapshot(dir: impl AsRef<Path>, name: &str, actual: &str) {
    let path = dir.as_ref().join(format!("{name}.snap"));
    let write = || {
        std::fs::create_dir_all(dir.as_ref()).unwrap();
        std::fs::write(&path, actual).unwrap();
    };
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        return write();
    }
    let Ok(expected) = std::fs::read_to_string(&path) else {
        write();
        panic!(
            "snapshot {name} created at {}; review it and rerun",
            path.display()
        );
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
