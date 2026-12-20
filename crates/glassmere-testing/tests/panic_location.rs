//! A lookup or comparison that fails panics at the line of the test that made
//! it, not somewhere inside the harness. One test, because it installs a
//! panic hook, which is global to the process.
use glassmere_core::{App, Effects, Modifiers, NodeId, PointerButton, Ui};
use glassmere_scene::Size;
use glassmere_testing::{Harness, assert_snapshot};
use std::panic::{AssertUnwindSafe, catch_unwind, set_hook, take_hook};
use std::sync::{Arc, Mutex};

#[path = "support/compare_run.rs"]
mod compare_run;

struct Empty;

impl App for Empty {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_>) {
        ui.label("only");
    }
}

/// Where `run` panicked, as the file and line the panic reports.
fn panics_at(run: impl FnOnce()) -> (String, u32) {
    let seen = Arc::new(Mutex::new(None));
    let sink = seen.clone();
    set_hook(Box::new(move |info| {
        *sink.lock().unwrap() = info.location().map(|at| (at.file().to_owned(), at.line()));
    }));
    drop(catch_unwind(AssertUnwindSafe(run)));
    drop(take_hook());
    let found = seen.lock().unwrap().take();
    found.expect("it panicked")
}

/// Checks that `$call`, written on one line, reports that line as where it panicked.
macro_rules! reports_its_caller {
    ($call:expr) => {
        assert_eq!(
            panics_at(|| _ = std::hint::black_box($call)),
            (file!().to_owned(), line!()),
            stringify!($call)
        );
    };
}

#[test]
fn a_failing_helper_panics_at_the_line_of_its_caller() {
    if compare_run::in_a_child_without_updating("a_failing_helper_panics_at_the_line_of_its_caller")
    {
        return;
    }
    let mut harness = Harness::app(Size::new(200.0, 100.0), Empty);
    let gone = NodeId(u64::MAX);
    reports_its_caller!(harness.find(&["missing"]));
    reports_its_caller!(harness.by_label("missing"));
    reports_its_caller!(harness.bounds(gone));
    reports_its_caller!(harness.center(gone));
    reports_its_caller!(harness.hover(gone));
    reports_its_caller!(harness.click(gone));
    reports_its_caller!(harness.click_with(gone, PointerButton::Primary, Modifiers::default()));
    let dir = std::env::temp_dir().join(format!("glassmere-testing-caller-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sample.snap"), "one\n").unwrap();
    reports_its_caller!(assert_snapshot(&dir, "sample", "two\n"));
    std::fs::remove_dir_all(dir).unwrap();
}
