//! Stands in for `gpu.rs` in a build without the `gpu` feature. Its types have
//! no values, so nothing that would use one runs, and `open` says why there is
//! none; the host then paints with the CPU renderer.

use crate::{
    AppOptions, Result,
    graphics::{GraphicsBackend, GraphicsOptions},
    wakeup::WakeHandle,
    window::{Frame, Painter, Presented, WindowState},
};
use glassmere_text::TextSystem;
use std::{convert::Infallible, sync::Arc};
use winit::{dpi::PhysicalSize, event_loop::ActiveEventLoop, window::Window};

pub(crate) struct Renderer(Infallible);
pub(crate) struct Surface(Infallible);
pub(crate) type Device = Infallible;
#[derive(Default)]
pub(crate) struct Routing {}

pub(crate) fn set_up(_: &AppOptions, _: &mut Painter) {}

/// Why there is no GPU for a window asked to be drawn by `backend`.
fn refusal(backend: GraphicsBackend) -> String {
    format!("{backend:?} was asked for, but this build has no GPU renderer")
}

pub(crate) async fn open(
    _: &Arc<Window>,
    _: &ActiveEventLoop,
    options: &GraphicsOptions,
    _: &WakeHandle,
) -> std::result::Result<(Box<Surface>, Box<Renderer>), String> {
    Err(refusal(options.backend))
}

impl Renderer {
    pub(crate) fn text_system(&mut self) -> &mut TextSystem {
        match self.0 {}
    }

    pub(crate) fn set_profiling(&mut self, _: bool) {
        match self.0 {}
    }
}

impl Surface {
    pub(crate) fn share(&self, _: &Arc<Window>) -> Result<Box<Self>> {
        match self.0 {}
    }

    pub(crate) fn resize(&mut self, _: PhysicalSize<u32>) {
        match self.0 {}
    }

    pub(crate) fn release(&mut self, _: &Arc<Window>) {
        match self.0 {}
    }

    pub(crate) fn device(&self) -> &Device {
        match self.0 {}
    }

    pub(crate) fn adapter_name(&self) -> String {
        match self.0 {}
    }

    pub(crate) fn lost(&self) -> bool {
        match self.0 {}
    }
}

impl WindowState {
    pub(crate) fn present_gpu(
        &mut self,
        renderer: &mut Renderer,
        _: Frame<'_>,
    ) -> Result<Presented> {
        match renderer.0 {}
    }
}

pub(crate) fn record_profile(
    _: &mut glassmere_devtools::Recorder,
    _: bool,
    _: &WindowState,
    renderer: &Renderer,
    _: &mut Routing,
) {
    match renderer.0 {}
}

#[cfg(feature = "diagnostics")]
pub(crate) fn report_memory(_: &str, device: &Device) {
    match *device {}
}

pub(crate) fn render_statistics(_: &str, renderer: &Renderer) {
    match renderer.0 {}
}

#[cfg(test)]
mod tests {
    use super::refusal;
    use crate::graphics::{GraphicsBackend, GraphicsOptions};

    /// `WindowState::new` paints with the CPU renderer without a word where
    /// `wants_cpu` holds, and reports what `open` returns before it does where
    /// it does not.
    #[test]
    fn a_gpu_backend_is_refused_aloud_and_auto_is_the_cpu_without_a_word() {
        let asked = |backend| GraphicsOptions {
            backend,
            ..Default::default()
        };
        for backend in [GraphicsBackend::Auto, GraphicsBackend::Cpu] {
            assert!(asked(backend).wants_cpu(None), "{backend:?}");
        }
        for (backend, name) in [
            (GraphicsBackend::Direct3D12, "Direct3D12"),
            (GraphicsBackend::Vulkan, "Vulkan"),
            (GraphicsBackend::Metal, "Metal"),
            (GraphicsBackend::OpenGl, "OpenGl"),
        ] {
            assert!(!asked(backend).wants_cpu(None), "{backend:?}");
            assert_eq!(
                refusal(backend),
                format!("{name} was asked for, but this build has no GPU renderer")
            );
        }
    }
}
