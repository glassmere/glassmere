# Performance baseline

The state of Glassmere before the work in
[PERFORMANCE_ROADMAP.md](PERFORMANCE_ROADMAP.md). How each number is taken is
in [BENCHMARK_METHODOLOGY.md](BENCHMARK_METHODOLOGY.md); the targets are in
[targets.toml](targets.toml).

## What was measured

- Code: `feature/perf-baseline` 2d35040e, which is `release/v0.2.1` 12da1a4a
  with the measurement tools added and no change to the framework.
- Machine: Windows 11 Pro 10.0.26300, AMD Ryzen 9 3900X (12 cores, 24
  threads), 31.9 GiB, the High performance power plan, AC power. NVIDIA
  GeForce RTX 3070, driver 32.0.16.1692, on a 2560x1440 display at 170 Hz
  with 125% scaling, plus a Parsec virtual display. The user's desktop, with
  its usual background load.
- Toolchain: rustc 1.99.1, the `profiling` profile (`release` with line
  tables). Instruction counts: WSL Ubuntu, rustc 1.96.1, Valgrind 3.22.0.

## What was not measured

- Desktop runs (startup, idle, memory, extra windows) wait on one check that
  the minimal app no longer takes the foreground when it starts
  ([BENCHMARK_METHODOLOGY.md](BENCHMARK_METHODOLOGY.md#desktop-runs)).
- Binary size: the build output is read by the person running the build.
- PresentMon (frame pacing, presents while idle) needs an elevated run.
- Linux (secondary environment): not in this pass. No Linux number is
  claimed anywhere.

## Headless scenarios

Each scenario's own time per step, from the 30 paired rounds of 300 steps that
also measured the first milestones
([raw](raw/2026-12-13-ab-2d35040e-463b3bfc/summary-baseline.csv)): the
baseline's column of that run. Mean is the median over 30 processes of each
process's mean step, with a bootstrap 95% interval; p50, p95 and p99 are the
medians of the processes' percentiles and Max is the largest step of any
process. p99.9 is not given: a process has 300 steps. Instructions are
Callgrind's count per step at b5e153b3, the same code
([raw](raw/2026-12-13-b5e153b3/callgrind.csv)).

| Scenario | Mean µs [95% CI] | p50 | p95 | p99 | Max | Declare / layout / paint µs | Instructions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `animation/transitions` | 60.6 [59.8, 60.9] | 40.0 | 59.0 | 441.4 | 837.7 | 19.5 / 0.0 / 22.8 | 637,548 |
| `animation/transitions-1000` | 127.4 [126.6, 130.2] | 76.7 | 103.2 | 1,091.8 | 1,786.4 | 48.4 / 0.0 / 38.9 | 1,187,086 |
| `animation/transitions-10000` | 2,457.5 [2,299.6, 2,504.7] | 1,346.7 | 2,750.2 | 19,912.1 | 22,230.3 | 790.6 / 0.1 / 633.3 | 9,508,518 |
| `combo/navigate` | 60.9 [60.2, 61.2] | 60.5 | 115.3 | 120.0 | 240.8 | 38.4 / 7.5 / 6.1 | 543,989 |
| `controls/hover` | 53.8 [53.6, 54.4] | 52.0 | 63.0 | 65.5 | 123.4 | 0.0 / 0.0 / 20.4 | 429,549 |
| `controls/interact` | 718.2 [715.0, 728.3] | 700.4 | 812.0 | 842.5 | 1,046.7 | 598.9 / 15.9 / 33.8 | 5,652,462 |
| `controls/redeclare` | 666.5 [661.7, 668.6] | 664.0 | 686.0 | 710.1 | 984.0 | 594.3 / 0.3 / 18.6 | 5,173,496 |
| `editor/cursor` | 33.9 [33.6, 34.0] | 33.3 | 36.8 | 42.5 | 76.8 | 14.0 / 0.2 / 8.8 | 267,633 |
| `editor/scroll` | 50.5 [50.3, 50.7] | 51.8 | 56.6 | 59.2 | 125.9 | 12.7 / 0.0 / 7.8 | 449,510 |
| `editor/select` | 53.2 [52.9, 53.5] | 52.4 | 57.5 | 66.3 | 105.7 | 13.7 / 0.2 / 28.4 | 460,901 |
| `editor/type` | 31.9 [31.7, 32.1] | 31.4 | 35.0 | 39.9 | 83.9 | 13.1 / 0.0 / 7.7 | 246,474 |
| `editor/type-10mb` | 31.1 [31.0, 31.3] | 30.7 | 34.5 | 39.1 | 80.1 | 12.6 / 0.0 / 7.6 | 239,351 |
| `form/hover` | 66.2 [65.7, 67.0] | 65.5 | 69.5 | 73.7 | 126.5 | 0.0 / 0.0 / 10.0 | 491,872 |
| `form/idle` | 48.2 [47.7, 48.6] | 47.5 | 51.0 | 53.5 | 110.4 | 0.0 / 0.0 / 0.0 | 346,702 |
| `form/interact` | 892.8 [886.9, 899.2] | 891.5 | 936.5 | 977.5 | 1,202.5 | 756.8 / 0.6 / 17.2 | 7,311,620 |
| `form/memo` | 254.6 [253.0, 257.9] | 253.4 | 262.4 | 278.8 | 489.2 | 174.9 / 0.4 / 9.4 | 2,261,649 |
| `form/one-row` | 865.0 [857.5, 871.4] | 858.9 | 909.4 | 975.7 | 1,318.3 | 757.1 / 3.7 / 11.4 | 7,142,850 |
| `form/one-row-10000` | 19,251.3 [19,199.5, 19,309.1] | 18,769.1 | 20,895.3 | 22,658.0 | 27,051.1 | 16,276.2 / 87.2 / 231.2 | 65,804,693 |
| `form/one-row-100000` | 230,051.6 [227,031.8, 233,439.9] | 229,340.4 | 255,485.4 | 266,089.2 | 1,026,039.2 | 181,473.0 / 1,091.1 / 3,747.1 | 668,027,024 |
| `form/redeclare` | 851.9 [847.5, 854.1] | 846.6 | 876.6 | 903.1 | 1,100.2 | 750.2 / 0.6 / 9.7 | 7,025,947 |
| `form/redeclare-100` | 74.8 [74.2, 75.5] | 73.8 | 79.0 | 84.8 | 192.9 | 64.8 / 0.1 / 2.1 | 583,417 |
| `form/redeclare-1000` | 715.5 [711.1, 721.5] | 712.2 | 737.0 | 754.0 | 1,835.0 | 630.5 / 0.5 / 8.2 | 5,862,879 |
| `form/redeclare-10000` | 19,154.5 [19,118.4, 19,179.6] | 18,696.0 | 20,504.9 | 21,163.4 | 30,239.8 | 16,266.5 / 8.7 / 221.8 | 64,995,152 |
| `form/relayout` | 1,186.1 [1,180.0, 1,194.6] | 1,163.6 | 1,276.5 | 1,329.0 | 2,405.8 | 907.7 / 23.4 / 18.6 | 10,535,512 |
| `form/relayout-100` | 109.9 [108.8, 110.4] | 108.2 | 121.4 | 128.3 | 215.3 | 79.2 / 1.2 / 10.0 | 928,341 |
| `form/relayout-1000` | 988.5 [980.3, 996.6] | 968.8 | 1,072.3 | 1,105.3 | 1,714.6 | 753.6 / 19.6 / 16.5 | 8,798,344 |
| `form/relayout-10000` | 24,560.8 [24,461.8, 24,658.1] | 24,001.3 | 26,364.8 | 27,026.8 | 32,772.1 | 17,772.3 / 2,584.9 / 237.4 | 98,609,336 |
| `form/relayout-shaped` | 4,059.5 [4,032.2, 4,078.1] | 3,903.3 | 4,528.4 | 4,818.1 | 17,153.6 | 3,739.1 / 35.8 / 28.3 | 26,127,913 |
| `form/repaint` | 995.9 [984.3, 1,003.4] | 990.5 | 1,043.0 | 1,088.5 | 1,663.0 | 878.4 / 0.5 / 23.8 | 8,284,911 |
| `form/repaint-1000` | 826.4 [817.6, 830.7] | 820.9 | 852.5 | 879.0 | 1,677.3 | 728.8 / 0.4 / 20.2 | 6,920,175 |
| `form/repaint-10000` | 20,981.5 [20,914.5, 21,053.7] | 20,544.1 | 22,390.5 | 23,026.8 | 26,867.6 | 17,848.1 / 8.5 / 454.2 | 75,039,669 |
| `form/resize` | 1,255.4 [1,247.2, 1,267.8] | 1,240.1 | 1,366.6 | 1,458.0 | 2,371.1 | 766.5 / 384.2 / 10.3 | 11,176,941 |
| `form/scroll` | 178.5 [177.7, 180.1] | 177.6 | 185.7 | 194.1 | 305.9 | 0.0 / 0.0 / 47.9 | 1,545,904 |
| `input/key` | 76.6 [76.1, 77.3] | 97.3 | 103.2 | 108.7 | 326.7 | 4,892.7 / 1,381.0 / 181.9 | 670,720 |
| `input/pointer-move` | 4.6 [4.5, 4.6] | 4.5 | 4.7 | 5.6 | 45.5 | 4,895.2 / 1,366.3 / 174.3 | 49,595 |
| `list/toggle-child-1000` | 642.4 [639.8, 645.9] | 639.6 | 662.9 | 676.1 | 1,120.4 | 508.9 / 70.7 / 4.8 | 5,861,938 |
| `list/toggle-child-10000` | 11,800.0 [11,740.9, 11,823.6] | 11,342.0 | 13,139.4 | 13,493.2 | 17,609.2 | 8,355.3 / 1,444.2 / 31.9 | 54,100,727 |
| `pipeline/one-row` | 942.6 [936.5, 951.9] | 916.3 | 1,020.3 | 1,208.0 | 3,300.0 | 0.0 / 0.0 / 0.0 | 7,645,942 |
| `render-cpu/damage` | 93.6 [93.4, 94.4] | 92.7 | 97.7 | 101.5 | 178.4 | 0.0 / 0.0 / 0.0 | 1,236,517 |
| `render-cpu/full` | 1,435.5 [1,427.6, 1,445.5] | 1,430.8 | 1,479.8 | 1,508.2 | 2,331.9 | 0.0 / 0.0 / 0.0 | 18,208,203 |
| `render-cpu/photo-cold` | 11,536.1 [11,532.5, 11,547.7] | 11,538.7 | 11,712.4 | 11,787.4 | 19,719.6 | 0.0 / 0.0 / 0.0 | 137,964,089 |
| `render-cpu/photo-revisit` | 717.6 [716.2, 720.2] | 716.0 | 735.4 | 747.5 | 828.6 | 0.0 / 0.0 / 0.0 | 8,869,675 |
| `split/resize` | 303.9 [302.3, 306.2] | 302.4 | 331.8 | 340.6 | 505.3 | 128.9 / 127.7 / 30.0 | 2,790,433 |
| `table/cell` | 295.7 [290.4, 297.6] | 299.5 | 321.4 | 330.4 | 466.5 | 258.5 / 15.6 / 5.6 | 2,395,266 |
| `table/jump` | 913.2 [898.1, 918.2] | 906.8 | 946.1 | 965.3 | 1,550.7 | 552.6 / 164.3 / 123.9 | 7,765,992 |
| `table/scroll` | 573.3 [569.7, 578.1] | 570.2 | 595.8 | 608.6 | 966.0 | 367.0 / 72.1 / 99.3 | 4,666,988 |
| `table/select` | 440.7 [436.4, 447.2] | 436.0 | 460.5 | 478.7 | 890.1 | 296.6 / 35.6 / 87.9 | 3,503,888 |
| `tabs/switch` | 348.6 [347.1, 350.4] | 347.3 | 359.6 | 374.0 | 552.1 | 174.3 / 90.4 / 39.4 | 2,995,211 |
| `text/shape-cold` | 1,478.5 [1,471.9, 1,486.0] | 1,472.0 | 1,581.2 | 1,639.0 | 2,217.9 | 0.0 / 0.0 / 0.0 | 9,715,882 |
| `text/shape-warm` | 12.1 [12.1, 12.2] | 12.1 | 12.2 | 14.3 | 53.0 | 0.0 / 0.0 / 0.0 | 87,895 |
| `text/wrap-resize` | 98.0 [97.0, 100.1] | 76.3 | 85.5 | 91.8 | 6,708.2 | 44.5 / 47.8 / 5.0 | 1,371,918 |
| `tree/scroll` | 198.3 [197.1, 200.2] | 196.6 | 206.2 | 222.2 | 465.6 | 124.8 / 35.1 / 30.6 | 1,633,699 |
| `tree/select` | 146.4 [144.9, 147.0] | 144.8 | 153.3 | 162.3 | 236.1 | 96.5 / 17.1 / 27.2 | 1,215,895 |
| `tree/toggle` | 5,521.8 [5,502.7, 5,535.9] | 5,441.8 | 5,940.6 | 6,106.9 | 7,889.0 | 248.6 / 80.1 / 52.4 | 47,692,562 |


## Allocations and heap

From the same processes, counted by the `glassmere-allocations` allocator on
the measuring thread. Live heap is what the thread holds after the warm-up
steps; growth is the largest rise over a process's timed steps. The growth of
`form/relayout-shaped` and `text/wrap-resize` is the text system's cache of
shaped blocks, which only a renderer trims (`TextSystem::retain`): the
profile runner has none.

| Scenario | Allocations a step (mean / max) | Bytes a step | Live heap after warm-up | Growth over the steps |
| --- | ---: | ---: | ---: | ---: |
| `animation/transitions` | 74.3 / 1,225 | 11,060 | 2,224,311 | 0 |
| `animation/transitions-1000` | 165.4 / 3,028 | 22,826 | 5,964,815 | 0 |
| `animation/transitions-10000` | 1,519.5 / 30,035 | 314,341 | 66,622,175 | 0 |
| `combo/navigate` | 167.0 / 351 | 25,743 | 568,980 | 0 |
| `controls/hover` | 68.6 / 178 | 6,576 | 6,100,532 | 0 |
| `controls/interact` | 2,849.5 / 3,077 | 134,444 | 6,849,672 | 50,804 |
| `controls/redeclare` | 2,750.0 / 2,756 | 112,701 | 6,100,719 | 3 |
| `editor/cursor` | 259.2 / 266 | 65,788 | 4,010,485 | 200 |
| `editor/scroll` | 378.1 / 422 | 170,880 | 4,009,634 | -155 |
| `editor/select` | 366.2 / 373 | 127,516 | 4,010,485 | 200 |
| `editor/type` | 257.0 / 260 | 64,835 | 4,016,859 | 66,636 |
| `editor/type-10mb` | 257.0 / 260 | 64,837 | 11,765,469 | 66,636 |
| `form/hover` | 20.7 / 23 | 9,142 | 8,475,017 | 0 |
| `form/idle` | 0.0 / 0 | 0 | 8,474,857 | 0 |
| `form/interact` | 2,782.7 / 2,823 | 62,612 | 8,482,872 | 7,014 |
| `form/memo` | 323.0 / 329 | 21,108 | 10,334,896 | 3 |
| `form/one-row` | 2,729.4 / 2,743 | 55,136 | 8,475,558 | 43 |
| `form/one-row-10000` | 28,515.4 / 28,529 | 23,626,112 | 55,062,554 | 43 |
| `form/one-row-100000` | 313,524.5 / 313,540 | 252,846,688 | 642,676,974 | 43 |
| `form/redeclare` | 2,723.0 / 2,729 | 52,198 | 8,475,200 | 3 |
| `form/redeclare-100` | 240.0 / 246 | 4,119 | 939,995 | 3 |
| `form/redeclare-1000` | 2,272.0 / 2,278 | 42,312 | 7,872,024 | 3 |
| `form/redeclare-10000` | 28,509.0 / 28,515 | 23,607,334 | 55,062,196 | 3 |
| `form/relayout` | 3,339.4 / 3,351 | 107,196 | 8,481,076 | 99 |
| `form/relayout-100` | 304.9 / 318 | 8,446 | 941,789 | 56 |
| `form/relayout-1000` | 2,788.4 / 2,800 | 88,330 | 7,877,150 | 99 |
| `form/relayout-10000` | 33,534.5 / 33,543 | 24,527,995 | 55,102,604 | 399 |
| `form/relayout-shaped` | 12,671.4 / 12,683 | 2,841,914 | 82,943,233 | 657,385,385 |
| `form/repaint` | 2,737.0 / 2,743 | 52,646 | 8,484,092 | 3 |
| `form/repaint-1000` | 2,286.0 / 2,292 | 42,760 | 7,880,916 | 3 |
| `form/repaint-10000` | 28,523.0 / 28,529 | 23,607,782 | 55,132,016 | 3 |
| `form/resize` | 3,325.0 / 3,325 | 419,560 | 8,474,949 | 0 |
| `form/scroll` | 161.4 / 218 | 37,335 | 8,483,585 | -1,006 |
| `input/key` | 10.3 / 13 | 32,798 | 8,475,969 | 7,616 |
| `input/pointer-move` | 0.0 / 0 | 0 | 8,476,425 | 0 |
| `list/toggle-child-1000` | 2,205.5 / 2,208 | 105,170 | 5,989,783 | 0 |
| `list/toggle-child-10000` | 20,931.5 / 20,934 | 543,186 | 60,981,727 | 0 |
| `pipeline/one-row` | 2,808.4 / 3,696 | 82,094 | 13,220,044 | 277,791 |
| `render-cpu/damage` | 69.0 / 69 | 52,520 | 12,690,289 | 0 |
| `render-cpu/full` | 882.0 / 882 | 790,173 | 12,690,289 | 0 |
| `render-cpu/photo-cold` | 36.0 / 36 | 4,325,321 | 12,578,261 | 0 |
| `render-cpu/photo-revisit` | 13.0 / 13 | 20,541 | 12,646,705 | 0 |
| `split/resize` | 806.7 / 979 | 178,146 | 1,837,489 | 0 |
| `table/cell` | 1,214.6 / 1,227 | 41,969 | 4,744,811 | 1,418,326 |
| `table/jump` | 4,084.3 / 4,090 | 587,015 | 6,190,233 | 1,408,432 |
| `table/scroll` | 2,279.2 / 2,282 | 232,279 | 5,559,907 | 1,467,229 |
| `table/select` | 1,559.4 / 1,569 | 84,598 | 4,793,535 | 2,474,662 |
| `tabs/switch` | 1,160.8 / 1,168 | 232,025 | 1,547,571 | 0 |
| `text/shape-cold` | 3,800.0 / 3,800 | 1,463,863 | 270,817 | 0 |
| `text/shape-warm` | 100.0 / 100 | 3,290 | 1,744,901 | 0 |
| `text/wrap-resize` | 128.6 / 9,258 | 73,175 | 188,392,442 | 6,032,140 |
| `tree/scroll` | 714.9 / 727 | 82,800 | 18,266,536 | 342,466 |
| `tree/select` | 471.8 / 474 | 33,640 | 18,262,996 | 4,587 |
| `tree/toggle` | 1,270.0 / 1,271 | 4,558,179 | 18,626,924 | 0 |

## Targets at the baseline

From `python performance/targets.py` with the values above in
[targets.toml](targets.toml).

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
| `memory.heap.minimal` | Glassmere live heap of a minimal application | 0.8964 MiB | 8 MiB | - | TARGET_MET | medium |
| `memory.gpu.dedicated` | Dedicated GPU memory, minimal application | - | 64 MiB | 32 MiB | NOT_MEASURED | - |
| `memory.window.additional` | Private working set per additional simple window (slope of 1, 2, 5, 10 windows) | - | 5 MiB | 2 MiB | NOT_MEASURED | - |
| `memory.table.1m` | Live heap of the 1,000,000-row table, inclusive of the model | 5.302 MiB | 20 MiB | - | TARGET_MET | medium |
| `memory.tree.100k` | Live heap of the 100,000-node tree, inclusive of the model | 17.42 MiB | 20 MiB | - | TARGET_MET | medium |
| `memory.widgets.10k` | Live heap of 10,000 realized simple widgets | 52.51 MiB | 16 MiB | - | TARGET_NOT_MET | medium |
| `idle.cpu` | Idle process CPU, percent of one logical core (cycle counter) | - | 0.1 percent | 0.01 percent | NOT_MEASURED | - |
| `idle.cpu.software` | Idle process CPU, percent of one logical core, CPU renderer | - | 0.1 percent | 0.01 percent | NOT_MEASURED | - |
| `idle.wakeups` | Thread wakeups (context switches in) per second while idle | - | 1 per_s | - | NOT_MEASURED | - |
| `idle.redraws` | Framework-driven redraws and GPU submissions while idle | - | pass | - | NOT_MEASURED | - |
| `idle.allocations` | Heap allocations per idle frame | 0 count | 0 count | - | TARGET_MET | medium |
| `idle.power` | Idle power over the OS idle baseline | - | 0.5 W | - | BLOCKED_BY_PLATFORM | - |
| `frame.typical.cpu` | UI CPU processing p95 of a typical frame | 0.9094 ms | 2 ms | 1 ms | STRETCH_TARGET_MET | medium |
| `frame.typical.total` | Typical active frame processing p95 at 1440p (CPU + GPU, overlapping) | - | 4 ms | 2 ms | NOT_MEASURED | - |
| `frame.typical.gpu` | GPU execution p95 of a typical frame at 1440p | - | 2 ms | 1 ms | NOT_MEASURED | - |
| `frame.missed` | Missed frame deadlines under steady typical load at 144 Hz | - | 0.1 percent | 0.01 percent | NOT_MEASURED | - |
| `frame.stalls` | Framework frame stalls above 50 ms in steady state | - | 0 count | - | NOT_MEASURED | - |
| `input.dispatch` | Pointer event dispatch p95 (no frame) | 4.7 us | 100 us | - | TARGET_MET | medium |
| `input.hit_test` | Hit test of a pointer move p95 | 4.7 us | 50 us | - | TARGET_MET | low |
| `input.key` | Keyboard event processing p95 (no frame) | 103.2 us | 100 us | - | TARGET_NOT_MET | medium |
| `input.pointer_to_state` | Pointer event to updated UI state p95 (event and the frame it causes) | 0.06955 ms | 0.5 ms | - | TARGET_MET | low |
| `input.to_submission` | Input event to render submission p95 | - | 4 ms | 2 ms | NOT_MEASURED | - |
| `input.photon.144` | Physical input-to-photon latency p95 at 144 Hz | - | 20 ms | - | BLOCKED_BY_PLATFORM | - |
| `input.photon.240` | Physical input-to-photon latency p95 at 240 Hz | - | 12 ms | - | BLOCKED_BY_PLATFORM | - |
| `reconcile.unchanged.layout` | Layout work in a frame whose declaration changed nothing | - | pass | - | NOT_MEASURED | - |
| `reconcile.unchanged.paint` | Paint regenerated for unchanged subtrees | - | 0 count | - | NOT_MEASURED | - |
| `reconcile.unchanged.allocations` | Allocations of a fully unchanged frame (declared, nothing changed) | 2723 count | 0 count | - | TARGET_NOT_MET | medium |
| `reconcile.identical.10k` | Identical view reconciliation, 10,000 widgets, p95 (declare and reconcile) | 20.5 ms | 0.25 ms | - | TARGET_NOT_MET | medium |
| `reconcile.local.10k` | Localized update in a 10,000-widget tree p95 | 20.9 ms | 0.25 ms | - | TARGET_NOT_MET | medium |
| `reconcile.local.100k` | Localized update in a 100,000-widget tree p95 | 255.5 ms | 0.5 ms | - | TARGET_NOT_MET | medium |
| `reconcile.full.10k` | Full reconciliation of 10,000 simple nodes p95 (every row's text new) | 18.91 ms | 3 ms | - | TARGET_NOT_MET | medium |
| `reconcile.bookkeeping` | Incremental invalidation bookkeeping p95 | 0.06955 ms | 0.1 ms | - | TARGET_MET | low |
| `reconcile.keyed.single` | Keyed insertion or removal of one node p95 (10,000 labels) | 13.14 ms | 0.1 ms | - | TARGET_NOT_MET | medium |
| `layout.100` | Layout of 100 simple widgets p95 (layout phase, every text new) | 0.013 ms | 0.1 ms | - | TARGET_MET | medium |
| `layout.1000` | Layout of 1,000 simple widgets p95 | 0.0873 ms | 0.5 ms | - | TARGET_MET | medium |
| `layout.10000` | Layout of 10,000 simple widgets p95 | 2.792 ms | 3 ms | - | TARGET_MET | medium |
| `layout.local` | Localized layout update p95 | 0.0001 ms | 0.25 ms | - | TARGET_MET | low |
| `layout.cached` | Cached layout reuse overhead p95 | 0.0001 ms | 0.05 ms | - | TARGET_MET | medium |
| `layout.resize` | Typical workspace resize p95 (whole frame) | 1.367 ms | 2 ms | - | TARGET_MET | medium |
| `paint.1000` | Paint generation for 1,000 simple widgets p95 (paint phase) | 0.02185 ms | 0.5 ms | - | TARGET_MET | medium |
| `paint.10000` | Paint generation for 10,000 simple widgets p95 | 0.5205 ms | 2 ms | - | TARGET_MET | medium |
| `paint.local` | Localized paint regeneration p95 | 0.0132 ms | 0.25 ms | - | TARGET_MET | medium |
| `gpu.1440p` | Typical UI GPU execution p95 at 2560x1440 | - | 2 ms | - | NOT_MEASURED | - |
| `gpu.4k` | Typical UI GPU execution p95 at 3840x2160 | - | 4 ms | - | BLOCKED_BY_PLATFORM | - |
| `gpu.unchanged_upload` | Bytes uploaded to the GPU for unchanged paint data | - | 0 bytes | - | NOT_MEASURED | - |
| `table.scroll.mean` | 1,000,000-row table, steady scrolling, mean | 0.5733 ms | 0.5 ms | - | TARGET_NOT_MET | medium |
| `table.scroll.p95` | 1,000,000-row table, steady scrolling, p95 | 0.5958 ms | 1 ms | - | TARGET_MET | medium |
| `table.jump.mean` | 1,000,000-row table, random viewport jump, mean | 0.9132 ms | 0.75 ms | - | TARGET_NOT_MET | medium |
| `table.jump.p95` | 1,000,000-row table, random viewport jump, p95 | 0.9461 ms | 1.5 ms | - | TARGET_MET | medium |
| `table.cell` | Single visible cell update p95 | 0.3215 ms | 0.1 ms | - | TARGET_NOT_MET | medium |
| `table.select` | Selection change p95 | 0.4605 ms | 0.25 ms | - | TARGET_NOT_MET | medium |
| `table.realized` | Realized rows proportional to the viewport plus bounded overscan | - | pass | - | NOT_MEASURED | - |
| `tree.scroll.mean` | 100,000-node tree, steady scrolling, mean | 0.1983 ms | 0.15 ms | - | TARGET_NOT_MET | medium |
| `tree.scroll.p95` | 100,000-node tree, steady scrolling, p95 | 0.2062 ms | 0.5 ms | - | TARGET_MET | medium |
| `tree.toggle.mean` | Expand/collapse of a branch, mean | 5.522 ms | 2 ms | 1 ms | TARGET_NOT_MET | medium |
| `tree.toggle.p95` | Expand/collapse of a branch, p95 | 5.941 ms | 4 ms | - | TARGET_NOT_MET | medium |
| `tree.select` | Selection change p95 | 0.1533 ms | 0.1 ms | - | TARGET_NOT_MET | medium |
| `text.type.3mb` | Typing in the 3.2 MB document, mean | 31.92 us | 20 us | - | TARGET_NOT_MET | medium |
| `text.type.10mb` | Typing in a 10 MB document, p95 | 0.03455 ms | 0.25 ms | - | TARGET_MET | medium |
| `text.delete` | Localized deletion p95 | 0.03505 ms | 0.25 ms | - | TARGET_MET | medium |
| `text.cursor` | Cursor movement p95 | 0.03675 ms | 0.1 ms | - | TARGET_MET | medium |
| `text.scroll` | Viewport scrolling p95 | 0.05665 ms | 0.5 ms | - | TARGET_MET | medium |
| `text.select` | Selection update p95 | 0.05755 ms | 0.1 ms | - | TARGET_MET | medium |
| `text.visible_layout` | Visible text layout of a wrapped page p95 | 0.0855 ms | 1 ms | - | TARGET_MET | medium |
| `text.glyph_lookup` | Allocations of a cached shaping lookup | 100 count | 0 count | - | TARGET_NOT_MET | medium |
| `animation.400.mean` | 400 animated elements, mean | 0.06063 ms | 0.4 ms | - | TARGET_MET | medium |
| `animation.400.p95` | 400 animated elements, p95 | 0.05895 ms | 0.8 ms | - | TARGET_MET | medium |
| `animation.1000` | 1,000 animated elements, p95 | 0.1032 ms | 2 ms | - | TARGET_MET | medium |
| `animation.10000` | 10,000 animated elements, p95 | 2.75 ms | 6 ms | - | TARGET_MET | medium |
| `animation.allocations` | Allocations per frame of a fixed animation workload (frames that do not declare) | - | 0 count | - | NOT_MEASURED | - |
| `alloc.scroll` | Allocations per frame of steady wheel scrolling (nothing declared) | 161.4 count | 0 count | - | TARGET_NOT_MET | medium |
| `alloc.incremental.count` | Allocations of a typical incremental update | 2729 count | 10 count | - | TARGET_NOT_MET | medium |
| `alloc.incremental.bytes` | Bytes allocated by a typical incremental update | 55136 bytes | 4096 bytes | - | TARGET_NOT_MET | medium |
| `alloc.hover` | Allocations of a hover change (no declaration) | 20.67 count | 0 count | - | TARGET_NOT_MET | medium |
| `windows.ten.idle` | Ten simple windows idle: CPU percent of one core | - | 0.1 percent | - | NOT_MEASURED | - |
| `windows.tab_switch` | Tab switch UI processing p95 | 0.3596 ms | 1 ms | - | TARGET_MET | medium |
| `windows.panel_resize` | Panel resize UI processing p95 | 0.3318 ms | 2 ms | - | TARGET_MET | medium |
| `windows.docking` | Docking operation UI processing p95 | - | 4 ms | - | NOT_MEASURED | - |
| `software.local_repaint` | Localized repaint p95 (one row damaged, 1200x800) | 0.09765 ms | 2 ms | - | TARGET_MET | medium |
| `software.full.1080p` | Full typical software frame p95 at 1920x1080 | - | 16.67 ms | 8.33 ms | NOT_MEASURED | - |
| `size.gpu` | Stripped release executable, GPU-enabled (default features) | - | 10 MB | 7 MB | NOT_MEASURED | - |
| `size.software` | Stripped release executable, software renderer only | - | 5 MB | 3 MB | NOT_MEASURED | - |
| `stability.growth` | Post-warm-up live memory growth | - | 1 MiB | - | NOT_MEASURED | - |
| `stability.headless.growth` | Heap growth over the sampled steps of every headless scenario | 657385385 bytes | 0 bytes | - | TARGET_NOT_MET | medium |

93 targets: BLOCKED_BY_PLATFORM 4, NOT_MEASURED 32, STRETCH_TARGET_MET 1, TARGET_MET 33, TARGET_NOT_MET 23.
