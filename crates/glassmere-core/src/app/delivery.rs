//! What arrives from worker threads and channels, behind one trait.

use super::*;

/// Delivered values waiting in one task table or channel.
#[cfg(feature = "std")]
pub(super) trait Delivery {
    /// Up to `limit` values, each as `&mut Option<T>` with its task key.
    fn deliver(&mut self, limit: usize, out: &mut dyn FnMut(Option<&str>, &mut dyn Any));
    fn cancel(&mut self, _key: &str) {}
    fn running(&self, _key: &str) -> bool {
        false
    }
    /// Whether the table still holds the job under this key: running, or
    /// finished with results waiting.
    fn tracks(&self, _key: &str) -> bool {
        true
    }
    /// How many jobs or values have yet to be delivered.
    fn pending(&self) -> usize;
    fn as_any(&mut self) -> &mut dyn Any;
}

#[cfg(feature = "std")]
impl<T: Send + 'static> Delivery for Tasks<String, T> {
    fn deliver(&mut self, limit: usize, out: &mut dyn FnMut(Option<&str>, &mut dyn Any)) {
        for (key, value) in self.drain(limit) {
            out(Some(&key), &mut Some(value));
        }
    }

    fn cancel(&mut self, key: &str) {
        Tasks::cancel(self, &key.to_owned());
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
    fn deliver(&mut self, limit: usize, out: &mut dyn FnMut(Option<&str>, &mut dyn Any)) {
        for value in self.drain(limit) {
            out(None, &mut Some(value));
        }
    }

    fn pending(&self) -> usize {
        crate::Mailbox::pending(self)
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
