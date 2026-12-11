//! The startup measurement that `GLASSMERE_STARTUP` prints: when the host
//! was asked to run, and how long each stage and the first frame took.

use std::time::Instant;

/// When the host was asked to run, for the startup measurement. Whatever
/// happened before that, including loading the executable, is not in it.
pub(crate) static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static STARTUP_REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Prints how far into startup one step of it was reached, so that a slow
/// start can be blamed on the right thing. Costs an environment lookup.
#[expect(
    clippy::print_stderr,
    reason = "the documented output of `GLASSMERE_STARTUP`"
)]
pub(crate) fn startup_stage(stage: &str) {
    if std::env::var_os("GLASSMERE_STARTUP").is_none()
        || STARTUP_REPORTED.load(std::sync::atomic::Ordering::Acquire)
    {
        return;
    }
    if let Some(started) = STARTED.get() {
        eprintln!(
            "GLASSMERE_STARTUP {stage}_ms={:.1}",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// Prints how long the first window took to show something, when
/// `GLASSMERE_STARTUP` is set. Only the first frame of the first window is
/// reported; later windows and inspectors are not startup.
#[expect(
    clippy::print_stderr,
    reason = "the documented output of `GLASSMERE_STARTUP`"
)]
pub(crate) fn report_startup() {
    if std::env::var_os("GLASSMERE_STARTUP").is_none()
        || STARTUP_REPORTED.swap(true, std::sync::atomic::Ordering::AcqRel)
    {
        return;
    }
    if let Some(started) = STARTED.get() {
        eprintln!(
            "GLASSMERE_STARTUP first_frame_ms={:.1}",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}
