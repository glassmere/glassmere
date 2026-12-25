//! Nothing a superseded or cancelled job sent reaches `update` once the
//! supersede has run, even when the batch that supersedes it already took its
//! values out of the queue: typing fast in a search must not show the hits of
//! the query before.
#![expect(
    clippy::let_underscore_must_use,
    reason = "a job ignores a send that fails because it was superseded"
)]
use glassmere_core::{App, AppDriver, Context, Effects, MonospaceMeasurer, Ui};
use glassmere_scene::Size;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

const ROOT: Size = Size::new(400.0, 300.0);

/// What lets the test decide when a job sends: each number received on `open`
/// is a burst of that many values, and `done` says the burst was sent.
struct Gate {
    open: mpsc::Receiver<u32>,
    done: mpsc::Sender<()>,
}

#[derive(Clone)]
enum Msg {
    /// Starts the job named so under the key.
    Start(&'static str, &'static str),
    Cancel(&'static str),
    Got(&'static str, u32),
}

#[derive(Default)]
struct Jobs {
    gates: Rc<RefCell<HashMap<&'static str, Gate>>>,
    /// Every job start, cancel and value, in the order `update` saw them.
    log: Vec<String>,
    /// The job a value from the named one starts, as a search's result may.
    restart: Option<(&'static str, &'static str, &'static str)>,
}

impl App for Jobs {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Start(name, key) => {
                self.log.push(format!("start {name}"));
                let gate = self.gates.borrow_mut().remove(name).unwrap();
                let _ = effects.spawn(
                    key,
                    move |out| {
                        while let Ok(burst) = gate.open.recv() {
                            for value in 0..burst {
                                let _ = out.send(value);
                            }
                            let _ = gate.done.send(());
                        }
                        drop(out);
                        let _ = gate.done.send(());
                    },
                    move |value| Msg::Got(name, value),
                );
            }
            Msg::Cancel(key) => {
                self.log.push(format!("cancel {key}"));
                effects.cancel(key);
            }
            Msg::Got(name, value) => {
                self.log.push(format!("{name} {value}"));
                if let Some((from, next, key)) = self.restart
                    && from == name
                {
                    self.restart = None;
                    self.update(Msg::Start(next, key), effects);
                }
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(format!("{}", self.log.len()));
    }
}

struct Harness {
    app: Jobs,
    context: Context,
    driver: AppDriver<Msg>,
    handles: HashMap<&'static str, (mpsc::Sender<u32>, mpsc::Receiver<()>)>,
}

impl Harness {
    fn new(names: &[&'static str]) -> Self {
        let app = Jobs::default();
        let mut handles = HashMap::new();
        for name in names {
            let (open_tx, open) = mpsc::channel();
            let (done, done_rx) = mpsc::channel();
            app.gates.borrow_mut().insert(*name, Gate { open, done });
            handles.insert(*name, (open_tx, done_rx));
        }
        Self {
            app,
            context: Context::new(),
            driver: AppDriver::new(|| true),
            handles,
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

    /// Has the job send `count` values and waits until it has: they are
    /// queued, and the next frame takes them.
    fn burst(&self, name: &str, count: u32) {
        let (open, done) = &self.handles[name];
        open.send(count).unwrap();
        done.recv_timeout(Duration::from_secs(10)).unwrap();
    }

    /// Lets the job return and waits until it has let go of its sender.
    fn end(&mut self, name: &'static str) {
        let (open, done) = self.handles.remove(name).unwrap();
        drop(open);
        done.recv_timeout(Duration::from_secs(10)).unwrap();
    }

    /// The values that arrived from `name` after the log line `after`.
    fn late(&self, after: &str, name: &str) -> Vec<String> {
        let start = self.app.log.iter().position(|line| line == after).unwrap();
        let prefix = format!("{name} ");
        self.app.log[start..]
            .iter()
            .filter(|line| line.starts_with(&prefix))
            .cloned()
            .collect()
    }
}

#[test]
fn values_queued_when_the_supersede_runs_in_the_same_batch_are_dropped() {
    let mut harness = Harness::new(&["old", "new"]);
    harness.send(Msg::Start("old", "search"));
    harness.burst("old", 2);
    harness.frame();
    // Queued, not yet delivered: the batch that runs the supersede takes them.
    harness.burst("old", 3);
    harness.send(Msg::Start("new", "search"));
    harness.burst("old", 3);
    harness.burst("new", 1);
    harness.frame();
    assert_eq!(
        harness.app.log,
        ["start old", "old 0", "old 1", "start new", "new 0"]
    );
}

#[test]
fn values_queued_when_the_cancel_runs_in_the_same_batch_are_dropped() {
    let mut harness = Harness::new(&["old"]);
    harness.send(Msg::Start("old", "search"));
    harness.burst("old", 3);
    harness.send(Msg::Cancel("search"));
    harness.frame();
    assert!(harness.late("cancel search", "old").is_empty());
}

/// A value from one job whose `update` supersedes another job drops what that
/// job queued behind it in the same batch.
#[test]
fn a_supersede_made_by_a_delivered_value_drops_the_rest_of_the_batch() {
    let mut harness = Harness::new(&["trigger", "old", "new"]);
    harness.app.restart = Some(("trigger", "new", "search"));
    harness.send(Msg::Start("old", "search"));
    harness.send(Msg::Start("trigger", "other"));
    harness.burst("trigger", 1);
    harness.burst("old", 3);
    harness.frame();
    assert!(
        harness.late("start new", "old").is_empty(),
        "{:?}",
        harness.app.log
    );
}

/// The batch that delivers the last values of a job that has returned also
/// forgets the job, which must not let them past a supersede or a cancel.
#[test]
fn values_of_a_job_that_already_returned_are_dropped_by_the_same_batch() {
    for message in [Msg::Start("new", "search"), Msg::Cancel("search")] {
        let mut harness = Harness::new(&["old", "new"]);
        harness.send(Msg::Start("old", "search"));
        harness.burst("old", 2);
        harness.end("old");
        harness.send(message);
        assert!(
            !harness.app.log.iter().any(|line| line.starts_with("old ")),
            "{:?}",
            harness.app.log
        );
    }
}
