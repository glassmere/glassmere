//! Renders a scene to pixels without a GPU, for screenshots in any CI, for
//! export, and as the desktop host's fallback on machines where no graphics
//! adapter works.
//!
//! ```
//! use glassmere_core::Context;
//! use glassmere_render_cpu::CpuRenderer;
//! use glassmere_scene::{Color, Size};
//!
//! let mut context = Context::new();
//! let mut renderer = CpuRenderer::new();
//! context.run(Size::new(800.0, 600.0), renderer.text_system(), |ui| ui.label("Hello"));
//! let pixels = renderer.render([800, 600], 1.0, context.scene(), Color::rgb(16, 23, 34));
//! assert_eq!(pixels.len(), 800 * 600 * 4);
//! ```
//!
//! It follows the display list as `glassmere-render-wgpu` does: the same clip
//! stack, the same layers snapped to the pixel grid, the same shaped text from
//! `glassmere-text`, the same premultiplied linear texels. Like an sRGB render
//! target it blends in linear light, so translucent fills, faded layers and
//! the soft edges of glyphs come out the same. tiny-skia supplies geometry:
//! the coverage of rounded corners and the resampling of images and
//! transformed layers.
//!
//! It is close to the GPU's output, not identical. A quad's edge is covered by
//! its exact area here and feathered by the shader there, and what is resampled
//! is filtered on sRGB-encoded values here and in linear light there. Both show
//! at edges, never across a flat area.
#![warn(missing_docs)]
mod draw;
mod frame;
mod gamma;
mod image;
mod photo;
mod shadow;
mod skia;
mod surface;
mod text_memo;

use gamma::Gamma;
use glassmere_scene::filter::Premultiply;
use glassmere_text::TextSystem;
use glassmere_text::cosmic_text::SwashCache;
use photo::{PHOTO_BYTES, Raster};
use std::collections::HashMap;
use std::time::Duration;
use text_memo::TextMemo;
use tiny_skia::Pixmap;

/// The longest side a vector image or a layer is rasterized at.
const MAX_SIDE: u32 = 8192;
/// Bytes of text that frames painted in part may shape, beyond the text the
/// last whole frame held, before the next frame is painted whole.
const STALE_TEXT_BYTES: usize = 64 * 1024;
/// Stops of a gradient past this are dropped, as on the GPU, where the shader
/// holds a fixed number of them.
pub const MAX_GRADIENT_STOPS: usize = 8;

/// Counters from the CPU renderer, for an inspector or a test.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct CpuStats {
    /// Frames painted so far; a call with an unusable target does not count.
    pub frames: u64,
    /// Pixels of the target the last frame painted: all of them, or the
    /// damaged part when the caller gave one.
    pub redrawn: u64,
    /// Time the last `render` took.
    pub render: Duration,
    /// Offscreen layers of the last frame.
    pub layers: usize,
    /// Glyph images looked up to lay text over the last frame. A block of text
    /// is counted again for each damaged region it reaches. A glyph with no
    /// image is not counted; one whose pixels fall outside the clip is.
    pub glyphs: usize,
}

/// Paints a `Scene` into an RGBA8 buffer on the CPU, with no GPU or window.
/// It keeps the last frame, so that a frame of the same size is painted into
/// the same buffer and a damaged frame repaints only the damage, and it caches
/// shaped text and resampled images between frames.
pub struct CpuRenderer {
    text: TextSystem,
    swash: SwashCache,
    /// The finished frame, kept so that a frame of the same size reuses its
    /// buffer and so that a damaged frame has something to paint over.
    target: Option<Pixmap>,
    /// The size and scale the kept frame was painted at. Anything else, and
    /// what is in the target is not the previous picture.
    painted: Option<([u32; 2], u32)>,
    /// How many shaped texts the last whole frame kept.
    text_kept: usize,
    /// Bytes of text the last whole frame held.
    text_kept_bytes: usize,
    /// How many shaped texts the cache held, and how many bytes of text
    /// they came to, when the last frame ended or, for a frame painted in
    /// part, when it last grew. The count of blocks alone does not bound the
    /// memory, for a block of text can be large.
    text_seen: usize,
    text_seen_bytes: usize,
    /// What the last whole frame asked of the text cache, to be checked
    /// against rather than asked again.
    text_memo: TextMemo,
    /// Texels ready to sample, by image and pixel size, with the frame that
    /// used them last: vector images rasterized, translucent ones converted,
    /// photos filtered down. A filtered photo is kept for `PHOTO_IDLE_FRAMES`
    /// frames and up to `photo_budget` bytes, anything else for two frames.
    rasters: HashMap<(u64, [u32; 2]), Raster>,
    photo_budget: usize,
    gamma: Gamma,
    premultiply: Premultiply,
    /// How much of each visible column the square quad being filled covers,
    /// 0..=255. Every quad writes it afresh; it is kept only so that filling
    /// one allocates nothing.
    columns: Vec<u8>,
    stats: CpuStats,
}

impl Default for CpuRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuRenderer {
    /// A renderer with a default `TextSystem`.
    #[must_use]
    pub fn new() -> Self {
        Self::with_text_system(TextSystem::default())
    }

    /// Like `new`, with a caller-provided font system (see `TextSystem::with_fonts`).
    pub fn with_text_system(text: TextSystem) -> Self {
        Self {
            text,
            swash: SwashCache::new(),
            target: None,
            painted: None,
            text_kept: 0,
            text_kept_bytes: 0,
            text_seen: 0,
            text_seen_bytes: 0,
            text_memo: TextMemo::default(),
            rasters: HashMap::new(),
            photo_budget: PHOTO_BYTES,
            gamma: Gamma::new(),
            premultiply: Premultiply::new(),
            columns: Vec::new(),
            stats: CpuStats::default(),
        }
    }

    /// The measurer to lay the scene out with, so that text fits what is drawn.
    pub fn text_system(&mut self) -> &mut TextSystem {
        &mut self.text
    }

    /// A copy of the counters as of the last frame; see `CpuStats`.
    pub fn stats(&self) -> CpuStats {
        self.stats
    }
}

#[cfg(test)]
mod tests;
