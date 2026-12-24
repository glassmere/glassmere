//! Unit tests for the parent module, kept in their own file so the module itself stays short.
#![expect(
    clippy::let_underscore_must_use,
    reason = "cleanup of a scratch directory that may not exist"
)]

use super::*;
use glassmere_core::{App, AppDriver, Effects, MonospaceMeasurer, Ui};
use glassmere_scene::Size;

#[test]
fn state_files_round_trip_with_and_without_window_geometry() {
    let window = SavedWindow {
        x: -1200,
        y: 40,
        width: 900.5,
        height: 650.0,
    };
    let state = "count 3\nname multi\nline\n";
    assert_eq!(
        parse(&format(Some(window), state)),
        Some((Some(window), state.to_owned()))
    );
    assert_eq!(parse(&format(None, "")), Some((None, String::new())));
    // A state text may itself contain the keywords.
    assert_eq!(
        parse(&format(None, "state\nwindow 1 2 3 4\n")).unwrap().1,
        "state\nwindow 1 2 3 4\n"
    );
    assert_eq!(parse("something else\nstate\nx"), None);
    assert_eq!(parse("glassmere-hot v1\nwindow 0 0 0 0\n"), None);
}

#[test]
fn a_window_line_without_a_usable_geometry_gives_none_and_keeps_the_state() {
    let state = |window: &str| parse(&format!("{HEADER}\n{window}state\nx\ny\n"));
    let kept = Some((None, "x\ny\n".to_owned()));
    for window in [
        // A window that has no size is not one to put back.
        "window 1 2 0 4\n",
        "window 1 2 3 0\n",
        "window 1 2 -3 4\n",
        "window 1 2 3 NaN\n",
        // Not four numbers.
        "window 1 2 3\n",
        "window 1 2 3 4 5\n",
        "window a b c d\n",
        "window\n",
        "unknown 1 2 3 4\n",
    ] {
        assert_eq!(state(window), kept, "{window:?}");
    }
    // The geometry is the last good window line, and a bad one after it
    // takes nothing away.
    let window = Some(SavedWindow {
        x: 1,
        y: 2,
        width: 3.0,
        height: 4.0,
    });
    assert_eq!(
        state("window 1 2 3 4\nwindow 1 2 0 4\n"),
        Some((window, "x\ny\n".to_owned()))
    );
}

#[test]
fn a_state_file_with_windows_line_ends_is_read_whole() {
    let window = Some(SavedWindow {
        x: 5,
        y: 6,
        width: 700.0,
        height: 500.0,
    });
    let text = format(window, "count 3\nname\n").replace('\n', "\r\n");
    // The state is the text after its keyword's line, as it was written.
    assert_eq!(
        parse(&text),
        Some((window, "count 3\r\nname\r\n".to_owned()))
    );
}

#[test]
fn a_saved_state_is_read_back_whole_and_leaves_no_temporary_file() {
    let directory = scratch("save");
    let path = directory.join("state");
    let window = SavedWindow {
        x: 3,
        y: 4,
        width: 500.0,
        height: 400.0,
    };
    save_to(
        &path,
        Some(window),
        "count 3
",
    )
    .unwrap();
    save_to(
        &path, None, "count 4
",
    )
    .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        parse(&text),
        Some((
            None,
            "count 4
"
            .to_owned()
        ))
    );
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn the_poller_reports_new_changed_and_missing_files_once() {
    let directory = std::env::temp_dir().join(format!("glassmere-poller-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("asset.txt");
    let mut poller = Poller::default();
    assert!(matches!(poller.changed(&path), Some(Err(_))));
    assert!(poller.changed(&path).is_none());
    std::fs::write(&path, "one").unwrap();
    assert_eq!(poller.changed(&path), Some(Ok(b"one".to_vec())));
    assert!(poller.changed(&path).is_none());
    // Modification times can be coarse: make the change visible.
    let later = SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::write(&path, "two").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(later)
        .unwrap();
    assert_eq!(poller.changed(&path), Some(Ok(b"two".to_vec())));
    std::fs::remove_dir_all(&directory).unwrap();
    assert!(matches!(poller.changed(&path), Some(Err(_))));
}

fn scratch(name: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("glassmere-poller-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Writes the file and gives it a modification time of whole seconds, so
/// that two writes differ in time or agree in it as a test needs.
fn put(path: &Path, text: &str, seconds: u64) {
    std::fs::write(path, text).unwrap();
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + seconds))
        .unwrap();
}

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

fn content(text: &str) -> Option<Result<Vec<u8>, String>> {
    Some(Ok(text.as_bytes().to_vec()))
}

#[test]
fn a_changed_file_is_read_only_after_it_has_stopped_changing() {
    let directory = scratch("settles");
    let path = directory.join("sheet.style");
    let t0 = Instant::now();
    let at = |milliseconds| t0 + ms(milliseconds);
    let mut poller = Poller::default();
    put(&path, "a", 0);
    assert_eq!(poller.settled(&path, at(0)), content("a"));
    assert_eq!(poller.settled(&path, at(100)), None);
    assert_eq!(poller.settle_deadline([path.as_path()]), None);
    put(&path, "ab", 1);
    assert_eq!(poller.settled(&path, at(200)), None);
    assert_eq!(
        poller.settle_deadline([path.as_path()]),
        Some(at(200) + SETTLE)
    );
    assert_eq!(poller.settled(&path, at(200) + SETTLE - ms(1)), None);
    assert_eq!(poller.settled(&path, at(200) + SETTLE), content("ab"));
    assert_eq!(poller.settled(&path, at(300) + SETTLE), None);
    assert_eq!(poller.settle_deadline([path.as_path()]), None);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_file_replaced_through_a_gap_is_not_reported_missing() {
    let directory = scratch("gap");
    let path = directory.join("sheet.style");
    let t0 = Instant::now();
    let at = |milliseconds| t0 + ms(milliseconds);

    let mut poller = Poller::default();
    put(&path, "old", 1);
    assert_eq!(poller.settled(&path, at(0)), content("old"));
    std::fs::remove_file(&path).unwrap();
    assert_eq!(poller.settled(&path, at(100)), None);
    put(&path, "new!", 2);
    assert_eq!(poller.settled(&path, at(120)), None);
    assert_eq!(poller.settled(&path, at(120) + SETTLE - ms(1)), None);
    assert_eq!(poller.settled(&path, at(120) + SETTLE), content("new!"));

    // A file that stays away is reported once, after it has stayed away.
    let mut poller = Poller::default();
    put(&path, "old", 1);
    assert_eq!(poller.settled(&path, at(0)), content("old"));
    std::fs::remove_file(&path).unwrap();
    assert_eq!(poller.settled(&path, at(100)), None);
    assert_eq!(poller.settled(&path, at(100) + SETTLE), None);
    assert_eq!(poller.settled(&path, at(100) + SETTLE_LIMIT - ms(1)), None);
    let Some(Err(message)) = poller.settled(&path, at(100) + SETTLE_LIMIT) else {
        panic!("a file that stayed away was not reported");
    };
    assert!(message.starts_with(&format!("{}: ", path.display())));
    assert_eq!(
        poller.settled(&path, at(100) + SETTLE_LIMIT + ms(1000)),
        None
    );
    put(&path, "back", 3);
    assert_eq!(poller.settled(&path, at(2000)), None);
    assert_eq!(poller.settled(&path, at(2000) + SETTLE), content("back"));
    std::fs::remove_dir_all(&directory).unwrap();
}

/// Looks every 10 ms from 0 to `until`, after `act` has changed the file
/// at the time it is given. Returns the times at which something was handed
/// out, with what.
fn look_every_10_ms(
    poller: &mut Poller,
    path: &Path,
    t0: Instant,
    until: u64,
    mut act: impl FnMut(u64),
) -> Vec<(u64, Result<Vec<u8>, String>)> {
    let mut handed = Vec::new();
    for milliseconds in (10..=until).step_by(10) {
        act(milliseconds);
        if let Some(read) = poller.settled(path, t0 + ms(milliseconds)) {
            handed.push((milliseconds, read));
        }
    }
    handed
}

#[test]
fn a_file_left_empty_while_it_is_written_is_never_handed_out_empty() {
    // A gap shorter than `SETTLE` as well as longer ones.
    for gap in [20, 60, 150, 300] {
        let directory = scratch(&format!("slow-truncate-{gap}"));
        let path = directory.join("sheet.style");
        let t0 = Instant::now();
        let mut poller = Poller::default();
        put(&path, "long text", 5);
        assert_eq!(poller.settled(&path, t0), content("long text"));
        let handed = look_every_10_ms(&mut poller, &path, t0, 1000, |milliseconds| {
            if milliseconds == 10 {
                put(&path, "", 5);
            } else if milliseconds == 10 + gap {
                put(&path, "final", 5);
            }
        });
        // The content was first seen at 10 + gap and held for SETTLE.
        let at = 10 + gap + SETTLE.as_millis() as u64;
        assert_eq!(handed, [(at, Ok(b"final".to_vec()))], "gap {gap}");
        std::fs::remove_dir_all(&directory).unwrap();
    }
}

#[test]
fn a_file_removed_while_it_is_written_is_never_reported_missing() {
    let directory = scratch("slow-remove");
    let path = directory.join("sheet.style");
    let t0 = Instant::now();
    let mut poller = Poller::default();
    put(&path, "old", 1);
    assert_eq!(poller.settled(&path, t0), content("old"));
    let handed = look_every_10_ms(&mut poller, &path, t0, 1000, |milliseconds| {
        if milliseconds == 10 {
            std::fs::remove_file(&path).unwrap();
        } else if milliseconds == 160 {
            put(&path, "new!", 2);
        }
    });
    assert_eq!(handed, [(200, Ok(b"new!".to_vec()))]);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_file_that_stays_empty_is_handed_out_at_the_limit() {
    let directory = scratch("stays-empty");
    let path = directory.join("sheet.style");
    let t0 = Instant::now();
    let mut poller = Poller::default();
    put(&path, "long text", 5);
    assert_eq!(poller.settled(&path, t0), content("long text"));
    let handed = look_every_10_ms(&mut poller, &path, t0, 2000, |milliseconds| {
        if milliseconds == 10 {
            put(&path, "", 5);
        }
    });
    let limit = 10 + SETTLE_LIMIT.as_millis() as u64;
    assert_eq!(handed, [(limit, Ok(Vec::new()))]);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_file_that_stays_missing_is_reported_once_at_the_limit() {
    let directory = scratch("stays-missing");
    let path = directory.join("sheet.style");
    let t0 = Instant::now();
    let mut poller = Poller::default();
    put(&path, "old", 1);
    assert_eq!(poller.settled(&path, t0), content("old"));
    let handed = look_every_10_ms(&mut poller, &path, t0, 2000, |milliseconds| {
        if milliseconds == 10 {
            std::fs::remove_file(&path).unwrap();
        }
    });
    let limit = 10 + SETTLE_LIMIT.as_millis() as u64;
    assert_eq!(handed.len(), 1);
    assert_eq!(handed[0].0, limit);
    assert!(handed[0].1.is_err());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_file_that_is_empty_or_missing_when_first_followed_is_handed_out_at_once() {
    let directory = scratch("first-empty");
    let path = directory.join("sheet.style");
    let t0 = Instant::now();
    let mut poller = Poller::default();
    assert!(matches!(poller.settled(&path, t0), Some(Err(_))));
    let mut poller = Poller::default();
    put(&path, "", 1);
    assert_eq!(poller.settled(&path, t0), content(""));
    assert_eq!(poller.settle_deadline([path.as_path()]), None);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_pending_empty_file_is_due_at_the_limit_and_the_loop_does_not_spin() {
    let directory = scratch("empty-replay");
    let path = directory.join("sheet.style");
    let opened = Instant::now();
    put(&path, "old", 1);
    let mut replay = Replay::new(&path, opened, opened);
    put(&path, "", 1);
    let mut read = None;
    for _ in 0..20 {
        read = replay.look();
        if read.is_some() {
            break;
        }
    }
    // First seen at the first look, 100 ms in; read at the look that
    // falls on the limit.
    assert_eq!(read, content(""));
    assert_eq!(replay.now - opened, FILE_POLL + SETTLE_LIMIT);
    assert_eq!(replay.looks, 6);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_file_that_never_stops_changing_is_read_at_the_limit() {
    let directory = scratch("limit");
    let path = directory.join("log.txt");
    let t0 = Instant::now();
    let at = |milliseconds| t0 + ms(milliseconds);
    let mut poller = Poller::default();
    put(&path, "x", 0);
    assert!(poller.settled(&path, at(0)).is_some());
    // The change is first seen at 30 ms and never stays still for 40 ms.
    for k in 1..=17u64 {
        put(&path, &"x".repeat(k as usize + 1), k);
        assert_eq!(poller.settled(&path, at(30 * k)), None, "look {k}");
    }
    // The limit, not the quiet period, is when it is read next.
    assert_eq!(
        poller.settle_deadline([path.as_path()]),
        Some(at(30) + SETTLE_LIMIT)
    );
    put(&path, &"x".repeat(19), 18);
    assert!(matches!(poller.settled(&path, at(540)), Some(Ok(_))));
    // The next change starts a new wait.
    put(&path, &"x".repeat(20), 19);
    assert_eq!(poller.settled(&path, at(570)), None);
    assert_eq!(
        poller.settle_deadline([path.as_path()]),
        Some(at(570) + SETTLE)
    );
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_change_that_keeps_the_modification_time_but_not_the_size_is_seen() {
    let directory = scratch("size");
    let path = directory.join("asset.txt");
    let mut poller = Poller::default();
    put(&path, "one", 7);
    assert_eq!(poller.changed(&path), content("one"));
    put(&path, "three", 7);
    assert_eq!(poller.changed(&path), content("three"));
    assert_eq!(poller.changed(&path), None);

    let mut poller = Poller::default();
    put(&path, "one", 7);
    assert!(poller.stamp_changed(&path));
    put(&path, "twelve", 7);
    assert!(poller.stamp_changed(&path));
    assert!(!poller.stamp_changed(&path));
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn changed_is_immediate_and_clears_a_pending_change() {
    let directory = scratch("immediate");
    let path = directory.join("sheet.style");
    let other = directory.join("other.style");
    let t0 = Instant::now();
    let at = |milliseconds| t0 + ms(milliseconds);
    let mut poller = Poller::default();
    put(&path, "old", 1);
    assert_eq!(poller.settled(&path, at(0)), content("old"));
    put(&path, "new", 2);
    assert_eq!(poller.settled(&path, at(100)), None);
    assert!(poller.settle_deadline([path.as_path()]).is_some());
    // A file seen for the first time does not wait for one that does.
    put(&other, "first", 1);
    assert_eq!(poller.settled(&other, at(100)), content("first"));
    assert_eq!(poller.changed(&path), content("new"));
    assert_eq!(poller.settle_deadline([path.as_path()]), None);
    assert_eq!(poller.settled(&path, at(100) + ms(1000)), None);
    std::fs::remove_dir_all(&directory).unwrap();
}

fn stamp(seconds: u64, len: u64) -> Stamp {
    Some((SystemTime::UNIX_EPOCH + Duration::from_secs(seconds), len))
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table of rows that share their fixtures"
)]
fn settle_decides_by_stamp_and_time() {
    let t0 = Instant::now();
    let at = |milliseconds| t0 + ms(milliseconds);
    let (s1, s2, s3) = (stamp(1, 10), stamp(2, 10), stamp(3, 10));
    let waiting = Unsettled {
        stamp: s2,
        first: at(100),
        changed: at(100),
    };
    let empty = stamp(4, 0);
    let gone = Unsettled {
        stamp: None,
        first: at(0),
        changed: at(0),
    };
    let emptied = Unsettled {
        stamp: empty,
        first: at(0),
        changed: at(0),
    };
    let waiting_at = |milliseconds| Unsettled {
        stamp: s2,
        first: at(milliseconds),
        changed: at(milliseconds),
    };
    let table = [
        // Nothing differs from what was handed out, waiting or not.
        (s1, s1, None, at(0), Verdict::Same, None),
        (s1, s1, Some(waiting), at(5), Verdict::Same, None),
        // A first change starts the wait.
        (s1, s2, None, at(100), Verdict::Wait, Some(waiting)),
        // Unchanged for less than SETTLE, and for SETTLE.
        (
            s1,
            s2,
            Some(waiting),
            at(100) + SETTLE - ms(1),
            Verdict::Wait,
            Some(waiting),
        ),
        (s1, s2, Some(waiting), at(100) + SETTLE, Verdict::Read, None),
        // A different stamp restarts the quiet period, not the limit.
        (
            s1,
            s3,
            Some(waiting),
            at(120),
            Verdict::Wait,
            Some(Unsettled {
                stamp: s3,
                first: at(100),
                changed: at(120),
            }),
        ),
        // The limit wins over a different stamp.
        (
            s1,
            s3,
            Some(waiting),
            at(100) + SETTLE_LIMIT,
            Verdict::Read,
            None,
        ),
        (
            s1,
            s3,
            Some(waiting),
            at(100) + SETTLE_LIMIT - ms(1),
            Verdict::Wait,
            Some(Unsettled {
                stamp: s3,
                first: at(100),
                changed: at(100) + SETTLE_LIMIT - ms(1),
            }),
        ),
        // A change that was undone.
        (s1, s1, Some(waiting), at(120), Verdict::Same, None),
        // A file that is gone is read, as an error, once it has stayed gone.
        (
            s1,
            None,
            None,
            at(0),
            Verdict::Wait,
            Some(Unsettled {
                stamp: None,
                first: at(0),
                changed: at(0),
            }),
        ),
        (
            s1,
            None,
            Some(gone),
            at(0) + SETTLE,
            Verdict::Wait,
            Some(gone),
        ),
        (
            s1,
            None,
            Some(gone),
            at(0) + SETTLE_LIMIT - ms(1),
            Verdict::Wait,
            Some(gone),
        ),
        (
            s1,
            None,
            Some(gone),
            at(0) + SETTLE_LIMIT,
            Verdict::Read,
            None,
        ),
        // A file left empty waits the same way, and a change from missing
        // to empty restarts only the quiet period.
        (s1, empty, None, at(0), Verdict::Wait, Some(emptied)),
        (
            s1,
            empty,
            Some(emptied),
            at(0) + SETTLE,
            Verdict::Wait,
            Some(emptied),
        ),
        (
            s1,
            empty,
            Some(emptied),
            at(0) + SETTLE_LIMIT - ms(1),
            Verdict::Wait,
            Some(emptied),
        ),
        (
            s1,
            empty,
            Some(emptied),
            at(0) + SETTLE_LIMIT,
            Verdict::Read,
            None,
        ),
        (
            s1,
            empty,
            Some(gone),
            at(200),
            Verdict::Wait,
            Some(Unsettled {
                stamp: empty,
                first: at(0),
                changed: at(200),
            }),
        ),
        // Content arriving after the file was empty settles after SETTLE
        // from when it was first seen, but not later than the limit.
        (
            s1,
            s2,
            Some(emptied),
            at(120),
            Verdict::Wait,
            Some(Unsettled {
                stamp: s2,
                first: at(0),
                changed: at(120),
            }),
        ),
        (
            s1,
            s2,
            Some(Unsettled {
                stamp: s2,
                first: at(0),
                changed: at(120),
            }),
            at(120) + SETTLE,
            Verdict::Read,
            None,
        ),
        (
            s1,
            s2,
            Some(emptied),
            at(SETTLE_LIMIT.as_millis() as u64),
            Verdict::Read,
            None,
        ),
        // What was handed out was itself empty: a change to content settles
        // as usual, a change to another empty stamp waits.
        (empty, s2, None, at(0), Verdict::Wait, Some(waiting_at(0))),
        (empty, empty, None, at(0), Verdict::Same, None),
        (empty, None, None, at(0), Verdict::Wait, Some(gone)),
    ];
    for (index, (handed, current, pending, now, verdict, next)) in table.into_iter().enumerate() {
        assert_eq!(
            settle(handed, current, pending, now),
            (verdict, next),
            "row {index}"
        );
    }
}

#[test]
fn the_schedule_looks_often_after_a_change_and_rarely_when_quiet() {
    let t0 = Instant::now();
    let mut schedule = Schedule::new(t0);
    assert_eq!(schedule.files_next(t0 + ms(10), None), t0 + FILE_POLL);
    // Still active at the call, which is what decides the interval.
    let late = t0 + ms(119_950);
    schedule.looked_files(late);
    assert_eq!(schedule.files_next(late, None), late + FILE_POLL);
    let quiet = t0 + Duration::from_secs(121);
    assert_eq!(schedule.files_next(quiet, None), late + SLOW_POLL);
    let change = t0 + Duration::from_secs(200);
    schedule.activity(change);
    assert_eq!(schedule.files_next(change, None), late + FILE_POLL);
    // A file due to be read earlier than the interval wins; a later one does not.
    assert_eq!(
        schedule.files_next(change, Some(late + ms(30))),
        late + ms(30)
    );
    assert_eq!(
        schedule.files_next(change, Some(late + ms(300))),
        late + FILE_POLL
    );
}

#[test]
fn the_next_look_does_not_slide_with_the_clock() {
    let t0 = Instant::now();
    let mut schedule = Schedule::new(t0);
    assert_eq!(
        schedule.files_next(t0 + ms(10), None),
        schedule.files_next(t0 + ms(90), None)
    );
    for settle in [None, Some(t0 + ms(30)), Some(t0 + ms(500))] {
        let next = schedule.files_next(t0 + ms(10), settle);
        assert!(schedule.files_due(next, settle));
        assert!(!schedule.files_due(next - Duration::from_nanos(1), settle));
    }
    // Only a look moves the next one, and it moves it into the future.
    let now = t0 + ms(300);
    schedule.looked_files(now);
    assert!(schedule.files_next(now, None) > now);
    assert!(!schedule.files_due(now, None));
    // The same for the slow tier, which does not depend on activity.
    assert_eq!(schedule.rest_next(), t0 + SLOW_POLL);
    schedule.activity(t0 + ms(400));
    assert_eq!(schedule.rest_next(), t0 + SLOW_POLL);
    assert!(schedule.rest_due(schedule.rest_next()));
    assert!(!schedule.rest_due(schedule.rest_next() - Duration::from_nanos(1)));
    schedule.looked_rest(now);
    assert_eq!(schedule.rest_next(), now + SLOW_POLL);
}

#[test]
fn a_pending_file_only_counts_while_it_is_followed() {
    let directory = scratch("followed");
    let path = directory.join("sheet.style");
    let other = directory.join("other.style");
    let t0 = Instant::now();
    let mut poller = Poller::default();
    put(&path, "old", 1);
    assert!(poller.settled(&path, t0).is_some());
    put(&path, "new", 2);
    assert_eq!(poller.settled(&path, t0 + ms(100)), None);
    assert_eq!(poller.settle_deadline([]), None);
    assert_eq!(poller.settle_deadline([other.as_path()]), None);
    assert_eq!(
        poller.settle_deadline([other.as_path(), path.as_path()]),
        Some(t0 + ms(100) + SETTLE)
    );
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn the_earliest_pending_file_sets_the_deadline() {
    let directory = scratch("earliest");
    let sooner = directory.join("sooner.style");
    let later = directory.join("later.style");
    let t0 = Instant::now();
    let steady = directory.join("steady.style");
    let mut poller = Poller::default();
    put(&steady, "old", 1);
    assert!(poller.settled(&steady, t0).is_some());
    for path in [&sooner, &later] {
        put(path, "old", 1);
        assert!(poller.settled(path, t0).is_some());
        put(path, "new", 2);
    }
    assert_eq!(poller.settled(&sooner, t0 + ms(100)), None);
    assert_eq!(poller.settled(&later, t0 + ms(120)), None);
    let first = Some(t0 + ms(100) + SETTLE);
    assert_eq!(
        poller.settle_deadline([sooner.as_path(), later.as_path()]),
        first
    );
    assert_eq!(
        poller.settle_deadline([later.as_path(), sooner.as_path()]),
        first
    );
    assert_eq!(
        poller.settle_deadline([later.as_path()]),
        Some(t0 + ms(120) + SETTLE)
    );
    // A file that was read and waits for nothing does not hide the others.
    assert_eq!(
        poller.settle_deadline([steady.as_path(), sooner.as_path(), later.as_path()]),
        first
    );
    assert_eq!(
        poller.settle_deadline([steady.as_path(), later.as_path()]),
        Some(t0 + ms(120) + SETTLE)
    );
    assert_eq!(poller.settle_deadline([steady.as_path()]), None);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn only_what_there_is_to_follow_is_scheduled() {
    assert_eq!(tiers(false, 0, 0, false), (false, false));
    assert_eq!(tiers(true, 0, 0, false), (true, false));
    assert_eq!(tiers(false, 1, 0, false), (true, false));
    assert_eq!(tiers(false, 2, 0, false), (true, false));
    assert_eq!(tiers(false, 0, 1, false), (false, true));
    assert_eq!(tiers(false, 0, 3, false), (false, true));
    assert_eq!(tiers(false, 0, 0, true), (false, true));
    assert_eq!(tiers(true, 1, 1, true), (true, true));
}

#[test]
fn the_intervals_are_the_ones_the_documentation_states() {
    assert_eq!(FILE_POLL, ms(100));
    assert_eq!(SLOW_POLL, ms(500));
    assert_eq!(SETTLE, ms(40));
    assert_eq!(SETTLE_LIMIT, ms(500));
    assert_eq!(ACTIVE_FOR, Duration::from_secs(120));
    // The pages that quote them, worded as they are: a number changed in
    // only one place fails here.
    let (fast, slow) = (FILE_POLL.as_millis(), SLOW_POLL.as_millis());
    let (settle, limit) = (SETTLE.as_millis(), SETTLE_LIMIT.as_millis());
    let two_minutes = "for two minutes after the window opens";
    for (page, text, quoted) in [
        (
            "limitations",
            include_str!("../../../../docs/limitations.md"),
            [
                format!(
                    "every {fast} ms {two_minutes} or one of them changes, and every {slow} ms after that"
                ),
                format!("stopped changing for {settle} ms"),
                format!("only {limit} ms after the change was first seen"),
            ],
        ),
        (
            "platform",
            include_str!("../../../../docs/platform.md"),
            [
                format!(
                    "every {fast} ms {two_minutes} or one of them changes, and every {slow} ms after that"
                ),
                format!("stopped changing for {settle} ms"),
                format!("only {limit} ms after the change was first seen"),
            ],
        ),
        (
            "styling",
            include_str!("../../../../docs/styling.md"),
            [
                format!(
                    "every {fast} ms {two_minutes} and after each time a sheet is installed or fails to load, and every {slow} ms otherwise"
                ),
                format!("stayed the same for {settle} ms"),
                format!("read {limit} ms after the change was first seen"),
            ],
        ),
    ] {
        for sentence in quoted {
            assert!(
                text.contains(&sentence),
                "{page}.md does not say {sentence:?}"
            );
        }
    }
}

#[test]
fn the_runner_may_stop_a_process_that_has_either_path() {
    assert!(!may_stop(None, None));
    assert!(may_stop(Some("state".into()), None));
    assert!(may_stop(None, Some("stop".into())));
    assert!(may_stop(Some("state".into()), Some("stop".into())));
}

/// A context whose last declaration asked for these files.
fn asking_for(paths: &[PathBuf]) -> Context {
    struct Asks(Vec<PathBuf>);
    impl App for Asks {
        type Message = ();
        fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}
        fn view(&self, ui: &mut Ui<'_, ()>) {
            for path in &self.0 {
                ui.watched_text(path);
            }
        }
    }
    let mut context = Context::new();
    AppDriver::new(|| true).frame(
        &mut Asks(paths.to_vec()),
        &mut context,
        Size::new(100.0, 100.0),
        &mut MonospaceMeasurer,
    );
    assert_eq!(context.watched_paths(), paths);
    context
}

#[test]
fn a_file_asked_for_late_is_read_at_once_and_looked_at_often() {
    let directory = scratch("late");
    let path = directory.join("data.txt");
    let t0 = Instant::now();
    let late = t0 + Duration::from_secs(300);
    let mut poller = Poller::default();
    let mut schedule = Schedule::new(t0);
    put(&path, "one", 1);
    let mut context = asking_for(std::slice::from_ref(&path));
    assert_eq!(schedule.files_next(late, None), t0 + SLOW_POLL);
    assert!(load_fresh(&mut poller, &mut schedule, &mut context, late));
    // The context has the content: delivering it again changes nothing.
    assert!(context.watched_known(&path));
    assert!(!context.set_watched_file(&path, Ok(b"one".to_vec())));
    assert_eq!(schedule.files_next(late, None), t0 + FILE_POLL);
    // Nothing is asked for the first time now, so nothing is activity.
    let quiet = late + Duration::from_secs(300);
    assert!(!load_fresh(&mut poller, &mut schedule, &mut context, quiet));
    assert_eq!(schedule.files_next(quiet, None), t0 + SLOW_POLL);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_watched_file_that_is_read_keeps_the_look_frequent() {
    let directory = scratch("watched");
    let path = directory.join("data.txt");
    let t0 = Instant::now();
    let mut poller = Poller::default();
    let mut schedule = Schedule::new(t0);
    put(&path, "one", 1);
    let mut context = asking_for(std::slice::from_ref(&path));
    assert!(load_fresh(&mut poller, &mut schedule, &mut context, t0));
    let quiet = t0 + Duration::from_secs(300);
    assert!(!follow(
        None,
        &mut poller,
        &mut schedule,
        &mut context,
        quiet
    ));
    assert_eq!(schedule.files_next(quiet, None), t0 + SLOW_POLL);

    // A change that is still settling is not activity yet; once read it is.
    put(&path, "two", 2);
    let seen = quiet + Duration::from_secs(1);
    assert!(!follow(
        None,
        &mut poller,
        &mut schedule,
        &mut context,
        seen
    ));
    assert_eq!(schedule.files_next(seen, None), t0 + SLOW_POLL);
    let read = seen + SETTLE;
    assert!(follow(None, &mut poller, &mut schedule, &mut context, read));
    assert_eq!(schedule.files_next(read, None), t0 + FILE_POLL);

    // A file that was written but kept its content changes nothing for the
    // window, and still shows that the file is being worked on.
    let quiet = read + Duration::from_secs(300);
    put(&path, "two", 3);
    assert!(!follow(
        None,
        &mut poller,
        &mut schedule,
        &mut context,
        quiet
    ));
    assert_eq!(schedule.files_next(quiet, None), t0 + SLOW_POLL);
    let read = quiet + SETTLE;
    assert!(!follow(
        None,
        &mut poller,
        &mut schedule,
        &mut context,
        read
    ));
    assert_eq!(schedule.files_next(read, None), t0 + FILE_POLL);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_stylesheet_that_is_installed_or_rejected_keeps_the_look_frequent() {
    let directory = scratch("sheet");
    let path = directory.join("app.style");
    let t0 = Instant::now();
    let mut poller = Poller::default();
    let mut schedule = Schedule::new(t0);
    let mut context = Context::new();
    put(&path, "class a { background: #112233 }", 1);
    let sheet = Some(path.as_path());
    let quiet = t0 + Duration::from_secs(300);
    assert!(follow(
        sheet,
        &mut poller,
        &mut schedule,
        &mut context,
        quiet
    ));
    assert!(context.stylesheet().class("a").is_some());
    assert_eq!(schedule.files_next(quiet, None), t0 + FILE_POLL);

    // A sheet that does not parse is reported and the last one stays.
    let quiet = quiet + Duration::from_secs(300);
    put(&path, "theme purple", 2);
    assert!(!follow(
        sheet,
        &mut poller,
        &mut schedule,
        &mut context,
        quiet
    ));
    assert_eq!(schedule.files_next(quiet, None), t0 + SLOW_POLL);
    let rejected = quiet + SETTLE;
    assert!(!follow(
        sheet,
        &mut poller,
        &mut schedule,
        &mut context,
        rejected
    ));
    assert!(context.stylesheet().class("a").is_some());
    assert_eq!(schedule.files_next(rejected, None), t0 + FILE_POLL);
    std::fs::remove_dir_all(&directory).unwrap();
}

const EMBEDDED: &str = "class a { background: #112233 }";

/// What a window does at start with the options' path and embedded sheet.
fn start(
    path: &mut Option<PathBuf>,
    embedded: Option<&str>,
    context: &mut Context,
) -> Result<bool, String> {
    start_stylesheet(
        path,
        embedded,
        &mut Poller::default(),
        context,
        Instant::now(),
    )
}

#[test]
fn the_embedded_sheet_is_installed_when_there_is_no_path() {
    let mut context = Context::new();
    assert_eq!(start(&mut None, Some(EMBEDDED), &mut context), Ok(true));
    assert!(context.stylesheet().class("a").is_some());
    assert_eq!(start(&mut None, None, &mut Context::new()), Ok(false));
}

#[test]
fn the_embedded_sheet_stands_in_for_a_missing_file_that_is_then_not_followed() {
    let directory = scratch("embedded-missing");
    let missing = directory.join("gone.style");
    let mut path = Some(missing.clone());
    let mut context = Context::new();
    assert_eq!(start(&mut path, Some(EMBEDDED), &mut context), Ok(true));
    assert!(context.stylesheet().class("a").is_some());
    assert_eq!(path, None);

    // Without an embedded sheet a missing file is an error, as it was.
    let mut path = Some(missing);
    assert!(start(&mut path, None, &mut Context::new()).is_err());
    assert!(path.is_some());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn the_file_wins_over_the_embedded_sheet_and_stays_followed() {
    let directory = scratch("embedded-file");
    let file = directory.join("app.style");
    put(&file, "class b { background: #445566 }", 1);
    let mut path = Some(file.clone());
    let mut context = Context::new();
    assert_eq!(start(&mut path, Some(EMBEDDED), &mut context), Ok(true));
    assert!(context.stylesheet().class("b").is_some());
    assert!(context.stylesheet().class("a").is_none());
    assert_eq!(path, Some(file));
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_mistake_in_the_embedded_sheet_is_reported_as_one_in_a_file_is() {
    let mut context = Context::new();
    let error = start(&mut None, Some("theme purple"), &mut context).unwrap_err();
    assert!(error.starts_with("stylesheet_text:1:"), "{error}");
}

/// The host's loop on a fake clock for one followed file: the loop wakes
/// at `files_next`, `files_due` lets it look, and the look reads what the
/// poller says is settled.
struct Replay {
    path: PathBuf,
    poller: Poller,
    schedule: Schedule,
    now: Instant,
    looks: u32,
}

impl Replay {
    /// The window opened at `opened` and first looked at the file at `start`.
    fn new(path: &Path, opened: Instant, start: Instant) -> Self {
        let mut replay = Self {
            path: path.to_owned(),
            poller: Poller::default(),
            schedule: Schedule::new(opened),
            now: start,
            looks: 0,
        };
        replay.schedule.looked_files(start);
        assert!(replay.poller.settled(path, start).is_some());
        replay
    }

    fn next_look(&self) -> Instant {
        let settle = self.poller.settle_deadline([self.path.as_path()]);
        self.schedule.files_next(self.now, settle)
    }

    /// Waits for the next look and makes it.
    fn look(&mut self) -> Option<Result<Vec<u8>, String>> {
        let next = self.next_look();
        assert!(next > self.now, "the loop would wake at once again");
        self.now = next;
        let settle = self.poller.settle_deadline([self.path.as_path()]);
        assert!(self.schedule.files_due(self.now, settle));
        self.schedule.looked_files(self.now);
        self.looks += 1;
        let read = self.poller.settled(&self.path, self.now);
        if read.is_some() {
            self.schedule.activity(self.now);
        }
        read
    }
}

/// How long a change made right after a look waits to be read.
fn wait_for_a_change(name: &str, quiet: bool) -> Duration {
    let directory = scratch(name);
    let path = directory.join("sheet.style");
    let opened = Instant::now();
    let start = if quiet {
        opened + ACTIVE_FOR + ms(1)
    } else {
        opened
    };
    put(&path, "old", 1);
    let mut replay = Replay::new(&path, opened, start);
    put(&path, "new", 2);
    let mut read = None;
    for _ in 0..10 {
        read = replay.look();
        if read.is_some() {
            break;
        }
    }
    assert_eq!(read, content("new"));
    std::fs::remove_dir_all(&directory).unwrap();
    replay.now - start
}

#[test]
fn a_change_is_read_within_the_time_the_documentation_states() {
    // docs/limitations.md and the changelog: about a tenth of a second
    // while active, and 540 ms for the first change after two quiet minutes.
    assert_eq!(wait_for_a_change("wait-active", false), ms(140));
    assert_eq!(wait_for_a_change("wait-quiet", true), ms(540));
}

#[test]
fn a_file_that_keeps_changing_is_looked_at_at_most_every_settle_period() {
    let directory = scratch("busy");
    let path = directory.join("log.txt");
    let t0 = Instant::now();
    put(&path, "x", 0);
    let mut replay = Replay::new(&path, t0, t0);
    let end = t0 + Duration::from_secs(10);
    let (mut written, mut write_at) = (0, t0 + ms(30));
    while replay.now < end {
        if write_at < replay.next_look() {
            written += 1;
            put(&path, &"x".repeat(written + 1), written as u64);
            write_at += ms(30);
        } else {
            replay.look();
        }
    }
    // The changelog says up to about twenty-five looks a second.
    assert!(
        (200..=250).contains(&replay.looks),
        "{} looks",
        replay.looks
    );
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn an_empty_or_missing_file_is_due_at_the_limit_not_after_the_quiet_period() {
    let t0 = Instant::now();
    let pending = |stamp, first, changed| Unsettled {
        stamp,
        first: t0 + ms(first),
        changed: t0 + ms(changed),
    };
    for stamp in [None, Some((SystemTime::UNIX_EPOCH, 0))] {
        assert_eq!(
            settles_at(&pending(stamp, 30, 30)),
            t0 + ms(30) + SETTLE_LIMIT
        );
        assert_eq!(
            settles_at(&pending(stamp, 30, 400)),
            t0 + ms(30) + SETTLE_LIMIT
        );
    }
    let content = Some((SystemTime::UNIX_EPOCH, 1));
    assert_eq!(
        settles_at(&pending(content, 30, 100)),
        t0 + ms(100) + SETTLE
    );
    assert_eq!(
        settles_at(&pending(content, 30, 499)),
        t0 + ms(30) + SETTLE_LIMIT
    );
}

#[test]
fn a_look_at_the_deadline_moves_the_deadline_into_the_future() {
    let t0 = Instant::now();
    let (s1, s2, s3) = (stamp(1, 10), stamp(2, 10), stamp(3, 10));
    let empty = stamp(4, 0);
    let mut pendings = vec![None];
    for stamp in [s2, None, empty] {
        for first in [0, 30] {
            for changed in [0, 20, 39, 40, 100, 499, 500] {
                pendings.push(Some(Unsettled {
                    stamp,
                    first: t0 + ms(first),
                    changed: t0 + ms(first.max(changed)),
                }));
            }
        }
    }
    for handed in [s1, None, empty] {
        for current in [s1, s2, s3, None, empty] {
            for pending in &pendings {
                let times = match pending {
                    None => vec![t0],
                    Some(pending) => {
                        let at = settles_at(pending);
                        vec![at, at + ms(1), at + ms(100)]
                    }
                };
                for now in times {
                    let (verdict, next) = settle(handed, current, *pending, now);
                    if let Some(next) = next {
                        assert!(
                            settles_at(&next) > now,
                            "{handed:?} {current:?} {pending:?}"
                        );
                    }
                    if verdict != Verdict::Wait {
                        assert_eq!(next, None);
                    }
                }
            }
        }
    }
}

#[test]
fn a_stylesheet_the_view_also_watches_reaches_both() {
    let directory = scratch("both");
    let path = directory.join("app.style");
    let t0 = Instant::now();
    let mut poller = Poller::default();
    let mut schedule = Schedule::new(t0);
    put(&path, "class a { background: #112233 }", 1);
    let mut context = asking_for(std::slice::from_ref(&path));
    assert_eq!(
        install_stylesheet(Some(&path), &mut poller, &mut context, t0),
        Ok(true)
    );
    assert!(load_fresh(&mut poller, &mut schedule, &mut context, t0));
    assert!(context.watched_known(&path));

    put(&path, "class b { background: #445566 }", 2);
    let seen = t0 + Duration::from_secs(1);
    let mut look =
        |context: &mut Context, now| follow(Some(&path), &mut poller, &mut schedule, context, now);
    assert!(!look(&mut context, seen));
    assert!(look(&mut context, seen + SETTLE));
    assert!(context.stylesheet().class("b").is_some());
    // The view has the new text too: delivering it again changes nothing.
    let text = b"class b { background: #445566 }".to_vec();
    assert!(!context.set_watched_file(&path, Ok(text)));
    std::fs::remove_dir_all(&directory).unwrap();
}
