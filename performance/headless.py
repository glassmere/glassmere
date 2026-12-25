#!/usr/bin/env python3
"""Headless scenario timings in fresh processes, in a randomized order.

Each round runs every chosen scenario once, in its own process of the
`profile` runner (`--samples`), in an order shuffled from a fixed seed. With
`--baseline-exe`, each scenario of a round runs once on each executable, in a
random order within the pair, and the report gives the median of the per-pair
ratios with a bootstrap interval. Where an executable file lies moves its
timings by several percent on Windows, so each build runs from `--copies`
copies under different names, one per round in turn. See
performance/BENCHMARK_METHODOLOGY.md.

    python performance/headless.py --out performance/raw/<run> --rounds 30
    python performance/headless.py --out ... --filter form/ table/
    python performance/headless.py --out ... --exe new.exe --baseline-exe old.exe

Standard library only.
"""

import argparse
import os
import random
import shutil
import statistics
import subprocess
import sys
import tempfile

DEFAULT_EXE = os.path.join("target", "profiling", "profile" + (".exe" if os.name == "nt" else ""))


def scenarios(exe):
    out = subprocess.run([exe, "--list"], check=True, capture_output=True, text=True).stdout
    return [line.split()[0] for line in out.splitlines() if line.strip()]


def run_one(exe, name, samples, warmup):
    """One process: the `name=value` fields of its summary line."""
    command = [exe, name, "--samples", str(samples), "--warmup", str(warmup)]
    out = subprocess.run(command, check=True, capture_output=True, text=True).stdout.split()
    if not out or out[0] != name:
        raise RuntimeError(f"unexpected output for {name}: {out[:3]}")
    fields = {}
    for token in out[1:]:
        key, _, value = token.partition("=")
        fields[key] = value
    return fields


def bootstrap(values, statistic, rounds=2000, seed=7):
    """A 95% percentile interval of `statistic` over resampled `values`."""
    generator = random.Random(seed)
    estimates = sorted(
        statistic([generator.choice(values) for _ in values]) for _ in range(rounds)
    )
    return estimates[int(0.025 * rounds)], estimates[int(0.975 * rounds) - 1]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--out", required=True, help="directory for raw.txt and summary.csv")
    parser.add_argument("--exe", default=DEFAULT_EXE)
    parser.add_argument("--baseline-exe", help="compare with this build, in adjacent pairs")
    parser.add_argument("--rounds", type=int, default=30, help="fresh processes per scenario")
    parser.add_argument("--samples", type=int, default=300, help="steps timed per process")
    parser.add_argument("--warmup", type=int, default=32)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--filter", nargs="*", default=[], help="scenario name prefixes")
    parser.add_argument("--copies", type=int, default=10,
                        help="copies of each executable, used in turn; 0 runs the given files")
    options = parser.parse_args()
    if options.rounds < 2 or options.samples < 1 or options.warmup < 0 or options.copies < 0:
        parser.error("use at least 2 rounds, 1 sample and a nonnegative warm-up and copy count")

    # Windows does not search a relative path written with forward slashes.
    options.exe = os.path.abspath(options.exe)
    names = [name for name in scenarios(options.exe)
             if not options.filter or any(name.startswith(prefix) for prefix in options.filter)]
    builds = {"candidate": options.exe}
    if options.baseline_exe:
        options.baseline_exe = os.path.abspath(options.baseline_exe)
        builds["baseline"] = options.baseline_exe
        if scenarios(options.baseline_exe) != scenarios(options.exe):
            names = [name for name in names if name in scenarios(options.baseline_exe)]
    if not names:
        parser.error("no scenario matches")

    os.makedirs(options.out, exist_ok=True)
    copies = tempfile.mkdtemp(prefix="glassmere-headless-") if options.copies else None
    try:
        run(options, names, builds, copies)
    finally:
        if copies:
            shutil.rmtree(copies, ignore_errors=True)


def run(options, names, builds, copies):
    files = {}
    for build, exe in builds.items():
        files[build] = [exe]
        if copies:
            files[build] = [shutil.copy2(exe, os.path.join(copies, f"{build}-{i}{os.path.splitext(exe)[1]}"))
                            for i in range(options.copies)]
    generator = random.Random(options.seed)
    results = {build: {name: [] for name in names} for build in builds}
    with open(os.path.join(options.out, "raw.txt"), "w", encoding="utf-8") as raw:
        raw.write(f"# seed={options.seed} rounds={options.rounds} samples={options.samples} "
                  f"warmup={options.warmup} copies={options.copies} builds={builds}\n")
        for round_ in range(options.rounds):
            order = names[:]
            generator.shuffle(order)
            for name in order:
                pair = list(builds)
                generator.shuffle(pair)
                for build in pair:
                    copy = round_ % len(files[build])
                    fields = run_one(files[build][copy], name, options.samples, options.warmup)
                    results[build][name].append(fields)
                    raw.write(f"round={round_} build={build} copy={copy} {name} "
                              + " ".join(f"{key}={value}" for key, value in fields.items()) + "\n")
            raw.flush()
            print(f"round {round_ + 1}/{options.rounds} done", file=sys.stderr)

    header = ["scenario", "processes", "mean_us_median", "mean_us_ci_low", "mean_us_ci_high",
              "p50_us_median", "p95_us_median", "p99_us_median", "max_us_max", "sd_of_means_us",
              "allocs_mean", "allocs_max", "bytes_mean", "heap_warm", "heap_growth_max",
              "declare_us", "layout_us", "paint_us", "declare_p95_us", "layout_p95_us", "paint_p95_us"]
    if "baseline" in builds:
        write_summary(os.path.join(options.out, "summary-baseline.csv"), header, names,
                      results["baseline"], None)
        header += ["ratio_median", "ratio_ci_low", "ratio_ci_high"]
    lines = write_summary(os.path.join(options.out, "summary.csv"), header, names,
                          results["candidate"], results.get("baseline"))
    print("\n".join(lines))


def write_summary(path, header, names, results, baseline):
    lines = [",".join(header)]
    for name in names:
        runs = results[name]
        means = [float(run["mean_us"]) for run in runs]
        low, high = bootstrap(means, statistics.median)
        median_of = lambda key: statistics.median(float(run[key]) for run in runs)
        row = [name, str(len(runs)), f"{statistics.median(means):.3f}", f"{low:.3f}", f"{high:.3f}",
               f"{median_of('p50_us'):.3f}", f"{median_of('p95_us'):.3f}", f"{median_of('p99_us'):.3f}",
               f"{max(float(run['max_us']) for run in runs):.3f}", f"{statistics.stdev(means):.3f}",
               f"{median_of('allocs_mean'):.2f}", str(max(int(run['allocs_max']) for run in runs)),
               f"{median_of('bytes_mean'):.1f}", f"{median_of('heap_warm'):.0f}",
               str(max(int(run['heap_growth']) for run in runs)),
               f"{median_of('declare_us'):.3f}", f"{median_of('layout_us'):.3f}", f"{median_of('paint_us'):.3f}",
               f"{median_of('declare_p95_us'):.3f}", f"{median_of('layout_p95_us'):.3f}",
               f"{median_of('paint_p95_us'):.3f}"]
        if baseline:
            # Round i of each build ran next to each other, so pair them.
            base = [float(run["mean_us"]) for run in baseline[name]]
            ratios = [new / old for new, old in zip(means, base)]
            low, high = bootstrap(ratios, statistics.median)
            row += [f"{statistics.median(ratios):.4f}", f"{low:.4f}", f"{high:.4f}"]
        lines.append(",".join(row))
    with open(path, "w", encoding="utf-8") as summary:
        summary.write("\n".join(lines) + "\n")
    return lines


if __name__ == "__main__":
    main()
