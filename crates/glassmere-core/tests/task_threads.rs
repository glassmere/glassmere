//! A job's thread is named, and a job that panics is reported on the
//! `glassmere::diagnostics` log target instead of ending unnoticed.
#![expect(
    clippy::let_underscore_must_use,
    reason = "a test ignores a send that fails only when the receiver is gone"
)]
use glassmere_core::{App, AppDriver, Context, Effects, MonospaceMeasurer, Tasks, Ui};
use glassmere_scene::Size;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// Every event logged on the diagnostics target, as `message`.
static LOGGED: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Collector;

struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl Subscriber for Collector {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, event: &Event<'_>) {
        if event.metadata().target() == "glassmere::diagnostics" {
            let mut message = Message(String::new());
            event.record(&mut message);
            LOGGED.lock().unwrap().push(message.0);
        }
    }
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

/// Jobs log from threads of their own, so the subscriber is the process's.
fn collect() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| tracing::subscriber::set_global_default(Collector).unwrap());
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn logged_containing(text: &str) -> Option<String> {
    LOGGED
        .lock()
        .unwrap()
        .iter()
        .find(|line| line.contains(text))
        .cloned()
}

#[derive(Clone)]
enum Msg {
    Start(&'static str),
    Panic,
    Thread(Option<String>),
}

#[derive(Default)]
struct Probe {
    threads: Vec<Option<String>>,
}

impl App for Probe {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Start(key) => {
                effects.spawn(
                    key,
                    |out| {
                        let _ = out.send(std::thread::current().name().map(str::to_owned));
                    },
                    Msg::Thread,
                );
            }
            Msg::Panic => {
                effects.spawn("load", |_| panic!("effects job failed"), |()| Msg::Panic);
            }
            Msg::Thread(name) => self.threads.push(name),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(format!("{}", self.threads.len()));
    }
}

fn run(message: Msg, done: impl Fn(&Probe) -> bool) -> Probe {
    let mut app = Probe::default();
    let mut context = Context::new();
    let mut driver = AppDriver::new(|| true);
    driver.send(message);
    let started = Instant::now();
    loop {
        driver.frame(
            &mut app,
            &mut context,
            Size::new(400.0, 300.0),
            &mut MonospaceMeasurer,
        );
        if done(&app) {
            return app;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_job_started_with_effects_runs_on_a_thread_named_for_its_key() {
    let app = run(Msg::Start("load"), |app| !app.threads.is_empty());
    assert_eq!(app.threads, [Some("glassmere-task:load".to_owned())]);
}

#[test]
fn a_key_with_a_nul_in_it_still_starts_the_job() {
    let app = run(Msg::Start("lo\0ad"), |app| !app.threads.is_empty());
    assert!(app.threads[0].is_some());
}

#[test]
fn a_job_started_with_tasks_runs_on_a_named_thread() {
    let mut tasks = Tasks::<&str, Option<String>>::new(4, || true);
    tasks.spawn("job", |out| {
        let _ = out.send(std::thread::current().name().map(str::to_owned));
    });
    let mut name = None;
    until("the job sends", || {
        name = tasks.drain(1).pop().map(|(_, name)| name);
        name.is_some()
    });
    assert_eq!(name.unwrap().as_deref(), Some("glassmere-task"));
}

#[test]
fn a_panic_in_a_job_started_with_effects_is_logged_with_its_key() {
    collect();
    let _ = run(Msg::Panic, |_| {
        logged_containing("effects job failed").is_some()
    });
    let line = logged_containing("effects job failed").unwrap();
    assert!(line.contains("glassmere-task:load"), "{line}");
}

#[test]
fn a_panic_in_a_job_started_with_tasks_is_logged_and_the_job_has_ended() {
    collect();
    let mut tasks = Tasks::<&str, u32>::new(4, || true);
    tasks.spawn("job", |out| {
        let _ = out.send(1);
        panic!("tasks job failed");
    });
    until("the panic is logged", || {
        logged_containing("tasks job failed").is_some()
    });
    until("the job has ended", || !tasks.running(&"job"));
    assert_eq!(tasks.drain(10), [("job", 1)]);
    let line = logged_containing("tasks job failed").unwrap();
    assert!(line.contains("glassmere-task"), "{line}");
}
