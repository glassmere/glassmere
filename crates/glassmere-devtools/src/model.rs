//! The copy of an inspected window that the inspector shows: its nodes, the
//! recorder's history and the layers of its last scene. Plain data, captured
//! by the host before the inspector declares.

use crate::record::{EventRecord, FrameRecord, GpuSnapshot, Recorder};
use glassmere_core::{Context, GraphNode, MemoryReport, NodeDetails, NodeId, NodeSnapshot};
use glassmere_scene::{Affine, Primitive, Rect, Size};
use std::collections::HashMap;
use std::path::PathBuf;

/// One node of the inspected window's tree, as captured.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct InspectedNode {
    /// The node's bounds, semantics and state.
    pub snapshot: NodeSnapshot,
    /// What the inspector shows about the node beyond its semantics: key, kind,
    /// text, style, resolved text properties, and what the last declaration
    /// changed.
    pub details: NodeDetails,
    /// How many ancestors the node has; the root is 0.
    pub depth: usize,
}

/// What a host reports about the last CSV export, which the Frames tab shows.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExportStatus {
    /// The file the frames were written to.
    Written(PathBuf),
    /// Why the file could not be written.
    Failed(String),
}

/// A copy of an inspected window's state, refreshed by the host before the
/// inspector declares.
#[derive(Clone, Debug)]
pub struct InspectorModel {
    /// Title of the inspected window, shown in the inspector's header.
    pub title: String,
    /// Logical size of the inspected window.
    pub size: Size,
    /// Logical size of the inspector's own window, for list heights.
    pub viewport: Size,
    /// The root of the inspected tree. It is left out of [`InspectorModel::path`].
    pub root: NodeId,
    nodes: Vec<InspectedNode>,
    index: HashMap<NodeId, usize>,
    /// The node with keyboard focus, if any.
    pub focused: Option<NodeId>,
    /// The node under the pointer, if any.
    pub hovered: Option<NodeId>,
    /// The damage rectangles of the last declaration, in logical pixels.
    pub damage: Vec<Rect>,
    /// The recorder's frames, oldest first.
    pub frames: Vec<FrameRecord>,
    /// The recorder's events, oldest first.
    pub events: Vec<EventRecord>,
    /// What the host reported about the last CSV export, if anything; the Frames
    /// tab shows it. `glassmere-winit` reports the file it wrote, or the error.
    pub export: Option<ExportStatus>,
    /// Unknown style classes requested by the inspected window.
    pub warnings: Vec<String>,
    /// Framework diagnostics of the inspected window.
    pub diagnostics: Vec<glassmere_core::FrameDiagnostic>,
    /// The renderer's latest report, when the host supplies one.
    pub gpu: Option<GpuSnapshot>,
    /// The reactive store the window observed, if it observed one.
    pub state: Vec<GraphNode>,
    /// What the window is holding on the CPU.
    pub memory: MemoryReport,
    /// The layers of the last scene.
    pub layers: Vec<LayerRow>,
}

impl Default for InspectorModel {
    fn default() -> Self {
        Self {
            title: String::new(),
            size: Size::default(),
            viewport: Size::new(760.0, 820.0),
            root: NodeId(0),
            nodes: Vec::new(),
            index: HashMap::new(),
            focused: None,
            hovered: None,
            damage: Vec::new(),
            frames: Vec::new(),
            events: Vec::new(),
            export: None,
            warnings: Vec::new(),
            diagnostics: Vec::new(),
            gpu: None,
            state: Vec::new(),
            memory: MemoryReport::default(),
            layers: Vec::new(),
        }
    }
}

impl InspectorModel {
    /// Copies the state of `context` into a model: its nodes, focused and hovered
    /// node, damage, style warnings, diagnostics, reactive state, memory and scene
    /// layers, plus the frames, events and GPU report held by `recorder`. `title`
    /// and `size` are the ones given. `viewport` and `export` are left at their
    /// defaults.
    pub fn capture(context: &Context, title: &str, size: Size, recorder: &Recorder) -> Self {
        let snapshots = context.snapshots();
        let mut nodes: Vec<InspectedNode> = Vec::with_capacity(snapshots.len());
        let mut index = HashMap::with_capacity(snapshots.len());
        for snapshot in snapshots {
            let depth = snapshot
                .parent
                .and_then(|parent| index.get(&parent))
                .map_or(0, |position: &usize| nodes[*position].depth + 1);
            let Some(details) = context.details(snapshot.id) else {
                continue;
            };
            index.insert(snapshot.id, nodes.len());
            nodes.push(InspectedNode {
                snapshot,
                details,
                depth,
            });
        }
        Self {
            title: title.into(),
            size,
            root: context.root(),
            nodes,
            index,
            focused: context.focused(),
            hovered: context.hovered(),
            damage: context.damage_regions().to_vec(),
            frames: recorder.frames().iter().copied().collect(),
            events: recorder.events().iter().cloned().collect(),
            warnings: context.style_warnings().to_vec(),
            diagnostics: context.diagnostics().to_vec(),
            state: context.state_graph().to_vec(),
            memory: context.memory(),
            layers: layers(&context.scene().primitives),
            gpu: recorder.gpu_snapshot().cloned(),
            ..Self::default()
        }
    }

    /// The captured nodes, parent first, in the order of `Context::snapshots`.
    #[must_use]
    pub fn nodes(&self) -> &[InspectedNode] {
        &self.nodes
    }

    /// The captured node with this id, or `None` if it was not captured.
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&InspectedNode> {
        self.index.get(&id).map(|position| &self.nodes[*position])
    }

    /// The keys from the root down to the node, joined with `/`, as in
    /// `page/actions/save`. The root's own key is left out, a node without an
    /// explicit key contributes its call site (`file.rs:line:column`), and an id
    /// that was not captured gives an empty string.
    #[must_use]
    pub fn path(&self, id: NodeId) -> String {
        let mut keys = Vec::new();
        let mut next = Some(id);
        while let Some(id) = next {
            let Some(node) = self.node(id) else { break };
            next = node.snapshot.parent;
            if id != self.root {
                keys.push(node.details.key.clone());
            }
        }
        keys.reverse();
        keys.join("/")
    }
}

/// A page of the inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Tab {
    /// Every node by its key and kind, and the details of the selected one,
    /// which include its style.
    Tree,
    /// The same node list and details as [`Tab::Tree`], with each row showing the
    /// node's role, label, value and state instead of its key and kind.
    Accessibility,
    /// The input events recorded for the window.
    Events,
    /// Per-frame timings, with CSV export.
    Frames,
    /// The adapter, GPU time per pass, draw call counters and GPU memory.
    Gpu,
    /// What the window holds on the CPU, and the layers of its last scene.
    Scene,
    /// The reactive store the window observed, if it observed one.
    State,
    /// Framework diagnostics of the inspected window.
    Diagnostics,
}

/// One group in the last scene, from a `Primitive::PushLayer` to its
/// `Primitive::PopLayer`. A renderer may draw a layer with full opacity and an
/// identity transform inline, and `glassmere-render-wgpu` does. It draws a
/// layer with less opacity or another transform to an offscreen texture, in a
/// pass of its own, unless the layer is invisible or clipped away; a view that
/// makes many of those is worth seeing.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct LayerRow {
    /// How many layers it sits inside.
    pub depth: usize,
    /// The area the layer covers, in logical pixels.
    pub bounds: Rect,
    /// Opacity of the layer as a whole: `0.0` is invisible, `1.0` opaque.
    pub opacity: f32,
    /// Transform applied to the layer's pixels, in absolute logical coordinates.
    pub transform: Affine,
    /// Primitives inside it, including those of the layers inside it.
    pub primitives: usize,
}

/// The layers of a scene, outermost first, in the order they are drawn.
fn layers(primitives: &[Primitive]) -> Vec<LayerRow> {
    let mut rows: Vec<LayerRow> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for primitive in primitives {
        match primitive {
            Primitive::PushLayer {
                bounds,
                opacity,
                transform,
            } => {
                open.push(rows.len());
                rows.push(LayerRow {
                    depth: open.len() - 1,
                    bounds: *bounds,
                    opacity: *opacity,
                    transform: *transform,
                    primitives: 0,
                });
            }
            Primitive::PopLayer => {
                open.pop();
            }
            _ => {
                for index in &open {
                    rows[*index].primitives += 1;
                }
            }
        }
    }
    rows
}
