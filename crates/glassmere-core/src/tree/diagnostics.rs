//! Framework diagnostics: the warnings a `Context` collects about how a view
//! uses the toolkit (unstable keys, needless relayout or repaint, controls
//! without an accessible name, oversized layers, API misuse and others), the
//! thresholds they are held to, and the checks that the declaration, layout
//! and paint passes call.

use super::*;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// What a framework diagnostic is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DiagnosticKind {
    /// A container removes some children and creates as many new ones in their
    /// places, frame after frame, which loses focus, scroll and editing state:
    /// their keys are not stable.
    UnstableIds,
    /// Layout runs every frame without moving anything.
    Relayout,
    /// Most of the tree repaints every frame.
    Repaint,
    /// An enabled button, text field, check box, radio button, slider, combo
    /// box, menu button or tab that a declaration touched has no accessible
    /// name, or only symbols for one, and no tooltip.
    Inaccessible,
    /// A node that is composited as a layer, for its opacity or a transform,
    /// has a box larger than `LAYER_AREA`.
    OversizedLayer,
    /// A container that is not a virtual list, tree or grid declares more than
    /// `HUGE_CHILDREN` children directly.
    HugeCollection,
    /// A file the view asked for could not be read or decoded.
    Resource,
    /// A style asks for a font family that is not installed, so the text is
    /// drawn in another one.
    Font,
    /// The view used the API in a way it does not support, such as two
    /// siblings with one key. Debug builds panic instead; release builds
    /// report it even with the other checks off, and go on. A widget with a
    /// key that a sibling has is left out.
    Misuse,
}

/// One framework warning. Repeats of the same kind on the same node count up
/// instead of adding entries. At most 256 entries are kept, and later ones are
/// dropped.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct FrameDiagnostic {
    /// What the warning is about.
    pub kind: DiagnosticKind,
    /// The node the warning is about. `None` for a warning that belongs to no one
    /// node, such as a missing font or a file that could not be read.
    pub node: Option<NodeId>,
    /// Keys from the root, such as `page/list/main.rs:42:9#3`. Empty when
    /// `node` is `None`.
    pub path: String,
    /// A sentence describing the problem. A repeat replaces it with the text
    /// of the latest one.
    pub message: String,
    /// How many times this kind of warning was reported for this node, counting
    /// the first.
    pub count: u32,
    /// The last frame that reported it.
    pub frame: u64,
}

/// Consecutive frames in which a container removed some children and created
/// as many in their places before it is reported.
pub const UNSTABLE_ID_FRAMES: u8 = 8;
/// Consecutive frames in which layout ran and moved nothing.
pub const RELAYOUT_FRAMES: u32 = 30;
/// Consecutive frames that repainted more than half of a tree of at least
/// `REPAINT_MIN_NODES` nodes.
pub const REPAINT_FRAMES: u32 = 60;
/// The smallest tree, in nodes, for which [`REPAINT_FRAMES`] is checked.
pub const REPAINT_MIN_NODES: usize = 20;
/// Layer area in square logical pixels, that of a 2560 by 1600 surface.
pub const LAYER_AREA: f32 = 4_096_000.0;
/// Direct children above which a container that is not a virtual collection
/// is reported.
pub const HUGE_CHILDREN: usize = 500;
const CAPACITY: usize = 256;

/// Streaks the per-frame checks keep between frames.
#[derive(Default)]
pub(super) struct DiagnosticState {
    pub entries: Vec<FrameDiagnostic>,
    pub enabled: bool,
    relayout: u32,
    repaint: u32,
    /// The first node that made this frame's layout dirty.
    pub layout_cause: Option<NodeId>,
    pub bounds_changed: bool,
    /// Whether a misuse panics rather than being skipped and reported.
    pub misuse_panics: bool,
}

impl DiagnosticState {
    pub fn new() -> Self {
        Self {
            enabled: cfg!(debug_assertions),
            misuse_panics: cfg!(debug_assertions),
            ..Self::default()
        }
    }
}

impl Context {
    /// Framework warnings collected so far: unstable ids, needless relayout,
    /// excessive repainting, controls without an accessible name, oversized
    /// layers, huge unvirtualized containers, files that could not be read,
    /// fonts that are not installed, and API misuse (see [`DiagnosticKind`]).
    /// Collected in debug builds by default, apart from misuse, which is
    /// always reported; see `set_diagnostics`.
    pub fn diagnostics(&self) -> &[FrameDiagnostic] {
        &self.diagnostic.entries
    }

    /// Turns the checks on or off. They are on in debug builds and off in
    /// release builds unless switched here. Misuse is reported either way.
    pub fn set_diagnostics(&mut self, enabled: bool) {
        self.diagnostic.enabled = enabled;
    }

    /// Whether the checks are on; see [`Context::set_diagnostics`].
    pub fn diagnostics_enabled(&self) -> bool {
        self.diagnostic.enabled
    }

    /// Reports a font family the host could not find. Hosts call this after
    /// a declaration, for the families `requested_families` names.
    pub fn report_font(&mut self, message: impl Into<String>) {
        self.diagnose(DiagnosticKind::Font, None, message.into());
    }

    /// Families a style named during the last declaration, for a host that
    /// can tell whether they are installed.
    pub fn requested_families(&self) -> Vec<String> {
        self.declaration.families.borrow().iter().cloned().collect()
    }

    /// Whether a misuse of the API panics, as it does in debug builds, or is
    /// reported as a [`DiagnosticKind::Misuse`] diagnostic and the view goes
    /// on, as in release builds.
    pub(crate) fn misuse_panics(&self) -> bool {
        self.diagnostic.misuse_panics
    }

    /// Chooses what a misuse of the API does: panics, as it does by default
    /// in a debug build, or is reported as a [`DiagnosticKind::Misuse`]
    /// diagnostic while the view goes on without what it describes, as it
    /// does by default in a release build. A test sets it to check either
    /// outcome whichever way it was built.
    pub fn set_misuse_panics(&mut self, panics: bool) {
        self.diagnostic.misuse_panics = panics;
    }

    /// Panics in a debug build; otherwise reports `message`, even with the
    /// other checks off, because what it describes was left out.
    pub(super) fn misuse(&mut self, node: Option<NodeId>, message: String) {
        assert!(!self.diagnostic.misuse_panics, "{message}");
        self.record(DiagnosticKind::Misuse, node, message);
    }

    /// Forgets every warning collected so far. A problem that persists is
    /// reported again, as a new entry with a count of one.
    pub fn clear_diagnostics(&mut self) {
        self.diagnostic.entries.clear();
    }

    fn node_path(&self, id: NodeId) -> String {
        let mut keys = Vec::new();
        let mut next = Some(id);
        while let Some(id) = next {
            let Some(node) = self.nodes.get(&id) else {
                break;
            };
            if node.parent.is_some() {
                keys.push(node.key.describe());
            }
            next = node.parent;
        }
        keys.reverse();
        keys.join("/")
    }

    /// A file that could not be used. Named rather than pointed at, because
    /// the node that asked for it is often long gone by the time the host
    /// answers.
    #[cfg(feature = "std")]
    pub(super) fn diagnose_resource(&mut self, path: &std::path::Path, error: &str) {
        self.diagnose(
            DiagnosticKind::Resource,
            None,
            format!("{}: {error}", path.display()),
        );
    }

    pub(super) fn diagnose(&mut self, kind: DiagnosticKind, node: Option<NodeId>, message: String) {
        if self.diagnostic.enabled {
            self.record(kind, node, message);
        }
    }

    /// Adds a warning, or counts it up when this kind was already reported
    /// for this node. New entries past `CAPACITY` are dropped.
    fn record(&mut self, kind: DiagnosticKind, node: Option<NodeId>, message: String) {
        let frame = self.frame;
        if let Some(entry) = self
            .diagnostic
            .entries
            .iter_mut()
            .find(|entry| entry.kind == kind && entry.node == node)
        {
            entry.count += 1;
            entry.frame = frame;
            entry.message = message;
            return;
        }
        if self.diagnostic.entries.len() >= CAPACITY {
            return;
        }
        let path = node.map_or_else(String::new, |id| self.node_path(id));
        tracing::warn!(target: "glassmere::diagnostics", ?kind, path, "{message}");
        self.diagnostic.entries.push(FrameDiagnostic {
            kind,
            node,
            path,
            message,
            count: 1,
            frame,
        });
    }

    /// After a parent's children were reconciled: wholesale replacement and size.
    pub(super) fn diagnose_children(
        &mut self,
        parent: NodeId,
        old: &[NodeId],
        created: usize,
        removed: usize,
    ) {
        if !self.diagnostic.enabled {
            return;
        }
        // The same number of children leaving and arriving, a new one where
        // an old one was, again and again, is what a key built from changing
        // data looks like. A log that drops its oldest row for a new one
        // loses it at one end and gets the other at the other end.
        let recreated = created > 0
            && created == removed
            && self.nodes.get(&parent).is_some_and(|node| {
                let mut places = old.iter().zip(&node.children);
                places.any(|(was, is)| !self.nodes.contains_key(was) && !old.contains(is))
            });
        // Rows that new ones push out of a live list's view are still in its
        // model.
        let pushed = self.list_anchor(parent).is_some_and(|anchor| anchor.pushed);
        let Some(node) = self.nodes.get_mut(&parent) else {
            return;
        };
        let count = node.children.len();
        // A virtual collection drops and adds rows as it scrolls, and so does
        // a long menu.
        let virtualized = matches!(node.kind, Kind::Collection | Kind::Popup);
        let offset = node.scroll.offset;
        let scrolled = virtualized && core::mem::replace(&mut node.churn_at, offset) != offset;
        node.churn = if recreated && !scrolled && !pushed {
            node.churn.saturating_add(1)
        } else {
            0
        };
        let churn = node.churn;
        if churn == UNSTABLE_ID_FRAMES {
            self.diagnose(
                DiagnosticKind::UnstableIds,
                Some(parent),
                format!(
                    "{created} children were recreated in each of the last {UNSTABLE_ID_FRAMES} \
                     frames; their keys change every frame, so they lose focus, scroll and \
                     editing state. Key them by a stable identity."
                ),
            );
        }
        if count > HUGE_CHILDREN && !virtualized && created > 0 {
            self.diagnose(
                DiagnosticKind::HugeCollection,
                Some(parent),
                format!(
                    "{count} children are declared directly; every one is reconciled, laid out \
                     and kept in memory. Use a virtual list, tree or grid."
                ),
            );
        }
    }

    /// Controls touched by this declaration that assistive technology cannot name.
    pub(super) fn diagnose_accessibility(&mut self) {
        if !self.diagnostic.enabled {
            return;
        }
        let frame = self.frame;
        let unnamed: Vec<(NodeId, Role, bool)> = self
            .nodes
            .iter()
            .filter(|(_, node)| node.changed_frame == frame && node.enabled)
            .filter_map(|(id, node)| {
                let semantics = node.semantics();
                let interactive = matches!(
                    semantics.role,
                    Role::Button
                        | Role::Link
                        | Role::TextInput
                        | Role::MultilineTextInput
                        | Role::PasswordInput
                        | Role::Checkbox
                        | Role::Radio
                        | Role::Slider
                        | Role::ComboBox
                        | Role::MenuButton
                        | Role::Tab
                );
                let described = node
                    .tooltip
                    .as_ref()
                    .is_some_and(|tooltip| !tooltip.text.trim().is_empty());
                let empty = semantics.label.trim().is_empty();
                let symbols = !empty && !semantics.label.chars().any(char::is_alphanumeric);
                (interactive && !described && (empty || symbols)).then_some((
                    *id,
                    semantics.role,
                    empty,
                ))
            })
            .collect();
        for (id, role, empty) in unnamed {
            self.diagnose(
                DiagnosticKind::Inaccessible,
                Some(id),
                if empty {
                    format!("{role:?} has no accessible name; give it a label or a tooltip.")
                } else {
                    format!(
                        "{role:?} is named only by symbols, which screen readers skip or \
                         misread; add a tooltip that says what it does."
                    )
                },
            );
        }
    }

    /// After layout and bounds: did the pass change anything?
    pub(super) fn diagnose_layout(&mut self, ran: bool) {
        let state = &mut self.diagnostic;
        let cause = state.layout_cause.take();
        let moved = core::mem::take(&mut state.bounds_changed);
        if !state.enabled {
            return;
        }
        state.relayout = if ran && !moved { state.relayout + 1 } else { 0 };
        if state.relayout == RELAYOUT_FRAMES {
            self.diagnose(
                DiagnosticKind::Relayout,
                cause,
                format!(
                    "Layout ran in each of the last {RELAYOUT_FRAMES} frames without moving \
                     anything. A wrapped text or a layout style here changes every frame but \
                     always measures the same; do not wrap a short text, or change it less often."
                ),
            );
        }
    }

    /// After paint: how much of the tree was repainted?
    pub(super) fn diagnose_paint(&mut self) {
        if !self.diagnostic.enabled {
            return;
        }
        let (painted, total) = (self.stats.paint_nodes, self.nodes.len());
        // A fling scrolls a page for a second or so, which repaints it every
        // frame; that is the framework's doing, and it ends by itself.
        let heavy = total >= REPAINT_MIN_NODES && painted * 2 > total && !self.flinging();
        self.diagnostic.repaint = if heavy {
            self.diagnostic.repaint + 1
        } else {
            0
        };
        if self.diagnostic.repaint == REPAINT_FRAMES {
            self.diagnose(
                DiagnosticKind::Repaint,
                None,
                format!(
                    "{painted} of {total} nodes repainted in each of the last {REPAINT_FRAMES} \
                     frames. Something near the root changes every frame (a style, a theme \
                     token, scroll or bounds) and invalidates the paint caches below it."
                ),
            );
        }
    }

    pub(super) fn diagnose_layer(&mut self, id: NodeId, bounds: Rect) {
        let area = bounds.width * bounds.height;
        if area > LAYER_AREA {
            self.diagnose(
                DiagnosticKind::OversizedLayer,
                Some(id),
                format!(
                    "A {:.0} by {:.0} layer is composited offscreen for opacity or a transform; \
                     that is {:.1} megapixels of texture. Animate a smaller subtree.",
                    bounds.width,
                    bounds.height,
                    area / 1.0e6
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::{Element, Kind, WidgetKey};
    use crate::{
        Context, DiagnosticKind, Event, FontFamily, Length, MenuItem, MonospaceMeasurer,
        PopoverOptions, Style, Ui,
    };
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;
    use glassmere_scene::{Point, Size};

    /// A context that treats misuse as a release build does, with the other
    /// checks off to show misuse is reported regardless.
    fn release() -> Context {
        let mut context = Context::new();
        context.set_misuse_panics(false);
        context.set_diagnostics(false);
        context
    }

    fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) {
        context.run(Size::new(800.0, 600.0), &mut MonospaceMeasurer, view);
    }

    fn labels(context: &Context) -> Vec<String> {
        context
            .snapshots()
            .into_iter()
            .map(|node| node.semantics.label)
            .filter(|label| !label.is_empty())
            .collect()
    }

    fn misuses(context: &Context) -> Vec<String> {
        context
            .diagnostics()
            .iter()
            .filter(|entry| entry.kind == DiagnosticKind::Misuse)
            .map(|entry| entry.message.clone())
            .collect()
    }

    #[test]
    fn a_signal_written_while_a_view_declares_is_a_misuse_and_is_not_written() {
        let mut context = release();
        let store = crate::Store::new();
        let signal = store.signal("count", 0);
        frame(&mut context, |ui| {
            signal.set(1);
            ui.label(format!("count {}", signal.get()));
        });
        assert_eq!(signal.get(), 0, "a refused write changed the value");
        let misuses = misuses(&context);
        assert_eq!(misuses.len(), 1, "{misuses:?}");
        // Without `std` the report counts the refused writes and names none.
        #[cfg(feature = "std")]
        assert!(misuses[0].contains("`count`"), "{misuses:?}");
        // Outside a declaration the same write goes ahead.
        signal.set(2);
        assert_eq!(signal.get(), 2);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "was written while a view was declaring")]
    fn a_signal_written_while_a_view_declares_panics_in_a_debug_build() {
        let mut context = Context::new();
        let store = crate::Store::new();
        let signal = store.signal("count", 0);
        frame(&mut context, |_| signal.set(1));
    }

    #[test]
    fn a_duplicate_key_leaves_the_second_widget_out_and_reports_it() {
        let mut context = release();
        frame(&mut context, |ui| {
            ui.keyed("same", |ui| ui.label("first"));
            ui.keyed("same", |ui| ui.label("second"));
            // Would have landed on "first" had the skip not been tracked.
            ui.tooltip("help");
            ui.label("after");
        });
        assert_eq!(labels(&context), ["first", "after"]);
        let first = context.nodes.values().find(|node| node.text == "first");
        assert_eq!(first.unwrap().tooltip, None);
        let reported = misuses(&context);
        assert_eq!(reported.len(), 1);
        assert!(reported[0].contains("duplicate widget key"), "{reported:?}");
    }

    #[test]
    fn a_duplicate_key_is_reported_once_wherever_it_lands_among_the_siblings() {
        for count in [2usize, 8, 9, 17, 40] {
            for repeated in [0, (count / 2) & !1, (count - 1) & !1] {
                let mut context = release();
                // The even siblings are keyed and the odd ones are told
                // apart by their line and their order.
                frame(&mut context, |ui| {
                    for index in 0..count {
                        if index % 2 == 0 {
                            ui.keyed(format!("key{index}"), |ui| {
                                ui.label(format!("label{index}"));
                            });
                        } else {
                            ui.label(format!("label{index}"));
                        }
                    }
                    ui.keyed(format!("key{repeated}"), |ui| ui.label("again"));
                    // Would land on the last sibling had the skip not been
                    // tracked.
                    ui.tooltip("help");
                });
                let kept: Vec<String> = (0..count).map(|index| format!("label{index}")).collect();
                assert_eq!(labels(&context), kept, "{count} siblings, {repeated}");
                assert!(context.nodes.values().all(|node| node.tooltip.is_none()));
                assert_eq!(context.stats().elements, count);
                let reported = misuses(&context);
                assert_eq!(reported.len(), 1, "{reported:?}");
                assert!(reported[0].contains("duplicate widget key"), "{reported:?}");
                assert!(reported[0].contains(&format!("key{repeated}\"")));
            }
        }
    }

    #[test]
    fn a_key_taken_back_out_stays_taken() {
        // What a scope keeps, and what is reported, when `content` declares
        // in it after `before` siblings.
        let declare = |before: usize, content: fn(&mut Ui<'_>)| {
            let mut context = release();
            frame(&mut context, |ui| {
                for index in 0..before {
                    ui.keyed(format!("early{index}"), |ui| ui.label("early"));
                }
                content(ui);
            });
            (labels(&context), misuses(&context))
        };
        let with = |before: usize, later: &[&str]| -> Vec<String> {
            let mut kept = alloc::vec![String::from("early"); before];
            kept.extend(later.iter().map(|label| String::from(*label)));
            kept
        };
        for before in [2, 20] {
            // Gone from the scope, a key is still not free; another one is.
            let (kept, reported) = declare(before, |ui| {
                ui.keyed("g", |ui| ui.label("first"));
                assert_eq!(ui.take_declared().unwrap().text, "first");
                ui.keyed("h", |ui| ui.label("other"));
                ui.keyed("g", |ui| ui.label("second"));
            });
            assert_eq!(kept, with(before, &["other"]), "{before} siblings");
            assert_eq!(reported.len(), 1, "{reported:?}");
            assert!(reported[0].contains("duplicate widget key"), "{reported:?}");
            assert!(reported[0].contains("\"g\""), "{reported:?}");
            // An element that is not the last one is not taken out, and its
            // key stays.
            let (kept, reported) = declare(before, |ui| {
                ui.keyed("i", |ui| ui.label("first"));
                ui.keyed("j", |ui| ui.label("second"));
                ui.declared = Some(ui.elements.len() - 2);
                assert!(ui.take_declared().is_none());
                ui.keyed("i", |ui| ui.label("third"));
            });
            assert_eq!(
                kept,
                with(before, &["first", "second"]),
                "{before} siblings"
            );
            assert_eq!(reported.len(), 1, "{reported:?}");
            assert!(reported[0].contains("\"i\""), "{reported:?}");
        }
    }

    #[test]
    fn a_key_taken_back_out_stays_taken_through_a_map() {
        // What a scope keeps, and what is reported, when `content` declares
        // in it after `before` siblings.
        let declare = |before: usize, content: fn(&mut Ui<'_>)| {
            let mut context = release();
            frame(&mut context, |ui| {
                for index in 0..before {
                    ui.keyed(format!("early{index}"), |ui| ui.label("early"));
                }
                content(ui);
            });
            (labels(&context), misuses(&context))
        };
        for before in [2, 20] {
            // Taken back out before the map, and still taken in it.
            let (kept, reported) = declare(before, |ui| {
                ui.keyed("gone", |ui| ui.label("first"));
                assert!(ui.take_declared().is_some());
                ui.map(|()| (), |ui| ui.keyed("gone", |ui| ui.label("again")));
            });
            assert_eq!(kept, ["early"].repeat(before), "{before} siblings");
            assert_eq!(reported.len(), 1, "{reported:?}");
            assert!(reported[0].contains("\"gone\""), "{reported:?}");
            // Taken back out in the map, and still taken after it.
            let (kept, reported) = declare(before, |ui| {
                ui.map(
                    |()| (),
                    |ui| {
                        ui.keyed("gone", |ui| ui.label("first"));
                        assert!(ui.take_declared().is_some());
                    },
                );
                ui.keyed("gone", |ui| ui.label("again"));
            });
            assert_eq!(kept, ["early"].repeat(before), "{before} siblings");
            assert_eq!(reported.len(), 1, "{reported:?}");
            assert!(reported[0].contains("\"gone\""), "{reported:?}");
        }
    }

    // A scope reads the keys of whatever is in it, so an element added
    // without a claim, as a popup's is, is taken even when it comes after a
    // key was taken back out.
    #[test]
    fn an_element_added_after_a_key_was_taken_back_out_is_taken_too() {
        for before in [2, 20] {
            let mut context = release();
            frame(&mut context, |ui| {
                for index in 0..before {
                    ui.keyed(format!("early{index}"), |ui| ui.label("early"));
                }
                ui.keyed("gone", |ui| ui.label("first"));
                assert!(ui.take_declared().is_some());
                let element = Element::new(WidgetKey::named("added"), Kind::Label);
                ui.elements.push(element);
                ui.keyed("added", |ui| ui.label("again"));
            });
            assert_eq!(labels(&context), ["early"].repeat(before));
            let reported = misuses(&context);
            assert_eq!(reported.len(), 1, "{reported:?}");
            assert!(reported[0].contains("\"added\""), "{reported:?}");
        }
    }

    /// What the images of a declaration did, in order.
    #[cfg(feature = "std")]
    type Log = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

    /// An image that notes when it is dropped.
    #[cfg(feature = "std")]
    struct Probe {
        name: &'static str,
        log: Log,
    }

    #[cfg(feature = "std")]
    impl glassmere_scene::VectorImage for Probe {
        fn size(&self) -> Size {
            Size::new(1.0, 1.0)
        }

        fn rasterize(&self, width: u32, height: u32) -> Vec<u8> {
            alloc::vec![0; (width * height * 4) as usize]
        }
    }

    #[cfg(feature = "std")]
    impl Drop for Probe {
        fn drop(&mut self) {
            self.log.lock().unwrap().push(format!("drop {}", self.name));
        }
    }

    /// A style whose background is a probe that nothing else refers to.
    #[cfg(feature = "std")]
    fn probed(log: &Log, name: &'static str) -> Style {
        let image = glassmere_scene::Image::from_vector(Probe {
            name,
            log: log.clone(),
        });
        Style::default().background_image(crate::BackgroundImage::new(&image))
    }

    #[cfg(feature = "std")]
    fn note(log: &Log, what: &str) {
        log.lock().unwrap().push(what.into());
    }

    // A widget left out for its key is dropped as its declaration ends,
    // before the next one begins, like a widget that was never added.
    #[cfg(feature = "std")]
    #[test]
    fn a_duplicate_is_dropped_as_its_declaration_ends() {
        let log = Log::default();
        let mut context = release();
        frame(&mut context, |ui| {
            ui.keyed("a", |ui| ui.column(probed(&log, "first"), |_| {}));
            ui.keyed("a", |ui| ui.column(probed(&log, "duplicate"), |_| {}));
            note(&log, "declared the duplicate");
            ui.keyed("b", |ui| ui.column(probed(&log, "second"), |_| {}));
            note(&log, "declared the second");
        });
        // The nodes keep the images of the two that were added.
        let noted = core::mem::take(&mut *log.lock().unwrap());
        assert_eq!(
            noted,
            [
                "drop duplicate",
                "declared the duplicate",
                "declared the second"
            ]
        );
        assert_eq!(context.stats().elements, 2);
        assert_eq!(misuses(&context).len(), 1);
    }

    // The widget is out of the list before the misuse stops a debug build,
    // so unwinding drops it before the list that holds the siblings.
    #[cfg(feature = "std")]
    #[test]
    fn a_duplicate_is_dropped_before_the_siblings_when_the_misuse_panics() {
        let log = Log::default();
        let mut context = Context::new();
        context.set_misuse_panics(true);
        context.set_diagnostics(false);
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            frame(&mut context, |ui| {
                ui.keyed("a", |ui| ui.column(probed(&log, "first"), |_| {}));
                ui.keyed("a", |ui| ui.column(probed(&log, "duplicate"), |_| {}));
                note(&log, "declared the duplicate");
            });
        }));
        assert!(unwound.is_err());
        let noted = core::mem::take(&mut *log.lock().unwrap());
        assert_eq!(noted.first().map(String::as_str), Some("drop duplicate"));
        assert!(!noted.iter().any(|entry| entry.starts_with("declared")));
    }

    // The key is claimed before a font family is named, so a widget left
    // out for its key names none.
    #[test]
    fn a_duplicate_names_no_font_family() {
        let mut context = release();
        frame(&mut context, |ui| {
            let named = |name: &str| Style::default().font_family(FontFamily::Named(name.into()));
            ui.keyed("a", |ui| ui.column(named("First"), |_| {}));
            ui.keyed("a", |ui| ui.column(named("Duplicate"), |_| {}));
            ui.keyed("b", |ui| ui.column(named("Second"), |_| {}));
        });
        assert_eq!(misuses(&context).len(), 1);
        assert_eq!(context.requested_families(), ["First", "Second"]);
    }

    // The key is claimed after a background file is asked for, so a widget
    // left out for its key has still asked for it.
    #[cfg(feature = "std")]
    #[test]
    fn a_duplicate_still_asks_for_its_background_file() {
        use crate::BackgroundImage;
        let mut context = release();
        frame(&mut context, |ui| {
            let panel = |path: &str| Style::default().background_image(BackgroundImage::file(path));
            ui.keyed("a", |ui| ui.column(panel("skin/first.png"), |_| {}));
            ui.keyed("a", |ui| ui.column(panel("skin/duplicate.png"), |_| {}));
        });
        assert_eq!(misuses(&context).len(), 1);
        let asked: Vec<_> = context.image_paths().iter().collect();
        assert_eq!(asked, ["skin/first.png", "skin/duplicate.png"]);
    }

    #[test]
    fn a_context_menu_popup_takes_its_key_before_the_content_does() {
        for siblings in [0, 10] {
            let mut context = release();
            let view = |ui: &mut Ui<'_>| {
                let items = [MenuItem::new("Copy"), MenuItem::new("Paste")];
                let style = Style::default()
                    .width(Length::Px(400.0))
                    .height(Length::Px(200.0));
                ui.keyed("area", |ui| {
                    ui.context_menu(
                        &items,
                        style,
                        |_| (),
                        |ui| {
                            for index in 0..siblings {
                                ui.keyed(format!("sibling{index}"), |ui| ui.label("sibling"));
                            }
                            ui.keyed("$popup", |ui| ui.label("squatter"));
                        },
                    );
                });
            };
            // Closed, the menu has no popup to collide with.
            frame(&mut context, view);
            assert!(misuses(&context).is_empty());
            assert!(context.event(Event::ContextMenu(Point { x: 100.0, y: 120.0 })));
            frame(&mut context, view);
            assert!(context.find(&["area", "$popup"]).is_some());
            let reported = misuses(&context);
            assert_eq!(reported.len(), 1, "{reported:?}");
            assert!(reported[0].contains("duplicate widget key"), "{reported:?}");
            assert!(reported[0].contains("$popup"), "{reported:?}");
            assert!(!labels(&context).contains(&"squatter".into()));
        }
    }

    #[test]
    fn a_popover_without_an_anchor_is_left_out() {
        let mut context = release();
        frame(&mut context, |ui| {
            ui.popover(
                true,
                PopoverOptions::default(),
                |_| (),
                |ui| ui.label("inside"),
            );
            ui.label("after");
        });
        assert_eq!(labels(&context), ["after"]);
        assert!(misuses(&context)[0].contains("popover needs a preceding anchor"));
    }

    #[test]
    fn a_tooltip_without_a_widget_before_it_is_reported() {
        let mut context = release();
        frame(&mut context, |ui| {
            ui.tooltip("help");
            ui.label("after");
        });
        assert_eq!(labels(&context), ["after"]);
        let reported = misuses(&context);
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert!(reported[0].contains("tooltip needs a preceding widget"));
    }

    #[test]
    #[should_panic(expected = "tooltip needs a preceding widget")]
    fn a_tooltip_without_a_widget_before_it_panics_in_debug() {
        let mut context = Context::new();
        context.set_misuse_panics(true);
        frame(&mut context, |ui| ui.tooltip("help"));
    }
}
