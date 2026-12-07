//! Task keys belong to the `Effects` they are used on: components that spawn
//! under one key do not supersede, cancel or see each other's jobs, nor their
//! parent's.
#![expect(
    clippy::let_underscore_must_use,
    reason = "a test ignores a send to a receiver that is gone and a wait that times out"
)]
use glassmere_core::{App, AppDriver, Component, Context, Effects, MonospaceMeasurer, Ui};
use glassmere_scene::Size;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const ROOT: Size = Size::new(400.0, 300.0);

/// What a job does once the test opens its gate: record whether it was asked to
/// stop, send its number, then report that it is done.
struct Gate {
    open: mpsc::Receiver<()>,
    done: mpsc::Sender<()>,
    saw_cancelled: Arc<AtomicBool>,
}

struct Handles {
    open: mpsc::Sender<()>,
    done: mpsc::Receiver<()>,
    saw_cancelled: Arc<AtomicBool>,
}

impl Handles {
    fn finish(&self) {
        self.open.send(()).unwrap();
        self.done.recv_timeout(Duration::from_secs(10)).unwrap();
    }
}

type Gates = Rc<RefCell<Vec<Option<Gate>>>>;

/// Starts the job behind gate `index` under the key "load" of whichever
/// `Effects` it is given; it sends `index`.
fn load<M: 'static>(
    gates: &Gates,
    index: usize,
    effects: &mut Effects<'_, M>,
    message: impl Fn(u32) -> M + 'static,
) {
    let gate = gates.borrow_mut()[index].take().unwrap();
    effects.spawn(
        "load",
        move |out| {
            let _ = gate.open.recv();
            gate.saw_cancelled.store(out.cancelled(), Ordering::Release);
            let _ = out.send(index as u32);
            let _ = gate.done.send(());
        },
        message,
    );
}

#[derive(Clone)]
enum LoaderMsg {
    Load(usize),
    Cancel,
    Probe,
    Loaded(u32),
}

struct Loader {
    gates: Gates,
    loaded: Vec<u32>,
    running: Vec<bool>,
}

impl Loader {
    fn new(gates: &Gates) -> Self {
        Self {
            gates: gates.clone(),
            loaded: Vec::new(),
            running: Vec::new(),
        }
    }
}

impl Component for Loader {
    type Message = LoaderMsg;

    fn update(&mut self, message: LoaderMsg, effects: &mut Effects<'_, LoaderMsg>) {
        match message {
            LoaderMsg::Load(index) => load(&self.gates, index, effects, LoaderMsg::Loaded),
            LoaderMsg::Cancel => effects.cancel("load"),
            LoaderMsg::Probe => self.running.push(effects.running("load")),
            LoaderMsg::Loaded(number) => self.loaded.push(number),
        }
    }

    fn view(&self, ui: &mut Ui<'_, LoaderMsg>) {
        ui.label(format!("{}", self.loaded.len()));
    }
}

/// A component that loads on its own and holds a `Loader` too.
#[derive(Clone)]
enum ShellMsg {
    Inner(LoaderMsg),
    Load(usize),
    Loaded(u32),
}

struct Shell {
    gates: Gates,
    inner: Loader,
    loaded: Vec<u32>,
}

impl Component for Shell {
    type Message = ShellMsg;

    fn update(&mut self, message: ShellMsg, effects: &mut Effects<'_, ShellMsg>) {
        match message {
            ShellMsg::Inner(message) => self
                .inner
                .update(message, &mut effects.map(ShellMsg::Inner)),
            ShellMsg::Load(index) => load(&self.gates, index, effects, ShellMsg::Loaded),
            ShellMsg::Loaded(number) => self.loaded.push(number),
        }
    }

    fn view(&self, ui: &mut Ui<'_, ShellMsg>) {
        ui.label(format!("{}", self.loaded.len()));
    }
}

#[derive(Clone)]
enum Msg {
    A(LoaderMsg),
    B(LoaderMsg),
    Shell(ShellMsg),
    Load(usize),
    Loaded(u32),
    Probe,
}

struct Page {
    gates: Gates,
    a: Loader,
    b: Loader,
    shell: Shell,
    loaded: Vec<u32>,
    running: Vec<bool>,
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::A(message) => self.a.update(message, &mut effects.map(Msg::A)),
            Msg::B(message) => self.b.update(message, &mut effects.map(Msg::B)),
            Msg::Shell(message) => self.shell.update(message, &mut effects.map(Msg::Shell)),
            Msg::Load(index) => load(&self.gates, index, effects, Msg::Loaded),
            Msg::Loaded(number) => self.loaded.push(number),
            Msg::Probe => self.running.push(effects.running("load")),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(format!("{}", self.loaded.len()));
    }
}

struct Harness {
    app: Page,
    context: Context,
    driver: AppDriver<Msg>,
    woken: mpsc::Receiver<()>,
}

impl Harness {
    fn new() -> Self {
        let (wake, woken) = mpsc::channel();
        let wake = Mutex::new(wake);
        let gates = Gates::default();
        let shell = Shell {
            gates: gates.clone(),
            inner: Loader::new(&gates),
            loaded: Vec::new(),
        };
        Self {
            app: Page {
                a: Loader::new(&gates),
                b: Loader::new(&gates),
                shell,
                gates,
                loaded: Vec::new(),
                running: Vec::new(),
            },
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

    /// A job that waits for `finish` and then sends its own number.
    fn gate(&mut self) -> (usize, Handles) {
        let (open_tx, open_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let saw_cancelled = Arc::new(AtomicBool::new(false));
        let mut gates = self.app.gates.borrow_mut();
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

    /// Frames until `done` holds, or fails.
    fn until(&mut self, what: &str, done: impl Fn(&Page) -> bool) {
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

#[test]
fn siblings_that_spawn_under_one_key_both_deliver() {
    let mut harness = Harness::new();
    let ((first, first_handles), (second, second_handles)) = (harness.gate(), harness.gate());
    harness.send(Msg::A(LoaderMsg::Load(first)));
    harness.send(Msg::B(LoaderMsg::Load(second)));
    first_handles.finish();
    second_handles.finish();
    harness.until("both arrive", |page| {
        !page.a.loaded.is_empty() && !page.b.loaded.is_empty()
    });
    harness.settle();
    assert_eq!(harness.app.a.loaded, [first as u32]);
    assert_eq!(harness.app.b.loaded, [second as u32]);
    assert!(!first_handles.saw_cancelled.load(Ordering::Acquire));
}

#[test]
fn a_component_and_its_parent_and_its_own_child_do_not_supersede_each_other() {
    let mut harness = Harness::new();
    let ((own, own_handles), (shell, shell_handles), (inner, inner_handles)) =
        (harness.gate(), harness.gate(), harness.gate());
    harness.send(Msg::Load(own));
    harness.send(Msg::Shell(ShellMsg::Load(shell)));
    harness.send(Msg::Shell(ShellMsg::Inner(LoaderMsg::Load(inner))));
    own_handles.finish();
    shell_handles.finish();
    inner_handles.finish();
    harness.until("all three arrive", |page| {
        !page.loaded.is_empty()
            && !page.shell.loaded.is_empty()
            && !page.shell.inner.loaded.is_empty()
    });
    harness.settle();
    assert_eq!(harness.app.loaded, [own as u32]);
    assert_eq!(harness.app.shell.loaded, [shell as u32]);
    assert_eq!(harness.app.shell.inner.loaded, [inner as u32]);
    assert!(!own_handles.saw_cancelled.load(Ordering::Acquire));
    assert!(!shell_handles.saw_cancelled.load(Ordering::Acquire));
}

#[test]
fn cancelling_in_one_component_leaves_a_siblings_job_alone() {
    let mut harness = Harness::new();
    let (job, handles) = harness.gate();
    harness.send(Msg::A(LoaderMsg::Load(job)));
    harness.send(Msg::B(LoaderMsg::Cancel));
    harness.send(Msg::Shell(ShellMsg::Inner(LoaderMsg::Cancel)));
    handles.finish();
    harness.until("the job arrives", |page| !page.a.loaded.is_empty());
    assert!(!handles.saw_cancelled.load(Ordering::Acquire));
}

#[test]
fn running_is_asked_of_the_component_that_started_the_job() {
    let mut harness = Harness::new();
    let (job, handles) = harness.gate();
    harness.send(Msg::A(LoaderMsg::Load(job)));
    harness.send(Msg::A(LoaderMsg::Probe));
    harness.send(Msg::B(LoaderMsg::Probe));
    harness.send(Msg::Shell(ShellMsg::Inner(LoaderMsg::Probe)));
    harness.send(Msg::Probe);
    assert_eq!(harness.app.a.running, [true]);
    assert_eq!(harness.app.b.running, [false]);
    assert_eq!(harness.app.shell.inner.running, [false]);
    assert_eq!(harness.app.running, [false]);
    handles.finish();
}

#[test]
fn a_component_still_supersedes_and_cancels_its_own_job_by_key() {
    let mut harness = Harness::new();
    let ((older, older_handles), (newer, newer_handles), (last, last_handles)) =
        (harness.gate(), harness.gate(), harness.gate());
    harness.send(Msg::A(LoaderMsg::Load(older)));
    harness.send(Msg::A(LoaderMsg::Load(newer)));
    older_handles.finish();
    assert!(older_handles.saw_cancelled.load(Ordering::Acquire));
    newer_handles.finish();
    harness.until("the newer job arrives", |page| !page.a.loaded.is_empty());
    harness.send(Msg::A(LoaderMsg::Load(last)));
    harness.send(Msg::A(LoaderMsg::Cancel));
    harness.send(Msg::A(LoaderMsg::Probe));
    last_handles.finish();
    harness.settle();
    assert_eq!(harness.app.a.loaded, [newer as u32]);
    assert_eq!(harness.app.a.running, [false]);
    assert!(last_handles.saw_cancelled.load(Ordering::Acquire));
}
