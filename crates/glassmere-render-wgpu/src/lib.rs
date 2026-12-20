//! GPU scene backend. This crate knows paint primitives, never widgets.
#![warn(missing_docs)]
mod image;
mod path;
mod profile;
mod recording;
mod renderer;
mod vertex;
pub use glassmere_scene::MAX_GRADIENT_STOPS;
pub use glassmere_text::{Font, TextSystem};
pub use profile::{DriverMemory, GpuPassTime, GpuProfile, MAX_TIMED_PASSES, MemoryStats};
pub use renderer::Pipelines;
pub use wgpu;

use glassmere_scene::{Color, Rect, Scene};
use glyphon::{Cache, SwashCache, TextAtlas, TextRenderer, Viewport};
use recording::Surface;
use renderer::LayerTexture;
use std::{collections::HashMap, error::Error, fmt};
use vertex::{GradientVertex, PathVertex, RoundedVertex, ShadowVertex, Vertex};

/// The result of the renderer's fallible calls.
pub type RenderResult<T> = Result<T, RenderError>;

/// Why a frame could not be rendered: the text renderer failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum RenderError {
    /// Glyphs could not be prepared, for example because the atlas is full.
    PrepareText(Box<dyn Error + Send + Sync>),
    /// Prepared glyphs could not be drawn.
    DrawText(Box<dyn Error + Send + Sync>),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PrepareText(error) => write!(f, "text not prepared: {error}"),
            Self::DrawText(error) => write!(f, "text not drawn: {error}"),
        }
    }
}

impl Error for RenderError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        let (Self::PrepareText(error) | Self::DrawText(error)) = self;
        Some(error.as_ref())
    }
}

/// An application's own drawing for one `Primitive::Custom` id.
pub type CustomDrawFn = Box<dyn FnMut(CustomDraw<'_>)>;

/// What an application's own wgpu code is handed for a `Primitive::Custom`
/// (see `Renderer::set_custom_draw`). The pass is scissored to the primitive's
/// clipped rectangle and the renderer restores its own state afterwards. A
/// frame that redraws damage calls it once for each damaged region it meets.
#[non_exhaustive]
pub struct CustomDraw<'a> {
    /// The device passed to `render` or `render_cached`.
    pub device: &'a wgpu::Device,
    /// The queue passed to `render` or `render_cached`, which the frame is
    /// submitted to.
    pub queue: &'a wgpu::Queue,
    /// The render pass being recorded. Set the pipeline, bind groups and draw
    /// into it; the renderer sets its own state again for what follows.
    pub pass: &'a mut wgpu::RenderPass<'static>,
    /// The primitive's rectangle, in the logical pixels of the surface being
    /// drawn: the scene's own coordinates, unless this is inside a layer that
    /// renders offscreen.
    pub rect: Rect,
    /// Physical pixels per logical one of the surface being drawn. Inside an
    /// offscreen layer it is the layer's own, which is lower than the
    /// window's when the layer is too large for a texture and renders at
    /// reduced resolution.
    pub scale: f32,
    /// Size in physical pixels of what is drawn into: the window target, or
    /// the offscreen layer when this is inside one.
    pub target_size: [u32; 2],
    /// The colour format of the pass, which the colour target of a pipeline
    /// used in it has to match. It is the format the renderer was created with
    /// (`Renderer::new`) in the window pass and in an offscreen layer's pass
    /// alike: layer textures and the damage canvas are created with it, and
    /// the host's target view has to have it because the renderer's own
    /// pipelines target it.
    pub format: wgpu::TextureFormat,
}

/// Counters from the renderer, for an inspector or a test. Those that count
/// events (`preparations`, the `*_allocations`, `layer_passes`, `image_uploads`
/// and `frames`) run from the renderer's creation. The others describe the
/// prepared frame, the last frame drawn or what the renderer holds now, and
/// are replaced as those change.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct RenderStats {
    /// Scenes prepared so far: walked and uploaded, as opposed to a frame
    /// that was drawn again from what was already prepared.
    pub preparations: u64,
    /// Times the quad vertex buffer was created, the first time included,
    /// because the scene did not fit in the one held.
    pub quad_buffer_allocations: u64,
    /// Capacity in bytes of the quad vertex buffer.
    pub quad_buffer_bytes: u64,
    /// Text batches in the prepared frame; each is drawn by its own glyphon
    /// text renderer.
    pub text_batches: usize,
    /// Glyphon text renderers created so far: one for each batch of a frame
    /// that has no renderer held to draw it. After each preparation the
    /// renderers held are cut to the larger of that frame's batches and 16.
    pub text_renderer_allocations: u64,
    /// Offscreen layer passes executed so far, replays included.
    pub layer_passes: u64,
    /// Pooled layer textures currently alive, and their size.
    pub layer_textures: usize,
    /// Bytes held by the pooled layer textures, from their size and the
    /// target format.
    pub layer_texture_bytes: u64,
    /// Batched image draw calls in the prepared frame.
    pub image_draws: usize,
    /// Gradient draw calls in the prepared frame: one for each gradient
    /// primitive and each path filled with a gradient that is drawn.
    pub gradients: usize,
    /// Shadow draw calls in the prepared frame, one for each shadow drawn.
    pub shadows: usize,
    /// Path draw calls in the prepared frame: one for a fill, one for a stroke.
    /// A fill with a gradient counts as a gradient.
    pub paths: usize,
    /// Image uploads so far; a cached image does not upload again.
    pub image_uploads: u64,
    /// Shared image atlas pages alive.
    pub atlas_pages: usize,
    /// Standalone image textures alive: an upload whose longer side is over
    /// 512 pixels gets one of its own instead of a place on an atlas page.
    pub image_textures: usize,
    /// Bytes held by the atlas pages and standalone image textures.
    pub image_bytes: u64,
    /// Frames drawn so far, cached replays included; counted when drawing
    /// begins.
    pub frames: u64,
    /// In the prepared frame: render passes (the target plus one per offscreen
    /// layer), draw calls the renderer issues, and how many of those are quads.
    /// A text batch counts as one draw call; glyphon's own draws inside it are
    /// not visible from here. Layer composites, image batches, gradients,
    /// shadows and custom draws are one each, a custom draw included while its
    /// id has no callback: those come and go between frames.
    pub passes: usize,
    /// Draw calls the renderer issues in the prepared frame; see `passes`.
    pub draw_calls: usize,
    /// Quad draw calls in the prepared frame, counted within `draw_calls`: a
    /// quad with a radius at each corner is one too.
    pub quads: usize,
    /// Physical pixels the last frame redrew: the whole target, or the damage
    /// the host asked for when the renderer could keep the rest.
    pub redrawn: u64,
    /// GPU memory the renderer allocated, by category.
    pub memory: MemoryStats,
}

/// What `Renderer::render_cached` draws and where: the host's wgpu objects, the
/// target and the scene, with what the host knows about how the scene differs
/// from the last frame. `RenderFrame::new` takes what has no default; set
/// `scene_changed` and `damage` after it to let the renderer reuse the last
/// frame.
#[non_exhaustive]
pub struct RenderFrame<'a> {
    /// The device the renderer was made with.
    pub device: &'a wgpu::Device,
    /// The queue the frame is submitted to.
    pub queue: &'a wgpu::Queue,
    /// What to draw into. It has to have the format given to `Renderer::new`.
    pub target: &'a wgpu::TextureView,
    /// The size of `target` in physical pixels. A zero side draws nothing.
    pub physical_size: [u32; 2],
    /// Physical pixels to a logical pixel. The scene's geometry stays in
    /// logical pixels. One that is not positive and finite draws nothing.
    pub scale: f32,
    /// What to paint, in display-list order.
    pub scene: &'a Scene,
    /// The colour the target is cleared to.
    pub clear: Color,
    /// Whether any primitive of `scene` differs from the one the previous
    /// successful call drew. Pass `false` only when none does, as for an
    /// exposure redraw, and the renderer draws again from what it prepared;
    /// pass `true` whenever unsure, which is what `new` sets and what
    /// `Renderer::render` always does. A change of `physical_size` or `scale`
    /// forces preparation either way.
    pub scene_changed: bool,
    /// The logical rectangles that changed since the last call that drew;
    /// empty, which is what `new` sets, means all of it. A host that skipped a
    /// frame since then must pass empty, or the union of what the skipped
    /// frames changed. Where the renderer can honour damage it redraws them
    /// alone, as at most eight regions (rectangles that overlap or nearly touch
    /// are one), and takes the rest of the frame from an offscreen canvas, so a
    /// host may only name damage that is the truth.
    pub damage: &'a [Rect],
}

impl<'a> RenderFrame<'a> {
    /// A frame that draws `scene` into `target` whole, as `Renderer::render`
    /// does: `scene_changed` is `true` and `damage` empty.
    #[must_use]
    pub fn new(
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        target: &'a wgpu::TextureView,
        physical_size: [u32; 2],
        scale: f32,
        scene: &'a Scene,
        clear: Color,
    ) -> Self {
        Self {
            device,
            queue,
            target,
            physical_size,
            scale,
            scene,
            clear,
            scene_changed: true,
            damage: &[],
        }
    }
}

/// Draws a `Scene` with wgpu into a texture view the host provides, usually
/// a window surface's current texture. It holds the pipelines, vertex
/// buffers, glyph and image atlases and pooled layer textures, so a host
/// keeps one for the life of its device and calls `render` or `render_cached`
/// each frame.
pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    layer_pipeline: wgpu::RenderPipeline,
    image_pipeline: wgpu::RenderPipeline,
    gradient_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    rounded_pipeline: wgpu::RenderPipeline,
    rounded_buffer: Option<wgpu::Buffer>,
    rounded_buffer_bytes: u64,
    rounded_vertices: Vec<RoundedVertex>,
    path_pipeline: wgpu::RenderPipeline,
    path_buffer: Option<wgpu::Buffer>,
    path_buffer_bytes: u64,
    path_vertices: Vec<PathVertex>,
    corners: Vec<path::Corner>,
    gradient_buffer: Option<wgpu::Buffer>,
    gradient_buffer_bytes: u64,
    gradient_vertices: Vec<GradientVertex>,
    shadow_buffer: Option<wgpu::Buffer>,
    shadow_buffer_bytes: u64,
    shadow_vertices: Vec<ShadowVertex>,
    custom: HashMap<u64, CustomDrawFn>,
    images: image::ImageCache,
    image_buffer: Option<wgpu::Buffer>,
    image_buffer_bytes: u64,
    image_vertices: Vec<image::ImageVertex>,
    sampler: wgpu::Sampler,
    format: wgpu::TextureFormat,
    text_system: TextSystem,
    swash: SwashCache,
    cache: Cache,
    viewport: Viewport,
    atlas: TextAtlas,
    text_renderers: Vec<TextRenderer>,
    quad_buffer: Option<wgpu::Buffer>,
    vertices: Vec<Vertex>,
    surfaces: Vec<Surface>,
    pool: Vec<LayerTexture>,
    /// Holds the last frame at the size of the target, so a damaged frame can
    /// redraw part of it and keep the rest.
    canvas: Option<LayerTexture>,
    /// The target the canvas was drawn for. While it differs from the one at
    /// hand the canvas holds nothing usable and the frame must be redrawn whole.
    canvas_holds: Option<([u32; 2], u32)>,
    /// Start of the six vertices that put the canvas on the target.
    blit: u32,
    /// Paints the clear colour over a damaged rectangle, which a loaded
    /// attachment has no other way of getting.
    clear_pipeline: wgpu::RenderPipeline,
    clear_quad: Option<wgpu::Buffer>,
    prepared_target: Option<([u32; 2], u32)>,
    stats: RenderStats,
    profiling: bool,
    /// Created by the first profiled frame on a device with timestamp queries.
    timestamps: Option<profile::Timestamps>,
    timestamps_supported: bool,
}
