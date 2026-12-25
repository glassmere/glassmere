//! Reading Markdown costs time in proportion to its length, also for one very
//! long line of openers that never close.
//!
//! Sixteen times the input takes about sixteen times as long when the reading
//! is linear and 256 times as long when it is quadratic, so each test allows
//! 64: a factor of four either way, which a busy machine does not reach. The
//! fastest of a few runs of each size is compared.
use glassmere_core::RichDocument;
use std::time::{Duration, Instant};

/// The shortest time of up to ten readings of `input`; a reading that took
/// half a second is not repeated, because it has already shown the answer.
fn fastest(input: &str) -> Duration {
    let mut fastest = Duration::MAX;
    // The longer reading rarely fits in one time slice on a busy machine, so
    // it needs more tries than the shorter one to run undisturbed once.
    for _ in 0..10 {
        let started = Instant::now();
        std::hint::black_box(RichDocument::from_markdown(input));
        let took = started.elapsed();
        fastest = fastest.min(took);
        if took > Duration::from_millis(500) {
            break;
        }
    }
    fastest
}

/// Reads `make(n)` for two sizes, one sixteen times the other.
fn assert_linear(what: &str, units: usize, make: impl Fn(usize) -> String) {
    let (small, large) = (make(units), make(16 * units));
    let (small_time, large_time) = (fastest(&small), fastest(&large));
    // A floor under the small time, so that a reading too quick to measure
    // does not make the ratio meaningless.
    let floor = small_time.max(Duration::from_micros(200));
    assert!(
        large_time < 64 * floor,
        "{what}: {} bytes took {small_time:?} and {} bytes took {large_time:?}",
        small.len(),
        large.len()
    );
}

#[test]
fn open_brackets_that_never_close_are_read_in_linear_time() {
    assert_linear("[", 8_000, |n| "[".repeat(n));
}

#[test]
fn open_underline_tags_that_never_close_are_read_in_linear_time() {
    assert_linear("<u>", 3_000, |n| "<u>".repeat(n));
}

#[test]
fn link_labels_without_a_closing_parenthesis_are_read_in_linear_time() {
    assert_linear("[x](", 2_000, |n| "[x](".repeat(n));
}

#[test]
fn openers_before_a_link_label_end_without_a_target_are_read_in_linear_time() {
    assert_linear("[ then ](", 2_000, |n| format!("{}](", "[".repeat(n)));
}

#[test]
fn a_line_of_arrays_is_read_in_linear_time() {
    assert_linear("[1,2,3],", 1_000, |n| "[1,2,3],".repeat(n));
}

#[test]
fn backtick_runs_without_a_match_are_read_in_linear_time() {
    // Each backslash escapes the first backtick of its pair, and the second
    // finds no single backtick after it.
    assert_linear("\\``", 2_500, |n| "\\``".repeat(n));
}

#[test]
fn openers_before_backtick_runs_without_a_match_are_read_in_linear_time() {
    assert_linear("[ then \\``", 1_000, |n| {
        format!("{}{}", "[".repeat(n), "\\``".repeat(n))
    });
}

/// What a miss must not hide: the constructs that do close, after openers
/// that did not.
#[test]
fn constructs_that_close_are_still_read_after_openers_that_did_not() {
    let document = RichDocument::from_markdown("x <u> [x](y *z* `c` w");
    let runs: Vec<_> = document.blocks()[0]
        .runs
        .iter()
        .map(|run| (run.text.as_str(), run.marks.italic, run.marks.code))
        .collect();
    assert_eq!(
        runs,
        [
            ("x <u> [x](y ", false, false),
            ("z", true, false),
            (" ", false, false),
            ("c", false, true),
            (" w", false, false),
        ]
    );
}
