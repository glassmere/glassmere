//! A global allocator that counts, for the calling thread, the `alloc` and
//! `realloc` calls, the bytes they asked for and the bytes still live. The
//! kernel crates forbid the unsafe a global allocator takes, so it lives here:
//! `tests/allocations.rs` installs it, and so does the `profile` runner of
//! glassmere-bench. Run the tests with `cargo test -p glassmere-allocations`.
//!
//! What other threads allocate or free is not counted, so a block freed on
//! another thread than the one that allocated it stays live in the counts.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// Install it with `#[global_allocator] static GLOBAL: Counting = Counting;`.
pub struct Counting;

struct State {
    allocations: Cell<usize>,
    bytes: Cell<usize>,
    live: Cell<isize>,
    peak: Cell<isize>,
}

thread_local! {
    static STATE: State = const {
        State {
            allocations: Cell::new(0),
            bytes: Cell::new(0),
            live: Cell::new(0),
            peak: Cell::new(0),
        }
    };
}

/// One `alloc` or `realloc` (`requested` bytes asked for, `live` the change in
/// live bytes), or a `dealloc` (no request).
fn record(requested: Option<usize>, live: isize) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "the counters may be gone while a thread ends"
    )]
    let _ = STATE.try_with(|state| {
        if let Some(requested) = requested {
            state.allocations.set(state.allocations.get() + 1);
            state.bytes.set(state.bytes.get().wrapping_add(requested));
        }
        let now = state.live.get().wrapping_add(live);
        state.live.set(now);
        state.peak.set(state.peak.get().max(now));
    });
}

#[expect(
    clippy::cast_possible_wrap,
    reason = "no allocation is larger than isize::MAX bytes"
)]
fn signed(bytes: usize) -> isize {
    bytes as isize
}

#[allow(unsafe_code, reason = "a counting global allocator is an unsafe impl")]
mod imp {
    use super::{Counting, GlobalAlloc, Layout, System, record, signed};

    // SAFETY: every call is forwarded to `System`; counting touches only
    // thread-local `Cell`s, which do not allocate.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            record(Some(layout.size()), signed(layout.size()));
            // SAFETY: the caller's contract is the one `System` needs.
            unsafe { System.alloc(layout) }
        }
        // Forwarded rather than left to the default, which would zero the
        // block by hand instead of asking the system for zeroed pages.
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            record(Some(layout.size()), signed(layout.size()));
            // SAFETY: as above.
            unsafe { System.alloc_zeroed(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            record(None, -signed(layout.size()));
            // SAFETY: as above.
            unsafe { System.dealloc(ptr, layout) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            record(Some(new_size), signed(new_size) - signed(layout.size()));
            // SAFETY: as above.
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }
}

fn read<T>(field: impl FnOnce(&State) -> T) -> T {
    STATE.with(field)
}

/// `alloc` and `realloc` calls this thread made.
#[must_use]
pub fn allocations() -> usize {
    read(|state| state.allocations.get())
}

/// Bytes those calls asked for; a `realloc` counts its new size.
#[must_use]
pub fn allocated_bytes() -> usize {
    read(|state| state.bytes.get())
}

/// Bytes this thread allocated and has not freed.
#[must_use]
pub fn live_bytes() -> isize {
    read(|state| state.live.get())
}

/// The most `live_bytes` has been since the thread started or since
/// `reset_peak`.
#[must_use]
pub fn peak_live_bytes() -> isize {
    read(|state| state.peak.get())
}

/// Starts the peak again from what is live now.
pub fn reset_peak() {
    STATE.with(|state| state.peak.set(state.live.get()));
}
