//! What arrives from worker threads and channels, behind one trait.

use super::*;

/// Takes each delivered value, with its task key and job generation.
#[cfg(feature = "std")]
pub(super) type Delivered<'a> = dyn FnMut(Option<(&str, u64)>, &mut dyn Any) + 'a;

/// Delivered values waiting in one task table or channel.
#[cfg(feature = "std")]
pub(super) trait Delivery {
    /// Up to `limit` values, each as `&mut Option<T>` with its task key and
    /// the generation of the job that sent it.
    fn deliver(&mut self, limit: usize, out: &mut Delivered<'_>);
    fn cancel(&mut self, _key: &str) {}
    /// Whether the job of this generation was cancelled or superseded since
    /// its values were delivered, so they must not reach `update`.
    fn dropped(&self, _generation: u64) -> bool {
        false
    }
    fn running(&self, _key: &str) -> bool {
        false
    }
    /// Whether the table still holds the job under this key: running, or
    /// finished with results waiting.
    fn tracks(&self, _key: &str) -> bool {
        true
    }
    /// Whether nothing can ever arrive here again.
    fn closed(&mut self) -> bool {
        false
    }
    /// How many jobs or values have yet to be delivered.
    fn pending(&self) -> usize;
    fn as_any(&mut self) -> &mut dyn Any;
}

#[cfg(feature = "std")]
impl<T: Send + 'static> Delivery for Tasks<String, T> {
    fn deliver(&mut self, limit: usize, out: &mut Delivered<'_>) {
        for (key, generation, value) in self.drain_generations(limit) {
            out(Some((&key, generation)), &mut Some(value));
        }
    }

    fn cancel(&mut self, key: &str) {
        Tasks::cancel(self, &key.to_owned());
    }

    fn dropped(&self, generation: u64) -> bool {
        Tasks::dropped(self, generation)
    }

    fn running(&self, key: &str) -> bool {
        Tasks::running(self, &key.to_owned())
    }

    fn tracks(&self, key: &str) -> bool {
        Tasks::tracks(self, &key.to_owned())
    }

    fn pending(&self) -> usize {
        Tasks::pending(self)
    }

    fn as_any(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(feature = "std")]
impl<T: Send + 'static> Delivery for crate::Mailbox<T> {
    fn deliver(&mut self, limit: usize, out: &mut Delivered<'_>) {
        for value in self.drain(limit) {
            out(None, &mut Some(value));
        }
    }

    fn pending(&self) -> usize {
        crate::Mailbox::pending(self)
    }

    fn closed(&mut self) -> bool {
        crate::Mailbox::closed(self)
    }

    fn as_any(&mut self) -> &mut dyn Any {
        self
    }
}

/// How many values a task table or a channel hands over per batch, and how
/// many may wait in one.
#[cfg(feature = "std")]
pub(super) const DELIVERED_PER_BATCH: usize = 256;
#[cfg(feature = "std")]
pub(super) const TASK_CAPACITY: usize = 1024;
