//! Waking the event loop from other threads: the user event winit carries
//! and the handle that sends it. A wakeup that is still pending is not sent
//! again.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use winit::event_loop::EventLoopProxy;

pub(crate) enum UserEvent {
    Wake,
    Accessibility(accesskit_winit::Event),
    /// A later start of the application handed this over.
    Launched(crate::instance::Arrival),
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Accessibility(event)
    }
}

struct WakeState {
    proxy: EventLoopProxy<UserEvent>,
    pending: AtomicBool,
    closed: AtomicBool,
}

/// Cloneable, thread-safe wakeup of the event loop, for the host's own
/// threads (the mailbox, image decodes). Repeated requests coalesce.
///
/// The order is the protocol. A producer publishes its data and then wakes;
/// the loop acknowledges before it reads that data. A wake that finds one
/// pending sends nothing, which is safe only because the loop has not read
/// yet, so what it reads after `acknowledge` includes that producer's data.
#[derive(Clone)]
pub(crate) struct WakeHandle(Arc<WakeState>);

impl WakeHandle {
    pub(crate) fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self(Arc::new(WakeState {
            proxy,
            pending: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        }))
    }

    /// Returns false after shutdown. This wakes the event loop without polling.
    pub(crate) fn request_redraw(&self) -> bool {
        if self.0.closed.load(Ordering::Acquire) {
            return false;
        }
        if self.0.pending.swap(true, Ordering::AcqRel) {
            return true;
        }
        if self.0.proxy.send_event(UserEvent::Wake).is_err() {
            self.close();
            return false;
        }
        true
    }

    /// The loop's side: clears the pending wake. Call it before draining what
    /// the producers published, never after, or a wake in between is lost.
    pub(crate) fn acknowledge(&self) {
        self.0.pending.store(false, Ordering::Release);
    }
    pub(crate) fn close(&self) {
        self.0.closed.store(true, Ordering::Release);
    }
}
