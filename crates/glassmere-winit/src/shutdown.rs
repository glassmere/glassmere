//! SIGINT, SIGTERM and SIGHUP end the application the way its last window
//! closing does: the event loop exits through its normal path, every window
//! is dropped, `App::exiting` runs, and `run` returns `Ok`, so the process
//! exits with status 0. `App::close_requested` is not asked, so a window that
//! keeps itself open cannot keep a signal from ending the process. A second
//! signal, or one that comes when the loop is gone, ends the process at once,
//! as the signal's default action would. A signal the process was started
//! with ignored, as `nohup` leaves SIGHUP, stays ignored.

use crate::wakeup::UserEvent;
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
    low_level::emulate_default_handler,
};
use winit::event_loop::EventLoopProxy;

/// Listens for the signals on a thread of its own and hands the first one to
/// the event loop as `UserEvent::Terminate`.
pub(crate) fn end_on_signals(proxy: EventLoopProxy<UserEvent>) {
    // Registered on the thread that reads them, so a signal is never caught
    // with no one to answer it.
    let spawned = std::thread::Builder::new()
        .name("glassmere-signals".into())
        .spawn(move || {
            listen(
                || (),
                || proxy.send_event(UserEvent::Terminate).is_ok(),
                die_as_by_default,
            );
        });
    if let Err(error) = spawned {
        tracing::warn!(target: "glassmere", "signals keep their default action: {error}");
    }
}

/// Reads the signals this process does not ignore and acts on them as
/// `forward` says. `registered` runs once they are caught.
fn listen(registered: impl FnOnce(), end_loop: impl FnMut() -> bool, die: impl FnMut(i32)) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let listened = listened(ignored_mask(&status));
    if listened.is_empty() {
        return;
    }
    let mut signals = match Signals::new(listened) {
        Ok(signals) => signals,
        Err(error) => {
            tracing::warn!(target: "glassmere", "signals keep their default action: {error}");
            return;
        }
    };
    registered();
    forward(signals.forever(), end_loop, die);
}

/// Ends the process the way `signal` would have, had it not been caught.
fn die_as_by_default(signal: i32) {
    if emulate_default_handler(signal).is_err() {
        std::process::exit(128 + signal);
    }
}

/// The signals the process inherited as ignored, from Linux's
/// `/proc/self/status`: bit `n - 1` is signal `n`. None elsewhere, since
/// asking the system directly would take `unsafe`.
fn ignored_mask(status: &str) -> u64 {
    status
        .lines()
        .find_map(|line| line.strip_prefix("SigIgn:"))
        .and_then(|hex| u64::from_str_radix(hex.trim(), 16).ok())
        .unwrap_or(0)
}

/// The signals to listen for: the three that end the application, less
/// those `ignored` holds.
fn listened(ignored: u64) -> Vec<i32> {
    [SIGINT, SIGTERM, SIGHUP]
        .into_iter()
        .filter(|signal| ignored & (1 << (signal - 1)) == 0)
        .collect()
}

/// The first signal asks the event loop to end; a later one, or one the loop
/// can no longer take, dies.
fn forward(
    signals: impl IntoIterator<Item = i32>,
    mut end_loop: impl FnMut() -> bool,
    mut die: impl FnMut(i32),
) {
    let mut asked = false;
    for signal in signals {
        if asked || !end_loop() {
            die(signal);
            return;
        }
        asked = true;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SIGHUP, SIGINT, SIGTERM, die_as_by_default, forward, ignored_mask, listen, listened,
    };
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::os::unix::process::ExitStatusExt as _;
    use std::process::{Command, Stdio};

    #[test]
    fn a_signal_started_ignored_stays_ignored() {
        // What `nohup` leaves behind: SIGHUP (1) ignored, and SIGPIPE (13).
        let status = "Name:\tnotes\nSigBlk:\t0000000000000000\nSigIgn:\t0000000000001001\n";
        assert_eq!(listened(ignored_mask(status)), [SIGINT, SIGTERM]);
        assert_eq!(listened(ignored_mask("")), [SIGINT, SIGTERM, SIGHUP]);
    }

    #[test]
    fn the_first_signal_ends_the_loop_and_a_second_dies() {
        let (mut asked, mut died) = (0, Vec::new());
        forward(
            [SIGTERM, SIGINT, SIGTERM],
            || {
                asked += 1;
                true
            },
            |signal| died.push(signal),
        );
        assert_eq!(asked, 1);
        assert_eq!(died, [SIGINT]);
    }

    #[test]
    fn a_signal_the_loop_can_no_longer_take_dies() {
        let mut died = Vec::new();
        forward([SIGTERM], || false, |signal| died.push(signal));
        assert_eq!(died, [SIGTERM]);
    }

    /// Set in the process that `a_real_signal_ends_the_loop_and_a_second_one_ends_the_process`
    /// starts, which listens for signals and says what happens to it.
    const LISTENING: &str = "GLASSMERE_TEST_LISTEN_FOR_SIGNALS";

    fn say(message: &str) {
        println!("{message}");
        std::io::stdout().flush().unwrap();
    }

    #[test]
    fn a_real_signal_ends_the_loop_and_a_second_one_ends_the_process() {
        if std::env::var_os(LISTENING).is_some() {
            // The listener as `end_on_signals` runs it, with the loop that is
            // asked to end said aloud. A process nobody signals ends alone.
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(15));
                std::process::exit(3);
            });
            listen(
                || say("registered"),
                || {
                    say("ended");
                    true
                },
                die_as_by_default,
            );
            return;
        }
        // A signal is the process's own, so it is sent to a process of its
        // own, which the harness captures nothing of.
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "a_real_signal_ends_the_loop",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(LISTENING, "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id().to_string();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut said = |what: &str| {
            for line in lines.by_ref() {
                if line.unwrap().ends_with(what) {
                    return;
                }
            }
            panic!("the process ended before it said {what:?}");
        };
        let send = |signal: &str| {
            let sent = Command::new("kill").args([signal, &pid]).status().unwrap();
            assert!(sent.success(), "{signal} not sent");
        };
        said("registered");
        send("-TERM");
        said("ended");
        // It is still running: the first signal asked the loop to end, and
        // this one is the one that ends it, by the signal's own default.
        send("-TERM");
        let status = child.wait().unwrap();
        assert_eq!(status.signal(), Some(SIGTERM), "{status:?}");
    }
}
