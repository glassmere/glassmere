# Benchmark methodology

How Glassmere's performance numbers are produced, and what each kind of run
can and cannot claim. The targets are in [targets.toml](targets.toml), the
current values in [PERFORMANCE_RESULTS.md](PERFORMANCE_RESULTS.md).

## Kinds of measurement

| Kind | Tool | Measures | Sensitive to machine load |
| --- | --- | --- | --- |
| Instruction count | [callgrind.sh](callgrind.sh) (Valgrind, WSL or Linux) | instructions per step of each headless scenario | no: the regression signal for CI and A/B |
| Allocation count | `profile` (`glassmere-allocations::Counting`) | allocations and bytes per step, live heap | no: deterministic |
| Headless timing | [headless.py](headless.py) over the `profile` runner | wall time per step, the declare, layout, paint and shaping phases | yes |
| Microbenchmark | `cargo bench -p glassmere-bench` (Criterion) | single operations | yes |
| Desktop | [desktop.ps1](desktop.ps1) over [minimal](minimal) | startup stages, working set, GPU memory, idle CPU and wakeups, extra windows | yes |
| Displayed frames | PresentMon (elevated session) | present intervals, missed deadlines | yes |
| Physical latency | external photodiode or camera | input to photon | not available |

A number from one kind is never reported as another: a headless frame time is
"UI CPU processing", not a frame time on screen.

## Headless scenarios

`crates/glassmere-bench/src/scenarios.rs` defines each workload once; the
Criterion benches, the `profile` runner and the documentation test all run
the same code. A scenario is deterministic: fixed data, no clock, no
randomness except a seeded generator, the headless text system with fixed
metrics unless its name says it shapes real text. `profile --fingerprint`
prints a digest of each scenario's output, so a change that alters what a
scenario does is visible.

A step is one call of the scenario's step function: usually one frame, an
event and the frame it causes, or a bare event dispatch for the `input/`
scenarios. A step that has a frame reports the phases of `FrameStats`.

### The `profile` runner

```
cargo build -p glassmere-bench --profile profiling --bin profile --locked
target/profiling/profile <scenario> --samples 300 --warmup 32 [--raw steps.csv]
```

It builds the scenario, runs `--warmup` steps, then times `--samples` steps
one at a time with `Instant` (100 ns resolution on Windows) and counts each
step's allocations with the counting global allocator, which forwards to the
system allocator. The sample buffer is allocated before the measurement, so it
is not counted. It prints one line: mean, standard deviation, p50, p90, p95,
p99, p99.9 (only with at least 1000 samples), max, allocation and byte means
and maxima, the mean and p95 of each phase, the last frame's element counts,
and the live heap after building, after warm-up and its growth over the
samples. Percentiles are nearest rank. `--raw` writes every step.

A scenario is not always steady after the warm-up: from M4a to M4d,
`table/jump` painted 1.45 times slower for its first 625 to 975 steps on
Windows, while the heap had not settled, and 300 samples after 32 timed
only that. `--raw` over 1,500 steps shows such a start.

### Timing runs

[headless.py](headless.py) runs each scenario in a fresh process per round
(30 rounds by default), in an order shuffled from a fixed seed, so caches,
heap layout and thermal drift do not favour one scenario. It reports the
median over processes of each process's mean, with a bootstrap 95% interval,
and the medians of the per-process percentiles. Nothing is dropped as an
outlier: the max column is the largest step of any process.

Comparisons (`--baseline-exe`) run the two builds of a scenario next to each
other in every round, in a random order within the pair, and report the
median of the per-round ratios with a bootstrap interval. A difference is a
result only if the interval excludes 1 and an A/A run of the same executable
against itself, on the same day, stays inside the noise band it implies.

Where an executable file lies moves its timings on this machine: the same
binary from two file names gave `table/jump` 1.013 [1.008, 1.024] and
`render-cpu/damage` 0.986 [0.980, 0.995] against itself, and an earlier audit
saw 6.5% between two paths. So each build runs from ten copies under
different names (`--copies`, default 10), copy `round % 10` in round `round`,
and the interval spans the copies. With ten copies the same A/A run gives
intervals that include 1 for all four scenarios
([raw](raw/2026-12-13-aa-2d35040e)). A comparison of one file against one
file (`--copies 0`) cannot show a difference smaller than this bias.

Timing runs are made with release-grade code (`profiling` is `release` plus
line tables), with no other build or test running (agents are paused), on AC
power with the High performance plan. The machine is the user's desktop, so
background load is not zero; this is recorded as medium confidence.

### Instruction counts

`callgrind.sh` builds the same runner in WSL and runs every scenario under
Callgrind with collection only inside `profile::run`, so building the
scenario is not counted. Instruction counts are repeatable to within a few
parts per million and are the primary A/B signal: a change that is faster in
wall time should show fewer instructions, and a change that is not should
not be claimed. They do not see cache misses, branch mispredictions, the
allocator of Windows or the GPU, so a wall-clock run backs every claim.

## Desktop runs

`performance/minimal` is a window with two labels and a button (`--windows N`
opens more, `--stress` makes it redraw continuously). `desktop.ps1` starts it
with `CreateProcess` and `SW_SHOWNOACTIVATE`, so the window shows without
taking the keyboard focus, and stops if the foreground window becomes the
measured process. It never moves the pointer.

| Mode | Records |
| --- | --- |
| `env` | commit, dirty flag, rustc, OS build, CPU, RAM, power plan, GPUs and drivers, displays |
| `startup` | every `GLASSMERE_STARTUP=1` stage of the child, and the parent's clock from `CreateProcess` to the first-frame line, per run |
| `idle` | after `-SettleSeconds`, over `-IdleSeconds`: private working set, working set, peak, commit, dedicated and shared GPU memory, CPU time, cycles as a percent of one core, context switches per second, threads |
| `windows` | the idle measurements with 1, 2, 5 and 10 windows; the slope is the cost of a window |

Startup stages are measured by the child from its own process start; the
parent's clock adds process creation and loading. "Warm" is the median of runs
2 to 30; run 1 after a rebuild is reported separately and is not a cold
start. A cold start needs a reboot and is measured by hand.

CPU percent is from `QueryProcessCycleTime` against the measured cycle rate,
because the process time counters have a 15.6 ms granularity. Wakeups are
context switches into the process's threads, from
`NtQuerySystemInformation`. GPU memory is read from the GPU process memory
performance counters through WMI, because counter paths are localized.

## Binary size

The stripped release executable of `performance/minimal`, built with
`cargo build --profile dist -p glassmere-perf-minimal --locked`. The size is read
by the person running the measurement (`target/` is not read by agents).

## Recording a run

Raw output goes to `performance/raw/<date>-<commit>/`: `environment.txt`,
the headless `raw.txt` and `summary.csv`, `callgrind.csv`, and the desktop
CSV files. `PERFORMANCE_BASELINE.md` cites the directory of every number;
`targets.toml` names it as each measured value's `source`.

## What these runs cannot claim

- Nothing about Linux, macOS, Wayland, X11 or Vulkan: only Windows 11 with
  Direct3D 12 and the CPU renderer is measured in this pass.
- Nothing about frames on screen without PresentMon, or about input-to-photon
  latency without external equipment.
- Nothing about a cold start without a reboot before the run.
- Nothing about 8, 24 or 72 hour stability until such a run is made.
