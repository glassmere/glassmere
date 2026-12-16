//! The part of the graphics options that speaks wgpu: what the device and the
//! surface are asked for, and the order in which backends are tried.

use super::{
    GpuMemoryPolicy, GpuPowerPreference, GpuPresentMode, GraphicsBackend, GraphicsOptions,
};
use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

impl GpuMemoryPolicy {
    pub(crate) fn hints(self) -> wgpu::MemoryHints {
        match self {
            Self::Compact => wgpu::MemoryHints::Manual {
                suballocated_device_memory_block_size: 4 * 1024 * 1024..16 * 1024 * 1024,
            },
            Self::Balanced => wgpu::MemoryHints::MemoryUsage,
        }
    }
}

impl GpuPowerPreference {
    pub(crate) fn preference(self) -> wgpu::PowerPreference {
        match self {
            Self::LowPower => wgpu::PowerPreference::LowPower,
            Self::HighPerformance => wgpu::PowerPreference::HighPerformance,
        }
    }
}

impl GpuPresentMode {
    fn mode(self) -> wgpu::PresentMode {
        match self {
            Self::Fifo => wgpu::PresentMode::Fifo,
            Self::Mailbox => wgpu::PresentMode::Mailbox,
            Self::Immediate => wgpu::PresentMode::Immediate,
        }
    }

    /// The mode if the surface offers it, else `Fifo`.
    pub(crate) fn among(self, offered: &[wgpu::PresentMode]) -> wgpu::PresentMode {
        offered_or_fifo(self.mode(), offered)
    }
}

/// `mode` if the surface offers it, else `Fifo`, which every surface has. A new
/// window takes the first window's mode through this, as its surface can differ.
pub(crate) fn offered_or_fifo(
    mode: wgpu::PresentMode,
    offered: &[wgpu::PresentMode],
) -> wgpu::PresentMode {
    if offered.contains(&mode) {
        mode
    } else {
        wgpu::PresentMode::Fifo
    }
}

impl GraphicsOptions {
    /// The backends to try, in order: those asked for (by the option, or by
    /// `environment`, the value of `WGPU_BACKEND`, when the option is `Auto`)
    /// that are also in `compiled`.
    pub(crate) fn candidates(
        &self,
        compiled: wgpu::Backends,
        environment: Option<&str>,
    ) -> Vec<wgpu::Backends> {
        use wgpu::Backends as B;
        let requested = match self.backend {
            GraphicsBackend::Auto => environment.map_or_else(B::all, B::from_comma_list),
            GraphicsBackend::Direct3D12 => B::DX12,
            GraphicsBackend::Vulkan => B::VULKAN,
            GraphicsBackend::Metal => B::METAL,
            GraphicsBackend::OpenGl => B::GL,
            GraphicsBackend::Cpu => B::empty(),
        } & compiled;
        [B::METAL, B::DX12, B::VULKAN, B::GL]
            .into_iter()
            .filter(|backend| requested.contains(*backend))
            .collect()
    }

    /// The limits to ask the device for, given what `adapter` offers. The
    /// largest texture is asked for up to `MAX_TEXTURE_SIDE`, since wgpu's
    /// default of 8192 is below a window across three 4K screens.
    pub(crate) fn limits(&self, adapter: &wgpu::Limits) -> wgpu::Limits {
        wgpu::Limits {
            max_non_sampler_bindings: self.max_resource_bindings,
            max_texture_dimension_2d: adapter.max_texture_dimension_2d.min(MAX_TEXTURE_SIDE),
            ..Default::default()
        }
    }
}

/// The largest texture side the device is asked for: what Direct3D 12 allows,
/// and what most adapters offer.
const MAX_TEXTURE_SIDE: u32 = 16_384;

/// The size to give a window's surface: the window's, but at least a pixel and
/// at most `limit`, the largest side of a texture the device can make
/// (`max_texture_dimension_2d`). Past that wgpu panics, and a window spanning
/// several screens, or one at a high scale factor, can get there.
pub(crate) fn surface_extent(window: [u32; 2], limit: u32) -> [u32; 2] {
    window.map(|side| side.clamp(1, limit.max(1)))
}

/// Configures `surface`, handing back what wgpu refused instead of passing it to
/// the device's error handler. A surface the adapter cannot present to (a
/// virtual or remote display, a GPU that does not drive the screen) is refused
/// here, and taking its first frame would panic.
pub(crate) fn configure(
    surface: &wgpu::Surface<'_>,
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> Result<(), String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    surface.configure(device, config);
    refused(pollster::block_on(scope.pop()))
}

/// The error a configuration scope caught, on one line for `report`.
fn refused(error: Option<wgpu::Error>) -> Result<(), String> {
    error.map_or(Ok(()), |error| {
        let text = error.to_string();
        Err(format!(
            "the window's surface cannot be shown: {}",
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        ))
    })
}

/// A flag that goes up when `device` is lost or out of memory, which only a
/// new device cures. `wake` is called then, so that the windows see it without
/// waiting for input. Other errors that wgpu cannot hand back (it panics on
/// them unless told otherwise) are reported, the first through `report` and
/// the rest as `tracing` events, and the frame goes on.
pub(crate) fn watch(
    device: &wgpu::Device,
    wake: impl Fn() + Send + Sync + 'static,
) -> Arc<AtomicBool> {
    let gone = Arc::new(AtomicBool::new(false));
    let wake = Arc::new(wake);
    let (flag, call) = (gone.clone(), wake.clone());
    device.set_device_lost_callback(move |reason, message| {
        flag.store(true, Ordering::Release);
        // Dropping a device, as closing a window or recovering one does, is
        // reported as `Destroyed` and is no news.
        if reason != wgpu::DeviceLostReason::Destroyed {
            crate::report(format_args!(
                "glassmere: the graphics device was lost ({reason:?}): {message}"
            ));
            call();
        }
    });
    let flag = gone.clone();
    let reported = AtomicBool::new(false);
    device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
        if matches!(error, wgpu::Error::OutOfMemory { .. }) {
            flag.store(true, Ordering::Release);
            wake();
        }
        if reported.swap(true, Ordering::Relaxed) {
            tracing::error!(%error, "graphics error");
        } else {
            crate::report(format_args!("glassmere: graphics error: {error}"));
        }
    }));
    gone
}

pub(crate) async fn first_available<T, E: fmt::Display, F, Fut>(
    candidates: Vec<wgpu::Backends>,
    mut attempt: F,
) -> Result<T, String>
where
    F: FnMut(wgpu::Backends) -> Fut,
    Fut: std::future::Future<Output = Result<T, E>>,
{
    let mut failures = Vec::new();
    for backend in candidates {
        match attempt(backend).await {
            Ok(value) => return Ok(value),
            Err(error) => failures.push(format!("{backend:?}: {error}")),
        }
    }
    if failures.is_empty() {
        Err("No compiled desktop backend matches the requested backend or WGPU_BACKEND".into())
    } else {
        Err(format!(
            "Could not initialize a graphics backend: {}",
            failures.join("; ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::Backends as B;

    #[test]
    fn explicit_backend_overrides_environment_and_cannot_escape_compiled_set() {
        let options = GraphicsOptions {
            backend: GraphicsBackend::Vulkan,
            ..Default::default()
        };
        assert_eq!(
            options.candidates(B::VULKAN | B::DX12, Some("dx12")),
            vec![B::VULKAN]
        );
        let cpu = GraphicsOptions {
            backend: GraphicsBackend::Cpu,
            ..Default::default()
        };
        // An explicit choice leaves no adapter to try.
        assert!(cpu.candidates(B::all(), Some("vulkan")).is_empty());
        assert!(options.candidates(B::DX12, None).is_empty());
        assert_eq!(
            GraphicsOptions::default().candidates(B::VULKAN | B::DX12 | B::GL, Some("vulkan,gl")),
            vec![B::VULKAN, B::GL]
        );
    }

    #[test]
    fn the_defaults_ask_for_the_adapter_and_the_presentation_the_host_always_used() {
        let options = GraphicsOptions::default();
        assert_eq!(
            options.power_preference.preference(),
            wgpu::PowerPreference::LowPower
        );
        assert_eq!(options.present_mode.mode(), wgpu::PresentMode::Fifo);
        let chosen = GraphicsOptions {
            power_preference: GpuPowerPreference::HighPerformance,
            present_mode: GpuPresentMode::Mailbox,
            ..Default::default()
        };
        assert_eq!(
            chosen.power_preference.preference(),
            wgpu::PowerPreference::HighPerformance
        );
        assert_eq!(chosen.present_mode.mode(), wgpu::PresentMode::Mailbox);
        assert_eq!(
            GpuPresentMode::Immediate.mode(),
            wgpu::PresentMode::Immediate
        );
        // A mode the surface lacks gives way to the one every surface has.
        let offered = [wgpu::PresentMode::Fifo, wgpu::PresentMode::Mailbox];
        assert_eq!(
            GpuPresentMode::Mailbox.among(&offered),
            wgpu::PresentMode::Mailbox
        );
        assert_eq!(
            GpuPresentMode::Immediate.among(&offered),
            wgpu::PresentMode::Fifo
        );
        // A window opened later checks the first window's mode the same way.
        assert_eq!(
            offered_or_fifo(wgpu::PresentMode::Mailbox, &[wgpu::PresentMode::Fifo]),
            wgpu::PresentMode::Fifo
        );
    }

    #[test]
    fn the_largest_texture_asked_for_is_the_adapters_up_to_a_cap() {
        let adapter = |side| wgpu::Limits {
            max_texture_dimension_2d: side,
            ..Default::default()
        };
        let options = GraphicsOptions::default();
        assert_eq!(
            options.limits(&adapter(32_768)).max_texture_dimension_2d,
            16_384
        );
        assert_eq!(
            options.limits(&adapter(16_384)).max_texture_dimension_2d,
            16_384
        );
        // An adapter below wgpu's default is not asked for more than it has.
        assert_eq!(
            options.limits(&adapter(4_096)).max_texture_dimension_2d,
            4_096
        );
        assert_eq!(
            options.limits(&adapter(4_096)).max_non_sampler_bindings,
            4096
        );
    }

    #[test]
    fn a_surface_is_never_empty_and_never_past_what_the_device_can_hold() {
        assert_eq!(surface_extent([800, 600], 8192), [800, 600]);
        assert_eq!(surface_extent([8192, 8192], 8192), [8192, 8192]);
        // Three 4K screens side by side, and a tall one: each side on its own.
        assert_eq!(surface_extent([11_520, 2_160], 8192), [8192, 2_160]);
        assert_eq!(surface_extent([3_000, 20_000], 8192), [3_000, 8192]);
        assert_eq!(surface_extent([0, 5], 8192), [1, 5]);
        // A limit of zero would panic `clamp`.
        assert_eq!(surface_extent([0, 9], 0), [1, 1]);
    }

    #[test]
    fn a_surface_configuration_wgpu_refuses_is_a_one_line_failure() {
        assert_eq!(refused(None), Ok(()));
        let error = wgpu::Error::Validation {
            source: Box::new(std::fmt::Error),
            description:
                "Validation Error\n\nCaused by:\n  In Surface::configure\n    Invalid surface\n"
                    .into(),
        };
        assert_eq!(
            refused(Some(error)),
            Err("the window's surface cannot be shown: Validation Error Caused by: In Surface::configure Invalid surface".into())
        );
    }

    /// Requires a graphics adapter. Run explicitly on a machine with graphics
    /// drivers, and not without the filter: the other ignored test of this
    /// crate writes to the clipboard. `cargo test -p glassmere-winit --lib
    /// graphics:: -- --ignored`
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_device_that_is_gone_raises_the_flag_and_other_errors_do_not_panic() {
        pollster::block_on(async {
            let instance = wgpu::Instance::new(
                wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
            );
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .expect("graphics adapter");
            let (device, _queue) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
                .unwrap();
            let lost = watch(&device, || {});
            // Without the handler wgpu panics on this.
            drop(device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 4,
                usage: wgpu::BufferUsages::empty(),
                mapped_at_creation: false,
            }));
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            assert!(!lost.load(Ordering::Acquire));
            device.destroy();
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            assert!(lost.load(Ordering::Acquire));
        });
    }

    #[test]
    fn detection_stops_at_first_success_and_releases_failed_attempt() {
        use std::{
            cell::{Cell, RefCell},
            rc::Rc,
        };
        struct Probe(Rc<Cell<usize>>);
        impl Drop for Probe {
            fn drop(&mut self) {
                self.0.set(self.0.get() - 1);
            }
        }
        let alive = Rc::new(Cell::new(0));
        let attempts = RefCell::new(Vec::new());
        let selected = pollster::block_on(first_available(
            vec![B::DX12, B::VULKAN, B::GL],
            |backend| {
                attempts.borrow_mut().push(backend);
                assert_eq!(
                    alive.get(),
                    0,
                    "failed backend must be dropped before fallback"
                );
                alive.set(1);
                let probe = Probe(alive.clone());
                async move {
                    if backend == B::DX12 {
                        Err("not available")
                    } else {
                        Ok((backend, probe))
                    }
                }
            },
        ))
        .unwrap();
        assert_eq!(selected.0, B::VULKAN);
        assert_eq!(*attempts.borrow(), vec![B::DX12, B::VULKAN]);
        assert_eq!(alive.get(), 1);
        drop(selected);
        assert_eq!(alive.get(), 0);
    }
}
