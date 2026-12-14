# Performance roadmap

Where Glassmere stands against its [targets](targets.toml), what is slow and
why, and the order of the work. Every claim here comes from a measurement in
[PERFORMANCE_BASELINE.md](PERFORMANCE_BASELINE.md); a cause that is inferred
and not yet proven by a profile says so. How things are measured is in
[BENCHMARK_METHODOLOGY.md](BENCHMARK_METHODOLOGY.md).

## Where the time goes

Instruction counts at b5e153b3 (Callgrind, 100 steps, `performance/callgrind.sh`; [raw](raw/2026-12-13-b5e153b3/callgrind.csv)).
Wall-clock timings are in the baseline.

| Scenario | Instructions per step | Where most of them go |
| --- | ---: | --- |
| `form/idle` (1,200 widgets, nothing changed) | 346,694 | 99.5% in `prepare_controls`: the ellipsis check and `text_place` of every one-line label, every frame |
| `form/hover` (no declaration) | 491,860 | the same per-label text preparation, then paint |
| `form/scroll` (wheel, no declaration) | 1,545,864 | `scrolled` moves the bounds of every descendant (`update_bounds`), then paint |
| `form/redeclare` (1,502 elements, nothing new) | 7,023,293 | 4,676 per element: moving `Element` and `Style` values (memcpy 12%), 2,723 allocations (malloc and free 11%), `Style::same_as`, `Control::eq` |
| `table/scroll` (1,000,000 rows, ten rows a frame) | 4,666,988 | redeclaring and comparing the rows that did not change 44%, rows entering and leaving 28%, repainting rows that only moved 12% (M3's profile; paint is 17% of the frame, not the 97% a recursive inclusive count suggests) |
| `tree/scroll` (100,000 nodes) | 1,633,699 | as the table: redeclaring unchanged rows 39%, then row churn and repaint; 4 to 5 SipHash lookups per row in `TreeModel` |
| `list/toggle-child-10000` (one keyed insert) | 54,097,192 | the whole list declared and reconciled: linear in the list, not in the change |
| `tree/toggle` (one branch collapsed or expanded) | 47,692,562 | 94.5% in `TreeModel::rebuild`: the visible order and its id index rebuilt over all 100,000 nodes |
| `form/redeclare-10000` (12,502 elements, nothing new) | 64,995,152 | 23.6 MB allocated a frame: past 512 containers the declaration's spare vectors were dropped and grown again every frame; `Element` is 1,048 bytes |
| `editor/type` (3.2 MB) | 246,474 | allocation (malloc and free 20%), grapheme segmentation |
| `animation/transitions` (400) | 637,544 | paint invalidation and repaint of the animated nodes |

## Milestones

Each milestone is one branch and one pull request: a failing or pinning test
first, the narrowest change, the scenario's instruction count and wall time
before and after (paired A/B, `headless.py --baseline-exe`), and the
[results](PERFORMANCE_RESULTS.md) updated. A milestone that does not move its
numbers is reverted, and the attempt is recorded below.

| # | Milestone | Evidence | Targets it serves | Status |
| --- | --- | --- | --- | --- |
| M1 | Frames without a declaration skip the text preparation of labels and editors whose box, text and style did not change | `form/idle` 99.5% in `prepare_controls` | `reconcile.bookkeeping`, `input.pointer_to_state`, `alloc.hover`, idle and hover frames | done: `form/idle` -99.4%, `form/hover` -70%, `form/scroll` -21%, `animation/transitions` -17% instructions; fingerprints identical |
| M2 | A cheaper bounds walk, and a scroll that places only what is inside the scrolled view | `form/scroll` 43% in `update_bounds` under `scrolled` | `table.scroll.*`, `tree.scroll.*`, `alloc.scroll` | done: `form/scroll` -9%, `split/scroll` (new: a pane beside 1,000 widgets) -51%, `input/key` -10.7%; also fixes `unclipped` switched alone leaving clips and hit testing stale |
| M3 | Removing a node skips the per-node tables that are empty | `Context::remove` hashed every removed id four times | `table.scroll.*`, `tree.scroll.*` | done: -1.5% table, -1.8% tree scroll |
| M4a | Each container keeps the vector its children were declared in | 23.6 MB allocated a frame at 12,502 elements | `reconcile.*`, `alloc.*` | done: 0.43 MB a frame, -9% instructions; live heap +13 MB at 10,000 widgets (it was held at the peak of every frame before) |
| M4b | Fewer copies of each element, and a smaller `Node` | `Element` 1,048 bytes; memcpy 12% of `form/redeclare` | `reconcile.identical.10k`, `memory.widgets.10k` | done: an unchanged style stays in its node, `Node` 1,352 to 1,176 bytes; forms -4.5 to -7.4%, 2.9 MB less held at 10,000 widgets. `Element` itself stays 1,048 bytes: its fields are public API (boxing `custom` gives 872, estimated -0.2 to -0.5%; needs a decision) |
| M4c | No framework allocation for an unchanged widget | 7 of 9 allocations a row are the framework's | `reconcile.unchanged.allocations`, `alloc.incremental.*` | done: 9 to 6 allocations an unchanged row, `form/redeclare` 2,723 to 1,813 a frame and -7.8% instructions. The 6 left come from public signatures (`From<&str>` labels, string keys, boxed handlers); integer keys and borrowed constant texts reach 0 in an experiment: needs a decision |
| M5 | A keyed insert into a long list costs the change, not the list | `list/toggle-child-10000` 54 M instructions | `reconcile.keyed.single`, `reconcile.local.*` | needs a decision: memoized rows or a model revision signal |
| M6 | Tree expand and collapse patch the visible rows | `tree/toggle` 94.5% in `TreeModel::rebuild` | `tree.toggle.*` | done: -93.7% instructions, 4.56 MB to 0.19 MB allocated a step |
| M7 | GPU startup | adapter request about 278 ms of 491 ms in the old docs; to be re-measured | `startup.gpu.*` | waits for desktop runs |
| M8 | Idle memory of the GPU renderer | 67 MiB private in the old docs; to be re-measured | `memory.gpu.private_ws`, `memory.window.additional` | waits for desktop runs |
| M9 | Binary size and a software-only build | 12.3 to 15.8 MB in the old docs; no build without wgpu exists | `size.*` | needs a decision: a new Cargo feature is public API |
| M10 | Virtualized rows that did not change are not declared again | 44% of `table/scroll`, 39% of `tree/scroll` | `table.*`, `tree.*` | needs a decision: a row memo needs a model revision signal |
| M11 | Rows that only moved keep their paint | 12% of `table/scroll` | `table.scroll.*`, `paint.local` | needs a decision: node-local paint coordinates change every fingerprint once |

Order: the narrow, output-neutral milestones first (M1, M3, M4a, M6, then
M2, M4b, M4c); M5, M9, M10 and M11 after the decisions they need; M7 and M8
once the desktop runs are possible.

## Wall-clock result of M1 to M6 together

Branch `perf/integration` at 463b3bfc against `feature/perf-baseline`
2d35040e: 30 paired rounds, 300 steps a process, ten copies of each build
([raw](raw/2026-12-13-ab-2d35040e-463b3bfc); the one-copy run beside it is
kept to show the path bias). Ratio is the stack's time over the baseline's,
median with a bootstrap 95% interval.

- Faster in 44 of 54 scenarios: `form/idle` 0.007, `tree/toggle` 0.056
  (5.5 ms to 0.31 ms), `form/hover` 0.255, `controls/hover` 0.473,
  `form/scroll` 0.646, 10,000-widget forms 0.73 to 0.79, `form/redeclare`
  0.893, `tree/scroll` 0.919, `table/select` 0.938, `table/scroll` 0.955.
- Same in 5: `input/pointer-move`, `editor/type-10mb`, `editor/select`,
  `render-cpu/photo-revisit`, `text/shape-warm`.
- Slower in 5, with the interval above 1 and instruction counts that did not
  rise (`table/jump` -2.2%, the others within 0.1%):

  | Scenario | Ratio | Interval |
  | --- | ---: | --- |
  | `table/jump` | 1.054 | [1.047, 1.070] |
  | `render-cpu/damage` | 1.044 | [1.040, 1.050] |
  | `render-cpu/full` | 1.034 | [1.024, 1.045] |
  | `text/shape-cold` | 1.007 | [1.001, 1.018] |
  | `render-cpu/photo-cold` | 1.002 | [1.000, 1.003] |

  Not explained yet. More instructions are ruled out, and so is the file path
  (ten copies). Left are memory (M4a keeps a vector with every node, M4c
  pools) and code placement. Next: build `profile` at each milestone commit
  and time `table/jump` and `render-cpu/damage` with ten copies to find the
  commit, then a callgrind cache simulation of that commit.

## Blocked or not measured in this pass

- Linux (Gentoo, KDE Wayland, Vulkan): not measured in this pass.
- Displayed frames and missed deadlines: PresentMon needs an elevated
  session, which the agent does not have.
- Physical input-to-photon latency, idle power: no instruments.
- 4K GPU time: no 4K display.
- Cold start: needs a reboot before the run.
- Soak tests longer than one hour.

## Revised targets

None. A target is changed only with a line here: the old value, the new one,
the reason and the date.

## Attempts that did not pay

- A Fenwick tree of visible counts for `TreeModel` (strict O(k log n) toggles):
  `tree/toggle` 2.67 M instructions against 3.03 M for the sorted rows kept,
  but every row lookup becomes O(log n), and `tree/scroll` (+2.1%) and
  `tree/select` (+3.3%) have the tighter targets.
- Refilling `children_by_key` in place in `adopt_children`: -78 k instructions
  there, +74 k in taffy; not kept.
- Presizing the paint children list: no measurable change.
- A pool of removed nodes' vectors for created rows (M4a): recovered half of
  the +1% that `table/scroll` pays, for two more caps; not kept.
