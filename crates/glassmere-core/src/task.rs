//! Background work: cancellation, many results per job, and superseding.
//!
//! No executor is started. A job is a thread, or a future on whatever runtime
//! the application already runs; this module adds what a user interface needs
//! on top of a plain channel. A job can be asked to stop, and a newer job
//! under the same key supersedes the older one: its results never reach the
//! view, including those already sent. That is what keeps search as you type
//! correct, since the answer to the query before last cannot overtake the
//! current one.

use crate::mailbox::{Mailbox, MessageSender, message_channel};
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use std::{
    collections::HashMap,
    hash::Hash,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{SendError, TrySendError},
    },
};

/// Asks a job to stop. Cancelling is cooperative: it sets a flag, and the job
/// decides how often to look. Cloneable, and cheap to look at.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// A flag that has not been set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the flag. Nothing stops the job by force: it has to look at the
    /// flag, with [`Cancel::cancelled`], and return of its own accord.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    /// Whether [`Cancel::cancel`] was called.
    #[must_use]
    pub fn cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// One job's messages, tagged so that a superseded job's are recognised.
struct Message<K, T> {
    key: K,
    generation: u64,
    value: T,
}

/// What a job holds while it runs. Dropping it says the job has ended, and
/// wakes the window so a view showing that it runs can stop.
pub struct TaskSender<K, T> {
    key: K,
    generation: u64,
    cancel: Cancel,
    finished: Arc<AtomicBool>,
    sender: MessageSender<Message<K, T>>,
}

impl<K: Clone, T> TaskSender<K, T> {
    /// Sends a result without waiting.
    ///
    /// # Errors
    ///
    /// A full mailbox hands the value back as [`TrySendError::Full`]; the job
    /// decides whether to drop it, keep it or wait. A mailbox whose receiving
    /// end is gone hands it back as [`TrySendError::Disconnected`], and so
    /// does a job that was cancelled or superseded, whose results nobody
    /// listens to: it does not take room from the job that replaced it.
    pub fn send(&self, value: T) -> Result<(), TrySendError<T>> {
        if self.cancelled() {
            return Err(TrySendError::Disconnected(value));
        }
        self.sender
            .try_send(self.wrap(value))
            .map_err(|error| match error {
                TrySendError::Full(message) => TrySendError::Full(message.value),
                TrySendError::Disconnected(message) => TrySendError::Disconnected(message.value),
            })
    }

    /// Waits for room, which is what a job producing a long stream wants.
    /// Look at [`TaskSender::cancelled`] between sends: a cancelled job that
    /// blocks here waits for a view that has stopped caring.
    ///
    /// # Errors
    ///
    /// Hands the value back when the receiving end is gone, or the job was
    /// cancelled or superseded.
    pub fn send_blocking(&self, value: T) -> Result<(), SendError<T>> {
        if self.cancelled() {
            return Err(SendError(value));
        }
        self.sender
            .send_blocking(self.wrap(value))
            .map_err(|SendError(message)| SendError(message.value))
    }

    /// Whether the view has asked this job to stop, either directly or by
    /// starting another under the same key.
    pub fn cancelled(&self) -> bool {
        self.cancel.cancelled()
    }

    fn wrap(&self, value: T) -> Message<K, T> {
        Message {
            key: self.key.clone(),
            generation: self.generation,
            value,
        }
    }
}

impl<K, T> Drop for TaskSender<K, T> {
    fn drop(&mut self) {
        self.finished.store(true, Ordering::Release);
        self.sender.wake();
    }
}

/// What the view knows about a job it started.
struct Live {
    generation: u64,
    cancel: Cancel,
    finished: Arc<AtomicBool>,
    /// How many results will have been drained once all of this job's have,
    /// set when a drain first sees that it ended.
    all_drained: Option<u64>,
}

impl Live {
    fn finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }
}

impl Drop for Live {
    /// Jobs left running when their [`Tasks`] is dropped are told to stop.
    fn drop(&mut self) {
        if !self.finished() {
            self.cancel.cancel();
        }
    }
}

/// Background jobs, one at a time under each key. Drain it before declaring
/// the view, like a [`Mailbox`], which is what it is built on. Dropping it
/// sets the [`Cancel`] of every job still running.
///
/// ```no_run
/// # use glassmere_core::Tasks;
/// # fn go(tasks: &mut Tasks<String, String>, query: String) {
/// // Typing supersedes the job the last keystroke started.
/// tasks.spawn(query, move |out| {
///     for line in ["a", "b"] {
///         if out.cancelled() {
///             return;
///         }
///         let _ = out.send_blocking(line.to_owned());
///     }
/// });
/// for (query, hit) in tasks.drain(64) {
///     let _ = (query, hit);
/// }
/// # }
/// ```
pub struct Tasks<K, T> {
    sender: MessageSender<Message<K, T>>,
    mailbox: Mailbox<Message<K, T>>,
    live: HashMap<K, Live>,
    next: u64,
    /// How many results have been drained, the stale ones included.
    drained: u64,
    /// The generations cancelled or superseded since the last drain, whose
    /// results that drain may already have handed over.
    dropped: Vec<u64>,
    /// The ended jobs the last drain forgot, which a cancel or a supersede
    /// still has to reach while their results are in use.
    ended: Vec<(K, u64)>,
}

impl<K: Clone + Eq + Hash, T> Tasks<K, T> {
    /// `capacity` is how many results can wait, over all jobs together.
    /// `wake` asks for a UI turn; an application has jobs ready in
    /// `Effects::spawn`.
    pub fn new(capacity: usize, wake: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        let (sender, mailbox) = message_channel(capacity, wake);
        Self {
            sender,
            mailbox,
            live: HashMap::new(),
            next: 0,
            drained: 0,
            dropped: Vec::new(),
            ended: Vec::new(),
        }
    }

    /// The sending end for a new job under `key`, cancelling and forgetting
    /// whatever ran under that key before. Hand it to a thread, or to a
    /// future on the runtime the application already has.
    pub fn start(&mut self, key: K) -> TaskSender<K, T> {
        self.cancel(&key);
        self.next += 1;
        let live = Live {
            generation: self.next,
            cancel: Cancel::new(),
            finished: Arc::new(AtomicBool::new(false)),
            all_drained: None,
        };
        let sender = TaskSender {
            key: key.clone(),
            generation: live.generation,
            cancel: live.cancel.clone(),
            finished: live.finished.clone(),
            sender: self.sender.clone(),
        };
        self.live.insert(key, live);
        sender
    }

    /// Starts a job on a thread of its own, for work that blocks rather than
    /// awaits. Returns its cancellation handle, which [`Tasks::cancel`] also
    /// reaches by key.
    ///
    /// The thread is named `glassmere-task`. A job that panics ends like one
    /// that returned, and the panic is logged as an error on the
    /// `glassmere::diagnostics` target; one the OS cannot make a thread for
    /// is logged the same way and ends without running.
    pub fn spawn(&mut self, key: K, job: impl FnOnce(TaskSender<K, T>) + Send + 'static) -> Cancel
    where
        K: Send + 'static,
        T: Send + 'static,
    {
        self.spawn_named("glassmere-task".to_owned(), key, job)
    }

    /// [`Tasks::spawn`] with the thread named `name`, which also names the
    /// job in the log.
    pub(crate) fn spawn_named(
        &mut self,
        name: String,
        key: K,
        job: impl FnOnce(TaskSender<K, T>) + Send + 'static,
    ) -> Cancel
    where
        K: Send + 'static,
        T: Send + 'static,
    {
        let sender = self.start(key);
        let cancel = sender.cancel.clone();
        // A thread that is not made drops the closure and with it the sender,
        // which ends the job as a return does.
        let started = std::thread::Builder::new()
            .name(name.clone())
            .spawn(move || {
                if let Err(panic) = catch_unwind(AssertUnwindSafe(|| job(sender))) {
                    let message = panic
                        .downcast_ref::<&str>()
                        .copied()
                        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
                        .unwrap_or("no message");
                    let thread = std::thread::current();
                    let name = thread.name().unwrap_or_default();
                    tracing::error!(target: "glassmere::diagnostics", "`{name}` panicked: {message}");
                }
            });
        if let Err(error) = started {
            tracing::error!(target: "glassmere::diagnostics", "`{name}` not started: {error}");
        }
        cancel
    }

    /// Up to `limit` results, with the key of the job that sent them, in the
    /// order they were sent. Results from a cancelled or superseded job are
    /// dropped here rather than handed over. A partial drain asks for
    /// another UI turn, so a long stream does not stall the view.
    pub fn drain(&mut self, limit: usize) -> Vec<(K, T)> {
        self.drain_as(limit, |message| (message.key, message.value))
    }

    /// [`Tasks::drain`] with the generation of the job each result came
    /// from, which [`Tasks::dropped`] asks about.
    pub(crate) fn drain_generations(&mut self, limit: usize) -> Vec<(K, u64, T)> {
        self.drain_as(limit, |message| {
            (message.key, message.generation, message.value)
        })
    }

    fn drain_as<R>(&mut self, limit: usize, f: impl FnMut(Message<K, T>) -> R) -> Vec<R> {
        self.dropped.clear();
        self.ended.clear();
        let messages = self.mailbox.drain(limit);
        self.drained += messages.len() as u64;
        let live = &self.live;
        let results: Vec<R> = messages
            .into_iter()
            .filter(|message| {
                live.get(&message.key)
                    .is_some_and(|live| live.generation == message.generation)
            })
            .map(f)
            .collect();
        self.forget_ended();
        results
    }

    /// Forgets the finished jobs none of whose results still wait, because
    /// forgetting one earlier would drop those results as stale.
    fn forget_ended(&mut self) {
        // Which jobs ended is read before the count: a job marks itself
        // finished only after its last send, so a count read afterwards
        // covers everything those jobs sent. Read the other way round, a job
        // could send and finish in between and lose its result.
        let ended: Vec<K> = self
            .live
            .iter()
            .filter(|(_, live)| live.finished())
            .map(|(key, _)| key.clone())
            .collect();
        let waiting = self.mailbox.pending() as u64;
        for key in ended {
            let Some(live) = self.live.get_mut(&key) else {
                continue;
            };
            // Results leave in the order they were sent, so a job's are gone
            // once everything waiting now has been drained, however much
            // other jobs send meanwhile.
            let all = *live.all_drained.get_or_insert(self.drained + waiting);
            if waiting == 0 || self.drained >= all {
                let generation = live.generation;
                self.live.remove(&key);
                self.ended.push((key, generation));
            }
        }
    }

    /// Asks the job under `key` to stop, and stops listening to it at once:
    /// whatever it has already sent is dropped when drained.
    pub fn cancel(&mut self, key: &K) {
        if let Some(live) = self.live.remove(key) {
            live.cancel.cancel();
            self.dropped.push(live.generation);
        }
        let dropped = &mut self.dropped;
        self.ended.retain(|(ended, generation)| {
            if ended == key {
                dropped.push(*generation);
            }
            ended != key
        });
    }

    /// Whether the job of this generation was cancelled or superseded after
    /// the last drain handed its result over, so the result must not be used.
    pub(crate) fn dropped(&self, generation: u64) -> bool {
        self.dropped.contains(&generation)
    }

    /// Asks every job to stop, as [`Tasks::cancel`] does for one.
    pub fn cancel_all(&mut self) {
        for (_, live) in self.live.drain() {
            live.cancel.cancel();
            self.dropped.push(live.generation);
        }
        self.dropped
            .extend(self.ended.drain(..).map(|(_, generation)| generation));
    }

    /// Whether a job under `key` was started and has not ended. A job that
    /// ended is reported as such as soon as it drops its sender, without
    /// waiting for its results to be drained.
    pub fn running(&self, key: &K) -> bool {
        self.live.get(key).is_some_and(|live| !live.finished())
    }

    /// Whether the job under `key` is still known: running, or ended with
    /// results not yet drained. Cancelled and superseded-away jobs are not.
    pub(crate) fn tracks(&self, key: &K) -> bool {
        self.live.contains_key(key)
    }

    /// How many jobs are still known: running, or ended with results not yet
    /// drained.
    pub(crate) fn pending(&self) -> usize {
        self.live.len()
    }

    /// The keys of the jobs that have not ended. Cancelling a job, or starting
    /// another under its key, takes it out of this list at once, whether or
    /// not its thread has stopped.
    pub fn running_keys(&self) -> impl Iterator<Item = &K> {
        self.live
            .iter()
            .filter(|(_, live)| !live.finished())
            .map(|(key, _)| key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    /// Longest a test waits for another thread, so that a regression fails
    /// instead of hanging the run and spinning a core.
    const WAIT: Duration = Duration::from_secs(10);

    fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + WAIT;
        while !ready() {
            assert!(Instant::now() < deadline, "gave up waiting for {what}");
            core::hint::spin_loop();
        }
    }

    fn counted<K: Clone + Eq + Hash, T>(capacity: usize) -> (Tasks<K, T>, Arc<AtomicUsize>) {
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = wakes.clone();
        let tasks = Tasks::new(capacity, move || {
            counter.fetch_add(1, Ordering::Relaxed);
            true
        });
        (tasks, wakes)
    }

    #[test]
    fn a_stream_that_never_pauses_does_not_keep_finished_jobs_known() {
        let (mut tasks, _) = counted::<&str, u32>(8);
        let stream = tasks.start("stream");
        stream.send(1).unwrap();
        let one = tasks.start("one");
        one.send(10).unwrap();
        drop(one);
        stream.send(2).unwrap();
        assert_eq!(tasks.drain(1), [("stream", 1)]);
        assert!(tasks.tracks(&"one"), "its result still waits");
        stream.send(3).unwrap();
        assert_eq!(tasks.drain(2), [("one", 10), ("stream", 2)]);
        assert!(!tasks.tracks(&"one"));
    }

    #[test]
    fn dropping_the_tasks_cancels_the_jobs_still_running() {
        let (mut tasks, _) = counted::<&str, u32>(8);
        let running = tasks.start("running");
        let ended = tasks.start("ended");
        let flag = ended.cancel.clone();
        drop(ended);
        drop(tasks);
        assert!(running.cancelled());
        assert!(!flag.cancelled(), "a job that ended was not cancelled");
    }

    #[test]
    fn a_superseded_job_cannot_reach_the_view_even_with_results_already_sent() {
        let (mut tasks, _) = counted::<&str, u32>(8);
        let old = tasks.start("search");
        old.send(1).unwrap();
        let new = tasks.start("search");
        // The older job is told to stop and is no longer listened to, so the
        // answer to the query before last cannot overtake this one.
        assert!(old.cancelled());
        assert!(!new.cancelled());
        assert!(matches!(old.send(2), Err(TrySendError::Disconnected(2))));
        new.send(3).unwrap();
        assert_eq!(tasks.drain(10), [("search", 3)]);
    }

    #[test]
    fn a_superseded_job_does_not_take_room_from_the_current_one() {
        let (mut tasks, _) = counted::<&str, u32>(2);
        let old = tasks.start("search");
        let new = tasks.start("search");
        assert!(old.send(1).is_err() && old.send(2).is_err());
        assert!(old.send_blocking(3).is_err());
        new.send(4).unwrap();
        new.send(5).unwrap();
        assert_eq!(tasks.drain(10), [("search", 4), ("search", 5)]);
    }

    #[test]
    fn cancelling_stops_the_job_and_drops_what_it_had_sent() {
        let (mut tasks, _) = counted::<&str, u32>(8);
        let job = tasks.start("scan");
        job.send(1).unwrap();
        assert!(tasks.running(&"scan"));
        tasks.cancel(&"scan");
        assert!(job.cancelled());
        assert!(!tasks.running(&"scan"));
        assert!(tasks.drain(10).is_empty());
        assert_eq!(tasks.running_keys().count(), 0);
    }

    #[test]
    fn a_job_streams_many_results_and_a_partial_drain_asks_for_another_turn() {
        let (mut tasks, wakes) = counted::<&str, u32>(8);
        let job = tasks.start("lines");
        for value in 0..5 {
            job.send(value).unwrap();
        }
        assert_eq!(tasks.drain(2), [("lines", 0), ("lines", 1)]);
        // Five sends woke the window, and so did the drain that left some.
        assert_eq!(wakes.load(Ordering::Relaxed), 6);
        assert_eq!(tasks.drain(10), [("lines", 2), ("lines", 3), ("lines", 4)]);
        assert_eq!(wakes.load(Ordering::Relaxed), 6);
    }

    #[test]
    fn a_full_mailbox_hands_the_value_back_and_blocking_sends_wait_for_room() {
        let (mut tasks, _) = counted::<&str, u32>(1);
        let job = tasks.start("stream");
        job.send(1).unwrap();
        assert!(matches!(job.send(2), Err(TrySendError::Full(2))));
        drop(job);
        let sender = tasks.start("stream");
        let worker = std::thread::spawn(move || {
            for value in 0..4 {
                sender.send_blocking(value).unwrap();
            }
        });
        let mut seen = Vec::new();
        wait_for("the worker's four values", || {
            seen.extend(tasks.drain(1).into_iter().map(|(_, value)| value));
            seen.len() >= 4
        });
        worker.join().unwrap();
        assert_eq!(seen, [0, 1, 2, 3]);
    }

    #[test]
    fn a_thread_reports_that_it_has_ended_and_is_forgotten_once_drained() {
        let (mut tasks, wakes) = counted::<u32, u32>(8);
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        tasks.spawn(7, move |out| {
            out.send(70).unwrap();
            flag.store(true, Ordering::Release);
        });
        wait_for("the job to send", || done.load(Ordering::Acquire));
        // Ending wakes the window on its own, so a view that shows the job as
        // running is asked to declare again even when nothing was sent.
        wait_for("the end of the job to wake the window", || {
            wakes.load(Ordering::Relaxed) >= 2
        });
        assert!(!tasks.running(&7));
        assert_eq!(tasks.drain(10), [(7, 70)]);
        assert_eq!(tasks.live.len(), 0);
    }

    #[test]
    fn a_cancelled_thread_stops_at_the_next_look() {
        let (mut tasks, _) = counted::<&str, u32>(4);
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = stopped.clone();
        let cancel = tasks.spawn("loop", move |out| {
            // Gives up on its own, without setting the flag, so a cancel that
            // never arrives ends the thread and fails the test below.
            let deadline = Instant::now() + WAIT;
            while !out.cancelled() && Instant::now() < deadline {
                core::hint::spin_loop();
            }
            if out.cancelled() {
                flag.store(true, Ordering::Release);
            }
        });
        cancel.cancel();
        wait_for("the job to see the cancellation", || {
            stopped.load(Ordering::Acquire)
        });
    }
}
