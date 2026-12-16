//! The graphics part of `AppOptions`: which backend to render with, how the
//! device is set up, and the order in which backends are tried before the
//! window falls back to the CPU renderer.

/// What wgpu is told of the options, and what the host does with its surfaces.
#[cfg(feature = "gpu")]
mod device;
#[cfg(feature = "gpu")]
pub(crate) use device::*;

/// Automatic selection probes one platform-compatible backend at a time. An
/// explicit backend is the only one tried and overrides `WGPU_BACKEND`. When
/// every backend tried fails to start, or there is none to try (the one asked
/// for is not compiled in), the window prints what failed and falls back to
/// the CPU renderer. `GLASSMERE_RENDERER=cpu` in the environment chooses the CPU
/// renderer whatever the backend, upper or lower case. A window whose device is
/// lost later makes a new one once, and falls back to the CPU renderer in the
/// same way when it cannot.
///
/// A build without the `gpu` feature has no backend to start: every variant
/// paints with the CPU renderer, and one that names a graphics API says so
/// first.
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
    /// Whether windows should be painted without a graphics adapter: the CPU
    /// backend was chosen, or `environment`, the value of `GLASSMERE_RENDERER`,
    /// is `cpu` in any case. The variable is there to try the fallback on a
    /// working machine.
    pub(crate) fn wants_cpu(&self, environment: Option<&str>) -> bool {
        self.backend == GraphicsBackend::Cpu
            // Without the GPU renderer this is what `Auto` finds; a backend
            // asked for by name is refused aloud instead, see `gpu_absent.rs`.
            || !cfg!(feature = "gpu") && self.backend == GraphicsBackend::Auto
            || environment.is_some_and(|value| value.eq_ignore_ascii_case("cpu"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cpu_renderer_is_asked_for_by_the_option_or_the_environment() {
        let cpu = GraphicsOptions {
            backend: GraphicsBackend::Cpu,
            ..Default::default()
        };
        assert!(cpu.wants_cpu(None));
        let auto = GraphicsOptions::default();
        // Without the GPU renderer `Auto` has nothing but the CPU to find.
        for environment in [None, Some("vulkan")] {
            assert_eq!(auto.wants_cpu(environment), !cfg!(feature = "gpu"));
        }
        assert!(auto.wants_cpu(Some("CPU")));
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
}
