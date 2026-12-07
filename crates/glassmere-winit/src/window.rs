//! One window's surface and the renderer the windows share: making them for
//! a graphics backend or for the CPU renderer, resizing, and presenting a
//! frame. `Application` decides what a frame holds; this puts it on screen.

use crate::{
    Result, RunError, diagnostics,
    graphics::{self, GraphicsOptions},
    startup::startup_stage,
};
use glassmere_render_cpu::CpuRenderer;
use glassmere_render_wgpu::Renderer;
use glassmere_scene::{Color, Scene};
use std::{
    cell::RefCell,
    num::NonZeroU32,
    rc::Rc,
    sync::Arc,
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
    ) -> Result<Self> {
        let renderer = std::env::var("GLASSMERE_RENDERER").ok();
        if options.wants_cpu(renderer.as_deref()) {
            return Self::cpu(window, Self::display(event_loop)?, None);
        }
        // Initializing every compiled backend loads unused driver stacks and
        // enumerates their adapters. Try one backend, dropping failed attempts
        // before opening the next. WGPU_BACKEND restricts the candidate set.
        let environment = std::env::var("WGPU_BACKEND").ok();
        let candidates = options.candidates(
            wgpu::Instance::enabled_backend_features(),
            environment.as_deref(),
        );
        match graphics::first_available(candidates, |backend| {
            Self::with_backend(window.clone(), event_loop, backend, options)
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
        })
    }

    async fn with_backend(
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        backend: wgpu::Backends,
        options: &GraphicsOptions,
    ) -> Result<Self> {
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
                power_preference: wgpu::PowerPreference::LowPower,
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
                required_limits: options.limits(),
                ..Default::default()
            })
            .await
            .map_err(RunError::gpu)?;
        startup_stage("gpu_device");
        diagnostics::checkpoint("gpu_device", Some(&device));
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or_else(|| RunError::Graphics("No compatible surface configuration".into()))?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(wgpu::TextureFormat::is_srgb)
            .ok_or_else(|| RunError::Graphics("No sRGB surface format".into()))?;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = options.maximum_frame_latency.max(1);
        surface.configure(&device, &config);
        startup_stage("presentation_buffers");
        diagnostics::checkpoint("presentation_buffers", Some(&device));
        let renderer = Renderer::new(&device, &queue, config.format);
        startup_stage("renderer_and_fonts");
        diagnostics::checkpoint("renderer_and_fonts", Some(&device));
        Ok(Self {
            surfaces: Surfaces::Gpu {
                instance,
                adapter,
                device,
                queue,
                surface,
                config,
            },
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
                ..
            } => {
                config.width = size.width;
                config.height = size.height;
                surface.configure(device, config);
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
            Surfaces::Cpu { .. } => "CPU renderer, no graphics adapter".to_owned(),
        }
    }

    pub(crate) fn present_gpu(
        &mut self,
        renderer: &mut Renderer,
        frame: Frame<'_>,
    ) -> Result<Presented> {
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
                self.resize();
                self.window.request_redraw();
                return Ok(Presented::Skipped);
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                if let Surfaces::Gpu {
                    instance, surface, ..
                } = &mut self.surfaces
                {
                    *surface = instance
                        .create_surface(self.window.clone())
                        .map_err(RunError::gpu)?;
                }
                self.resize();
                self.window.request_redraw();
                return Ok(Presented::Skipped);
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(RunError::Graphics("Surface validation failed".into()));
            }
        };
        let target = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let size = self.window.inner_size();
        let scale = self.scale() as f32;
        let started = Instant::now();
        {
            let _render_span = tracing::trace_span!("glassmere.render").entered();
            renderer.render_cached(
                &device,
                &queue,
                &target,
                [size.width, size.height],
                scale,
                frame.scene,
                frame.clear,
                frame.changed,
                frame.damage,
            )?;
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
            frame.damage,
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
