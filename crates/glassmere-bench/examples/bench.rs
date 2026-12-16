//! The four cases of `docs/performance.md`: a million-row table, a
//! hundred-thousand-node tree, a multi-megabyte text file and hundreds of
//! animated elements; and an `App`'s batches that declare nothing. Headless,
//! so the numbers are the framework's own work without a GPU, a font stack or
//! a compositor in them.
//!
//! Each scenario is an `App`: a frame sends the messages its input produces,
//! and a frame with none declares only when something it reads changed.
//!
//! The phases named `open` time the first frame of a scenario, the one that
//! declares and lays out everything for the first time: one frame, so its mean
//! and p95 are the same number. The phases named `still` or `idle` time frames
//! with no input after that, and the example stops if one of them declares or
//! if an `open` does not. Every other phase times `RUNS` frames after one
//! that is thrown away.
//!
//! ```sh
//! cargo run -p glassmere-bench --example bench --release
//! ```
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a benchmark reports on standard output and warns on standard error"
)]
use glassmere_bench::{
    CELLS, Outline, OutlineMsg, ROWS, Source, SourceMsg, Table, TableMsg, WINDOW, Wall, WallMsg,
};
use glassmere_core::{
    Action, App, AppDriver, Button, Context, Effects, Event, FrameStats, MonospaceMeasurer, NodeId,
    Style, Ui,
};
use glassmere_scene::Point;
use std::time::{Duration, Instant};

const LINES: usize = 40_000;
const ANIMATED: usize = 400;
/// Frames per phase, after one that is thrown away as the cold one. The
/// `open` phases are the exception: they are that cold frame, timed.
const RUNS: usize = 30;

/// One phase: how long a frame takes, and what it cost to declare.
struct Timing {
    scenario: &'static str,
    phase: &'static str,
    mean: f64,
    p95: f64,
    stats: FrameStats,
}

impl Timing {
    fn row(&self) -> String {
        format!(
            "{},{},{:.1},{:.1},{:.1},{},{},{},{},{}",
            self.scenario,
            self.phase,
            self.mean,
            self.p95,
            self.stats.shaping.as_secs_f64() * 1_000_000.0,
            self.stats.elements,
            self.stats.element_bytes,
            self.stats.text_measures,
            self.stats.paint_nodes,
            self.stats.paint_cache_hits,
        )
    }
}

/// Runs `frame` `runs` times, throwing a first one away because it builds the
/// tree that all the others reuse.
fn measure(
    scenario: &'static str,
    phase: &'static str,
    runs: usize,
    mut frame: impl FnMut(usize) -> FrameStats,
) -> Timing {
    frame(0);
    let mut times = Vec::with_capacity(runs);
    let mut stats = FrameStats::default();
    for run in 0..runs {
        let started = Instant::now();
        stats = frame(run + 1);
        times.push(started.elapsed().as_secs_f64() * 1_000_000.0);
    }
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    times.sort_by(f64::total_cmp);
    Timing {
        scenario,
        phase,
        mean,
        p95: times[(times.len() * 95 / 100).min(times.len() - 1)],
        stats,
    }
}

/// The frame that opens a scenario: the first, timed on its own, and the only
/// sample, so `mean` and `p95` are the same. It has to declare something,
/// since nothing was declared before it.
fn open(scenario: &'static str, frame: impl FnOnce() -> FrameStats) -> Timing {
    let started = Instant::now();
    let stats = frame();
    let time = started.elapsed().as_secs_f64() * 1_000_000.0;
    assert!(
        stats.declared && stats.elements > 0,
        "{scenario}: the opening frame declares"
    );
    Timing {
        scenario,
        phase: "open",
        mean: time,
        p95: time,
        stats,
    }
}

/// Frames with no input, after the opening one: like `measure`, and every
/// measured frame has to declare nothing, or the phase would not be what it
/// is called. The frame `measure` throws away is not held to that: the table
/// declares once more after its opening frame, before it settles.
fn idle(
    scenario: &'static str,
    phase: &'static str,
    mut frame: impl FnMut() -> FrameStats,
) -> Timing {
    measure(scenario, phase, RUNS, |run| {
        let stats = frame();
        assert!(
            run == 0 || !stats.declared,
            "{scenario} {phase}: an idle frame declares"
        );
        stats
    })
}

/// One scenario's application with its context, driven one batch at a time.
struct Run<A: App> {
    app: A,
    driver: AppDriver<A::Message>,
    context: Context,
}

impl<A: App> Run<A> {
    fn new(app: A) -> Self {
        Self {
            app,
            driver: AppDriver::new(|| true),
            context: Context::new(),
        }
    }

    /// One frame: `messages` are what the frame's input produced, and the
    /// batch is one `update` each, then at most one declaration.
    fn frame(&mut self, messages: Vec<A::Message>) -> FrameStats {
        for message in messages {
            self.driver.send(message);
        }
        self.driver.frame(
            &mut self.app,
            &mut self.context,
            WINDOW,
            &mut MonospaceMeasurer,
        )
    }
}

fn table() -> Vec<Timing> {
    let mut run = Run::new(Table::new());
    let open = open("table", || run.frame(Vec::new()));
    vec![
        open,
        idle("table", "still", || run.frame(Vec::new())),
        measure("table", "scrolling", RUNS, |index| {
            run.frame(vec![TableMsg::Reveal(index * 10)])
        }),
        // Jumping about the million rows, where a table that realized them
        // all would already have given up.
        measure("table", "far", RUNS, |index| {
            run.frame(vec![TableMsg::Reveal(index * 97_003 % ROWS)])
        }),
        scrolling_unrevised("table", Table::unrevised(), TableMsg::Reveal),
    ]
}

/// The scrolling phase of `app` with a model that gives no row revisions, so
/// that every row is declared on every frame, beside the one that keeps them.
fn scrolling_unrevised<A: App>(
    scenario: &'static str,
    app: A,
    reveal: fn(usize) -> A::Message,
) -> Timing {
    let mut run = Run::new(app);
    run.frame(Vec::new());
    measure(scenario, "scrolling-unrevised", RUNS, |index| {
        run.frame(vec![reveal(index * 10)])
    })
}

fn tree() -> Vec<Timing> {
    let mut run = Run::new(Outline::new());
    let open = open("tree", || run.frame(Vec::new()));
    vec![
        open,
        idle("tree", "still", || run.frame(Vec::new())),
        measure("tree", "scrolling", RUNS, |index| {
            run.frame(vec![OutlineMsg::Reveal(index * 10)])
        }),
        measure("tree", "collapse", RUNS, |index| {
            run.frame(vec![
                OutlineMsg::Collapse(index % 2 == 0),
                OutlineMsg::Reveal(0),
            ])
        }),
        scrolling_unrevised("tree", Outline::unrevised(), OutlineMsg::Reveal),
    ]
}

fn text() -> Vec<Timing> {
    let mut run = Run::new(Source::new(LINES));
    let open = open("text", || run.frame(Vec::new()));
    let still = idle("text", "still", || run.frame(Vec::new()));
    let typing = measure("text", "typing", RUNS, |index| {
        run.frame(vec![SourceMsg::Type(format!("{index}"))])
    });
    vec![open, still, typing]
}

fn animation() -> Vec<Timing> {
    let mut run = Run::new(Wall::new(CELLS));
    let mut clock = Duration::ZERO;
    vec![measure("animation", "transitions", RUNS * 4, |index| {
        // Sixteen milliseconds a frame.
        clock += Duration::from_millis(16);
        run.context.set_now(clock);
        let messages = if index % 20 == 0 {
            vec![WallMsg::Retarget((index / 20).is_multiple_of(2))]
        } else {
            Vec::new()
        };
        run.frame(messages)
    })]
}

/// A screenful of buttons whose hover and focus the view does not read. The
/// count of clicks is the one thing the view reads.
struct Buttons {
    clicks: usize,
}

impl App for Buttons {
    type Message = usize;

    fn update(&mut self, _: usize, _: &mut Effects<'_, usize>) {
        self.clicks += 1;
    }

    fn view(&self, ui: &mut Ui<'_, usize>) {
        ui.keyed("buttons", |ui| {
            ui.column(Style::default(), |ui| {
                ui.label(format!("Clicks {}", self.clicks));
                for index in 0..ANIMATED {
                    ui.keyed(format!("button{index}"), |ui| {
                        ui.button(Button::new(format!("Button {index}")).on_click(index));
                    });
                }
            });
        });
    }
}

/// Batches with no input, and with the pointer moving over buttons nobody
/// observes: neither declares.
fn app() -> Vec<Timing> {
    let mut app = Buttons { clicks: 0 };
    let mut driver = AppDriver::new(|| true);
    let mut context = Context::new();
    let mut first = true;
    let mut frame = |app: &mut Buttons, context: &mut Context| {
        let stats = driver.frame(app, context, WINDOW, &mut MonospaceMeasurer);
        assert_eq!(stats.declared, first, "only the first batch declares");
        first = false;
        stats
    };
    let idle = measure("app", "idle", RUNS, |_| frame(&mut app, &mut context));
    // The middle of each of the first ten buttons, from their boxes, and the
    // node the pointer is over there. Found once, so that the timed frames
    // only move the pointer and compare.
    let targets: Vec<(Point, NodeId)> = (0..10)
        .map(|index| {
            let name = format!("button{index}");
            let button = context.find(&["buttons", &name]).expect("a button");
            let over = context.node(button).expect("the button").bounds;
            let at = Point {
                x: over.x + over.width / 2.0,
                y: over.y + over.height / 2.0,
            };
            context.event(Event::pointer_moved(at));
            let hovered = context.hovered().expect("the pointer is over a node");
            assert!(
                hovered == button
                    || context
                        .node(hovered)
                        .is_some_and(|node| node.parent == Some(button)),
                "app hover: the pointer is not over {name}"
            );
            (at, hovered)
        })
        .collect();
    let hover = measure("app", "hover", RUNS, |run| {
        let (at, hovered) = targets[run % 10];
        context.event(Event::pointer_moved(at));
        assert_eq!(
            context.hovered(),
            Some(hovered),
            "app hover: the pointer is not over button{}",
            run % 10
        );
        frame(&mut app, &mut context)
    });
    vec![idle, hover]
}

/// One click: an activation that sends one message, the update it runs, and
/// the one declaration that follows.
fn click() -> Vec<Timing> {
    let mut run = Run::new(Buttons { clicks: 0 });
    run.frame(Vec::new());
    let button = run
        .context
        .find(&["buttons", "button0"])
        .expect("the first button");
    let timing = measure("app", "click", RUNS, |_| {
        assert!(
            run.context.action(button, Action::Activate),
            "app click: the button refused the click"
        );
        let stats = run.frame(Vec::new());
        assert!(stats.declared, "app click: a click declares");
        stats
    });
    assert_eq!(run.app.clicks, RUNS + 1, "every frame of the phase clicked");
    vec![timing]
}

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("warning: a debug build; the numbers are only valid with --release");
    }
    println!(
        "scenario,phase,mean_us,p95_us,shaping_us,elements,element_bytes,measures,paint_nodes,cache_hits"
    );
    // A row is printed as its scenario ends, so a failed assertion in a later
    // one does not lose the rows before it.
    let scenarios: [fn() -> Vec<Timing>; 6] = [table, tree, text, animation, app, click];
    for scenario in scenarios {
        for timing in scenario() {
            println!("{}", timing.row());
        }
    }
}
