# Measuring and profiling

How to find out what a frame costs, whether a change made it cheaper, and where the time goes. [The performance model](performance.md) says what to expect; this is how to check.

The scenarios run headless from `crates/glassmere-bench`, so they need no window, GPU or display.

## The scenarios

A scenario is a small application and one step of it: a frame with the input that frame would have, a paint, or a batch of text to shape. The same step is timed by the benchmarks and sampled by the profiler.

```sh
cargo run -p glassmere-bench --profile profiling --bin profile -- --list
```

| Scenario | What a step is |
| --- | --- |
| `form/idle` | A form of 300 rows of a label, a field, a checkbox and a button (1,200 widgets) and a frame with no input. |
| `form/redeclare` | The same form declared again with only the heading's frame count changed: declare and reconcile. |
| `form/memo` | The same, each row behind `Ui::memo`: what skipping a subtree costs. |
| `form/repaint` | Every row a new colour: paint as well. |
| `form/relayout` | Every row a new text: measure and layout as well. |
| `form/one-row` | The text of one row changes, as most frames of an application go. |
| `form/redeclare-100`, `form/redeclare-1000`, `form/redeclare-10000` | `form/redeclare` with 25, 250 or 2,500 rows (100, 1,000 or 10,000 widgets): how a step grows with the tree. |
| `form/relayout-100`, `form/relayout-1000`, `form/relayout-10000` | `form/relayout` at the same three sizes. |
| `form/repaint-1000`, `form/repaint-10000` | `form/repaint` with 1,000 or 10,000 widgets. |
| `form/one-row-10000`, `form/one-row-100000` | `form/one-row` with 10,000 or 100,000 widgets. |
| `form/resize` | The window a different width every frame. |
| `form/hover` | The pointer moves to another widget: a hit test and the repaint of a few nodes, with no declaration and no layout. |
| `form/scroll` | The wheel scrolls the form: every box moves, nothing is declared. |
| `form/interact` | A checkbox clicked, a field focused, typed in and erased, Tab, a button. |
| `input/pointer-move` | The pointer moves to another widget of the form and no frame follows: the event alone. |
| `input/key` | Tab moves the focus to the next widget of the form and no frame follows: the event alone. |
| `controls/redeclare` | A settings page of 100 rows of a label, a switch, three radio buttons, a progress bar, a spinner and a closed collapsible section, declared again with only the heading changed. |
| `controls/hover` | The pointer moves to the next part of a row, then of the next row: a hit test and the repaint of a few nodes. |
| `controls/interact` | A switch clicked, a radio button clicked, ArrowDown in the radio buttons, Enter on a section header, Tab. |
| `form/relayout-shaped` | `form/relayout` with real text shaping in place of the monospace measurer. |
| `combo/navigate` | A combo box opened, three arrow keys, Enter, and a frame after. |
| `animation/transitions` | 400 cells easing to a colour that changes every twentieth frame. |
| `animation/transitions-1000`, `animation/transitions-10000` | `animation/transitions` with 1,000 or 10,000 cells. |
| `table/scroll` | A grid of 1,000,000 rows scrolled ten rows. |
| `table/jump` | The grid of 1,000,000 rows jumps to a pseudo-random row each frame. |
| `table/jump-shaped` | `table/jump` with real text shaping in place of the monospace measurer. |
| `table/select` | ArrowDown moves the selection to the next row of the grid, and a frame follows. |
| `table/cell` | The text of one visible cell of the grid changes. |
| `tree/scroll` | A tree of 100,000 expanded nodes scrolled ten rows. |
| `tree/toggle` | The first branch of the tree of 100,000 nodes collapsed, then expanded. |
| `tree/select` | ArrowDown moves the selection to the next node of the tree, and a frame follows. |
| `editor/type` | A character typed into a 40,000-line document, or erased from it. |
| `editor/type-10mb` | `editor/type` in a document of 125,000 lines, 10,013,890 bytes. |
| `editor/cursor` | ArrowDown moves the caret a line down in the 40,000-line document, and Ctrl+Home takes it back to the top after 10,000 lines. |
| `editor/select` | Shift+ArrowDown extends the selection by a line in the same document, and it starts again at the top after 1,000 lines. |
| `editor/scroll` | The wheel scrolls the same document down sixteen notches, then back up. |
| `text/wrap-resize` | 40 wrapped paragraphs in a window dragged narrower and wider, with real shaping. |
| `list/toggle-child-1000`, `list/toggle-child-10000` | One keyed child added to, then removed from, a list of 1,000 or 10,000 labels in columns of a hundred: reconcile of one node. |
| `tabs/switch` | A click on the next of ten tabs, each over a page of 100 widgets of its own: that page is declared and the one before it dropped. |
| `split/resize` | The divider between two panes of 100 widgets each dragged 8 pixels a frame, right and back. |
| `split/scroll` | The wheel scrolls a pane of 50 rows, eight notches down and back up, beside a pane of 1,000 widgets that stays where it is. |
| `render-cpu/full` | The CPU renderer painting the whole form at 1200 by 800. |
| `render-cpu/damage` | The same scene with one row damaged. |
| `render-cpu/photo-cold` | A 3 MP photo drawn at thumbnail size by a renderer that has not seen it: the filtering on the render thread. |
| `render-cpu/photo-revisit` | The same photo repainted by a hover after frames that did not draw it. |
| `pipeline/one-row` | One row's text changes and the CPU renderer paints the damage: a message to pixels. |
| `text/shape-cold` | 100 lines of text shaped for the first time. |
| `text/shape-warm` | The same 100 lines asked for again. |

Apart from `form/memo`, the form deliberately does not use `Ui::memo`: it is what the tree costs when a view declares all of it. Text shaping uses the one font the workspace carries and no system fonts, so the shaped scenarios do not depend on what is installed.

A new scenario is an entry in `scenarios()` in `crates/glassmere-bench/src/scenarios.rs`. Add one for anything you are about to optimize, before you optimize it.

## Benchmarks: did it get faster

```sh
cargo bench -p glassmere-bench                         # every scenario
cargo bench -p glassmere-bench -- form/                # the ones that match
```

Criterion times each scenario's step in batches over a measurement window (100 samples in five seconds by default) and reports an estimate of the time of one step with its confidence interval. To compare a change with what was there before it:

```sh
git switch main
cargo bench -p glassmere-bench -- --save-baseline before
git switch my-change
cargo bench -p glassmere-bench -- --baseline before
```

It then says for each scenario whether the difference is real or within the noise. A laptop on battery, a busy machine and a CI runner all add noise: compare two runs on the same machine in the same state, and distrust a difference of a few percent.

`cargo test --workspace --all-targets --all-features`, which CI runs, builds the benchmarks and runs each scenario once, so a change that breaks one fails CI; plain `cargo test` does not run the bench targets. CI does not time them: shared runners are too noisy for the numbers to mean anything.

## Flamegraphs: where the time goes

The `profile` binary runs one scenario for five seconds, or for `--seconds N`, to be sampled from outside, for example by `samply`, which runs on Windows, Linux and macOS and shows a flame graph:

```sh
cargo install samply
cargo build -p glassmere-bench --profile profiling --bin profile
samply record target/profiling/profile editor/type --seconds 10
```

The width of a box is the share of samples with that function on the stack. Read it from the bottom for the wide boxes, then up into whichever is wider than it should be. On Windows the binary is `target/profiling/profile.exe`.

The `profiling` profile is the release build with line tables, so that stacks have names. Always profile with it: a debug build spends its time in different places.

To profile an application instead of a scenario, add this profile to the application's own `Cargo.toml` (the one in this workspace is not inherited by an application), build with `--profile profiling` and record it the same way:

```toml
[profile.profiling]
inherits = "release"
debug = "line-tables-only"
```

## Each step timed alone

`--samples N` times each of N steps on its own, after `--warmup N` steps (32 unless given), and prints one line of `name=value` fields: the mean, p50, p90, p95, p99, p99.9 (with 1,000 samples or more) and maximum of a step, the allocations and bytes a step made, the mean and p95 of each phase, the element counts of the last frame, and the heap the scenario holds after building and after the warm-up. `--raw FILE` also writes every step as a CSV row. `performance/headless.py` runs every scenario this way in fresh processes, in a shuffled order, and compares two builds; [the benchmark methodology](../performance/BENCHMARK_METHODOLOGY.md) says how its numbers are read.

```sh
target/profiling/profile table/jump --samples 1000
```

## Counting instead of timing

A timing moves by a few percent from one run to the next, more on a busy machine, so it cannot show that a change saved two percent. Counting what the processor executed can. `--steps` runs exactly that many steps, which makes a run the same work every time:

```sh
cargo build -p glassmere-bench --profile profiling --bin profile
valgrind --tool=callgrind --toggle-collect='profile::run' --callgrind-out-file=relayout.out \
    target/profiling/profile form/relayout --steps 100
callgrind_annotate relayout.out | head -40
```

Callgrind, part of Valgrind, reports instructions executed, in total and for each function, and the totals of two runs of the same build agree to a fraction of a percent. `--toggle-collect='profile::run'` counts only the steps: not building the scenario, which for a tree of 100,000 nodes is most of the run, and not the steps that warm it up. Compare the total before and after a change; `callgrind_annotate --inclusive=yes` shows the cost of a function with everything it calls. It runs the program many times slower, so keep `--steps` small.

`valgrind --tool=dhat` on the same command counts allocations and says where they are made.

## Checking that nothing else changed

A scenario can describe what a step left: every node with its box, state and semantics, which node has the focus and which is hovered, the damage and the scene, or the pixels a renderer painted. `--fingerprint` runs a scenario for 64 steps (`--steps N` changes that) and prints one line with its name, the number of steps and a hash of the description it gave before the first step and after each one:

```sh
target/profiling/profile all --fingerprint > before.txt
# change something that should only make it cheaper
cargo build -p glassmere-bench --profile profiling --bin profile
target/profiling/profile all --fingerprint > after.txt
diff before.txt after.txt
```

No difference means that over those steps of those scenarios the change altered nothing that is described. A difference names the scenario; `--dump FILE` writes what the last step left in full, to compare (with `all`, to `FILE.<scenario>` each, a `/` in the name written as `-`), and a smaller `--steps` finds the first step that differs. Identities are written as places in the tree, so a change in how many nodes were made before one does not count.

It is a second check beside the tests, not in place of them: it covers what the scenarios do, and only that.

## Inside a running application

- The inspector (F12) shows the time of each phase of each frame and what repainted; [the performance model](performance.md) says what each of its tabs answers. A release build, which is the one whose times mean something, has the inspector only when the application sets `AppOptions::devtools` to `true`.
- `FrameStats`, returned by every frame, has the same numbers for a test or a log: time declaring, in layout, painting and shaping text, elements declared, nodes painted, cache hits.
- `GLASSMERE_STARTUP=1` prints how far into startup each step was reached.
- `tracing` spans at trace level named `glassmere.declare`, `glassmere.layout` and `glassmere.paint` wrap the phases in the kernel, and `glassmere.frame` and `glassmere.render` a redraw and the GPU renderer's draw in the desktop host.
- `crates/glassmere-allocations` counts allocations per batch with an allocator of its own.

## A way of working

1. Write the scenario, save a baseline and the fingerprints.
2. Take a flamegraph and find the widest box that should not be wide.
3. Change one thing.
4. Count the scenario again, or run its benchmark against the baseline, and the others to see nothing else moved.
5. Compare the fingerprints, and run the tests.
6. Keep the scenario.

The first use of this found that typing in the code editor read the whole document again on every keystroke to find its widest line: 8.5 ms a key in a 40,000-line file, almost all of it under one function in the flamegraph. Keeping the widest line up to date from the lines an edit changes brought it to 37 µs.
