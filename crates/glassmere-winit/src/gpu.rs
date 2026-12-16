//! The part of the host that talks to wgpu: the device the windows of a
//! display share, a window's surface, and what the GPU renderer reports.
//! `gpu_absent.rs` stands in for this module in a build without the `gpu`
//! feature, with the same names.

use crate::{
    AppOptions, Result, RunError, diagnostics,
    graphics::{self, GraphicsOptions},
    startup::startup_stage,
    wakeup::WakeHandle,
    window::{Frame, Painter, Presented, Surfaces, WindowState},
};
use glassmere_render_wgpu::RenderFrame;
pub(crate) use glassmere_render_wgpu::Renderer;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
pub(crate) use wgpu::Device;
use winit::{
    dpi::PhysicalSize,
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};

/// What an application draws itself, registered once the window's renderer
/// exists. Inside it, `Renderer::set_custom_draw` takes a callback for an id,
/// and a `Primitive::Custom` with that id in a `CustomWidget` is where it
/// draws. Nothing runs on a window painted without a graphics adapter.
///
/// The closure has to be `Send`. It is called on the event loop's thread,
/// when a window opens.
///
/// ```
/// use glassmere_winit::{AppOptions, GpuSetup};
///
/// let options = AppOptions {
///     gpu: Some(GpuSetup::new(|renderer| {
///         renderer.set_custom_draw(7, Some(Box::new(|draw| { /* wgpu here */ })));
///     })),
///     ..AppOptions::default()
/// };
/// ```
#[derive(Clone)]
pub struct GpuSetup(SharedSetup);

type SharedSetup = Arc<std::sync::Mutex<dyn FnMut(&mut Renderer) + Send>>;

impl GpuSetup {
    /// Wraps `setup`, which is called with the GPU renderer each time a window
    /// opens with these options, to register custom draw callbacks on it.
    /// Windows share one renderer, so a later window calls it again on the
    /// renderer the first one made. A window whose graphics were lost calls
    /// it once more on the new renderer it gets, which has none of the old
    /// one's callbacks or GPU resources.
    pub fn new(setup: impl FnMut(&mut Renderer) + Send + 'static) -> Self {
        Self(Arc::new(std::sync::Mutex::new(setup)))
    }
}

impl std::fmt::Debug for GpuSetup {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("GpuSetup")
    }
}

/// Gives a window's GPU renderer the drawing the application registered.
pub(crate) fn set_up(options: &AppOptions, painter: &mut Painter) {
    if let Some(setup) = &options.gpu
        && let Painter::Gpu(renderer) = painter
        && let Ok(mut setup) = setup.0.lock()
    {
        setup(renderer);
    }
}

/// A window's surface and the device it presents with.
pub(crate) struct Surface {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// Whether wgpu took `config` the last time it was given. A surface
    /// it refused cannot be drawn to: the window is lost.
    configured: bool,
    /// Raised by the device when it is lost; shared by the windows that
    /// share the device.
    lost: Arc<AtomicBool>,
}

/// A surface and a renderer for `window` on the first backend that starts, or
/// why none did.
pub(crate) async fn open(
    window: &Arc<Window>,
    event_loop: &ActiveEventLoop,
    options: &GraphicsOptions,
    wake: &WakeHandle,
) -> std::result::Result<(Box<Surface>, Box<Renderer>), String> {
    // Initializing every compiled backend loads unused driver stacks and
    // enumerates their adapters. Try one backend, dropping failed attempts
    // before opening the next. WGPU_BACKEND restricts the candidate set.
    let environment = std::env::var("WGPU_BACKEND").ok();
    let candidates = options.candidates(
        wgpu::Instance::enabled_backend_features(),
        environment.as_deref(),
    );
    graphics::first_available(candidates, |backend| {
        with_backend(window.clone(), event_loop, backend, options, wake)
    })
    .await
}

async fn with_backend(
    window: Arc<Window>,
    event_loop: &ActiveEventLoop,
    backend: wgpu::Backends,
    options: &GraphicsOptions,
    wake: &WakeHandle,
) -> Result<(Box<Surface>, Box<Renderer>)> {
    let mut descriptor = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
        event_loop.owned_display_handle(),
    ));
    descriptor.backends = backend;
    let instance = wgpu::Instance::new(descriptor);
    startup_stage("gpu_instance");
    diagnostics::checkpoint("gpu_instance", None);
    let surface = instance
        .create_surface(window.clone())
        .map_err(RunError::gpu)?;
    startup_stage("surface_created");
    diagnostics::checkpoint("surface_created", None);
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: options.power_preference.preference(),
            ..Default::default()
        })
        .await
        .map_err(RunError::gpu)?;
    #[cfg(feature = "diagnostics")]
    #[expect(
        clippy::print_stderr,
        reason = "diagnostics output, read by hand when measuring"
    )]
    {
        eprintln!("GPU_ADAPTER {:?}", adapter.get_info());
    }
    startup_stage("adapter_detected");
    diagnostics::checkpoint("adapter_detected", None);
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("glassmere device"),
            // Lets the inspector time render passes on the GPU's own
            // clock where the adapter can; nothing is measured until an
            // inspector is open.
            required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
            memory_hints: options.memory_policy.hints(),
            required_limits: options.limits(&adapter.limits()),
            ..Default::default()
        })
        .await
        .map_err(RunError::gpu)?;
    startup_stage("gpu_device");
    diagnostics::checkpoint("gpu_device", Some(&device));
    // Every window is woken: those that share this device are lost with
    // it, and an idle one would show a dead frame until its next event.
    let lost = graphics::watch(&device, {
        let wake = wake.clone();
        move || {
            wake.wake();
        }
    });
    let size = window.inner_size();
    let [width, height] = graphics::surface_extent(
        [size.width, size.height],
        device.limits().max_texture_dimension_2d,
    );
    let mut config = surface
        .get_default_config(&adapter, width, height)
        .ok_or_else(|| RunError::Graphics("No compatible surface configuration".into()))?;
    let capabilities = surface.get_capabilities(&adapter);
    config.format = capabilities
        .formats
        .into_iter()
        .find(wgpu::TextureFormat::is_srgb)
        .ok_or_else(|| RunError::Graphics("No sRGB surface format".into()))?;
    config.present_mode = options.present_mode.among(&capabilities.present_modes);
    config.desired_maximum_frame_latency = options.maximum_frame_latency.max(1);
    // A surface this adapter cannot present to fails the backend, so the
    // next one, and at last the CPU renderer, is tried.
    graphics::configure(&surface, &device, &config).map_err(RunError::Graphics)?;
    startup_stage("presentation_buffers");
    diagnostics::checkpoint("presentation_buffers", Some(&device));
    let renderer = Renderer::new(&device, &queue, config.format);
    startup_stage("renderer_and_fonts");
    diagnostics::checkpoint("renderer_and_fonts", Some(&device));
    Ok((
        Box::new(Surface {
            instance,
            adapter,
            device,
            queue,
            surface,
            config,
            configured: true,
            lost,
        }),
        Box::new(renderer),
    ))
}

impl Surface {
    /// A surface for another window of the same display, on this device.
    pub(crate) fn share(&self, window: &Arc<Window>) -> Result<Box<Self>> {
        let surface = self
            .instance
            .create_surface(window.clone())
            .map_err(RunError::gpu)?;
        let capabilities = surface.get_capabilities(&self.adapter);
        if !capabilities.formats.contains(&self.config.format) {
            return Err(RunError::Graphics(
                "new window cannot present using the shared graphics device and format".into(),
            ));
        }
        let size = window.inner_size();
        let [width, height] = graphics::surface_extent(
            [size.width, size.height],
            self.device.limits().max_texture_dimension_2d,
        );
        let config = wgpu::SurfaceConfiguration {
            width,
            height,
            present_mode: graphics::offered_or_fifo(
                self.config.present_mode,
                &capabilities.present_modes,
            ),
            ..self.config.clone()
        };
        // A refused surface is found lost at the first frame, which recovers.
        let configured = graphics::configure(&surface, &self.device, &config)
            .inspect_err(|error| tracing::warn!("{error}"))
            .is_ok();
        #[cfg(feature = "diagnostics")]
        #[expect(
            clippy::print_stderr,
            reason = "diagnostics output, read by hand when measuring"
        )]
        {
            eprintln!("GPU_SHARED_DEVICE window={:?}", window.id());
        }
        Ok(Box::new(Self {
            instance: self.instance.clone(),
            adapter: self.adapter.clone(),
            device: self.device.clone(),
            queue: self.queue.clone(),
            surface,
            config,
            configured,
            lost: self.lost.clone(),
        }))
    }

    pub(crate) fn resize(&mut self, size: PhysicalSize<u32>) {
        [self.config.width, self.config.height] = graphics::surface_extent(
            [size.width, size.height],
            self.device.limits().max_texture_dimension_2d,
        );
        // The next frame finds a refused surface lost and recovers.
        self.configured = graphics::configure(&self.surface, &self.device, &self.config)
            .inspect_err(|error| tracing::warn!("{error}"))
            .is_ok();
    }

    /// Lets the window's swapchain go, for one that was never configured: a
    /// window takes one at a time.
    pub(crate) fn release(&mut self, window: &Arc<Window>) {
        if let Ok(blank) = self.instance.create_surface(window.clone()) {
            self.surface = blank;
        }
    }

    pub(crate) fn device(&self) -> &Device {
        &self.device
    }

    pub(crate) fn adapter_name(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} ({:?})", info.name, info.backend)
    }

    /// Whether the device has been lost, or has run out of memory, or the
    /// window's surface was refused.
    pub(crate) fn lost(&self) -> bool {
        !self.configured || self.lost.load(Ordering::Acquire)
    }
}

impl WindowState {
    pub(crate) fn present_gpu(
        &mut self,
        renderer: &mut Renderer,
        frame: Frame<'_>,
    ) -> Result<Presented> {
        if self.gpu_lost() {
            return Ok(Presented::GpuLost);
        }
        let Surfaces::Gpu(gpu) = &self.surfaces else {
            return Ok(Presented::Skipped);
        };
        // Cheap handle clones, so that a lost surface can be replaced below.
        let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
        let (texture, suboptimal) = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => (texture, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => (texture, true),
            wgpu::CurrentSurfaceTexture::Occluded => return Ok(Presented::Skipped),
            wgpu::CurrentSurfaceTexture::Timeout => return Ok(Presented::Retry),
            wgpu::CurrentSurfaceTexture::Outdated => {
                // Reconfiguring answers it, unless it keeps coming back.
                if self.gpu_loss.outdated() {
                    return Ok(Presented::GpuLost);
                }
                self.resize();
                self.window.request_redraw();
                return Ok(Presented::Skipped);
            }
            // The surface or the device is gone, or the configuration was
            // refused: only new graphics help.
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Validation => {
                return Ok(Presented::GpuLost);
            }
        };
        let target = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        // What the surface holds, which is the window's size unless that is
        // past what the device can make.
        let size = [texture.texture.width(), texture.texture.height()];
        let scale = self.scale() as f32;
        let started = Instant::now();
        {
            let _render_span = tracing::trace_span!("glassmere.render").entered();
            let mut input = RenderFrame::new(
                &device,
                &queue,
                &target,
                size,
                scale,
                frame.scene,
                frame.clear,
            );
            input.scene_changed = frame.changed;
            input.damage = frame.damage;
            renderer.render_cached(input)?;
        }
        if frame.first {
            diagnostics::checkpoint("first_render", Some(&device));
        }
        self.window.pre_present_notify();
        queue.present(texture);
        let render = started.elapsed();
        if frame.first {
            diagnostics::checkpoint("first_present", Some(&device));
        }
        if suboptimal {
            self.resize();
        }
        if !self.gpu_lost() {
            self.gpu_loss.presented();
        }
        Ok(Presented::Drawn(render))
    }
}

/// GPU times come back a few frames late and the renderer is shared, so the
/// time of a frame may complete while another window is drawing. This
/// remembers who drew which frame and holds a result until its window asks.
#[derive(Default)]
pub(crate) struct Routing {
    /// Renderer frame, the window that drew it and that window's frame number.
    drawn: std::collections::VecDeque<(u64, WindowId, u64)>,
    /// The renderer frame whose profile was routed last.
    routed: Option<u64>,
    arrived: std::collections::HashMap<WindowId, GpuTimes>,
}

/// A window's frame number, its GPU time and the passes it was made of.
type GpuTimes = (u64, Duration, Vec<(String, Duration)>);

/// Hands the GPU times of the frames that completed to the windows that drew
/// them, and the inspector the counters of this one.
pub(crate) fn record_profile(
    recorder: &mut glassmere_devtools::Recorder,
    inspected: bool,
    state: &WindowState,
    renderer: &Renderer,
    routing: &mut Routing,
) {
    let core_frame = recorder
        .frames()
        .back()
        .map_or(0, |record| record.stats.frame);
    let window = state.window.id();
    let stats = renderer.stats();
    routing.drawn.push_back((stats.frames, window, core_frame));
    while routing.drawn.len() > 32 {
        routing.drawn.pop_front();
    }
    // Whatever completed goes to the window that drew it, which may
    // not be this one.
    if let Some(profile) = renderer.gpu_profile()
        && routing.routed != Some(profile.frame)
    {
        routing.routed = Some(profile.frame);
        if let Some((_, owner, frame)) = routing
            .drawn
            .iter()
            .find(|(drawn, ..)| *drawn == profile.frame)
        {
            let passes = profile
                .passes
                .iter()
                .map(|pass| (pass.label.clone(), pass.duration))
                .collect();
            // One entry per window that ever drew while an
            // inspector was open, overwritten and never pruned; prune
            // on window close if apps start opening thousands.
            routing
                .arrived
                .insert(*owner, (*frame, profile.total, passes));
        }
    }
    if inspected {
        let arrived = routing.arrived.remove(&window);
        let memory = stats.memory;
        let snapshot = glassmere_devtools::GpuSnapshot {
            adapter: state.adapter_name(),
            software: false,
            timestamps: renderer.timestamps_supported(),
            passes: match &arrived {
                Some((_, _, passes)) => passes.clone(),
                None => recorder
                    .gpu_snapshot()
                    .map(|last| last.passes.clone())
                    .unwrap_or_default(),
            },
            draw_calls: stats.draw_calls as u32,
            quads: stats.quads as u32,
            text_batches: stats.text_batches as u32,
            render_passes: stats.passes as u32,
            memory: vec![
                ("Vertex and uniform buffers".into(), memory.buffers),
                ("Image atlas".into(), memory.image_atlas),
                ("Image textures".into(), memory.image_textures),
                ("Offscreen layers".into(), memory.layers),
                ("Damage canvas".into(), memory.canvas),
                ("Profiling".into(), memory.profiling),
            ],
            memory_peak: memory.peak,
            driver: state
                .device()
                .and_then(Renderer::driver_memory)
                .map(|driver| (driver.allocated, driver.reserved)),
        };
        recorder.gpu(snapshot, arrived.map(|(frame, total, _)| (frame, total)));
    }
}

/// What the device has allocated, for the memory diagnostics.
#[cfg(feature = "diagnostics")]
#[expect(
    clippy::let_underscore_must_use,
    clippy::print_stderr,
    reason = "the memory trace is best effort, and scripts/measure-window-memory.ps1 reads it"
)]
pub(crate) fn report_memory(stage: &str, device: &Device) {
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    if let Some(report) = device.generate_allocator_report() {
        eprintln!(
            "GPU_MEMORY {stage} allocated={} reserved={} allocations={}",
            report.total_allocated_bytes,
            report.total_reserved_bytes,
            report.allocations.len()
        );
    }
}

#[cfg_attr(
    feature = "diagnostics",
    expect(
        clippy::print_stderr,
        reason = "diagnostics output, read by hand when measuring"
    )
)]
pub(crate) fn render_statistics(stage: &str, renderer: &Renderer) {
    #[cfg(feature = "diagnostics")]
    if std::env::var_os("GLASSMERE_MEMORY_TRACE").is_some() {
        eprintln!("RENDER_STATS {stage} {:?}", renderer.stats());
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = (stage, renderer);
}
