//! The stopwatch behind the per-frame timings. Without `std` there is no
//! clock to read, and on `wasm32-unknown-unknown` the standard one panics, so
//! every timing is zero.

#[cfg(all(
    feature = "std",
    not(all(target_arch = "wasm32", target_os = "unknown"))
))]
pub(crate) use std::time::Instant;

#[cfg(any(
    not(feature = "std"),
    all(target_arch = "wasm32", target_os = "unknown")
))]
#[derive(Clone, Copy)]
pub(crate) struct Instant;

#[cfg(any(
    not(feature = "std"),
    all(target_arch = "wasm32", target_os = "unknown")
))]
impl Instant {
    pub(crate) fn now() -> Self {
        Self
    }

    pub(crate) fn elapsed(&self) -> core::time::Duration {
        core::time::Duration::ZERO
    }
}
