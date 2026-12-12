//! The reduced-motion preference, the text scaling factor and the
//! high-contrast setting of GNOME and the desktops that follow it, asked of
//! `gsettings`. The tool takes tens of milliseconds and may hang, so
//! it runs on a thread of its own and the window only ever reads the answer
//! that was kept. A tool that is still running when the application exits is
//! left to end by itself.
use super::SystemContrast;
use crate::wakeup::WakeHandle;
use std::{
    ffi::{OsStr, OsString},
    io::{self, Read},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// No probe starts within this of the start of the previous one, whatever the
/// number of windows that gained focus.
const MIN_INTERVAL: Duration = Duration::from_secs(1);
/// A tool that has not answered by then is killed and has no answer.
const TOOL_TIMEOUT: Duration = Duration::from_secs(3);
const TOOL_POLL: Duration = Duration::from_millis(5);
/// No more than this much of what the tool prints is read.
const MAX_OUTPUT: usize = 1024;

static PROBE: Probe = Probe::new();
static TEXT_PROBE: Probe<f32> = Probe::new();
static CONTRAST_PROBE: Probe<SystemContrast> = Probe::new();

/// `high-contrast` is on or off; on is a contrast theme.
fn contrast_from_high_contrast(stdout: &str) -> Option<bool> {
    match stdout.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// `color-scheme`: `'prefer-dark'` is a dark ground, and `'default'` and
/// `'prefer-light'` a light one, as GNOME draws them.
fn light_from_color_scheme(stdout: &str) -> Option<bool> {
    match stdout.trim() {
        "'prefer-dark'" => Some(false),
        "'default'" | "'prefer-light'" => Some(true),
        _ => None,
    }
}

/// `text-scaling-factor`, a number such as `1.25`; 1.0 is the usual size.
/// Nothing outside 0.5 to 3.0, which GNOME's own settings offer, is taken.
fn text_scale_from(stdout: &str) -> Option<f32> {
    let scale: f32 = stdout.trim().parse().ok()?;
    (0.5..=3.0).contains(&scale).then_some(scale)
}

/// `enable-animations` is on or off; off is reduced motion.
fn reduced_from_enable_animations(stdout: &str) -> Option<bool> {
    match stdout.trim() {
        "false" => Some(true),
        "true" => Some(false),
        _ => None,
    }
}

fn probe_due(running: bool, last_start: Option<Instant>, now: Instant) -> bool {
    !running && last_start.is_none_or(|start| now.saturating_duration_since(start) >= MIN_INTERVAL)
}

/// Without a session bus there is no desktop session whose setting could be
/// followed. `gsettings` would still be started, and `GLib` would create its
/// dconf cache file, on every headless run, so it is not asked.
fn session_bus_present(address: Option<&OsStr>, runtime_bus_exists: bool) -> bool {
    address.is_some_and(|address| !address.is_empty()) || runtime_bus_exists
}

/// What `program` printed on its standard output, when it started, exited
/// with success within `limit` and printed text. Anything else, including a
/// program that is not installed, is no answer.
fn read_stdout(program: &str, args: &[&str], limit: Duration) -> Option<String> {
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        // A child that outlives this call must not hold the pipe of a log.
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    collect(child, limit)
}

/// What `child` printed, when it exited with success within `limit`. The
/// output is read on a thread of its own: a process the tool started may
/// still hold the pipe after the tool exited, and then the read does not end
/// by itself. Output that ends in a newline is complete, since the tool has
/// exited; otherwise what was read when `limit` passes is used. A reader that
/// is still blocked then is left to end when the pipe closes.
fn collect(mut child: Child, limit: Duration) -> Option<String> {
    let started = Instant::now();
    let (sender, receiver) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "without the reader the tool just times out"
        )]
        let _ = thread::Builder::new()
            .name("glassmere-motion-read".into())
            .spawn(move || forward(stdout, sender));
    }
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < limit => thread::sleep(TOOL_POLL),
            _ => {
                // Reaped as well, so a hung tool leaves no zombie behind.
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "the tool may have ended already"
                )]
                let _ = child.kill();
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "the tool may have ended already"
                )]
                let _ = child.wait();
                return None;
            }
        }
    };
    if !status.success() {
        return None;
    }
    let mut output = Vec::new();
    while let Ok(chunk) = receiver.recv_timeout(limit.saturating_sub(started.elapsed())) {
        output.extend(chunk);
        if output.ends_with(b"\n") {
            break;
        }
    }
    String::from_utf8(output)
        .ok()
        .filter(|text| !text.is_empty())
}

/// Sends what `stdout` yields, up to `MAX_OUTPUT` bytes, as it arrives. The
/// rest is read and dropped: a tool whose pipe closed early would be killed
/// by SIGPIPE while it still prints.
fn forward(mut stdout: impl Read, sender: mpsc::Sender<Vec<u8>>) {
    let mut buffer = [0; MAX_OUTPUT];
    let mut left = MAX_OUTPUT;
    while left > 0 {
        match stdout.read(&mut buffer[..left]) {
            Ok(0) => return,
            Ok(read) => {
                left -= read;
                if sender.send(buffer[..read].to_vec()).is_err() {
                    break;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
    drop(sender);
    #[expect(
        clippy::let_underscore_must_use,
        reason = "draining is best effort; the tool ends anyway"
    )]
    let _ = io::copy(&mut stdout, &mut io::sink());
}

struct State<T> {
    answer: Option<T>,
    running: bool,
    last_start: Option<Instant>,
}

/// The last answer, how many times it changed, and whether a thread is asking.
/// The generation changes together with the answer under one lock, so the
/// pair a `snapshot` returns is always one the probe stored. The atomic
/// copy of it lets a frame ask whether anything changed without the lock.
struct Probe<T = bool> {
    generation: AtomicUsize,
    state: Mutex<State<T>>,
}

impl<T: Copy + PartialEq + Send + 'static> Probe<T> {
    const fn new() -> Self {
        Self {
            generation: AtomicUsize::new(0),
            state: Mutex::new(State {
                answer: None,
                running: false,
                last_start: None,
            }),
        }
    }

    /// Nothing that can panic runs under the lock; a poisoned one is still
    /// consistent.
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn generation(&self) -> usize {
        self.generation.load(Ordering::Acquire)
    }

    fn snapshot(&self) -> (usize, Option<T>) {
        let state = self.lock();
        (self.generation.load(Ordering::Acquire), state.answer)
    }

    /// Keeps `answer` and says whether it differs from the one kept. No
    /// answer, a failed read, changes nothing: the setting did not change
    /// because it could not be read.
    fn store(&self, answer: Option<T>) -> bool {
        let Some(answer) = answer else {
            return false;
        };
        let mut state = self.lock();
        if state.answer == Some(answer) {
            return false;
        }
        state.answer = Some(answer);
        self.generation.fetch_add(1, Ordering::Release);
        true
    }

    /// Starts a thread that runs `read` and keeps what it returns, then calls
    /// `changed` when that differs from the answer kept, unless a thread is
    /// still asking or one started less than `MIN_INTERVAL` ago. The handle is
    /// there for tests to wait on.
    fn refresh(
        &'static self,
        now: Instant,
        read: impl FnOnce() -> Option<T> + Send + 'static,
        changed: impl FnOnce() + Send + 'static,
    ) -> Option<JoinHandle<()>> {
        {
            let mut state = self.lock();
            if !probe_due(state.running, state.last_start, now) {
                return None;
            }
            state.running = true;
            state.last_start = Some(now);
        }
        // Clears `running` when the thread ends, however it ends, and when it
        // cannot be made: the closure is dropped unrun then. `last_start`
        // stays, so a thread that cannot be made is not retried on every focus
        // either.
        let running = Running(self);
        thread::Builder::new()
            .name("glassmere-gsettings".into())
            .spawn(move || {
                let _running = running;
                if self.store(read()) {
                    changed();
                }
            })
            .ok()
    }
}

struct Running<T: 'static>(&'static Probe<T>);

impl<T> Drop for Running<T> {
    fn drop(&mut self) {
        self.0
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .running = false;
    }
}

/// The answer kept and the generation it has, together.
pub(crate) fn snapshot() -> (usize, Option<bool>) {
    PROBE.snapshot()
}

/// Differs from the generation of a `snapshot` once the answer changed since.
pub(crate) fn generation() -> usize {
    PROBE.generation()
}

/// What `gsettings` is asked: the value of `enable-animations`.
const QUESTION: [&str; 3] = ["get", "org.gnome.desktop.interface", "enable-animations"];

/// What `gsettings` is asked for the text size.
const TEXT_QUESTION: [&str; 3] = ["get", "org.gnome.desktop.interface", "text-scaling-factor"];

/// Whether the tool `command` (a program and the arguments that go before the
/// question) says animations are off, and so asks for reduced motion.
fn ask(command: &[&str]) -> Option<bool> {
    ask_with(command, QUESTION, reduced_from_enable_animations)
}

/// What the tool `command` answers to `question`, read by `parse`.
fn ask_with<T>(command: &[&str], question: [&str; 3], parse: fn(&str) -> Option<T>) -> Option<T> {
    let (program, before) = command.split_first()?;
    let args: Vec<&str> = before.iter().copied().chain(question).collect();
    read_stdout(program, &args, TOOL_TIMEOUT).and_then(|text| parse(&text))
}

/// Whether the environment, read through `var`, has a session bus.
fn session_bus_in(var: impl Fn(&str) -> Option<OsString>) -> bool {
    let address = var("DBUS_SESSION_BUS_ADDRESS");
    let runtime_bus =
        var("XDG_RUNTIME_DIR").is_some_and(|dir| Path::new(&dir).join("bus").exists());
    session_bus_present(address.as_deref(), runtime_bus)
}

/// Starts a probe of `command` unless the environment switches it off or has
/// no session bus, and calls `changed` when its answer is a new one.
fn refresh_from(
    probe: &'static Probe,
    var: impl Fn(&str) -> Option<OsString>,
    now: Instant,
    command: &'static [&'static str],
    changed: impl FnOnce() + Send + 'static,
) -> Option<JoinHandle<()>> {
    if crate::reduced_motion::system_motion_switched_off(
        var(crate::reduced_motion::SYSTEM_MOTION_VARIABLE).as_deref(),
    ) || !session_bus_in(var)
    {
        return None;
    }
    probe.refresh(now, move || ask(command), changed)
}

/// The text scaling factor kept and the generation it has, together.
pub(crate) fn text_snapshot() -> (usize, Option<f32>) {
    TEXT_PROBE.snapshot()
}

/// Differs from the generation of a `text_snapshot` once the factor changed.
pub(crate) fn text_generation() -> usize {
    TEXT_PROBE.generation()
}

/// Asks `gsettings` for the text scaling factor in the background, and wakes
/// the event loop if it changed. Not without a session bus, as for motion.
pub(crate) fn refresh_text(wake: &WakeHandle) {
    if !session_bus_in(|name| std::env::var_os(name)) {
        return;
    }
    let wake = wake.clone();
    TEXT_PROBE.refresh(
        Instant::now(),
        || ask_with(&["gsettings"], TEXT_QUESTION, text_scale_from),
        move || {
            wake.wake();
        },
    );
}

/// What `gsettings` is asked for high contrast.
const CONTRAST_QUESTION: [&str; 3] = ["get", "org.gnome.desktop.a11y.interface", "high-contrast"];

/// What `gsettings` is asked for the colour scheme: the ground of a contrast
/// theme is the scheme's.
const SCHEME_QUESTION: [&str; 3] = ["get", "org.gnome.desktop.interface", "color-scheme"];

/// Whether the tool `command` says a contrast theme is on, and then whether
/// the colour scheme is a light one. The scheme is asked only while contrast
/// is on; one that cannot be read, as on a GNOME without the key, is dark.
fn ask_contrast(command: &[&str]) -> Option<SystemContrast> {
    if !ask_with(command, CONTRAST_QUESTION, contrast_from_high_contrast)? {
        return Some(SystemContrast::Off);
    }
    let light = ask_with(command, SCHEME_QUESTION, light_from_color_scheme);
    Some(if light == Some(true) {
        SystemContrast::Light
    } else {
        SystemContrast::Dark
    })
}

/// The high-contrast setting kept and the generation it has, together.
pub(crate) fn contrast_snapshot() -> (usize, Option<SystemContrast>) {
    CONTRAST_PROBE.snapshot()
}

/// Differs from the generation of a `contrast_snapshot` once the setting changed.
pub(crate) fn contrast_generation() -> usize {
    CONTRAST_PROBE.generation()
}

/// Asks `gsettings` for the high-contrast setting in the background, and
/// wakes the event loop if it changed. Not without a session bus, as for
/// motion.
pub(crate) fn refresh_contrast(wake: &WakeHandle) {
    if !session_bus_in(|name| std::env::var_os(name)) {
        return;
    }
    let wake = wake.clone();
    CONTRAST_PROBE.refresh(
        Instant::now(),
        || ask_contrast(&["gsettings"]),
        move || {
            wake.wake();
        },
    );
}

/// Asks `gsettings` in the background, and wakes the event loop if the answer
/// changed. Called on the event loop's thread: the environment is read here
/// and the thread only runs the tool.
pub(crate) fn refresh(wake: &WakeHandle) {
    let wake = wake.clone();
    refresh_from(
        &PROBE,
        |name| std::env::var_os(name),
        Instant::now(),
        &["gsettings"],
        move || {
            wake.wake();
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::AtomicBool, mpsc};

    const SECOND: Duration = Duration::from_secs(1);

    /// A stand-in for `gsettings` that says animations are off, and only to
    /// exactly the question the host asks.
    const ANSWERS_THE_QUESTION: &[&str] = &[
        "sh",
        "-c",
        "[ $# -eq 3 ] && [ \"$1\" = get ] && [ \"$2\" = org.gnome.desktop.interface ] \
         && [ \"$3\" = enable-animations ] && echo false",
        "sh",
    ];

    /// An environment of these variables and no others.
    fn environment<'a>(
        variables: &'a [(&'a str, OsString)],
    ) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            variables
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.clone())
        }
    }

    /// One probe that answers `answer` at `now`, waited for. Whether it
    /// called `changed`.
    fn probe_once(probe: &'static Probe, now: Instant, answer: Option<bool>) -> bool {
        let called = Arc::new(AtomicBool::new(false));
        let flag = called.clone();
        probe
            .refresh(
                now,
                move || answer,
                move || flag.store(true, Ordering::SeqCst),
            )
            .expect("the probe was due")
            .join()
            .expect("the probe thread did not panic");
        called.load(Ordering::SeqCst)
    }

    #[test]
    fn text_scaling_factors_in_range_are_taken() {
        assert_eq!(text_scale_from("1.0\n"), Some(1.0));
        assert_eq!(text_scale_from("1.25"), Some(1.25));
        assert_eq!(text_scale_from(" 2 \n"), Some(2.0));
        for text in ["", "abc", "0.1", "4.0", "NaN", "inf", "1,25"] {
            assert_eq!(text_scale_from(text), None, "{text:?}");
        }
    }

    #[test]
    fn gsettings_high_contrast_answers_map_to_the_setting() {
        assert_eq!(contrast_from_high_contrast("true\n"), Some(true));
        assert_eq!(contrast_from_high_contrast(" false "), Some(false));
        for text in ["", "1", "True", "(true,)", "No such key ?high-contrast?"] {
            assert_eq!(contrast_from_high_contrast(text), None, "{text:?}");
        }
    }

    #[test]
    fn the_tool_is_asked_for_the_high_contrast_setting() {
        let script = "[ $# -eq 3 ] && [ \"$1\" = get ] && [ \"$2\" = org.gnome.desktop.a11y.interface ] \
                      && [ \"$3\" = high-contrast ] && echo true";
        let command = ["sh", "-c", script, "sh"];
        let asked = ask_with(&command, CONTRAST_QUESTION, contrast_from_high_contrast);
        assert_eq!(asked, Some(true));
    }

    #[test]
    fn color_scheme_answers_map_to_light_or_dark() {
        assert_eq!(light_from_color_scheme("'prefer-dark'\n"), Some(false));
        assert_eq!(light_from_color_scheme("'default'\n"), Some(true));
        assert_eq!(light_from_color_scheme(" 'prefer-light' "), Some(true));
        for text in [
            "",
            "prefer-dark",
            "'dark'",
            "(true,)",
            "No such key ?color-scheme?",
        ] {
            assert_eq!(light_from_color_scheme(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_contrast_theme_is_light_or_dark_by_the_colour_scheme() {
        // A stand-in that answers `contrast` for the high-contrast key and
        // `scheme` for the colour scheme: a command, or nothing.
        let answers = |contrast: &str, scheme: &str| {
            let script = format!(
                "case \"$3\" in high-contrast) {contrast};; color-scheme) {scheme};; *) exit 1;; esac"
            );
            ask_contrast(&["sh", "-c", &script, "sh"])
        };
        let on = "echo true";
        assert_eq!(answers("echo false", "exit 1"), Some(SystemContrast::Off));
        assert_eq!(
            answers("echo false", "echo \"'prefer-dark'\""),
            Some(SystemContrast::Off)
        );
        assert_eq!(
            answers(on, "echo \"'prefer-dark'\""),
            Some(SystemContrast::Dark)
        );
        assert_eq!(
            answers(on, "echo \"'default'\""),
            Some(SystemContrast::Light)
        );
        assert_eq!(
            answers(on, "echo \"'prefer-light'\""),
            Some(SystemContrast::Light)
        );
        // No colour scheme to read: dark, as before it was asked.
        assert_eq!(answers(on, "exit 1"), Some(SystemContrast::Dark));
        // No answer about contrast is no answer.
        assert_eq!(answers("exit 1", "echo \"'default'\""), None);
    }

    #[test]
    fn a_probe_keeps_a_text_scale_too() {
        static TEXT: Probe<f32> = Probe::new();
        let base = Instant::now();
        let called = TEXT
            .refresh(base, || Some(1.5), || {})
            .expect("the probe was due")
            .join();
        assert!(called.is_ok());
        assert_eq!(TEXT.snapshot(), (1, Some(1.5)));
    }

    #[test]
    fn gsettings_answers_map_to_the_preference() {
        assert_eq!(reduced_from_enable_animations("false\n"), Some(true));
        assert_eq!(reduced_from_enable_animations("true\n"), Some(false));
        assert_eq!(reduced_from_enable_animations("  false  "), Some(true));
        for text in [
            "",
            "\n",
            "No such schema ?org.gnome.desktop.interface?",
            "1",
            "False",
            "(true,)",
            "nonfalse",
            "true false",
            "false true",
        ] {
            assert_eq!(reduced_from_enable_animations(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_probe_is_due_once_per_interval_and_never_twice_at_once() {
        let base = Instant::now();
        assert!(probe_due(false, None, base));
        assert!(!probe_due(true, None, base));
        assert!(!probe_due(true, Some(base), base + 10 * SECOND));
        assert!(!probe_due(
            false,
            Some(base),
            base + Duration::from_millis(999)
        ));
        assert!(probe_due(false, Some(base), base + SECOND));
        // A start later than `now` is not a panic and not due.
        assert!(!probe_due(false, Some(base + 5 * SECOND), base));
    }

    #[test]
    fn a_probe_stores_the_answer_and_signals_only_on_change() {
        static P: Probe = Probe::new();
        let base = Instant::now();
        // The first answer counts as a change.
        assert!(probe_once(&P, base, Some(false)));
        assert_eq!(P.snapshot(), (1, Some(false)));
        assert!(!probe_once(&P, base + 2 * SECOND, Some(false)));
        assert_eq!(P.snapshot(), (1, Some(false)));
        assert!(probe_once(&P, base + 4 * SECOND, Some(true)));
        assert_eq!(P.snapshot(), (2, Some(true)));
        assert_eq!(P.generation(), 2);
    }

    #[test]
    fn a_failed_read_keeps_the_last_answer() {
        static KEPT: Probe = Probe::new();
        static NEVER: Probe = Probe::new();
        let base = Instant::now();
        assert!(probe_once(&KEPT, base, Some(true)));
        assert!(!probe_once(&KEPT, base + 2 * SECOND, None));
        assert_eq!(KEPT.snapshot(), (1, Some(true)));
        assert_eq!(KEPT.generation(), 1);

        assert!(!probe_once(&NEVER, base, None));
        assert_eq!(NEVER.snapshot(), (0, None));
    }

    #[test]
    fn an_overlapping_or_early_refresh_is_refused() {
        static P: Probe = Probe::new();
        let base = Instant::now();
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let first = P
            .refresh(
                base,
                move || {
                    started_tx.send(()).unwrap();
                    release_rx.recv().ok();
                    Some(true)
                },
                || {},
            )
            .expect("the first probe was due");
        started_rx.recv().unwrap();
        // The first is still asking, however long ago it started.
        let ran = Arc::new(AtomicUsize::new(0));
        let counter = ran.clone();
        let overlapping = P.refresh(
            base + 10 * SECOND,
            move || {
                counter.fetch_add(1, Ordering::SeqCst);
                None
            },
            || {},
        );
        assert!(overlapping.is_none());
        assert_eq!(ran.load(Ordering::SeqCst), 0);
        release_tx.send(()).unwrap();
        first.join().unwrap();

        let counter = ran.clone();
        let later = P
            .refresh(
                base + 20 * SECOND,
                move || {
                    counter.fetch_add(1, Ordering::SeqCst);
                    None
                },
                || {},
            )
            .expect("the probe was due once the first had finished");
        later.join().unwrap();
        assert_eq!(ran.load(Ordering::SeqCst), 1);

        // Finished, but started less than a second ago.
        let counter = ran.clone();
        let early = P.refresh(
            base + 20 * SECOND + Duration::from_millis(10),
            move || {
                counter.fetch_add(1, Ordering::SeqCst);
                None
            },
            || {},
        );
        assert!(early.is_none());
        assert_eq!(ran.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_panicking_read_does_not_block_later_probes() {
        static P: Probe = Probe::new();
        let base = Instant::now();
        let called = Arc::new(AtomicBool::new(false));
        let flag = called.clone();
        let handle = P
            .refresh(
                base,
                || panic!("the tool failed in a way nobody expected"),
                move || flag.store(true, Ordering::SeqCst),
            )
            .expect("the probe was due");
        assert!(handle.join().is_err());
        assert!(!called.load(Ordering::SeqCst));
        assert_eq!(P.snapshot(), (0, None));

        assert!(probe_once(&P, base + 10 * SECOND, Some(true)));
        assert_eq!(P.snapshot(), (1, Some(true)));
    }

    #[test]
    fn a_session_bus_is_needed_before_asking() {
        assert!(!session_bus_present(None, false));
        assert!(!session_bus_present(Some(OsStr::new("")), false));
        assert!(session_bus_present(Some(OsStr::new("unix:path=/x")), false));
        assert!(session_bus_present(None, true));
        assert!(session_bus_present(Some(OsStr::new("")), true));
    }

    #[test]
    fn a_tool_that_prints_the_answer_is_read() {
        let text = read_stdout("sh", &["-c", "echo false"], 10 * SECOND);
        assert_eq!(text.as_deref(), Some("false\n"));
        assert_eq!(reduced_from_enable_animations(&text.unwrap()), Some(true));
    }

    #[test]
    fn a_tool_that_fails_or_is_missing_reads_as_none() {
        let limit = 10 * SECOND;
        // A failing tool's output is not an answer, whatever it printed.
        assert_eq!(
            read_stdout("sh", &["-c", "echo false; exit 3"], limit),
            None
        );
        assert_eq!(
            read_stdout("sh", &["-c", "echo oops >&2; exit 1"], limit),
            None
        );
        assert_eq!(read_stdout("glassmere-no-such-tool-xyz", &[], limit), None);
        assert_eq!(read_stdout("sh", &["-c", "printf '\\377'"], limit), None);
    }

    #[test]
    fn a_tool_that_prints_a_lot_is_read_up_to_a_limit() {
        let script = "i=0; while [ $i -lt 2000 ]; do printf aaaa; i=$((i + 1)); done";
        let text = read_stdout("sh", &["-c", script], 10 * SECOND);
        assert_eq!(text.map(|text| text.len()), Some(1024));
    }

    #[test]
    fn a_tool_that_hangs_is_killed_and_reads_as_none() {
        let started = Instant::now();
        let text = read_stdout("sh", &["-c", "exec sleep 30"], Duration::from_millis(100));
        assert_eq!(text, None);
        assert!(started.elapsed() < 10 * SECOND);
    }

    #[test]
    fn a_snapshot_pairs_the_generation_with_its_answer() {
        static P: Probe = Probe::new();
        let base = Instant::now();
        probe_once(&P, base, Some(false));
        // A window that took the first answer.
        let (seen, answer) = P.snapshot();
        assert_eq!((seen, answer), (1, Some(false)));
        assert_eq!(P.generation(), seen);

        probe_once(&P, base + 2 * SECOND, Some(true));
        // The window is told the answer moved on, and what it moved to.
        assert_ne!(P.generation(), seen);
        let (now_seen, now_answer) = P.snapshot();
        assert_eq!((now_seen, now_answer), (P.generation(), Some(true)));
        assert_eq!(P.generation(), now_seen);
    }

    #[test]
    fn the_tool_is_asked_for_the_animations_setting_and_off_is_reduced_motion() {
        assert_eq!(ask(ANSWERS_THE_QUESTION), Some(true));
        // Animations on is no reduced motion.
        assert_eq!(ask(&["sh", "-c", "echo true", "sh"]), Some(false));
        assert_eq!(ask(&["sh", "-c", "echo maybe", "sh"]), None);
        assert_eq!(ask(&[]), None);
    }

    #[test]
    fn a_tool_that_takes_a_moment_still_answers() {
        let command = ["sh", "-c", "sleep 0.2; echo false", "sh"];
        assert_eq!(ask(&command), Some(true));
    }

    #[test]
    fn a_session_bus_is_looked_for_in_the_environment() {
        let directory = std::env::temp_dir().join(format!("glassmere-bus-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        assert!(!session_bus_in(environment(&[])));
        let address = [("DBUS_SESSION_BUS_ADDRESS", "unix:path=/x".into())];
        assert!(session_bus_in(environment(&address)));
        let empty = [("DBUS_SESSION_BUS_ADDRESS", "".into())];
        assert!(!session_bus_in(environment(&empty)));
        // The runtime directory has one when it holds a `bus`.
        let runtime = [("XDG_RUNTIME_DIR", directory.clone().into_os_string())];
        assert!(!session_bus_in(environment(&runtime)));
        std::fs::write(directory.join("bus"), "").unwrap();
        assert!(session_bus_in(environment(&runtime)));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_probe_starts_only_where_a_session_bus_exists() {
        static P: Probe = Probe::new();
        let base = Instant::now();
        let woken = Arc::new(AtomicUsize::new(0));
        let counter = woken.clone();
        let without = refresh_from(
            &P,
            environment(&[]),
            base,
            ANSWERS_THE_QUESTION,
            move || {
                counter.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert!(without.is_none());
        assert_eq!(P.snapshot(), (0, None));
        assert_eq!(woken.load(Ordering::SeqCst), 0);

        let bus = [("DBUS_SESSION_BUS_ADDRESS", "unix:path=/x".into())];
        let counter = woken.clone();
        refresh_from(
            &P,
            environment(&bus),
            base,
            ANSWERS_THE_QUESTION,
            move || {
                counter.fetch_add(1, Ordering::SeqCst);
            },
        )
        .expect("a session bus exists")
        .join()
        .unwrap();
        assert_eq!(P.snapshot(), (1, Some(true)));
        assert_eq!(woken.load(Ordering::SeqCst), 1);

        // The command it is given is the one it runs.
        let counter = woken.clone();
        refresh_from(
            &P,
            environment(&bus),
            base + 2 * SECOND,
            &["sh", "-c", "echo true", "sh"],
            move || {
                counter.fetch_add(1, Ordering::SeqCst);
            },
        )
        .expect("a session bus exists")
        .join()
        .unwrap();
        assert_eq!(P.snapshot(), (2, Some(false)));
        assert_eq!(woken.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_tool_is_given_no_standard_input() {
        // A runner may start the tests with standard input already on
        // /dev/null, and then a tool that inherits it passes the check too.
        // So the check runs in a child of ours that has a pipe for input.
        const PIPED: &str = "GLASSMERE_TEST_STDIN_IS_A_PIPE";
        if std::env::var_os(PIPED).is_none() {
            let output = Command::new(std::env::current_exe().unwrap())
                .args(["a_tool_is_given_no_standard_input", "--test-threads=1"])
                .env(PIPED, "1")
                .stdin(Stdio::piped())
                .output()
                .unwrap();
            let report = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success(), "{report}");
            assert!(report.contains("1 passed"), "{report}");
            return;
        }
        let script = "[ /dev/stdin -ef /dev/null ] && echo false";
        let text = read_stdout("sh", &["-c", script], 10 * SECOND);
        assert_eq!(text.as_deref(), Some("false\n"));
    }

    #[test]
    fn a_tool_is_not_given_our_standard_error() {
        let script = "[ /dev/stderr -ef /dev/null ] && echo false";
        let text = read_stdout("sh", &["-c", script], 10 * SECOND);
        assert_eq!(text.as_deref(), Some("false\n"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_tool_that_hangs_is_reaped_once_it_is_killed() {
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        assert_eq!(collect(child, Duration::from_millis(100)), None);
        // A killed process nobody waited for stays in the process table.
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
    }

    /// A probe of `script` run by `sh`, with `limit` and not the real one,
    /// waited for. What it stored, how long it took, and whether a probe
    /// started a second later (so none was left running).
    fn probe_of_script(script: &str, limit: Duration) -> (Option<bool>, Duration, bool) {
        let probe: &'static Probe = Box::leak(Box::new(Probe::new()));
        let base = Instant::now();
        let script = script.to_owned();
        probe
            .refresh(
                base,
                move || {
                    read_stdout("sh", &["-c", &script], limit)
                        .and_then(|text| reduced_from_enable_animations(&text))
                },
                || {},
            )
            .expect("the probe was due")
            .join()
            .unwrap();
        let took = base.elapsed();
        let next = probe.refresh(base + 2 * SECOND, || None, || {});
        let started = next.is_some();
        if let Some(next) = next {
            next.join().unwrap();
        }
        (probe.snapshot().1, took, started)
    }

    #[test]
    fn an_answer_is_used_while_a_child_of_the_tool_holds_its_output() {
        // The sleeper keeps the standard output open for 3 s after `sh` is gone.
        let (answer, took, started) =
            probe_of_script("sleep 3 & echo false", Duration::from_millis(300));
        assert_eq!(answer, Some(true));
        assert!(took < 2 * SECOND, "{took:?}");
        assert!(started);
    }

    #[test]
    fn no_answer_is_returned_by_the_limit_while_a_child_holds_the_output() {
        let (answer, took, started) = probe_of_script("sleep 3 &", Duration::from_millis(300));
        assert_eq!(answer, None);
        assert!(took < 2 * SECOND, "{took:?}");
        assert!(started);
    }

    #[test]
    fn the_environment_can_switch_the_tool_off() {
        let marker = std::env::temp_dir().join(format!("glassmere-ran-{}", std::process::id()));
        #[expect(
            clippy::let_underscore_must_use,
            reason = "the marker may not exist yet"
        )]
        let _ = std::fs::remove_file(&marker);
        let script = format!("touch '{}'; echo false", marker.display());
        let command: &'static [&'static str] = Box::leak(
            vec!["sh", "-c", Box::leak(script.into_boxed_str()), "sh"].into_boxed_slice(),
        );
        let bus = |value: Option<&str>| {
            let mut variables = vec![("DBUS_SESSION_BUS_ADDRESS", OsString::from("unix:path=/x"))];
            if let Some(value) = value {
                variables.push(("GLASSMERE_SYSTEM_MOTION", value.into()));
            }
            variables
        };
        let probe = |value: Option<&str>| {
            let probe: &'static Probe = Box::leak(Box::new(Probe::new()));
            let variables = bus(value);
            refresh_from(
                probe,
                environment(&variables),
                Instant::now(),
                command,
                || {},
            )
        };
        assert!(probe(Some("off")).is_none());
        assert!(!marker.exists());
        for value in [None, Some(""), Some("on"), Some("OFF"), Some("off ")] {
            probe(value)
                .unwrap_or_else(|| panic!("{value:?} left the probe on"))
                .join()
                .unwrap();
            assert!(marker.exists(), "{value:?}");
            std::fs::remove_file(&marker).unwrap();
        }
    }

    #[test]
    fn a_probe_needs_a_session_bus_and_the_tool_not_switched_off() {
        // Whether the application asks for reduced motion and whether the
        // system is followed are `reduced_motion::probe_wanted`'s, tested there.
        let command: &'static [&'static str] = &["sh", "-c", "echo false", "sh"];
        for value in [None, Some("off"), Some("on")] {
            for address in [None, Some(""), Some("unix:path=/x")] {
                let mut variables = Vec::new();
                if let Some(value) = value {
                    variables.push(("GLASSMERE_SYSTEM_MOTION", OsString::from(value)));
                }
                if let Some(address) = address {
                    variables.push(("DBUS_SESSION_BUS_ADDRESS", OsString::from(address)));
                }
                let probe: &'static Probe = Box::leak(Box::new(Probe::new()));
                let started = refresh_from(
                    probe,
                    environment(&variables),
                    Instant::now(),
                    command,
                    || {},
                );
                let expected = value != Some("off") && address.is_some_and(|a| !a.is_empty());
                assert_eq!(started.is_some(), expected, "{value:?} {address:?}");
                if let Some(started) = started {
                    started.join().unwrap();
                }
            }
        }
    }

    #[test]
    fn a_probe_works_after_a_thread_died_holding_its_lock() {
        static P: Probe = Probe::new();
        let died = thread::spawn(|| {
            let _held = P.lock();
            panic!("a thread died holding the lock");
        });
        assert!(died.join().is_err());
        assert!(P.state.is_poisoned());
        assert_eq!(P.snapshot(), (0, None));
        assert!(probe_once(&P, Instant::now(), Some(true)));
        assert_eq!(P.snapshot(), (1, Some(true)));
    }
}
