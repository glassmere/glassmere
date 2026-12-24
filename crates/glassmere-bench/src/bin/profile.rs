//! Runs one scenario so that it can be looked at: for a while, for a
//! profiler; a fixed number of steps, for a tool that counts; or with a
//! fingerprint of what every step left, to check that a change made a step
//! cheaper and nothing else.
//!
//! ```sh
//! profile --list
//! profile form/relayout                           # five seconds of it
//! profile form/relayout --steps 200               # exactly 200 steps
//! profile form/relayout --fingerprint             # what 64 steps left
//! profile all --fingerprint                       # for every scenario
//! profile form/relayout --samples 1000            # each step timed alone
//! ```
//!
//! `--samples N` times each of N steps on its own after the warm-up and prints
//! one line of `name=value` fields: the distribution of a step's time, what a
//! step allocated, the phases of its last frame, and the heap the scenario
//! holds. `--raw FILE` also writes every step as a CSV row. Allocations are
//! this thread's, counted by `glassmere-allocations`.
//!
//! Run it through `cargo run -p glassmere-bench --profile profiling --bin
//! profile --`. See `docs/profiling.md`.
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command line tool"
)]
use glassmere_allocations::{Counting, allocated_bytes, allocations, live_bytes};
use glassmere_bench::{Fingerprint, Scenario, Step, scenarios};
use glassmere_core::FrameStats;
use std::fmt::Write as _;
use std::process::ExitCode;
use std::time::{Duration, Instant};

#[global_allocator]
static GLOBAL: Counting = Counting;

struct Options {
    scenario: String,
    seconds: f64,
    /// Exactly this many steps, in place of running for a time.
    steps: Option<u64>,
    fingerprint: bool,
    /// Where to write what the last step left, in full.
    dump: Option<String>,
    /// Steps to time one at a time.
    samples: Option<usize>,
    /// Where to write each sampled step.
    raw: Option<String>,
    /// Steps run before anything is measured.
    warmup: usize,
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: profile <scenario|all> [--seconds N | --steps N] [--fingerprint] [--dump FILE]"
    );
    eprintln!("       profile <scenario> --samples N [--warmup N] [--raw FILE]");
    eprintln!("       profile --list");
    ExitCode::from(2)
}

fn parse(mut arguments: impl Iterator<Item = String>) -> Option<Options> {
    let mut options = Options {
        scenario: String::new(),
        seconds: 5.0,
        steps: None,
        fingerprint: false,
        dump: None,
        samples: None,
        raw: None,
        warmup: 32,
    };
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--seconds" => options.seconds = arguments.next()?.parse().ok()?,
            "--steps" => options.steps = Some(arguments.next()?.parse().ok()?),
            "--fingerprint" => options.fingerprint = true,
            "--dump" => options.dump = Some(arguments.next()?),
            "--samples" => options.samples = Some(arguments.next()?.parse().ok()?),
            "--raw" => options.raw = Some(arguments.next()?),
            "--warmup" => options.warmup = arguments.next()?.parse().ok()?,
            name if !name.starts_with('-') && options.scenario.is_empty() => {
                name.clone_into(&mut options.scenario);
            }
            _ => return None,
        }
    }
    let timed = Duration::try_from_secs_f64(options.seconds).is_ok_and(|limit| !limit.is_zero());
    (!options.scenario.is_empty() && timed && options.samples != Some(0)).then_some(options)
}

/// Runs `step` for about `seconds`, or exactly `steps` times, and returns
/// how many steps that was and how long they took.
///
/// Never inlined, so that a tool can be told to count what happens inside
/// it and nothing else: not building the scenario, and not warming it up.
#[inline(never)]
fn run(step: &mut dyn FnMut(), seconds: f64, steps: Option<u64>) -> (u64, Duration) {
    let started = Instant::now();
    if let Some(steps) = steps {
        for _ in 0..steps {
            step();
        }
        return (steps, started.elapsed());
    }
    let limit = Duration::from_secs_f64(seconds);
    let mut done = 0;
    while started.elapsed() < limit {
        // The clock is read once per batch, so that it is not what is measured.
        for _ in 0..16 {
            step();
        }
        done += 16;
    }
    (done, started.elapsed())
}

/// The fingerprint of what each of `steps` steps of a scenario left, and
/// the full text of what the last one did.
fn fingerprint(scenario: &Scenario, steps: u64) -> (u64, String) {
    let mut step = (scenario.build)();
    let mut hash = Fingerprint::default();
    let mut last = step.describe();
    hash.add(&last);
    for _ in 0..steps {
        step.step();
        last = step.describe();
        hash.add(&last);
    }
    (hash.value(), last)
}

/// One sampled step.
struct Sample {
    nanos: u64,
    allocations: usize,
    bytes: usize,
    /// Declare, layout, paint and shaping of the step's last frame.
    phases: [u64; 4],
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// Fills `out` to its capacity with steps, timing and counting each on its
/// own. Its room is allocated before, so that the heap it takes is not a
/// step's.
fn sample(step: &mut dyn Step, out: &mut Vec<Sample>) {
    for _ in 0..out.capacity() {
        let (calls, bytes) = (allocations(), allocated_bytes());
        let started = Instant::now();
        step.step();
        let elapsed = started.elapsed();
        let (calls, bytes) = (allocations() - calls, allocated_bytes() - bytes);
        step.settle();
        let phases = step.stats().map_or([0; 4], |stats| {
            [stats.declare, stats.layout, stats.paint, stats.shaping].map(nanos)
        });
        out.push(Sample {
            nanos: nanos(elapsed),
            allocations: calls,
            bytes,
            phases,
        });
    }
}

/// The nearest-rank percentile of sorted values: never interpolated, so a
/// tail is a time that was observed.
fn rank(sorted: &[u64], percent: f64) -> u64 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a rank within the slice"
    )]
    let at = ((percent / 100.0 * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    sorted[at - 1]
}

#[expect(clippy::cast_precision_loss, reason = "statistics of counts")]
#[expect(
    clippy::let_underscore_must_use,
    reason = "writing to a String cannot fail"
)]
fn summary(name: &str, samples: &[Sample], last: Option<FrameStats>, heap: [isize; 3]) -> String {
    let count = samples.len() as f64;
    let mut times: Vec<u64> = samples.iter().map(|sample| sample.nanos).collect();
    times.sort_unstable();
    let mean = times.iter().map(|&time| time as f64).sum::<f64>() / count;
    let variance = times
        .iter()
        .map(|&time| (time as f64 - mean).powi(2))
        .sum::<f64>()
        / (count - 1.0).max(1.0);
    let us = |nanos: u64| nanos as f64 / 1000.0;
    let mut line = format!(
        "{name} samples={} mean_us={:.3} sd_us={:.3}",
        samples.len(),
        mean / 1000.0,
        variance.sqrt() / 1000.0
    );
    for (label, percent) in [("p50", 50.0), ("p90", 90.0), ("p95", 95.0), ("p99", 99.0)] {
        let _ = write!(line, " {label}_us={:.3}", us(rank(&times, percent)));
    }
    // A thousand samples before the 99.9th is more than one observation.
    if samples.len() >= 1000 {
        let _ = write!(line, " p999_us={:.3}", us(rank(&times, 99.9)));
    } else {
        line.push_str(" p999_us=na");
    }
    let _ = write!(line, " max_us={:.3}", us(times[times.len() - 1]));
    let mean_of = |of: &dyn Fn(&Sample) -> f64| samples.iter().map(of).sum::<f64>() / count;
    let _ = write!(
        line,
        " allocs_mean={:.2} allocs_max={} bytes_mean={:.1} bytes_max={}",
        mean_of(&|sample| sample.allocations as f64),
        samples
            .iter()
            .map(|sample| sample.allocations)
            .max()
            .unwrap_or(0),
        mean_of(&|sample| sample.bytes as f64),
        samples.iter().map(|sample| sample.bytes).max().unwrap_or(0),
    );
    for (index, label) in ["declare", "layout", "paint", "shaping"].iter().enumerate() {
        let mut phase: Vec<u64> = samples.iter().map(|sample| sample.phases[index]).collect();
        phase.sort_unstable();
        let _ = write!(
            line,
            " {label}_us={:.3} {label}_p95_us={:.3}",
            mean_of(&|sample| sample.phases[index] as f64) / 1000.0,
            us(rank(&phase, 95.0))
        );
    }
    if let Some(last) = last {
        let _ = write!(
            line,
            " elements={} reused={} paint_nodes={}",
            last.elements, last.reused, last.paint_nodes
        );
    }
    let [built, warmed, after] = heap;
    let _ = write!(
        line,
        " heap_built={built} heap_warm={warmed} heap_growth={}",
        after - warmed
    );
    line
}

#[expect(
    clippy::let_underscore_must_use,
    reason = "writing to a String cannot fail"
)]
fn write_raw(path: &str, samples: &[Sample]) -> std::io::Result<()> {
    let mut text =
        String::from("step,ns,allocations,bytes,declare_ns,layout_ns,paint_ns,shaping_ns\n");
    for (index, sample) in samples.iter().enumerate() {
        let [declare, layout, paint, shaping] = sample.phases;
        let _ = writeln!(
            text,
            "{index},{},{},{},{declare},{layout},{paint},{shaping}",
            sample.nanos, sample.allocations, sample.bytes
        );
    }
    std::fs::write(path, text)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let all = scenarios();
    if arguments.iter().any(|argument| argument == "--list") {
        for scenario in &all {
            println!("{:<24} {}", scenario.name, scenario.about);
        }
        return ExitCode::SUCCESS;
    }
    let Some(options) = parse(arguments.into_iter()) else {
        return usage();
    };
    let chosen: Vec<&Scenario> = all
        .iter()
        .filter(|scenario| options.scenario == "all" || scenario.name == options.scenario)
        .collect();
    if chosen.is_empty() {
        eprintln!(
            "no scenario named `{}`; --list shows them",
            options.scenario
        );
        return ExitCode::from(2);
    }
    if options.fingerprint || options.dump.is_some() {
        let steps = options.steps.unwrap_or(64);
        for scenario in &chosen {
            let (hash, last) = fingerprint(scenario, steps);
            println!("{:<24} {steps} steps {hash:016x}", scenario.name);
            if let Some(path) = &options.dump {
                // With `all`, a file each and not the last over the others.
                let path = match chosen.len() {
                    1 => path.clone(),
                    _ => format!("{path}.{}", scenario.name.replace('/', "-")),
                };
                if let Err(error) = std::fs::write(&path, last) {
                    eprintln!("{path}: {error}");
                    return ExitCode::FAILURE;
                }
            }
        }
        return ExitCode::SUCCESS;
    }
    if chosen.len() != 1 {
        eprintln!("`all` is for --fingerprint; name one scenario to run it");
        return ExitCode::from(2);
    }
    let scenario = chosen[0];
    if let Some(samples) = options.samples {
        let before = live_bytes();
        let mut built = (scenario.build)();
        let built_heap = live_bytes() - before;
        for _ in 0..options.warmup {
            built.step();
            built.settle();
        }
        let mut taken = Vec::with_capacity(samples);
        let warm = live_bytes() - before;
        sample(built.as_mut(), &mut taken);
        let after = live_bytes() - before;
        let line = summary(
            scenario.name,
            &taken,
            built.stats(),
            [built_heap, warm, after],
        );
        println!("{line}");
        if let Some(path) = &options.raw
            && let Err(error) = write_raw(path, &taken)
        {
            eprintln!("{path}: {error}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    let mut built = (scenario.build)();
    // A renderer's share of the step is counted with it here.
    let mut step = || {
        built.step();
        built.settle();
    };
    // Warm caches and pools before anything is counted.
    for _ in 0..options.warmup {
        step();
    }
    let (steps, elapsed) = run(&mut step, options.seconds, options.steps);
    let each = elapsed.as_secs_f64() * 1_000_000.0 / steps as f64;
    println!(
        "{}: {steps} steps in {:.2} s, {each:.1} µs each",
        scenario.name,
        elapsed.as_secs_f64()
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn a_time_that_is_no_duration_is_refused() {
        let run =
            |seconds: &str| parse(["all", "--seconds", seconds].map(String::from).into_iter());
        assert!(run("2.5").is_some());
        for seconds in ["0", "-1", "nan", "inf", "1e300"] {
            assert!(run(seconds).is_none(), "{seconds}");
        }
    }
}
