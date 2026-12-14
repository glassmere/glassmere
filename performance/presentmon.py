"""Missed refreshes and stalls in a PresentMon 2.x CSV of one process.

    python performance/presentmon.py presentmon-stress.csv

The CSV comes from an elevated
`PresentMon --process_id <id> --timed 30 --terminate_after_timed --output_file <csv>`
over `performance/minimal --stress`. The refresh period is the median time
between display changes; a change that came n periods after the one before
missed n - 1 refreshes. A stall is a present more than 50 ms after the one
before it.
"""
import csv
import statistics
import sys


def number(row, key):
    return None if row[key] in ("", "NA") else float(row[key])


def main():
    with open(sys.argv[1], encoding="utf-8-sig") as file:
        rows = list(csv.DictReader(file))
    shown = [number(row, "MsBetweenDisplayChange") for row in rows[1:]]
    shown = [ms for ms in shown if ms]
    period = statistics.median(shown)
    missed = sum(max(0, round(ms / period) - 1) for ms in shown)
    refreshes = sum(max(1, round(ms / period)) for ms in shown)
    stalls = sum(1 for row in rows[1:] if number(row, "MsBetweenPresents") > 50)
    dropped = sum(1 for row in rows if number(row, "MsUntilDisplayed") is None)
    span = (number(rows[-1], "TimeInMs") - number(rows[0], "TimeInMs")) / 1000
    print(f"{len(rows)} presents in {span:.1f} s, refresh {1000 / period:.1f} Hz, "
          f"{missed} of {refreshes} refreshes missed ({100 * missed / refreshes:.3f}%), "
          f"{dropped} presents never shown, {stalls} stalls over 50 ms, "
          f"longest between display changes {max(shown):.2f} ms")


if __name__ == "__main__":
    main()
