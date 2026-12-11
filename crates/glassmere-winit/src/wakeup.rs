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
    /// SIGINT, SIGTERM or SIGHUP: the application ends; see `shutdown`.
    #[cfg(unix)]
    Terminate,
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Accessibility(event)
    }
}

struct WakeState {
    /// Hands one wake to the event loop; false once the loop is gone.
    send: Box<dyn Fn() -> bool + Send + Sync>,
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
        Self::with_sender(move || proxy.send_event(UserEvent::Wake).is_ok())
    }

    /// A handle that hands its wakes to `send`, which says whether the loop
    /// took it.
    fn with_sender(send: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(WakeState {
            send: Box::new(send),
            pending: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        }))
    }

    /// Wakes the event loop, which then gives every window a frame to take
    /// what the producers published. It is not `Window::request_redraw`: it
    /// may come from any thread, and wakes the loop itself. Returns false
    /// after shutdown. This wakes the event loop without polling.
    pub(crate) fn wake(&self) -> bool {
        if self.0.closed.load(Ordering::Acquire) {
            return false;
        }
        if self.0.pending.swap(true, Ordering::AcqRel) {
            return true;
        }
        if !(self.0.send)() {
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

#[cfg(test)]
mod tests {
    use super::WakeHandle;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    };
    use std::time::Duration;

    #[test]
    fn wakes_that_find_one_pending_send_nothing_until_it_is_acknowledged() {
        let sent = Arc::new(AtomicUsize::new(0));
        let wake = WakeHandle::with_sender({
            let sent = sent.clone();
            move || {
                sent.fetch_add(1, Ordering::SeqCst);
                true
            }
        });
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| assert!(wake.wake()));
            }
        });
        assert_eq!(sent.load(Ordering::SeqCst), 1, "eight wakes, one send");
        wake.acknowledge();
        assert!(wake.wake());
        assert_eq!(sent.load(Ordering::SeqCst), 2, "acknowledging re-arms");
        wake.close();
        wake.acknowledge();
        assert!(!wake.wake());
        assert_eq!(
            sent.load(Ordering::SeqCst),
            2,
            "nothing is sent after close"
        );
    }

    #[test]
    fn a_wake_that_could_not_be_sent_closes_the_handle() {
        let wake = WakeHandle::with_sender(|| false);
        assert!(!wake.wake());
        assert!(!wake.wake());
    }

    /// The protocol of the module comment: producers publish and then wake,
    /// the loop acknowledges and then reads. However they interleave, the
    /// last read sees everything published, so no wake is lost.
    #[test]
    fn publishing_then_waking_and_acknowledging_then_reading_loses_nothing() {
        const PRODUCERS: usize = 4;
        const EACH: usize = 2000;
        let published = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel();
        let wake = WakeHandle::with_sender(move || tx.send(()).is_ok());
        let consumer = {
            let (wake, published) = (wake.clone(), published.clone());
            std::thread::spawn(move || {
                loop {
                    // A lost wake shows as a timeout here, not as a hang.
                    rx.recv_timeout(Duration::from_secs(20))
                        .expect("a wake for what was published");
                    wake.acknowledge();
                    if published.load(Ordering::SeqCst) == PRODUCERS * EACH {
                        return;
                    }
                }
            })
        };
        let producers: Vec<_> = (0..PRODUCERS)
            .map(|_| {
                let (wake, published) = (wake.clone(), published.clone());
                std::thread::spawn(move || {
                    for _ in 0..EACH {
                        published.fetch_add(1, Ordering::SeqCst);
                        wake.wake();
                    }
                })
            })
            .collect();
        for producer in producers {
            producer.join().unwrap();
        }
        consumer.join().unwrap();
    }
}
