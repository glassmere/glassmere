//! The graphics part of `AppOptions`: which backend to render with, how the
//! device is set up, and the order in which backends are tried before the
//! window falls back to the CPU renderer.
use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// `Auto`, the default, probes one platform-compatible backend at a time.
/// `Adaptive` paints with the CPU renderer until something needs the GPU. An
/// explicit backend is the only one tried and overrides `WGPU_BACKEND`. When
/// every backend tried fails to start, or there is none to try (the one asked
/// for is not compiled in), the window prints what failed and falls back to
/// the CPU renderer. `GLASSMERE_RENDERER=cpu` in the environment chooses the CPU
/// renderer whatever the backend, upper or lower case. A window whose device is
/// lost later makes a new one once, and falls back to the CPU renderer in the
/// same way when it cannot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum GraphicsBackend {
    /// Try each backend compiled in for this platform, in the order Metal,
    /// Direct3D 12, Vulkan, OpenGL, and use the first that starts.
    /// `WGPU_BACKEND`, a comma-separated list of backends, if set, narrows the
    /// ones tried. Falls back to the CPU renderer when none works.
    #[default]
    Auto,
    /// Direct3D 12 only. Compiled in on Windows.
    Direct3D12,
    /// Vulkan only.
    Vulkan,
    /// Metal only. Compiled in on Apple platforms.
    Metal,
    /// OpenGL only.
    OpenGl,
    /// No graphics adapter: windows are painted by `CpuRenderer` and handed
    /// to the window system through softbuffer. This is also where the other
    /// variants end up when they find no backend that starts.
    Cpu,
    /// The CPU renderer first, and a graphics device only once one is needed,
    /// so that a window opens sooner, holds less memory and has no driver
    /// threads waking it. It is needed from the first frame by an application
    /// that set `AppOptions::gpu`, whose drawing the CPU renderer leaves out,
    /// and otherwise by frames that are slow to paint: six of the last twelve
    /// that each take the CPU renderer more than 4 ms, or more than two fifths
    /// of the display's refresh interval where that is less. The device is
    /// then made off the event loop's thread while the windows go on painting,
    /// and they all move to it, as `Auto` would have chosen it. A window never
    /// moves back. Where no backend starts, the windows stay on the CPU
    /// renderer and no second attempt is made. With `WGPU_BACKEND` set this is
    /// `Auto`.
    Adaptive,
}

/// How wgpu is hinted to allocate device memory. Each variant is a wgpu
/// `MemoryHints` value, which a backend may ignore.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum GpuMemoryPolicy {
    /// `MemoryHints::Manual`, with memory blocks of 4 to 16 MiB for
    /// sub-allocated resources.
    #[default]
    Compact,
    /// `MemoryHints::MemoryUsage`, which favours memory usage over
    /// performance.
    Balanced,
}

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

/// Which adapter the host asks for when the machine has more than one, such as
/// an integrated and a discrete GPU. The adapter must be able to present to the
/// window, and a backend may ignore the preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum GpuPowerPreference {
    /// The adapter that draws least power, usually the integrated one.
    #[default]
    LowPower,
    /// The fastest adapter, usually the discrete one.
    HighPerformance,
}

impl GpuPowerPreference {
    pub(crate) fn preference(self) -> wgpu::PowerPreference {
        match self {
            Self::LowPower => wgpu::PowerPreference::LowPower,
            Self::HighPerformance => wgpu::PowerPreference::HighPerformance,
        }
    }
}

/// When a finished frame reaches the screen. A mode the surface does not offer
/// is replaced by `Fifo`, which every surface has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum GpuPresentMode {
    /// A queue of frames, one shown at each refresh of the display (vertical
    /// sync): no tearing, and a frame waits for its turn.
    #[default]
    Fifo,
    /// A frame replaces the one waiting for the next refresh, so the display
    /// shows the newest one without tearing.
    Mailbox,
    /// A frame is shown at once, which can tear.
    Immediate,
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

/// Which graphics backend the desktop host renders with and how it sets up the
/// device and the surface, part of `AppOptions`. The defaults are in the `Default`
/// impl.
#[derive(Clone, Debug)]
pub struct GraphicsOptions {
    /// Explicit choices override `WGPU_BACKEND` and do not try another graphics
    /// API; see `GraphicsBackend` for what happens when it cannot start.
    pub backend: GraphicsBackend,
    /// Live non-sampler bindings, not widget count. This controls an up-front
    /// descriptor heap on Direct3D 12. Raise it for applications with many images.
    pub max_resource_bindings: u32,
    /// The surface's `desired_maximum_frame_latency`: 1 by default, and a 0 is
    /// raised to 1.
    pub maximum_frame_latency: u32,
    /// How the device allocates memory; see `GpuMemoryPolicy`.
    pub memory_policy: GpuMemoryPolicy,
    /// Which adapter to ask for; see `GpuPowerPreference`.
    pub power_preference: GpuPowerPreference,
    /// When a frame is shown; see `GpuPresentMode`.
    pub present_mode: GpuPresentMode,
}

impl Default for GraphicsOptions {
    fn default() -> Self {
        Self {
            backend: GraphicsBackend::Auto,
            max_resource_bindings: 4096,
            maximum_frame_latency: 1,
            memory_policy: GpuMemoryPolicy::Compact,
            power_preference: GpuPowerPreference::LowPower,
            present_mode: GpuPresentMode::Fifo,
        }
    }
}

impl GraphicsOptions {
    /// The backends to try, in order: those asked for (by the option, or by
    /// `environment`, the value of `WGPU_BACKEND`, when the option is `Auto`
    /// or `Adaptive`) that are also in `compiled`.
    pub(crate) fn candidates(
        &self,
        compiled: wgpu::Backends,
        environment: Option<&str>,
    ) -> Vec<wgpu::Backends> {
        use wgpu::Backends as B;
        let requested = match self.backend {
            GraphicsBackend::Auto | GraphicsBackend::Adaptive => {
                environment.map_or_else(B::all, B::from_comma_list)
            }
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

    /// Whether windows should be painted without a graphics adapter: the CPU
    /// backend was chosen, or `environment`, the value of `GLASSMERE_RENDERER`,
    /// is `cpu` in any case. The variable is there to try the fallback on a
    /// working machine.
    pub(crate) fn wants_cpu(&self, environment: Option<&str>) -> bool {
        self.backend == GraphicsBackend::Cpu
            || environment.is_some_and(|value| value.eq_ignore_ascii_case("cpu"))
    }

    /// Whether windows start on the CPU renderer and ask for a device when
    /// they need one: `Adaptive`, unless `environment`, the value of
    /// `WGPU_BACKEND`, chooses a backend.
    pub(crate) fn starts_on_cpu(&self, environment: Option<&str>) -> bool {
        self.backend == GraphicsBackend::Adaptive && environment.is_none()
    }

    /// The limits to ask the device for, given what `adapter` offers. The
    /// largest texture is asked for up to `MAX_TEXTURE_SIDE`, since wgpu's
    /// default of 8192 is below a window across three 4K screens.
    pub(crate) fn limits(&self, adapter: &wgpu::Limits) -> wgpu::Limits {
        let default = wgpu::Limits::default();
        wgpu::Limits {
            max_non_sampler_bindings: self.max_resource_bindings,
            max_texture_dimension_2d: adapter.max_texture_dimension_2d.min(MAX_TEXTURE_SIDE),
            // Asking for more than the adapter has of any side fails the
            // whole request, and a small one has less than the default.
            max_texture_dimension_1d: adapter
                .max_texture_dimension_1d
                .min(default.max_texture_dimension_1d),
            max_texture_dimension_3d: adapter
                .max_texture_dimension_3d
                .min(default.max_texture_dimension_3d),
            ..default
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

/// What `make` builds on `device`, or what wgpu refused of it. For a device
/// that `watch` does not have yet: wgpu panics on an error nobody takes.
pub(crate) async fn checked<T>(
    device: &wgpu::Device,
    make: impl FnOnce() -> T,
) -> Result<T, String> {
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let made = make();
    // Popped innermost first, all before the first wait.
    for error in [validation.pop(), internal.pop(), memory.pop()] {
        if let Some(error) = error.await {
            return Err(one_line(&error));
        }
    }
    Ok(made)
}

fn one_line(error: &wgpu::Error) -> String {
    let text = error.to_string();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The error a configuration scope caught, on one line for `report`.
fn refused(error: Option<wgpu::Error>) -> Result<(), String> {
    error.map_or(Ok(()), |error| {
        Err(format!(
            "the window's surface cannot be shown: {}",
            one_line(&error)
        ))
    })
}

/// The most the CPU renderer may spend on one frame. Full repaints of the
/// examples measured 2 to 6 ms in windows up to 1700 by 1075 and 10 to 19 ms
/// at 2560 by 1440, damaged ones 1 to 2 ms and 4 to 6 ms.
const FRAME_BUDGET: Duration = Duration::from_millis(4);

/// How many of the last twelve frames over the budget ask for the GPU: enough
/// that a first frame, a maximize or a change of theme does not, and not in a
/// row, so that one quick frame among slow ones does not start the count again.
const SLOW_FRAMES: u32 = 6;

/// What the frames of an `Adaptive` window painted on the CPU say about its
/// need for a graphics device.
#[derive(Default)]
pub(crate) struct Demand {
    /// One bit for each of the last twelve frames, set where it was slow.
    recent: u16,
    wanted: bool,
}

impl Demand {
    /// A frame that took the CPU renderer `took` on a display that shows one
    /// every `refresh`. `custom_draws`: the application registers drawing of
    /// its own, which only the GPU does.
    pub(crate) fn frame(&mut self, took: Duration, refresh: Duration, custom_draws: bool) {
        let budget = FRAME_BUDGET.min(refresh * 2 / 5);
        self.recent = (self.recent << 1 | u16::from(took > budget)) & 0x0fff;
        self.wanted |= custom_draws || self.recent.count_ones() >= SLOW_FRAMES;
    }

    /// Whether the GPU is needed. It stays so once it was.
    pub(crate) fn wanted(&self) -> bool {
        self.wanted
    }
}

/// What a window does when its graphics device or surface is lost.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Recovery {
    /// Make a new device and surface; the window falls back to the CPU
    /// renderer, as at start, when that fails.
    Recreate,
    /// Go straight to the CPU renderer.
    Cpu,
}

/// How many times in a row a surface is reconfigured when it is found out of
/// date, before it is taken for lost.
const RECONFIGURATIONS: u8 = 3;

/// Keeps a window from recreating its graphics in a loop: a loss is answered
/// with a new device, and one that follows before a frame has been shown is
/// answered with the CPU renderer. A surface that stays out of date through
/// `RECONFIGURATIONS` reconfigurations without a frame is a loss too.
#[derive(Default)]
pub(crate) struct LossLadder {
    recreated: bool,
    reconfigured: u8,
}

impl LossLadder {
    pub(crate) fn lost(&mut self) -> Recovery {
        self.reconfigured = 0;
        if std::mem::replace(&mut self.recreated, true) {
            Recovery::Cpu
        } else {
            Recovery::Recreate
        }
    }

    /// The surface is out of date. True when reconfiguring it has not helped
    /// and it is to be taken for lost.
    pub(crate) fn outdated(&mut self) -> bool {
        self.reconfigured += 1;
        self.reconfigured > RECONFIGURATIONS
    }

    /// A frame reached the screen on a device that is still there.
    pub(crate) fn presented(&mut self) {
        *self = Self::default();
    }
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
        assert!(options.candidates(B::DX12, None).is_empty());
        assert_eq!(
            GraphicsOptions::default().candidates(B::VULKAN | B::DX12 | B::GL, Some("vulkan,gl")),
            vec![B::VULKAN, B::GL]
        );
    }

    #[test]
    fn the_cpu_renderer_is_asked_for_by_the_option_or_the_environment() {
        let cpu = GraphicsOptions {
            backend: GraphicsBackend::Cpu,
            ..Default::default()
        };
        assert!(cpu.wants_cpu(None));
        // An explicit choice leaves no adapter to try.
        assert!(cpu.candidates(B::all(), Some("vulkan")).is_empty());
        let auto = GraphicsOptions::default();
        assert!(!auto.wants_cpu(None) && !auto.wants_cpu(Some("vulkan")));
        assert!(auto.wants_cpu(Some("CPU")));
    }

    #[test]
    fn only_adaptive_starts_on_the_cpu_and_a_chosen_backend_stops_it() {
        assert_eq!(GraphicsOptions::default().backend, GraphicsBackend::Auto);
        let adaptive = GraphicsOptions {
            backend: GraphicsBackend::Adaptive,
            ..Default::default()
        };
        assert!(adaptive.starts_on_cpu(None));
        assert!(!adaptive.starts_on_cpu(Some("dx12")));
        // What it moves to is what `Auto` tries.
        assert_eq!(
            adaptive.candidates(B::VULKAN | B::DX12, None),
            vec![B::DX12, B::VULKAN]
        );
        for backend in [GraphicsBackend::Auto, GraphicsBackend::Cpu] {
            let options = GraphicsOptions {
                backend,
                ..Default::default()
            };
            assert!(!options.starts_on_cpu(None));
        }
    }

    const AT_60_HZ: Duration = Duration::from_micros(16_667);

    #[test]
    fn six_slow_frames_of_the_last_twelve_want_the_gpu() {
        let (slow, fast) = (FRAME_BUDGET + Duration::from_millis(1), FRAME_BUDGET);
        // Three frames in four are slow, never five in a row.
        let mut demand = Demand::default();
        for frame in 0..8 {
            let took = if frame % 4 == 3 { fast } else { slow };
            demand.frame(took, AT_60_HZ, false);
        }
        assert!(demand.wanted());

        // Five alone, as a maximize or a change of theme may take, do not, and
        // are forgotten after twelve in time.
        let mut demand = Demand::default();
        for took in [[slow; 5].as_slice(), &[fast; 12], &[slow; 5]].concat() {
            demand.frame(took, AT_60_HZ, false);
        }
        assert!(!demand.wanted());
        demand.frame(slow, AT_60_HZ, false);
        assert!(demand.wanted());
        // It is not taken back while the device is being made.
        demand.frame(fast, AT_60_HZ, false);
        assert!(demand.wanted());
    }

    #[test]
    fn a_faster_display_leaves_the_cpu_renderer_less_time() {
        // Two fifths of a frame at 170 Hz are 2.35 ms.
        for (hertz, wants) in [(60, false), (170, true)] {
            let mut demand = Demand::default();
            for _ in 0..12 {
                let refresh = Duration::from_secs(1) / hertz;
                demand.frame(Duration::from_millis(3), refresh, false);
            }
            assert_eq!(demand.wanted(), wants, "{hertz} Hz");
        }
    }

    #[test]
    fn an_application_that_draws_its_own_wants_the_gpu_from_its_first_frame() {
        let mut demand = Demand::default();
        demand.frame(Duration::ZERO, AT_60_HZ, false);
        assert!(!demand.wanted());
        demand.frame(Duration::ZERO, AT_60_HZ, true);
        assert!(demand.wanted());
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
    fn no_texture_side_is_asked_for_past_what_the_adapter_has() {
        // An OpenGL adapter as small as this has one limit for every side.
        let adapter = wgpu::Limits {
            max_texture_dimension_1d: 4_096,
            max_texture_dimension_2d: 4_096,
            max_texture_dimension_3d: 512,
            ..Default::default()
        };
        let limits = GraphicsOptions::default().limits(&adapter);
        assert_eq!(
            [
                limits.max_texture_dimension_1d,
                limits.max_texture_dimension_2d,
                limits.max_texture_dimension_3d
            ],
            [4_096, 4_096, 512]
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

    #[test]
    fn a_lost_gpu_is_recreated_once_and_then_the_cpu_takes_over() {
        let mut ladder = LossLadder::default();
        assert_eq!(ladder.lost(), Recovery::Recreate);
        // The new graphics were lost before a frame was shown: no loop.
        assert_eq!(ladder.lost(), Recovery::Cpu);
        assert_eq!(ladder.lost(), Recovery::Cpu);
    }

    #[test]
    fn a_surface_that_stays_out_of_date_is_lost_and_a_frame_clears_the_count() {
        let mut ladder = LossLadder::default();
        for _ in 0..RECONFIGURATIONS {
            assert!(!ladder.outdated());
        }
        assert!(ladder.outdated());
        // A resize that was answered by a frame is not counted against the next.
        ladder.presented();
        assert!(!ladder.outdated());
        // The new graphics start with their own allowance.
        for _ in 0..RECONFIGURATIONS {
            ladder.outdated();
        }
        assert_eq!(ladder.lost(), Recovery::Recreate);
        assert!(!ladder.outdated());
    }

    #[test]
    fn a_frame_shown_after_a_recreation_makes_the_next_loss_recoverable_again() {
        let mut ladder = LossLadder::default();
        // A frame shown without a loss changes nothing.
        ladder.presented();
        assert_eq!(ladder.lost(), Recovery::Recreate);
        ladder.presented();
        assert_eq!(ladder.lost(), Recovery::Recreate);
        assert_eq!(ladder.lost(), Recovery::Cpu);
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

    /// Requires a graphics adapter; see the test above.
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_pipeline_wgpu_refuses_is_an_error_and_not_a_panic() {
        pollster::block_on(async {
            let instance = wgpu::Instance::new(
                wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
            );
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .expect("graphics adapter");
            // No handler is installed, as on the thread that makes a device.
            let (device, _queue) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
                .unwrap();
            let device = &device;
            let compile = move |format| {
                checked(device, move || {
                    glassmere_render_wgpu::Pipelines::new(device, format)
                })
            };
            assert!(compile(wgpu::TextureFormat::Bgra8UnormSrgb).await.is_ok());
            // A depth format is no colour target.
            assert!(compile(wgpu::TextureFormat::Depth32Float).await.is_err());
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
