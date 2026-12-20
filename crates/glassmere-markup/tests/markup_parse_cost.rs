//! Parsing markup costs time in proportion to its length: every element,
//! property and condition finds its line and column, which once meant
//! counting from the start of the file. Showing `len(list)` does not copy the
//! list.
//!
//! Sixteen times the input takes about sixteen times as long when the parsing
//! is linear and 256 times as long when it is quadratic, so each test allows
//! 64: a narrower margin failed on a shared runner. The fastest of a few runs
//! of each size is compared, which keeps a busy machine from failing them.
use glassmere_core::{App, Effects, Ui};
use glassmere_markup::{Markup, MarkupEvent, Value, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Held while a test measures, so that the tests do not slow each other down.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The shortest of the times `run` reports, trying until one is below `enough`
/// or ten seconds have passed, or seven times when `enough` is zero. A busy
/// machine only makes a run slower, so a run below the limit proves the answer
/// and a slow one is tried again.
fn fastest(enough: Duration, mut run: impl FnMut() -> Duration) -> Duration {
    let (mut fastest, mut runs, begun) = (Duration::MAX, 0, Instant::now());
    loop {
        fastest = fastest.min(run());
        runs += 1;
        if fastest < enough
            || (enough.is_zero() && runs == 7)
            || begun.elapsed() > Duration::from_secs(10)
        {
            return fastest;
        }
    }
}

#[test]
fn a_run_slowed_by_a_busy_machine_is_tried_again() {
    let mut runs = 0;
    let time = fastest(Duration::from_millis(20), || {
        runs += 1;
        Duration::from_millis(if runs <= 50 { 60 } else { 10 })
    });
    assert_eq!((time, runs), (Duration::from_millis(10), 51));
}

/// How long one parse of `input` takes.
fn parse(input: &str) -> Duration {
    let started = Instant::now();
    std::hint::black_box(Markup::parse(input).expect("the input is valid markup"));
    started.elapsed()
}

/// Parses `make(n)` for two sizes, one sixteen times the other.
fn assert_linear(what: &str, units: usize, make: impl Fn(usize) -> String) {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let (small, large) = (make(units), make(16 * units));
    let small_time = fastest(Duration::ZERO, || parse(&small));
    // A floor under the small time, so that a parse too quick to measure does
    // not make the ratio meaningless.
    let limit = 64 * small_time.max(Duration::from_micros(200));
    let large_time = fastest(limit, || parse(&large));
    assert!(
        large_time < limit,
        "{what}: {} bytes took {small_time:?} and {} bytes took {large_time:?}",
        small.len(),
        large.len()
    );
}

#[test]
fn many_elements_are_parsed_in_linear_time() {
    assert_linear("label", 2_000, |n| {
        format!("column {{\n{}}}", "  label \"x\"\n".repeat(n))
    });
}

#[test]
fn many_properties_are_parsed_in_linear_time() {
    assert_linear("padding", 2_000, |n| {
        format!(
            "column {{\n{}}}",
            "  label \"x\" { padding: 2 }\n".repeat(n)
        )
    });
}

#[test]
fn many_conditions_are_parsed_in_linear_time() {
    assert_linear("if len(xs) > 1", 2_000, |n| {
        format!(
            "column {{\n{}}}",
            "  if len(xs) > 1 { label \"x\" }\n".repeat(n)
        )
    });
}

struct Lengths {
    view: Markup,
    values: Values,
}

impl App for Lengths {
    type Message = MarkupEvent;

    fn update(&mut self, _event: MarkupEvent, _effects: &mut Effects<'_, MarkupEvent>) {}

    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.view.show(ui, &self.values, |event| event);
    }
}

/// How long the first frame takes of a view that asks for the length of a list
/// of `items` texts in 500 labels.
fn length_frame(source: &str, items: usize) -> Duration {
    let mut values = Values::new();
    values.set("xs", Value::List(vec![Value::Text("x".into()); items]));
    let app = Lengths {
        view: Markup::parse(source).unwrap(),
        values,
    };
    let started = Instant::now();
    std::hint::black_box(Harness::app(Size::new(480.0, 640.0), app));
    started.elapsed()
}

/// A copy of the list for each use makes the frame take as long as the list is
/// long, four times as long for four times the items; measuring it in place
/// takes the same time for any length.
#[test]
fn the_length_of_a_list_is_taken_without_copying_it() {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let source = format!("column {{\n{}}}", "  label \"{len(xs)}\"\n".repeat(500));
    let small = fastest(Duration::ZERO, || length_frame(&source, 2_000));
    let limit = 2 * small.max(Duration::from_micros(200));
    let large = fastest(limit, || length_frame(&source, 8_000));
    assert!(
        large < limit,
        "2000 items took {small:?} and 8000 items took {large:?}"
    );
}
