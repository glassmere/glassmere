#!/usr/bin/env python3
"""Checks performance/targets.toml, derives each target's status and prints
the results table of PERFORMANCE_RESULTS.md (or, with --check, only checks).

    python performance/targets.py            # the Markdown table
    python performance/targets.py --check    # exit 1 on a malformed target

A status is derived, never written by hand: NOT_MEASURED without `measured`,
BLOCKED_BY_PLATFORM with `blocked`, else TARGET_NOT_MET, TARGET_MET or
STRETCH_TARGET_MET from the value against `target` and `stretch` (lower is
better for every unit but `check`, which is "pass" or "fail").
Standard library only (Python 3.11 or later, for tomllib).
"""

import os
import sys
import tomllib

UNITS = {"ms", "us", "MiB", "MB", "percent", "per_s", "count", "bytes", "W", "check"}
PLATFORMS = {"headless-win", "win-d3d12", "win-cpu", "any"}
REQUIRED = ("id", "section", "metric", "workload", "platform", "unit", "target")


def status(target):
    if "blocked" in target and "measured" not in target:
        return "BLOCKED_BY_PLATFORM"
    if "measured" not in target:
        return "NOT_MEASURED"
    value = target["measured"]
    if target["unit"] == "check":
        return "TARGET_MET" if value == "pass" else "TARGET_NOT_MET"
    if "stretch" in target and value <= target["stretch"]:
        return "STRETCH_TARGET_MET"
    return "TARGET_MET" if value <= target["target"] else "TARGET_NOT_MET"


def problems(targets):
    seen = set()
    for index, target in enumerate(targets):
        where = target.get("id", f"target {index + 1}")
        for field in REQUIRED:
            if field not in target:
                yield f"{where}: no {field}"
        if target.get("id") in seen:
            yield f"{where}: duplicate id"
        seen.add(target.get("id"))
        if target.get("unit") not in UNITS:
            yield f"{where}: unit {target.get('unit')!r} is not one of {sorted(UNITS)}"
        if target.get("platform") not in PLATFORMS:
            yield f"{where}: platform {target.get('platform')!r} is not one of {sorted(PLATFORMS)}"
        if target.get("unit") == "check":
            if target.get("target") != "pass" or target.get("measured", "pass") not in ("pass", "fail"):
                yield f"{where}: a check targets \"pass\" and measures \"pass\" or \"fail\""
        elif not all(isinstance(target.get(field, 0), (int, float)) for field in ("target", "stretch", "measured")):
            yield f"{where}: target, stretch or measured is not a number"
        elif "target" not in target:
            pass  # reported as a missing field
        elif "stretch" in target and not target["stretch"] <= target["target"]:
            yield f"{where}: stretch is looser than the target"
        if "measured" in target and not {"confidence", "source"} <= target.keys():
            yield f"{where}: a measured value needs confidence and source"
        if target.get("confidence", "low") not in ("low", "medium", "high"):
            yield f"{where}: confidence is low, medium or high"


def table(targets):
    rows = ["| Target | Metric | Measured | Target | Stretch | Status | Confidence |",
            "| --- | --- | --- | --- | --- | --- | --- |"]
    for target in targets:
        unit = "" if target["unit"] == "check" else " " + target["unit"]
        measured = f"{target['measured']}{unit}" if "measured" in target else "-"
        stretch = f"{target['stretch']}{unit}" if "stretch" in target else "-"
        rows.append(f"| `{target['id']}` | {target['metric']} | {measured} | {target['target']}{unit} "
                    f"| {stretch} | {status(target)} | {target.get('confidence', '-')} |")
    counts = {}
    for target in targets:
        counts[status(target)] = counts.get(status(target), 0) + 1
    summary = ", ".join(f"{name} {count}" for name, count in sorted(counts.items()))
    return "\n".join(rows) + f"\n\n{len(targets)} targets: {summary}.\n"


def main():
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "targets.toml")
    with open(path, "rb") as file:
        targets = tomllib.load(file)["target"]
    found = list(problems(targets))
    for problem in found:
        print(problem, file=sys.stderr)
    if found:
        sys.exit(1)
    if "--check" not in sys.argv:
        print(table(targets), end="")


if __name__ == "__main__":
    main()
