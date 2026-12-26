//! One window's surface and the renderer the windows share: making them for
//! a graphics backend or for the CPU renderer, resizing, and presenting a
//! frame. `Application` decides what a frame holds; this puts it on screen.

use crate::{
    Result, RunError, diagnostics,
    graphics::{self, Demand, GraphicsBackend, GraphicsOptions, LossLadder, Recovery},
    startup::startup_stage,
    wakeup::WakeHandle,
};
use glassmere_render_cpu::CpuRenderer;
use glassmere_render_wgpu::{RenderFrame, Renderer};
use glassmere_scene::{Color, Scene};
use std::{
    cell::RefCell,
    num::NonZeroU32,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use winit::{
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};

pub(crate) struct WindowState {
    pub(crate) surfaces: Surfaces,
    pub(crate) renderer: Rc<RefCell<SharedRenderer>>,
    pub(crate) pending_scene: bool,
    pub(crate) accessibility: Option<accesskit_winit::Adapter>,
    pub(crate) window: Arc<Window>,
    pub(crate) ime_target: Option<glassmere_core::NodeId>,
    pub(crate) ime_enabled: bool,
    /// `Context::zoom`, as the host last applied it.
    pub(crate) zoom: f64,
    /// The system's text size the host last applied, 1.0 when it is not
    /// followed.
    pub(crate) text_scale: f64,
    /// How far this window has got in recovering from a lost GPU.
    pub(crate) gpu_loss: LossLadder,
    /// Some for a window that is on the CPU renderer only until it needs the
    /// GPU; see `GraphicsBackend::Adaptive`.
    pub(crate) demand: Option<Demand>,
}

impl WindowState {
    /// Physical pixels per logical pixel of the view: the system's scale for
    /// the screen the window is on, times the zoom and the system's text
    /// size. Everything the view lays
    /// out, and every position it is given, goes through this; the window's
    /// own size and place as the system keeps them do not.
    pub(crate) fn scale(&self) -> f64 {
        self.window.scale_factor() * self.zoom * self.text_scale
    }
}

/// The display's software presentation, shared by its windows.
type CpuContext = Rc<softbuffer::Context<winit::event_loop::OwnedDisplayHandle>>;
type CpuSurface = softbuffer::Surface<winit::event_loop::OwnedDisplayHandle, Arc<Window>>;

/// How a window's pixels reach the screen.
pub(crate) enum Surfaces {
    Gpu {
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
    },
    Cpu {
        context: CpuContext,
        surface: CpuSurface,
        /// What the surface was last sized to; zero asks for a resize.
        size: [u32; 2],
    },
}

pub(crate) struct SharedRenderer {
    pub(crate) renderer: Painter,
    pub(crate) window: Option<WindowId>,
    pub(crate) gpu: GpuRouting,
}

/// The renderer the windows of one display share.
/// Boxed: both are a few kilobytes, and this lives behind an `Rc` anyway.
pub(crate) enum Painter {
    Gpu(Box<Renderer>),
    Cpu(Box<CpuRenderer>),
}

impl Painter {
    /// Both renderers lay text out with the system they will draw it with.
    pub(crate) fn text_system(&mut self) -> &mut glassmere_render_wgpu::TextSystem {
        match self {
            Self::Gpu(renderer) => renderer.text_system(),
            Self::Cpu(renderer) => renderer.text_system(),
        }
    }
}

/// What a presentation leaves for the caller to do.
pub(crate) enum Presented {
    Drawn(Duration),
    /// Nothing was shown; a redraw was asked for where one is needed.
    Skipped,
    /// The surface was busy: come back shortly.
    Retry,
    /// The device or the surface is gone: the window's graphics are to be made
    /// again.
    GpuLost,
}

/// What to paint, and what the renderer needs to know about it.
pub(crate) struct Frame<'a> {
    pub(crate) scene: &'a Scene,
    pub(crate) clear: Color,
    /// The scene differs from the one the renderer prepared.
    pub(crate) changed: bool,
    /// What changed since this renderer's last frame, in logical pixels.
    /// Empty means everything, which is what a renderer that has nothing to
    /// keep needs anyway.
    pub(crate) damage: &'a [glassmere_scene::Rect],
    /// The window's first frame, for the startup diagnostics.
    pub(crate) first: bool,
}

/// GPU times come back a few frames late and the renderer is shared, so the
/// time of a frame may complete while another window is drawing. This
/// remembers who drew which frame and holds a result until its window asks.
#[derive(Default)]
pub(crate) struct GpuRouting {
    /// Renderer frame, the window that drew it and that window's frame number.
    pub(crate) drawn: std::collections::VecDeque<(u64, WindowId, u64)>,
    /// The renderer frame whose profile was routed last.
    pub(crate) routed: Option<u64>,
    pub(crate) arrived: std::collections::HashMap<WindowId, GpuTimes>,
}

/// A window's frame number, its GPU time and the passes it was made of.
type GpuTimes = (u64, Duration, Vec<(String, Duration)>);

impl WindowState {
    pub(crate) async fn new(
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        options: &GraphicsOptions,
        wake: &WakeHandle,
    ) -> Result<Self> {
        let renderer = std::env::var("GLASSMERE_RENDERER").ok();
        if options.wants_cpu(renderer.as_deref()) {
            return Self::cpu(window, Self::display(event_loop)?, None);
        }
        // Initializing every compiled backend loads unused driver stacks and
        // enumerates their adapters. Try one backend, dropping failed attempts
        // before opening the next. WGPU_BACKEND restricts the candidate set.
        let environment = std::env::var("WGPU_BACKEND").ok();
        // Without software presentation an adaptive window takes the GPU.
        if options.starts_on_cpu(environment.as_deref())
            && let Ok(display) = Self::display(event_loop)
            && let Ok(mut state) = Self::cpu(window.clone(), display, None)
        {
            state.demand = Some(Demand::default());
            return Ok(state);
        }
        let candidates = options.candidates(
            wgpu::Instance::enabled_backend_features(),
            environment.as_deref(),
        );
        match graphics::first_available(candidates, |backend| {
            Self::with_backend(window.clone(), event_loop, backend, options, wake)
        })
        .await
        {
            Ok(state) => Ok(state),
            // Painting without an adapter is slower, and it is how the
            // application runs at all on a machine whose drivers cannot.
            Err(error) => {
                crate::report(format_args!(
                    "glassmere: {error}. Falling back to the CPU renderer."
                ));
                Self::cpu(window, Self::display(event_loop)?, None)
            }
        }
    }

    fn display(event_loop: &ActiveEventLoop) -> Result<CpuContext> {
        softbuffer::Context::new(event_loop.owned_display_handle())
            .map(Rc::new)
            .map_err(|error| RunError::Graphics(format!("no software presentation: {error}")))
    }

    /// A window painted by `CpuRenderer`, sharing the renderer of the windows
    /// that are already open when there are any.
    pub(crate) fn cpu(
        window: Arc<Window>,
        context: CpuContext,
        renderer: Option<Rc<RefCell<SharedRenderer>>>,
    ) -> Result<Self> {
        let surface = softbuffer::Surface::new(&context, window.clone())
            .map_err(|error| RunError::Graphics(format!("no software presentation: {error}")))?;
        Ok(Self {
            surfaces: Surfaces::Cpu {
                context,
                surface,
                size: [0; 2],
            },
            renderer: renderer.unwrap_or_else(|| {
                Rc::new(RefCell::new(SharedRenderer {
                    renderer: Painter::Cpu(Box::new(CpuRenderer::new())),
                    window: None,
                    gpu: GpuRouting::default(),
                }))
            }),
            pending_scene: true,
            accessibility: None,
            window,
            ime_target: None,
            ime_enabled: false,
            zoom: 1.0,
            text_scale: 1.0,
            gpu_loss: LossLadder::default(),
            demand: None,
        })
    }

    async fn with_backend(
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        backend: wgpu::Backends,
        options: &GraphicsOptions,
        wake: &WakeHandle,
    ) -> Result<Self> {
        let (instance, surface) = instance_and_surface(&window, event_loop, backend)?;
        let (adapter, device, queue) = open_device(&instance, &surface, options).await?;
        let (surfaces, format) = gpu_surfaces(
            &window,
            instance,
            adapter,
            device.clone(),
            queue.clone(),
            surface,
            options,
            wake,
        )?;
        let renderer = Renderer::new(&device, &queue, format);
        startup_stage("renderer_and_fonts");
        diagnostics::checkpoint("renderer_and_fonts", Some(&device));
        Ok(Self {
            surfaces,
            renderer: Rc::new(RefCell::new(SharedRenderer {
                renderer: Painter::Gpu(Box::new(renderer)),
                window: None,
                gpu: GpuRouting::default(),
            })),
            pending_scene: true,
            accessibility: None,
            window,
            ime_target: None,
            ime_enabled: false,
            zoom: 1.0,
            text_scale: 1.0,
            gpu_loss: LossLadder::default(),
            demand: None,
        })
    }

    pub(crate) fn resize(&mut self) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        match &mut self.surfaces {
            Surfaces::Gpu {
                device,
                surface,
                config,
                configured,
                ..
            } => {
                [config.width, config.height] = graphics::surface_extent(
                    [size.width, size.height],
                    device.limits().max_texture_dimension_2d,
                );
                // The next frame finds a refused surface lost and recovers.
                *configured = graphics::configure(surface, device, config)
                    .inspect_err(|error| tracing::warn!("{error}"))
                    .is_ok();
            }
            // A software surface is sized by the frame that is about to use it.
            Surfaces::Cpu { size, .. } => *size = [0; 2],
        }
    }

    /// The graphics device, for the startup and memory diagnostics.
    pub(crate) fn device(&self) -> Option<&wgpu::Device> {
        match &self.surfaces {
            Surfaces::Gpu { device, .. } => Some(device),
            Surfaces::Cpu { .. } => None,
        }
    }

    pub(crate) fn adapter_name(&self) -> String {
        match &self.surfaces {
            Surfaces::Gpu { adapter, .. } => {
                let info = adapter.get_info();
                format!("{} ({:?})", info.name, info.backend)
            }
            Surfaces::Cpu { .. } => "CPU renderer".to_owned(),
        }
    }

    /// Whether the device has been lost, or has run out of memory, or the
    /// window's surface was refused.
    pub(crate) fn gpu_lost(&self) -> bool {
        matches!(&self.surfaces, Surfaces::Gpu { lost, configured, .. }
            if !configured || lost.load(Ordering::Acquire))
    }

    /// Notes what a frame says about an adaptive window's need for the GPU.
    pub(crate) fn weigh_frame(&mut self, took: Duration, custom_draws: bool) {
        if let Some(demand) = &mut self.demand {
            demand.frame(took, refresh_interval(&self.window), custom_draws);
        }
    }

    /// Before a CPU surface makes way for a GPU one. softbuffer 0.4.8 leaves
    /// its layer behind when dropped, with the last frame in it, hidden under
    /// the GPU's: a single pixel takes that frame's place.
    #[cfg(target_os = "macos")]
    pub(crate) fn blank_cpu_surface(&mut self) {
        if let Surfaces::Cpu { surface, .. } = &mut self.surfaces
            && surface.resize(NonZeroU32::MIN, NonZeroU32::MIN).is_ok()
            && let Ok(buffer) = surface.buffer_mut()
        {
            // Failing to leaves the frame there and nothing else.
            buffer.present().ok();
        }
    }

    /// Takes the surfaces and renderer of `fresh`, made for the same window.
    pub(crate) fn take_graphics(&mut self, fresh: Self) {
        #[cfg(target_os = "macos")]
        self.blank_cpu_surface();
        self.surfaces = fresh.surfaces;
        self.renderer = fresh.renderer;
        self.demand = fresh.demand;
        self.pending_scene = true;
    }

    /// Makes this window's graphics again after `present_gpu` found them lost:
    /// a new instance, device, surface and renderer for this window alone,
    /// since the others that shared the old device find out for themselves.
    /// Where that fails, or this is the second loss since a frame was shown,
    /// the window gets the CPU renderer, as at start. The caller gives the new
    /// renderer what the application registered with the old.
    pub(crate) fn recover(
        &mut self,
        event_loop: &ActiveEventLoop,
        options: &GraphicsOptions,
        wake: &WakeHandle,
    ) -> Result<()> {
        // A window takes one swapchain at a time: let the lost surface go, for
        // one that was never configured, before a new one is made.
        if let Surfaces::Gpu {
            instance, surface, ..
        } = &mut self.surfaces
            && let Ok(blank) = instance.create_surface(self.window.clone())
        {
            *surface = blank;
        }
        // A window that had a device gets one again, not the CPU renderer an
        // adaptive one starts on.
        let mut options = options.clone();
        if options.backend == GraphicsBackend::Adaptive {
            options.backend = GraphicsBackend::Auto;
        }
        let fresh = match self.gpu_loss.lost() {
            Recovery::Recreate => {
                crate::report(format_args!(
                    "glassmere: the graphics were lost. Making new ones for the window."
                ));
                pollster::block_on(Self::new(self.window.clone(), event_loop, &options, wake))?
            }
            Recovery::Cpu => {
                crate::report(format_args!(
                    "glassmere: the graphics were lost again. Falling back to the CPU renderer."
                ));
                Self::cpu(self.window.clone(), Self::display(event_loop)?, None)?
            }
        };
        self.take_graphics(fresh);
        Ok(())
    }

    pub(crate) fn present_gpu(
        &mut self,
        renderer: &mut Renderer,
        frame: Frame<'_>,
    ) -> Result<Presented> {
        if self.gpu_lost() {
            return Ok(Presented::GpuLost);
        }
        let Surfaces::Gpu {
            device,
            queue,
            surface,
            ..
        } = &self.surfaces
        else {
            return Ok(Presented::Skipped);
        };
        // Cheap handle clones, so that a lost surface can be replaced below.
        let (device, queue) = (device.clone(), queue.clone());
        let (texture, suboptimal) = match surface.get_current_texture() {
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

    pub(crate) fn present_cpu(
        &mut self,
        renderer: &mut CpuRenderer,
        frame: Frame<'_>,
    ) -> Result<Presented> {
        let physical = self.window.inner_size();
        let scale = self.scale() as f32;
        let (Some(width), Some(height)) = (
            NonZeroU32::new(physical.width),
            NonZeroU32::new(physical.height),
        ) else {
            return Ok(Presented::Skipped);
        };
        let Surfaces::Cpu { surface, size, .. } = &mut self.surfaces else {
            return Ok(Presented::Skipped);
        };
        let started = Instant::now();
        if *size != [physical.width, physical.height] {
            surface.resize(width, height).map_err(|error| {
                RunError::Graphics(format!("software surface not resized: {error}"))
            })?;
            *size = [physical.width, physical.height];
        }
        let pixels = renderer.render_damaged(
            [physical.width, physical.height],
            scale,
            frame.scene,
            frame.clear,
            cpu_damage(&frame),
        );
        let mut buffer = surface
            .buffer_mut()
            .map_err(|error| RunError::Graphics(format!("no software buffer: {error}")))?;
        for (out, pixel) in buffer.iter_mut().zip(pixels.as_chunks::<4>().0) {
            *out = u32::from(pixel[0]) << 16 | u32::from(pixel[1]) << 8 | u32::from(pixel[2]);
        }
        self.window.pre_present_notify();
        buffer.present().map_err(|error| {
            RunError::Graphics(format!("software frame not presented: {error}"))
        })?;
        Ok(Presented::Drawn(started.elapsed()))
    }
}

/// How long the window's display shows each frame: from its refresh rate
/// where the platform says it, else 60 Hz.
pub(crate) fn refresh_interval(window: &winit::window::Window) -> Duration {
    let millihertz = window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .filter(|&rate| rate > 0)
        .unwrap_or(60_000);
    Duration::from_secs(1000) / millihertz
}

/// An instance of `backend` and its surface for `window`: the first step
/// towards a device, and on the event loop's thread, the only one the window
/// system gives the window's handle to.
pub(crate) fn instance_and_surface(
    window: &Arc<Window>,
    event_loop: &ActiveEventLoop,
    backend: wgpu::Backends,
) -> Result<(wgpu::Instance, wgpu::Surface<'static>)> {
    let mut descriptor = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
        event_loop.owned_display_handle(),
    ));
    descriptor.backends = backend;
    // A swapchain made for the window itself is stretched to its new size until
    // the next frame, so everything in it twitches while an edge is dragged. In
    // a DirectComposition visual it keeps its own size.
    descriptor.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    let instance = wgpu::Instance::new(descriptor);
    startup_stage("gpu_instance");
    diagnostics::checkpoint("gpu_instance", None);
    let surface = instance
        .create_surface(window.clone())
        .map_err(RunError::gpu)?;
    startup_stage("surface_created");
    diagnostics::checkpoint("surface_created", None);
    Ok((instance, surface))
}

/// An adapter that can present to `surface` and a device of it: what takes
/// the time, and may be done on any thread.
pub(crate) async fn open_device(
    instance: &wgpu::Instance,
    surface: &wgpu::Surface<'static>,
    options: &GraphicsOptions,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(surface),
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
    Ok((adapter, device, queue))
}

/// The format windows are drawn in: the surface's first sRGB one.
pub(crate) fn srgb_format(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
) -> Result<wgpu::TextureFormat> {
    surface
        .get_capabilities(adapter)
        .formats
        .into_iter()
        .find(wgpu::TextureFormat::is_srgb)
        .ok_or_else(|| RunError::Graphics("No sRGB surface format".into()))
}

/// The last step: `surface` configured for `window` over the device, and the
/// format its renderer is to draw in. The device is watched from here on. On
/// the event loop's thread, as every configuration is.
#[expect(
    clippy::too_many_arguments,
    reason = "the wgpu objects of a window, taken over one by one"
)]
pub(crate) fn gpu_surfaces(
    window: &Window,
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    options: &GraphicsOptions,
    wake: &WakeHandle,
) -> Result<(Surfaces, wgpu::TextureFormat)> {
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
    config.format = srgb_format(&surface, &adapter)?;
    let capabilities = surface.get_capabilities(&adapter);
    config.present_mode = options.present_mode.among(&capabilities.present_modes);
    // What wgpu makes of `Auto`, except on a DirectComposition visual, where it
    // leaves the alpha mode unspecified.
    if capabilities
        .alpha_modes
        .contains(&wgpu::CompositeAlphaMode::Opaque)
    {
        config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
    }
    config.desired_maximum_frame_latency = options.maximum_frame_latency.max(1);
    // A surface this adapter cannot present to fails the backend, so the
    // next one, and at last the CPU renderer, is tried.
    graphics::configure(&surface, &device, &config).map_err(RunError::Graphics)?;
    startup_stage("presentation_buffers");
    diagnostics::checkpoint("presentation_buffers", Some(&device));
    let format = config.format;
    Ok((
        Surfaces::Gpu {
            instance,
            adapter,
            device,
            queue,
            surface,
            config,
            configured: true,
            lost,
        },
        format,
    ))
}

/// Damage that covers no pixel.
const NOTHING: [glassmere_scene::Rect; 1] = [glassmere_scene::Rect {
    x: 0.0,
    y: 0.0,
    width: 0.0,
    height: 0.0,
}];

/// What the CPU renderer paints of `frame`. A scene it painted last has
/// nothing to paint, which no damage would not say: that means everything,
/// so a wake that changed nothing, such as a timer whose message leaves the
/// view as it was, would repaint the whole window. The renderer hands back
/// its last picture, which the window shows again.
fn cpu_damage<'a>(frame: &Frame<'a>) -> &'a [glassmere_scene::Rect] {
    if frame.changed {
        frame.damage
    } else {
        &NOTHING
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, cpu_damage};
    use glassmere_render_cpu::CpuRenderer;
    use glassmere_scene::{Color, Primitive, Rect, Scene, Size};

    #[test]
    fn a_cpu_frame_whose_scene_did_not_change_repaints_no_pixel() {
        let scene = Scene {
            size: Size::new(40.0, 30.0),
            primitives: vec![Primitive::Quad {
                rect: Rect {
                    x: 5.0,
                    y: 5.0,
                    width: 20.0,
                    height: 10.0,
                },
                color: Color::rgb(200, 30, 30),
                radius: 0.0,
            }],
        };
        let white = Color::rgb(255, 255, 255);
        let frame = |changed| Frame {
            scene: &scene,
            clear: white,
            changed,
            damage: &[],
            first: false,
        };
        let mut renderer = CpuRenderer::default();
        let first = renderer
            .render_damaged([40, 30], 1.0, &scene, white, cpu_damage(&frame(true)))
            .to_vec();
        assert_eq!(renderer.stats().redrawn, 40 * 30);
        let again = renderer
            .render_damaged([40, 30], 1.0, &scene, white, cpu_damage(&frame(false)))
            .to_vec();
        assert_eq!(renderer.stats().redrawn, 0, "nothing changed");
        assert_eq!(again, first, "the last picture is shown again");
    }
}
