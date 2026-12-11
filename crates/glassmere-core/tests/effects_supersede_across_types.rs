//! A newer job under a key supersedes an older one under the same key, whatever
//! result types the two send. `Effects::cancel` and `Effects::running` look at
//! the key, not at the type.
#![expect(
    clippy::let_underscore_must_use,
    reason = "a test ignores a send to a receiver that is gone and a wait that times out"
)]
use glassmere_core::{App, AppDriver, Context, Effects, MonospaceMeasurer, Ui};
use glassmere_scene::Size;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const ROOT: Size = Size::new(400.0, 300.0);

/// What a job does once the test opens its gate: record whether it was asked to
/// stop, send, then report that it is done.
struct Gate {
    open: mpsc::Receiver<()>,
    done: mpsc::Sender<()>,
    saw_cancelled: Arc<AtomicBool>,
}

#[derive(Clone)]
enum Msg {
    /// Each starts a job whose gate is number `usize` of `Jobs::gates`.
    Number(usize),
    Text(usize),
    Another(usize),
    Cancel,
    Probe,
    GotNumber(u32),
    GotText(String),
}

#[derive(Default)]
struct Jobs {
    gates: Rc<RefCell<Vec<Option<Gate>>>>,
    received: Vec<String>,
    running: Vec<bool>,
    cancel_handle: Option<glassmere_core::Cancel>,
}

impl App for Jobs {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Number(index) => {
                let gate = self.gates.borrow_mut()[index].take().unwrap();
                self.cancel_handle = Some(effects.spawn(
                    "key",
                    move |out| {
                        let _ = gate.open.recv();
                        gate.saw_cancelled.store(out.cancelled(), Ordering::Release);
                        let _ = out.send(1u32);
                        let _ = gate.done.send(());
                    },
                    Msg::GotNumber,
                ));
            }
            Msg::Text(index) => {
                let gate = self.gates.borrow_mut()[index].take().unwrap();
                effects.spawn(
                    "key",
                    move |out| {
                        let _ = gate.open.recv();
                        gate.saw_cancelled.store(out.cancelled(), Ordering::Release);
                        let _ = out.send("newer".to_owned());
                        let _ = gate.done.send(());
                    },
                    Msg::GotText,
                );
            }
            Msg::Another(index) => {
                let gate = self.gates.borrow_mut()[index].take().unwrap();
                effects.spawn(
                    "key",
                    move |out| {
                        let _ = gate.open.recv();
                        gate.saw_cancelled.store(out.cancelled(), Ordering::Release);
                        let _ = out.send(2u32);
                        let _ = gate.done.send(());
                    },
                    Msg::GotNumber,
                );
            }
            Msg::Cancel => effects.cancel("key"),
            Msg::Probe => self.running.push(effects.running("key")),
            Msg::GotNumber(value) => self.received.push(format!("number {value}")),
            Msg::GotText(text) => self.received.push(format!("text {text}")),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(format!("{}", self.received.len()));
    }
}

struct Handles {
    open: mpsc::Sender<()>,
    done: mpsc::Receiver<()>,
    saw_cancelled: Arc<AtomicBool>,
}

fn gate(harness: &mut Harness) -> (usize, Handles) {
    let (open_tx, open_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let saw_cancelled = Arc::new(AtomicBool::new(false));
    let mut gates = harness.app.gates.borrow_mut();
    gates.push(Some(Gate {
        open: open_rx,
        done: done_tx,
        saw_cancelled: saw_cancelled.clone(),
    }));
    (
        gates.len() - 1,
        Handles {
            open: open_tx,
            done: done_rx,
            saw_cancelled,
        },
    )
}

struct Harness {
    app: Jobs,
    context: Context,
    driver: AppDriver<Msg>,
    woken: mpsc::Receiver<()>,
}

impl Harness {
    fn new() -> Self {
        let (wake, woken) = mpsc::channel();
        let wake = Mutex::new(wake);
        Self {
            app: Jobs::default(),
            context: Context::new(),
            driver: AppDriver::new(move || wake.lock().unwrap().send(()).is_ok()),
            woken,
        }
    }

    fn frame(&mut self) {
        self.driver.frame(
            &mut self.app,
            &mut self.context,
            ROOT,
            &mut MonospaceMeasurer,
        );
    }

    fn send(&mut self, message: Msg) {
        self.driver.send(message);
        self.frame();
    }

    /// Runs frames until `done` holds, or fails.
    fn until(&mut self, what: &str, done: impl Fn(&Jobs) -> bool) {
        let started = Instant::now();
        while !done(&self.app) {
            assert!(started.elapsed() < Duration::from_secs(10), "{what}");
            let _ = self.woken.recv_timeout(Duration::from_millis(20));
            self.frame();
        }
    }

    /// A few more frames, so anything wrongly delivered would have arrived.
    fn settle(&mut self) {
        for _ in 0..10 {
            let _ = self.woken.recv_timeout(Duration::from_millis(10));
            self.frame();
        }
    }
}

fn finish(handles: &Handles) {
    handles.open.send(()).unwrap();
    handles.done.recv_timeout(Duration::from_secs(10)).unwrap();
}

/// A text job started under a key whose number job is still running supersedes
/// it: the number job is told to stop, and only the text arrives.
#[test]
fn a_newer_job_of_another_result_type_supersedes_the_older_one() {
    let mut harness = Harness::new();
    let (older, older_handles) = gate(&mut harness);
    let (newer, newer_handles) = gate(&mut harness);
    harness.send(Msg::Number(older));
    harness.send(Msg::Probe);
    harness.send(Msg::Text(newer));
    harness.send(Msg::Probe);
    assert_eq!(harness.app.running, [true, true]);
    assert!(
        harness.app.cancel_handle.as_ref().unwrap().cancelled(),
        "the older job's cancel handle is set by the newer job"
    );
    // The older job sends after being superseded, then the newer one sends.
    finish(&older_handles);
    assert!(older_handles.saw_cancelled.load(Ordering::Acquire));
    finish(&newer_handles);
    assert!(!newer_handles.saw_cancelled.load(Ordering::Acquire));
    harness.until("the newer value arrives", |app| !app.received.is_empty());
    harness.settle();
    assert_eq!(harness.app.received, ["text newer"]);
}

/// The order does not matter: a number job supersedes a text job.
#[test]
fn supersession_works_in_the_other_direction_too() {
    let mut harness = Harness::new();
    let (older, older_handles) = gate(&mut harness);
    let (newer, newer_handles) = gate(&mut harness);
    harness.send(Msg::Text(older));
    harness.send(Msg::Number(newer));
    finish(&older_handles);
    assert!(older_handles.saw_cancelled.load(Ordering::Acquire));
    finish(&newer_handles);
    harness.until("the newer value arrives", |app| !app.received.is_empty());
    harness.settle();
    assert_eq!(harness.app.received, ["number 1"]);
}

/// Jobs of the same result type behave as before: the newer supersedes.
#[test]
fn a_newer_job_of_the_same_result_type_still_supersedes_the_older_one() {
    let mut harness = Harness::new();
    let (older, older_handles) = gate(&mut harness);
    let (newer, newer_handles) = gate(&mut harness);
    harness.send(Msg::Number(older));
    harness.send(Msg::Another(newer));
    finish(&older_handles);
    assert!(older_handles.saw_cancelled.load(Ordering::Acquire));
    finish(&newer_handles);
    harness.until("the newer value arrives", |app| !app.received.is_empty());
    harness.settle();
    assert_eq!(harness.app.received, ["number 2"]);
}

/// Cancelling by key reaches a job of either type, and `running` stops
/// reporting it at once.
#[test]
fn cancel_by_key_stops_the_job_and_running_agrees() {
    let mut harness = Harness::new();
    let (job, handles) = gate(&mut harness);
    harness.send(Msg::Text(job));
    harness.send(Msg::Probe);
    harness.send(Msg::Cancel);
    harness.send(Msg::Probe);
    assert_eq!(harness.app.running, [true, false]);
    finish(&handles);
    assert!(handles.saw_cancelled.load(Ordering::Acquire));
    harness.settle();
    assert!(harness.app.received.is_empty());
}
