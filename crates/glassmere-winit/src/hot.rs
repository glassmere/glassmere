//! Development restarts that keep state. `glassmere-dev` rebuilds the app when
//! its sources change, asks the running process to stop through a file, and
//! starts the new build; the app saves its state with `App::save_state` and reads
//! it back here. Outside the runner everything in this module is inert.
use glassmere_core::{Context, StyleSheet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Set by the runner: where state is kept between restarts.
pub const STATE_ENV: &str = "GLASSMERE_HOT_STATE";
/// Set by the runner: the file whose appearance asks the app to stop.
pub const STOP_ENV: &str = "GLASSMERE_HOT_STOP";

const HEADER: &str = "glassmere-hot v1";

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Whether the runner may ask this process to stop through a file. The host
/// reads it once, not on every event.
pub(crate) fn watching() -> bool {
    may_stop(env_path(STATE_ENV), env_path(STOP_ENV))
}

/// The runner sets both paths, but a process that has only the stop file is
/// asked to stop through it all the same.
fn may_stop(state: Option<PathBuf>, stop: Option<PathBuf>) -> bool {
    state.is_some() || stop.is_some()
}

/// Window geometry saved by the previous run: outer position in physical
/// pixels and inner size in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedWindow {
    /// Horizontal position of the window's outer top-left corner, in physical
    /// pixels.
    pub x: i32,
    /// Vertical position of the window's outer top-left corner, in physical
    /// pixels.
    pub y: i32,
    /// Inner width, in logical pixels.
    pub width: f32,
    /// Inner height, in logical pixels.
    pub height: f32,
}

fn parse(text: &str) -> Option<(Option<SavedWindow>, String)> {
    let mut lines = text.split_inclusive('\n');
    let header = lines.next()?;
    if header.trim_end() != HEADER {
        return None;
    }
    let mut window = None;
    let mut consumed = header.len();
    for line in lines {
        consumed += line.len();
        let line = line.trim_end();
        if line == "state" {
            let state = text.get(consumed.min(text.len())..).unwrap_or_default();
            return Some((window, state.to_owned()));
        }
        let mut parts = line.split_whitespace();
        if parts.next() == Some("window") {
            let numbers: Vec<f32> = parts.filter_map(|part| part.parse().ok()).collect();
            if let [x, y, width, height] = numbers[..]
                && width > 0.0
                && height > 0.0
            {
                window = Some(SavedWindow {
                    x: x as i32,
                    y: y as i32,
                    width,
                    height,
                });
            }
        }
    }
    None
}

fn format(window: Option<SavedWindow>, state: &str) -> String {
    let mut text = format!("{HEADER}\n");
    if let Some(window) = window {
        text.push_str(&format!(
            "window {} {} {} {}\n",
            window.x, window.y, window.width, window.height
        ));
    }
    text.push_str("state\n");
    text.push_str(state);
    text
}

fn load() -> Option<(Option<SavedWindow>, String)> {
    parse(&std::fs::read_to_string(env_path(STATE_ENV)?).ok()?)
}

/// The text the previous run saved through `App::save_state`, when this
/// process was started by the development runner after a restart. An `App`
/// reads it itself, before `run`, as `counter.rs` does; the runner only passes
/// the file on.
#[must_use]
pub fn saved_state() -> Option<String> {
    load().map(|(_, state)| state)
}

pub(crate) fn saved_window() -> Option<SavedWindow> {
    load()?.0
}

pub(crate) fn save(window: Option<SavedWindow>, state: &str) -> std::io::Result<()> {
    match env_path(STATE_ENV) {
        Some(path) => save_to(&path, window, state),
        None => Ok(()),
    }
}

/// Writes the state file through a temporary one, so that a restart that
/// reads it while a stop is being saved never sees half of it.
fn save_to(path: &Path, window: Option<SavedWindow>, state: &str) -> std::io::Result<()> {
    crate::window_memory::write_atomically(path, &format(window, state))
}

pub(crate) fn stop_requested() -> bool {
    env_path(STOP_ENV).is_some_and(|path| path.exists())
}

/// How often the stylesheet and the watched files are looked at while they
/// are active: for `ACTIVE_FOR` after a window starts to follow one of them or
/// one of them changes.
const FILE_POLL: Duration = Duration::from_millis(100);
const ACTIVE_FOR: Duration = Duration::from_secs(120);
/// How often they are looked at when quiet, and how often image files and the
/// runner's stop file are. Image files are not looked at faster because a
/// window can show any number of them.
const SLOW_POLL: Duration = Duration::from_millis(500);
/// A changed file is read once its stamp has stayed the same this long, so a
/// writer that truncates and then writes is not read in between. A file that
/// is empty or missing waits for `SETTLE_LIMIT` instead: a writer is likelier
/// to be midway through a save than to want an empty file shown.
const SETTLE: Duration = Duration::from_millis(40);
/// A file that never stops changing, or stays empty or missing, is read this
/// long after its change was first seen, so it is not starved.
const SETTLE_LIMIT: Duration = Duration::from_millis(500);

/// What a look at a file found: its modification time and size, or nothing
/// when it is absent or unreadable.
type Stamp = Option<(SystemTime, u64)>;

/// One look at the file, with the error that made it a `None`.
fn look(path: &Path) -> (Stamp, Option<std::io::Error>) {
    match std::fs::metadata(path)
        .and_then(|metadata| metadata.modified().map(|t| (t, metadata.len())))
    {
        Ok(stamp) => (Some(stamp), None),
        Err(error) => (None, Some(error)),
    }
}

/// The file's content, or the error that prevented reading it: the one `look`
/// found, so a missing file is not opened again.
fn read(path: &Path, error: Option<std::io::Error>) -> Result<Vec<u8>, String> {
    match error {
        Some(error) => Err(error),
        None => std::fs::read(path),
    }
    .map_err(|error| format!("{}: {error}", path.display()))
}

/// A change that was seen and is waiting to stop.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Unsettled {
    stamp: Stamp,
    /// When this wait began, and when the stamp last differed from the
    /// one before.
    first: Instant,
    changed: Instant,
}

/// Whether a look found the file missing or of size 0.
fn is_empty(stamp: Stamp) -> bool {
    stamp.is_none_or(|(_, len)| len == 0)
}

/// When a file waiting to settle is read at the latest.
fn settles_at(pending: &Unsettled) -> Instant {
    let limit = pending.first + SETTLE_LIMIT;
    if is_empty(pending.stamp) {
        return limit;
    }
    (pending.changed + SETTLE).min(limit)
}

#[derive(Debug, PartialEq)]
enum Verdict {
    /// Nothing to hand out.
    Same,
    /// Changed, but still changing or not yet seen to have stopped.
    Wait,
    /// Changed and quiet: read it.
    Read,
}

/// Decides what a look at `current` means for a file last handed out as
/// `handed`. A look made at or after the file's `settles_at` leaves it either
/// read or settling later than `now`, so a timer set for that moment cannot
/// fire again at once. The order of the checks keeps that so: the limit is
/// tested before a changed stamp restarts the quiet period. An empty or missing
/// file is not read when it has been quiet for `SETTLE`, only at the limit.
fn settle(
    handed: Stamp,
    current: Stamp,
    pending: Option<Unsettled>,
    now: Instant,
) -> (Verdict, Option<Unsettled>) {
    // A change that was undone, or a gap that closed on the same file.
    if current == handed {
        return (Verdict::Same, None);
    }
    let Some(pending) = pending else {
        let first = Unsettled {
            stamp: current,
            first: now,
            changed: now,
        };
        return (Verdict::Wait, Some(first));
    };
    if now.saturating_duration_since(pending.first) >= SETTLE_LIMIT {
        return (Verdict::Read, None);
    }
    if current != pending.stamp {
        let again = Unsettled {
            stamp: current,
            changed: now,
            ..pending
        };
        return (Verdict::Wait, Some(again));
    }
    if !is_empty(current) && now.saturating_duration_since(pending.changed) >= SETTLE {
        return (Verdict::Read, None);
    }
    (Verdict::Wait, Some(pending))
}

/// What the poller last handed out for a file, and the change it is waiting
/// to settle.
struct Seen {
    stamp: Stamp,
    unsettled: Option<Unsettled>,
}

/// Polling for the files a window depends on. It compares the modification
/// time and the size, and reads a changed file once it has stopped changing
/// (`settled`). The files an application follows are looked at on a
/// `Schedule`; OS change notifications are not used, because they need a
/// dependency or unsafe code.
#[derive(Default)]
pub(crate) struct Poller {
    seen: std::collections::HashMap<PathBuf, Seen>,
}

impl Poller {
    /// Records what was handed out for the file and whether that differs from
    /// the last time. It also drops a change that was waiting to settle.
    fn hand_out(&mut self, path: &Path, stamp: Stamp) -> bool {
        match self.seen.get_mut(path) {
            Some(seen) => {
                seen.unsettled = None;
                std::mem::replace(&mut seen.stamp, stamp) != stamp
            }
            None => {
                let seen = Seen {
                    stamp,
                    unsettled: None,
                };
                self.seen.insert(path.to_owned(), seen);
                true
            }
        }
    }

    /// Whether the file is new, gone or modified since the last call, without
    /// reading it.
    pub fn stamp_changed(&mut self, path: &Path) -> bool {
        let (stamp, _) = look(path);
        self.hand_out(path, stamp)
    }

    /// The file's content when it is new or changed since the last call, or
    /// the error that prevented reading it (reported once per change).
    pub fn changed(&mut self, path: &Path) -> Option<Result<Vec<u8>, String>> {
        let (stamp, error) = look(path);
        if !self.hand_out(path, stamp) {
            return None;
        }
        Some(read(path, error))
    }

    /// Like `changed`, but a file seen before is read only once it has stopped
    /// changing: its stamp has stayed the same for `SETTLE`, or it was first
    /// seen changed `SETTLE_LIMIT` ago. A file that is empty or gone is not
    /// handed out until `SETTLE_LIMIT` has passed since the change was first
    /// seen, and only if it is still so. A file seen for the first time is
    /// handed out at once.
    pub fn settled(&mut self, path: &Path, now: Instant) -> Option<Result<Vec<u8>, String>> {
        let (current, error) = look(path);
        let Some(seen) = self.seen.get_mut(path) else {
            self.hand_out(path, current);
            return Some(read(path, error));
        };
        let (verdict, pending) = settle(seen.stamp, current, seen.unsettled, now);
        seen.unsettled = pending;
        match verdict {
            Verdict::Same | Verdict::Wait => None,
            Verdict::Read => {
                seen.stamp = current;
                Some(read(path, error))
            }
        }
    }

    /// The moment the earliest of the followed files that is waiting to settle
    /// is read, if any is. Files that are not followed do not count, or one that
    /// was left waiting would keep the loop awake.
    pub fn settle_deadline<'a>(
        &self,
        followed: impl IntoIterator<Item = &'a Path>,
    ) -> Option<Instant> {
        if self.seen.values().all(|seen| seen.unsettled.is_none()) {
            return None;
        }
        followed
            .into_iter()
            .filter_map(|path| self.seen.get(path)?.unsettled.as_ref().map(settles_at))
            .min()
    }
}

/// When the files are looked at next. A look is timed from the last look, not
/// from the clock, so events arriving in between do not push it back.
pub(crate) struct Schedule {
    files: Instant,
    rest: Instant,
    /// The files are looked at often until then.
    active_until: Instant,
}

impl Schedule {
    pub fn new(now: Instant) -> Self {
        Self {
            files: now,
            rest: now,
            active_until: now + ACTIVE_FOR,
        }
    }

    /// Something happened to a followed file: look often for a while.
    pub fn activity(&mut self, now: Instant) {
        self.active_until = now + ACTIVE_FOR;
    }

    /// When the stylesheet and the watched files are looked at next, or
    /// sooner when one is due to be read.
    pub fn files_next(&self, now: Instant, settle: Option<Instant>) -> Instant {
        let interval = if now < self.active_until {
            FILE_POLL
        } else {
            SLOW_POLL
        };
        let next = self.files + interval;
        settle.map_or(next, |settle| settle.min(next))
    }

    pub fn files_due(&self, now: Instant, settle: Option<Instant>) -> bool {
        now >= self.files_next(now, settle)
    }

    pub fn looked_files(&mut self, now: Instant) {
        self.files = now;
    }

    /// When image files and the runner's stop file are looked at next.
    pub fn rest_next(&self) -> Instant {
        self.rest + SLOW_POLL
    }

    pub fn rest_due(&self, now: Instant) -> bool {
        now >= self.rest_next()
    }

    pub fn looked_rest(&mut self, now: Instant) {
        self.rest = now;
    }
}

/// What a window has to look at: the stylesheet and watched files (often),
/// and image files and the runner's stop file (rarely).
pub(crate) fn tiers(stylesheet: bool, watched: usize, images: usize, runner: bool) -> (bool, bool) {
    (stylesheet || watched > 0, images > 0 || runner)
}

/// Installs the sheet at `path` when it is new or changed on disk. Returns
/// whether a sheet was installed; parse errors keep the previous sheet.
pub(crate) fn install_stylesheet(
    path: Option<&Path>,
    poller: &mut Poller,
    context: &mut Context,
    now: Instant,
) -> Result<bool, String> {
    let Some(path) = path else {
        return Ok(false);
    };
    let Some(content) = poller.settled(path, now) else {
        return Ok(false);
    };
    let text =
        String::from_utf8(content?).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut sheet = StyleSheet::parse(&text)
        .map_err(|error| format!("{}:{}: {}", path.display(), error.line, error.message))?;
    // `url(...)` in a sheet is relative to the sheet, not to where the app started.
    if let Some(directory) = path.parent() {
        sheet.rebase(directory);
    }
    context.set_stylesheet(sheet);
    Ok(true)
}

/// What a window starts with: the sheet at `path`, or `embedded` when `path`
/// is not set or its file is missing. A path that `embedded` stands in for is
/// dropped, so that the missing file is not looked at for ever. Without
/// `embedded` this is `install_stylesheet`.
pub(crate) fn start_stylesheet(
    path: &mut Option<PathBuf>,
    embedded: Option<&str>,
    poller: &mut Poller,
    context: &mut Context,
    now: Instant,
) -> Result<bool, String> {
    if embedded.is_some() && path.as_deref().is_some_and(|path| !path.exists()) {
        *path = None;
    }
    match (path.as_deref(), embedded) {
        (None, Some(text)) => {
            let sheet = StyleSheet::parse(text)
                .map_err(|error| format!("stylesheet_text:{}: {}", error.line, error.message))?;
            context.set_stylesheet(sheet);
            Ok(true)
        }
        (path, _) => install_stylesheet(path, poller, context, now),
    }
}

/// One look at the stylesheet and the files the view asked to watch: what has
/// settled is read and handed to the context. Whatever it applies or fails to
/// apply keeps the look frequent for a while. Returns whether the window has
/// to redraw.
pub(crate) fn follow(
    stylesheet: Option<&Path>,
    poller: &mut Poller,
    schedule: &mut Schedule,
    context: &mut Context,
    now: Instant,
) -> bool {
    let mut failed = false;
    let sheet = match install_stylesheet(stylesheet, poller, context, now) {
        Ok(installed) => installed,
        Err(error) => {
            crate::report(format_args!("stylesheet not reloaded: {error}"));
            failed = true;
            false
        }
    };
    let loaded: Vec<_> = context
        .watched_paths()
        .iter()
        .filter_map(|path| {
            let content = if stylesheet == Some(path) {
                // A second look would find nothing new, so the file is read
                // again when the sheet was.
                (sheet || failed).then(|| read(path, look(path).1))?
            } else {
                poller.settled(path, now)?
            };
            Some((path.clone(), content))
        })
        .collect();
    let read = !loaded.is_empty();
    let mut changed = false;
    for (path, content) in loaded {
        if let Err(error) = &content {
            crate::report(format_args!("watched file not loaded: {error}"));
        }
        changed |= context.set_watched_file(&path, content);
    }
    if sheet || failed || read {
        schedule.activity(now);
    }
    sheet || changed
}

/// Reads at once the files the view asked for that were never read. A file
/// asked for late, as when the designer is opened, is likely about to be
/// edited: look often. Returns whether any was read.
pub(crate) fn load_fresh(
    poller: &mut Poller,
    schedule: &mut Schedule,
    context: &mut Context,
    now: Instant,
) -> bool {
    let fresh: Vec<_> = context
        .watched_paths()
        .iter()
        .filter(|path| !context.watched_known(path))
        .cloned()
        .collect();
    let mut loaded = false;
    for path in fresh {
        // The stylesheet may have recorded the file already. Its stamp is left
        // alone, so that a change to it is still seen.
        let content = (!poller.seen.contains_key(&path))
            .then(|| poller.changed(&path))
            .flatten()
            .unwrap_or_else(|| read(&path, look(&path).1));
        if let Err(error) = &content {
            crate::report(format_args!("watched file not loaded: {error}"));
        }
        context.set_watched_file(&path, content);
        loaded = true;
    }
    if loaded {
        schedule.activity(now);
    }
    loaded
}

#[cfg(test)]
mod tests;
