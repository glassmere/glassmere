//! The renderer's methods: its settings and the two render entry points here,
//! construction, scene recording, preparation and drawing in the child modules,
//! one step of a frame each. The struct itself is in the crate root.

mod draw;
mod pipelines;
mod prepare;
mod record;

pub use pipelines::Pipelines;

use crate::{
    CustomDrawFn, DriverMemory, GpuProfile, RenderFrame, RenderResult, RenderStats, Renderer,
    TextSystem,
};
use glassmere_scene::{Color, Scene};
use glyphon::Viewport;

pub(crate) struct LayerTexture {
    size: [u32; 2],
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    /// glyphon needs the resolution of the surface it draws into.
    viewport: Viewport,
    /// Preparations since this texture was last used.
    idle: u32,
}

impl Renderer {
    /// Switches GPU pass timing on or off; off by default. While off nothing
    /// is written to query sets, nothing is read back and the buffers used for
    /// it are released. Hosts switch it on while an inspector is open.
    pub fn set_profiling(&mut self, enabled: bool) {
        self.profiling = enabled;
        if !enabled {
            self.timestamps = None;
            self.stats.memory.profiling = 0;
            self.stats.memory.settle();
        }
    }

    /// Whether GPU pass timing is on; see `set_profiling`.
    pub fn profiling(&self) -> bool {
        self.profiling
    }

    /// Whether the device was created with `wgpu::Features::TIMESTAMP_QUERY`,
    /// which the host has to request. Without it there are no GPU times and
    /// the CPU time around `render` is all a host can show.
    pub fn timestamps_supported(&self) -> bool {
        self.timestamps_supported
    }

    /// GPU times of the most recent profiled frame that has come back.
    pub fn gpu_profile(&self) -> Option<&GpuProfile> {
        self.timestamps.as_ref()?.latest.as_ref()
    }

    /// Starts the memory high-water mark again from the current total.
    pub fn reset_peak(&mut self) {
        self.stats.memory.peak = self.stats.memory.total;
    }

    /// The driver allocator's figures for the whole device, where the backend
    /// has such an allocator; show it beside `RenderStats::memory`, which is
    /// this renderer alone.
    #[must_use]
    pub fn driver_memory(device: &wgpu::Device) -> Option<DriverMemory> {
        let report = device.generate_allocator_report()?;
        Some(DriverMemory {
            allocated: report.total_allocated_bytes,
            reserved: report.total_reserved_bytes,
            allocations: report.allocations.len(),
        })
    }

    /// The text system the renderer shapes and caches text with.
    pub fn text_system(&mut self) -> &mut TextSystem {
        &mut self.text_system
    }

    /// A copy of the counters as of the last frame; see `RenderStats`.
    pub fn stats(&self) -> RenderStats {
        self.stats
    }

    /// GPU memory images may occupy before textures the last preparation did
    /// not draw are released early. 256 MiB by default. Images on screen are
    /// never dropped, so a frame that needs more than this still renders.
    pub fn set_image_budget(&mut self, bytes: u64) {
        self.images.budget = bytes;
    }

    /// What draws a `Primitive::Custom` carrying `id`: the application's own
    /// wgpu code, inside the renderer's pass, in display-list order. `None`
    /// forgets the id again, and a primitive whose id is not registered draws
    /// nothing. Callbacks are not part of the prepared frame, so registering
    /// one takes effect on the next frame, replay or not, which is drawn whole
    /// whatever damage it names.
    pub fn set_custom_draw(&mut self, id: u64, draw: Option<CustomDrawFn>) {
        match draw {
            Some(draw) => self.custom.insert(id, draw),
            None => self.custom.remove(&id),
        };
        // No damage covers what the callback draws, or drew.
        self.canvas_holds = None;
    }

    /// Paint in display-list order. `physical_size` and `scale` describe the target;
    /// scene geometry remains in logical pixels. A zero side in `physical_size`,
    /// or a `scale` that is not positive and finite, draws nothing and returns
    /// `Ok(())`. `target` has to have the format given to `new`.
    ///
    /// # Errors
    ///
    /// Returns a [`crate::RenderError`] when glyphs cannot be prepared or drawn.
    #[expect(
        clippy::too_many_arguments,
        reason = "the wgpu objects a host owns, and what to draw with them"
    )]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        physical_size: [u32; 2],
        scale: f32,
        scene: &Scene,
        clear: Color,
    ) -> RenderResult<()> {
        self.render_cached(RenderFrame::new(
            device,
            queue,
            target,
            physical_size,
            scale,
            scene,
            clear,
        ))
    }

    /// Paints `frame` as `render` does, but a frame whose `scene_changed` is
    /// `false` reuses the glyph and quad buffers prepared by the last call
    /// without uploading them again, and its `damage` limits what is redrawn.
    /// See [`RenderFrame`] for what a host has to pass when.
    ///
    /// # Errors
    ///
    /// Returns a [`crate::RenderError`] when glyphs cannot be prepared or drawn.
    pub fn render_cached(&mut self, frame: RenderFrame<'_>) -> RenderResult<()> {
        let RenderFrame {
            device,
            queue,
            target,
            physical_size,
            scale,
            scene,
            clear,
            scene_changed,
            damage,
        } = frame;
        if physical_size.contains(&0) || !scale.is_finite() || scale <= 0.0 {
            return Ok(());
        }
        let target_key = (physical_size, scale.to_bits());
        let damage = self.prepare_canvas(device, queue, target_key, damage);
        if !scene_changed && self.prepared_target == Some(target_key) {
            return self.draw(device, queue, target, clear, damage);
        }
        self.prepared_target = None;
        let mut recording = self.begin_recording(device, queue, physical_size, scale);
        self.record_scene(device, queue, &mut recording, scene);
        self.prepare_text(device, queue, &recording)?;
        self.upload_vertices(device, queue, &mut recording);
        self.finish_preparation(recording, target_key);
        self.draw(device, queue, target, clear, damage)
    }
}
