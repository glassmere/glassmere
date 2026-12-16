# Performance results

Where each target stands now. The table is the output of
`python performance/targets.py`, which derives each status from
[targets.toml](targets.toml); the baseline the work started from is in
[PERFORMANCE_BASELINE.md](PERFORMANCE_BASELINE.md), and the causes and the
order of the work in [PERFORMANCE_ROADMAP.md](PERFORMANCE_ROADMAP.md).

## What was measured

- Code: the milestones M1, M2, M3, M4a, M4b, M4c and M6 together (463b3bfc,
  the same code as this branch's 57f91dd7), against the baseline 2d35040e in
  30 paired rounds of 300 steps, each build run from ten copies
  ([raw](raw/2026-12-13-ab-2d35040e-463b3bfc/summary.csv)).
- Machine, toolchain and what was not measured: as in
  [PERFORMANCE_BASELINE.md](PERFORMANCE_BASELINE.md). Desktop and Linux
  targets, and the idle count PresentMon was to give, are still
  NOT_MEASURED or BLOCKED_BY_PLATFORM.
- An elevated session on 2026-12-14: PresentMon 2.6.1 over
  `performance/minimal --stress` for 30 s at 144 Hz, read by
  `python performance/presentmon.py`
  ([raw](raw/2026-12-14-elevated/presentmon-stress.csv)), and the size of
  `performance/minimal` built for release
  ([raw](raw/2026-12-14-size/sizes.csv)).

Against the baseline, 3 targets changed status: `input.key` (103 to 87 µs
p95) and `tree.toggle.p95` (5.9 to 0.32 ms) are met, and `tree.toggle.mean`
(5.5 to 0.31 ms) meets its stretch bound. Of the 54 scenarios, 44 are
faster, 5 the same and 5 slower; the slower ones are in the roadmap.

The elevated session settles 3 more: `frame.missed` (0 of 4,315 refreshes
missed) meets its stretch bound, `frame.stalls` (none over 50 ms) is met, and
`size.gpu` (19.48 MB against 10) is not (13.03 MB since 2026-12-16, with the dist profile and no Vulkan on Windows).

## Frame times in a real window (2026-12-16)

`performance/frames`, 1280x800, present mode `Immediate`, 2,000 frames after a
warm-up of 200, medians of three runs, Windows 11, Ryzen 9 3900X, RTX 3070,
Direct3D 12. A frame is the processor's work from the update to the present; GPU
execution and the wait for the display are not in it.

| Build | Renderer | Scrolling p50 / p99 | Jumping p50 / p99 |
|---|---|---|---|
| release/v0.2.1 | GPU | 1.80 / 2.71 ms | 1.96 / 2.87 ms |
| release/v0.2.1 | CPU | 3.64 / 4.85 ms | 3.83 / 5.19 ms |
| with #406, #414 and #415 | GPU (`--gpu`) | 1.55 / 2.41 ms | 1.92 / 2.92 ms |
| with #406, #414 and #415 | adaptive, which stayed on the CPU | 3.30 / 4.55 ms | 3.77 / 5.12 ms |

The goal of 6.94 ms at p99 is met by every row. The ambitious 4.17 ms is met on
the GPU and missed on the CPU.

## Targets

| Target | Metric | Measured | Target | Stretch | Status | Confidence |
| --- | --- | --- | --- | --- | --- | --- |
| `startup.gpu.cold` | GPU cold start to first frame presented | - | 250 ms | 150 ms | NOT_MEASURED | - |
| `startup.gpu.first_launch` | GPU start to first frame presented, first launch of a fresh build | - | 250 ms | 150 ms | NOT_MEASURED | - |
| `startup.gpu.warm` | GPU warm start to first frame presented (median of runs 2..30) | - | 100 ms | - | NOT_MEASURED | - |
| `startup.cpu.cold` | CPU renderer cold start to first frame presented | - | 50 ms | 30 ms | NOT_MEASURED | - |
| `startup.cpu.warm` | CPU renderer warm start to first frame presented (median of runs 2..30) | - | 25 ms | - | NOT_MEASURED | - |
| `startup.window.first` | Simple window creation after initialization (window created to first frame, GPU device ready) | - | 20 ms | - | NOT_MEASURED | - |
| `startup.window.additional` | Additional window creation to its first frame | - | 15 ms | - | NOT_MEASURED | - |
| `memory.gpu.private_ws` | Idle private working set, GPU renderer | - | 40 MiB | 25 MiB | NOT_MEASURED | - |
| `memory.cpu.private_ws` | Idle private working set, CPU renderer | - | 20 MiB | 12 MiB | NOT_MEASURED | - |
| `memory.heap.minimal` | Glassmere live heap of a minimal application | 0.8621 MiB | 8 MiB | - | TARGET_MET | medium |
| `memory.gpu.dedicated` | Dedicated GPU memory, minimal application | - | 64 MiB | 32 MiB | NOT_MEASURED | - |
| `memory.window.additional` | Private working set per additional simple window (slope of 1, 2, 5, 10 windows) | - | 5 MiB | 2 MiB | NOT_MEASURED | - |
| `memory.table.1m` | Live heap of the 1,000,000-row table, inclusive of the model | 3.005 MiB | 20 MiB | - | TARGET_MET | medium |
| `memory.tree.100k` | Live heap of the 100,000-node tree, inclusive of the model | 14.23 MiB | 20 MiB | - | TARGET_MET | medium |
| `memory.widgets.10k` | Live heap of 10,000 realized simple widgets | 62.55 MiB | 16 MiB | - | TARGET_NOT_MET | medium |
| `idle.cpu` | Idle process CPU, percent of one logical core (cycle counter) | - | 0.1 percent | 0.01 percent | NOT_MEASURED | - |
| `idle.cpu.software` | Idle process CPU, percent of one logical core, CPU renderer | - | 0.1 percent | 0.01 percent | NOT_MEASURED | - |
| `idle.wakeups` | Thread wakeups (context switches in) per second while idle | - | 1 per_s | - | NOT_MEASURED | - |
| `idle.redraws` | Framework-driven redraws and GPU submissions while idle | - | pass | - | NOT_MEASURED | - |
| `idle.allocations` | Heap allocations per idle frame | 0 count | 0 count | - | TARGET_MET | medium |
| `idle.power` | Idle power over the OS idle baseline | - | 0.5 W | - | BLOCKED_BY_PLATFORM | - |
| `frame.typical.cpu` | UI CPU processing p95 of a typical frame | 0.7993 ms | 2 ms | 1 ms | STRETCH_TARGET_MET | medium |
| `frame.typical.total` | Typical active frame processing p95 at 1440p (CPU + GPU, overlapping) | - | 4 ms | 2 ms | NOT_MEASURED | - |
| `frame.typical.gpu` | GPU execution p95 of a typical frame at 1440p | - | 2 ms | 1 ms | NOT_MEASURED | - |
| `frame.missed` | Missed frame deadlines under steady typical load at 144 Hz | 0.0 percent | 0.1 percent | 0.01 percent | STRETCH_TARGET_MET | low |
| `frame.stalls` | Framework frame stalls above 50 ms in steady state | 0 count | 0 count | - | TARGET_MET | low |
| `input.dispatch` | Pointer event dispatch p95 (no frame) | 4.7 us | 100 us | - | TARGET_MET | medium |
| `input.hit_test` | Hit test of a pointer move p95 | 4.7 us | 50 us | - | TARGET_MET | low |
| `input.key` | Keyboard event processing p95 (no frame) | 86.75 us | 100 us | - | TARGET_MET | medium |
| `input.pointer_to_state` | Pointer event to updated UI state p95 (event and the frame it causes) | 0.0176 ms | 0.5 ms | - | TARGET_MET | low |
| `input.to_submission` | Input event to render submission p95 | - | 4 ms | 2 ms | NOT_MEASURED | - |
| `input.photon.144` | Physical input-to-photon latency p95 at 144 Hz | - | 20 ms | - | BLOCKED_BY_PLATFORM | - |
| `input.photon.240` | Physical input-to-photon latency p95 at 240 Hz | - | 12 ms | - | BLOCKED_BY_PLATFORM | - |
| `reconcile.unchanged.layout` | Layout work in a frame whose declaration changed nothing | - | pass | - | NOT_MEASURED | - |
| `reconcile.unchanged.paint` | Paint regenerated for unchanged subtrees | - | 0 count | - | NOT_MEASURED | - |
| `reconcile.unchanged.allocations` | Allocations of a fully unchanged frame (declared, nothing changed) | 1813 count | 0 count | - | TARGET_NOT_MET | medium |
| `reconcile.identical.10k` | Identical view reconciliation, 10,000 widgets, p95 (declare and reconcile) | 15.32 ms | 0.25 ms | - | TARGET_NOT_MET | medium |
| `reconcile.local.10k` | Localized update in a 10,000-widget tree p95 | 15.56 ms | 0.25 ms | - | TARGET_NOT_MET | medium |
| `reconcile.local.100k` | Localized update in a 100,000-widget tree p95 | 202.2 ms | 0.5 ms | - | TARGET_NOT_MET | medium |
| `reconcile.full.10k` | Full reconciliation of 10,000 simple nodes p95 (every row's text new) | 13.8 ms | 3 ms | - | TARGET_NOT_MET | medium |
| `reconcile.bookkeeping` | Incremental invalidation bookkeeping p95 | 0.0176 ms | 0.1 ms | - | TARGET_MET | low |
| `reconcile.keyed.single` | Keyed insertion or removal of one node p95 (10,000 labels) | 12.01 ms | 0.1 ms | - | TARGET_NOT_MET | medium |
| `layout.100` | Layout of 100 simple widgets p95 (layout phase, every text new) | 0.0129 ms | 0.1 ms | - | TARGET_MET | medium |
| `layout.1000` | Layout of 1,000 simple widgets p95 | 0.0865 ms | 0.5 ms | - | TARGET_MET | medium |
| `layout.10000` | Layout of 10,000 simple widgets p95 | 2.633 ms | 3 ms | - | TARGET_MET | medium |
| `layout.local` | Localized layout update p95 | 0.0001 ms | 0.25 ms | - | TARGET_MET | low |
| `layout.cached` | Cached layout reuse overhead p95 | 0.0001 ms | 0.05 ms | - | TARGET_MET | medium |
| `layout.resize` | Typical workspace resize p95 (whole frame) | 1.262 ms | 2 ms | - | TARGET_MET | medium |
| `paint.1000` | Paint generation for 1,000 simple widgets p95 (paint phase) | 0.02085 ms | 0.5 ms | - | TARGET_MET | medium |
| `paint.10000` | Paint generation for 10,000 simple widgets p95 | 0.4629 ms | 2 ms | - | TARGET_MET | medium |
| `paint.local` | Localized paint regeneration p95 | 0.012 ms | 0.25 ms | - | TARGET_MET | medium |
| `gpu.1440p` | Typical UI GPU execution p95 at 2560x1440 | - | 2 ms | - | NOT_MEASURED | - |
| `gpu.4k` | Typical UI GPU execution p95 at 3840x2160 | - | 4 ms | - | BLOCKED_BY_PLATFORM | - |
| `gpu.unchanged_upload` | Bytes uploaded to the GPU for unchanged paint data | - | 0 bytes | - | NOT_MEASURED | - |
| `table.scroll.mean` | 1,000,000-row table, steady scrolling, mean | 0.5488 ms | 0.5 ms | - | TARGET_NOT_MET | medium |
| `table.scroll.p95` | 1,000,000-row table, steady scrolling, p95 | 0.5659 ms | 1 ms | - | TARGET_MET | medium |
| `table.jump.mean` | 1,000,000-row table, random viewport jump, mean | 0.9614 ms | 0.75 ms | - | TARGET_NOT_MET | medium |
| `table.jump.p95` | 1,000,000-row table, random viewport jump, p95 | 1.007 ms | 1.5 ms | - | TARGET_MET | medium |
| `table.cell` | Single visible cell update p95 | 0.2881 ms | 0.1 ms | - | TARGET_NOT_MET | medium |
| `table.select` | Selection change p95 | 0.4263 ms | 0.25 ms | - | TARGET_NOT_MET | medium |
| `table.realized` | Realized rows proportional to the viewport plus bounded overscan | - | pass | - | NOT_MEASURED | - |
| `tree.scroll.mean` | 100,000-node tree, steady scrolling, mean | 0.1821 ms | 0.15 ms | - | TARGET_NOT_MET | medium |
| `tree.scroll.p95` | 100,000-node tree, steady scrolling, p95 | 0.1899 ms | 0.5 ms | - | TARGET_MET | medium |
| `tree.toggle.mean` | Expand/collapse of a branch, mean | 0.3103 ms | 2 ms | 1 ms | STRETCH_TARGET_MET | medium |
| `tree.toggle.p95` | Expand/collapse of a branch, p95 | 0.3205 ms | 4 ms | - | TARGET_MET | medium |
| `tree.select` | Selection change p95 | 0.1388 ms | 0.1 ms | - | TARGET_NOT_MET | medium |
| `text.type.3mb` | Typing in the 3.2 MB document, mean | 31.15 us | 20 us | - | TARGET_NOT_MET | medium |
| `text.type.10mb` | Typing in a 10 MB document, p95 | 0.0344 ms | 0.25 ms | - | TARGET_MET | medium |
| `text.delete` | Localized deletion p95 | 0.03425 ms | 0.25 ms | - | TARGET_MET | medium |
| `text.cursor` | Cursor movement p95 | 0.036 ms | 0.1 ms | - | TARGET_MET | medium |
| `text.scroll` | Viewport scrolling p95 | 0.05645 ms | 0.5 ms | - | TARGET_MET | medium |
| `text.select` | Selection update p95 | 0.0575 ms | 0.1 ms | - | TARGET_MET | medium |
| `text.visible_layout` | Visible text layout of a wrapped page p95 | 0.0833 ms | 1 ms | - | TARGET_MET | medium |
| `text.glyph_lookup` | Allocations of a cached shaping lookup | 100 count | 0 count | - | TARGET_NOT_MET | medium |
| `animation.400.mean` | 400 animated elements, mean | 0.04848 ms | 0.4 ms | - | TARGET_MET | medium |
| `animation.400.p95` | 400 animated elements, p95 | 0.056 ms | 0.8 ms | - | TARGET_MET | medium |
| `animation.1000` | 1,000 animated elements, p95 | 0.0705 ms | 2 ms | - | TARGET_MET | medium |
| `animation.10000` | 10,000 animated elements, p95 | 0.5978 ms | 6 ms | - | TARGET_MET | medium |
| `animation.allocations` | Allocations per frame of a fixed animation workload (frames that do not declare) | - | 0 count | - | NOT_MEASURED | - |
| `alloc.scroll` | Allocations per frame of steady wheel scrolling (nothing declared) | 161.4 count | 0 count | - | TARGET_NOT_MET | medium |
| `alloc.incremental.count` | Allocations of a typical incremental update | 1819 count | 10 count | - | TARGET_NOT_MET | medium |
| `alloc.incremental.bytes` | Bytes allocated by a typical incremental update | 21922 bytes | 4096 bytes | - | TARGET_NOT_MET | medium |
| `alloc.hover` | Allocations of a hover change (no declaration) | 20.67 count | 0 count | - | TARGET_NOT_MET | medium |
| `windows.ten.idle` | Ten simple windows idle: CPU percent of one core | - | 0.1 percent | - | NOT_MEASURED | - |
| `windows.tab_switch` | Tab switch UI processing p95 | 0.3504 ms | 1 ms | - | TARGET_MET | medium |
| `windows.panel_resize` | Panel resize UI processing p95 | 0.3191 ms | 2 ms | - | TARGET_MET | medium |
| `windows.docking` | Docking operation UI processing p95 | - | 4 ms | - | NOT_MEASURED | - |
| `software.local_repaint` | Localized repaint p95 (one row damaged, 1200x800) | 0.1021 ms | 2 ms | - | TARGET_MET | medium |
| `software.full.1080p` | Full typical software frame p95 at 1920x1080 | - | 16.67 ms | 8.33 ms | NOT_MEASURED | - |
| `size.gpu` | Stripped release executable, GPU-enabled (default features) | 13.03 MB | 10 MB | 7 MB | TARGET_NOT_MET | high |
| `size.software` | Stripped release executable, software renderer only | - | 5 MB | 3 MB | NOT_MEASURED | - |
| `stability.growth` | Post-warm-up live memory growth | - | 1 MiB | - | NOT_MEASURED | - |
| `stability.headless.growth` | Heap growth over the sampled steps of every headless scenario | 657385385 bytes | 0 bytes | - | TARGET_NOT_MET | medium |

93 targets: BLOCKED_BY_PLATFORM 4, NOT_MEASURED 29, STRETCH_TARGET_MET 3, TARGET_MET 36, TARGET_NOT_MET 21.
