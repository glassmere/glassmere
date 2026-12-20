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
| M10 | Virtualized rows that did not change are not declared again | 44% of `table/scroll`, 39% of `tree/scroll` | `table.*`, `tree.*` | done: `ListModel::row_revision` (opt-in, `TreeModel` answers it). `table/scroll` -23.0%, `tree/scroll` -16.3%, `table/cell` -60.8%, `table/select` -40.1%, `tree/select` -30.8% instructions; without it `table/scroll` +0.3%, `table/jump` +0.5%, `tree/toggle` +1.4%; fingerprints identical |
| M11 | Rows that only moved keep their paint | 12% of `table/scroll` | `table.scroll.*`, `paint.local` | done for what is in a collection row (the row, rows, columns, containers, labels, images and grid cells in it): painted from the node's corner, moved as the scene is assembled. With M10 `table/scroll` -32.1%, `tree/scroll` -24.6%, `table/select` -58.8%, `tree/select` -47.8%; without `row_revision` `table/scroll` -9.0%, `tree/scroll` -8.0%. Costs since before M10: `form/scroll` +2.4%, `split/scroll` +3.3%, `table/jump` +1.7%, `tree/toggle` +2.0%. Timed against the head in 30 paired rounds ([raw](raw/2026-12-16-row-reuse)): `table/scroll` 557 to 372 us (509 without `row_revision`), `tree/scroll` 186 to 138 us (171 without), `table/select` 428 to 186 us, `table/cell` 278 to 108 us, `tree/select` 135 to 71 us; `form/scroll` +2.8%, `split/scroll` +3.3%, `table/jump` and `tree/toggle` within noise. Of what is left of `table/scroll`, rows coming into view are 53% and rows leaving 8%. Fingerprints identical: every scenario's positions are sums a float holds exactly. Three more steps after that, measured on the grid cells placed without the layout engine ([branch](raw/2026-12-16-row-reuse/callgrind-final.csv), [before](raw/2026-12-16-row-reuse/callgrind-final-base.csv)): a grid header kept while its columns, labels and sort stay, commands, caption buttons and event areas found in one walk, and damage inside the region damaged last left out. With M10 and M11, `table/scroll` 3,379,053 to 1,620,287 (2,612,125 without `row_revision`), `tree/scroll` 1,355,263 to 946,199 (1,205,075 without), `table/jump` 3,889,056 to 3,641,930, `table/select` 3,184,129 to 900,477, `table/cell` 1,982,920 to 422,519, `tree/select` 1,083,345 to 529,441; `form/scroll` +1.4%, `tree/toggle` +1.2%. Timed against that base in 30 paired rounds ([summary](raw/2026-12-16-row-reuse/summary-final.csv)): `table/scroll` 442 to 210 us (343 without `row_revision`), `tree/scroll` 173 to 121 us (158 without), `table/jump` 507 to 465 us. After the review of the kept rows (the model's address, the kind of collection and the inherited text style are in a row's hash, and a header is kept only for a model that gives `row_revision`; [branch](raw/2026-12-16-row-reuse/callgrind-review.csv), [before](raw/2026-12-16-row-reuse/callgrind-review-base.csv)): `table/scroll` 3,380,120 to 1,630,020 (2,907,177 without `row_revision`), `tree/scroll` 1,354,609 to 955,983 (1,210,720 without), `table/jump` 3,888,270 to 3,657,360, `form/redeclare` 5,545,976 to 5,406,251, 0.3% of it for the text style a declaration carries down; timed in 30 paired rounds ([summary](raw/2026-12-16-row-reuse/summary-review.csv)): `table/scroll` 426 to 208 us (376 without `row_revision`), `tree/scroll` 167 to 120 us (152 without). A row's hash is kept beside the nodes, so a node is no bigger |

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

  A bisect ([raw](raw/2026-12-14-bisect)) timed each milestone against the
  one before it, 30 paired rounds with ten copies, every build made with
  `cargo install --profile profiling`; the baseline against the whole stack,
  built the same way, gives 1.063, 1.049, 1.036, 1.009 and 1.002, as above.

  | Step | `table/jump` | `render-cpu/damage` | `render-cpu/full` |
  | --- | ---: | ---: | ---: |
  | M4a | 1.110 [1.091, 1.127] | 1.041 [1.036, 1.047] | 1.032 [1.019, 1.041] |
  | M6 | 1.003 | 0.989 | 1.001 |
  | M1 | 1.010 [1.002, 1.029] | 0.974 [0.971, 0.977] | 0.970 [0.965, 0.977] |
  | M3 | 0.981 | 1.000 | 0.997 |
  | M2 | 0.994 | 1.001 | 0.990 |
  | M4b | 0.991 | 1.018 [1.015, 1.024] | 1.013 |
  | M4c | 1.010 | 1.016 [1.012, 1.022] | 1.029 [1.019, 1.037] |

  - `table/jump` is M4a's: every visible row is new each frame, and a new
    node no longer gets a pooled vector while a removed one frees its own.
    At M4a its bytes allocated a step go from 587 KB to 1.2 MB, its
    allocations from 4,084 to 4,315, and its paint phase from 127 to 182 µs.
    M4d hands removed nodes' vectors to created ones
    ([raw](raw/2026-12-14-m4d)): bytes a step 1.2 MB -> 0.58 MB, allocations
    4,280 -> 4,049, instructions -2.55%, declare 560 -> 531 µs, below the
    baseline's 554. But `table/jump` as a whole is only 0.981 [0.972, 1.011],
    because its paint phase stays slow: 127 µs at the baseline, 182 at M4a,
    191 with M4d, on every step (p95 134 -> 207), with paint's instructions
    the same as the baseline's under callgrind. The baseline takes no page
    faults once warm; every build from M4a on takes 1 to 2 a step, with 2 MB
    less heap held. Turning off M4d's caps changes nothing, since they never
    apply here. A WPR trace sampled every 0.12 ms
    ([raw](raw/2026-12-14-elevated)) and the paint phase timed step by step
    ([raw](raw/2026-12-14-paint-warmup)) tell why. The slow paint is the
    first 625 to 975 steps of every process from M4a on, 175 to 190 µs, then
    120 to 124, the baseline's, which has no such start; the A/B times 300
    steps after 32, all inside it. Over the trace's 10 s the head's step is
    the shorter, 1,030 µs against 1,046. In its first half second the head's
    paint has 805 samples, where a later half second has 611 and the
    baseline's first 545, and the extra is the heap's: vectors growing into
    new heap subsegments (`RtlpSubSegmentInitialize`) and faulting their
    pages in (`KiPageFault`), and the chunks of removed rows freed and their
    pages decommitted (`MiDecommitAddToList`). A chunk was written over only
    by the node it was painted for, and every row `table/jump` shows is a
    new node.
  - M4e keeps the chunks of removed nodes for nodes painted without one of
    their own, a node's after its children's, so the first taken is a
    row's, and it lets go of its children's for the new row's children.
    `table/jump` paints in 86 µs from its first step, where the head took
    186 and then 121; allocations a step 4,049 -> 3,355, bytes 576 KB ->
    252 KB. Against the head ([raw](raw/2026-12-14-m4e)) `table/jump` is
    0.886 [0.875, 0.911], `tabs/switch` 0.968, `tree/toggle` 0.977 and
    `table/scroll` 0.991. 21 scenarios are 0.5 to 3.4% slower with the same
    allocations, `render-cpu/*` and `text/shape-cold` among them, which do
    not paint the tree, and under callgrind
    ([raw](raw/2026-12-14-m4e/callgrind-m4e.csv)) their instructions are the
    head's to 0.1%, `render-cpu/*` to the instruction, so that is placement.
    Instructions: `table/jump` -5.2%, `tree/toggle` -2.8%, `table/scroll`
    -2.0%, `tabs/switch` -1.8%; `controls/redeclare` +2.0%, all of it in
    glibc's `malloc` (`_int_malloc`, `malloc_consolidate`) for the same
    allocations of the same bytes, the heap's layout, as with M4d.
  - `render-cpu/*` time only the CPU rasterizer: no declare, layout or paint
    in the timed step, the same instructions and the same allocations at
    every step. They move by 1.6 to 4% at commits that do not touch the
    rasterizer, in both directions (M4a +4.1%, M1 -2.6%), so this reads as
    code or heap placement, not a cost of the changes. Not proven: shifting
    the heap or the code of one build on purpose would prove it.
  - `text/shape-cold` and `render-cpu/photo-cold` are within the noise over
    the whole stack.

## Blocked or not measured in this pass

- Linux (Gentoo, KDE Wayland, Vulkan): not measured in this pass.
- Idle presents (`idle.redraws` on the desktop): the elevated PresentMon
  run wrote nothing for the idle app, but did not check that the app was
  still running, so it is not counted.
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
- A memo around the grid header for any handler (M10): its handlers capture
  the caller's `on`, which a memo would keep from an earlier frame. Done only
  for an `on` that captures nothing and a model that gives `row_revision`,
  and while no menu of the grid is open.
- A walk that only moves the nodes of a kept row (M10): about 100 k of
  `table/scroll`, but the clip, the damage and the kept paint of each node
  are worked out again either way, and a row whose layout did change must
  never take it; not done.
- Moving a kept chunk's primitives within the scene instead of writing them
  again (M11): about 50 k of `table/scroll`, in one scroll direction only;
  not done.
- Moving a chunk painted at its node's place when the node moves (M11): the
  sum of the old place and the step is not always the float a repaint
  gives, so a carried row and a repainted one could differ in the last bit.
  Painting from the node's corner adds the corner last on both paths.
- A pool of removed nodes' vectors for created rows (M4a): recovered half of
  the +1% that `table/scroll` pays, for two more caps; not kept.
