//! One window's surface and the renderer the windows share: making them for
//! a graphics backend or for the CPU renderer, resizing, and presenting a
//! frame. `Application` decides what a frame holds; this puts it on screen.

use crate::{
    Result, RunError, gpu,
    graphics::{GraphicsOptions, LossLadder, Recovery},
    wakeup::WakeHandle,
};
use glassmere_render_cpu::CpuRenderer;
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
    /// How far this window has got in recovering from a lost GPU.
    pub(crate) gpu_loss: LossLadder,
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
    Gpu(Box<gpu::Surface>),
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
    pub(crate) gpu: gpu::Routing,
}

/// The renderer the windows of one display share.
/// Boxed: both are a few kilobytes, and this lives behind an `Rc` anyway.
pub(crate) enum Painter {
    Gpu(Box<gpu::Renderer>),
    Cpu(Box<CpuRenderer>),
}

impl Painter {
    /// Both renderers lay text out with the system they will draw it with.
    pub(crate) fn text_system(&mut self) -> &mut glassmere_text::TextSystem {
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
        match gpu::open(&window, event_loop, options, wake).await {
            Ok((surface, renderer)) => Ok(Self::of(
                window,
                Surfaces::Gpu(surface),
                Self::sole(Painter::Gpu(renderer)),
            )),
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
        let renderer =
            renderer.unwrap_or_else(|| Self::sole(Painter::Cpu(Box::new(CpuRenderer::new()))));
        let surfaces = Surfaces::Cpu {
            context,
            surface,
            size: [0; 2],
        };
        Ok(Self::of(window, surfaces, renderer))
    }

    /// A renderer of its own, for the first window of a display.
    fn sole(renderer: Painter) -> Rc<RefCell<SharedRenderer>> {
        Rc::new(RefCell::new(SharedRenderer {
            renderer,
            window: None,
            gpu: gpu::Routing::default(),
        }))
    }

    /// A window that has shown nothing yet.
    pub(crate) fn of(
        window: Arc<Window>,
        surfaces: Surfaces,
        renderer: Rc<RefCell<SharedRenderer>>,
    ) -> Self {
        Self {
            surfaces,
            renderer,
            pending_scene: true,
            accessibility: None,
            window,
            ime_target: None,
            ime_enabled: false,
            zoom: 1.0,
            text_scale: 1.0,
            gpu_loss: LossLadder::default(),
        }
    }

    pub(crate) fn resize(&mut self) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        match &mut self.surfaces {
            Surfaces::Gpu(gpu) => gpu.resize(size),
            // A software surface is sized by the frame that is about to use it.
            Surfaces::Cpu { size, .. } => *size = [0; 2],
        }
    }

    /// The graphics device, for the startup and memory diagnostics.
    pub(crate) fn device(&self) -> Option<&gpu::Device> {
        match &self.surfaces {
            Surfaces::Gpu(gpu) => Some(gpu.device()),
            Surfaces::Cpu { .. } => None,
        }
    }

    pub(crate) fn adapter_name(&self) -> String {
        match &self.surfaces {
            Surfaces::Gpu(gpu) => gpu.adapter_name(),
            Surfaces::Cpu { .. } => "CPU renderer, no graphics adapter".to_owned(),
        }
    }

    /// Whether the device has been lost, or has run out of memory, or the
    /// window's surface was refused.
    pub(crate) fn gpu_lost(&self) -> bool {
        matches!(&self.surfaces, Surfaces::Gpu(gpu) if gpu.lost())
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
        // Let the lost surface go before a new one is made.
        if let Surfaces::Gpu(gpu) = &mut self.surfaces {
            gpu.release(&self.window);
        }
        let fresh = match self.gpu_loss.lost() {
            Recovery::Recreate => {
                crate::report(format_args!(
                    "glassmere: the graphics were lost. Making new ones for the window."
                ));
                pollster::block_on(Self::new(self.window.clone(), event_loop, options, wake))?
            }
            Recovery::Cpu => {
                crate::report(format_args!(
                    "glassmere: the graphics were lost again. Falling back to the CPU renderer."
                ));
                Self::cpu(self.window.clone(), Self::display(event_loop)?, None)?
            }
        };
        self.surfaces = fresh.surfaces;
        self.renderer = fresh.renderer;
        Ok(())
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
