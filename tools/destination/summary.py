"""Summarize fresh output directories from run.sh as CSV."""
import csv
import statistics
import sys
from collections import defaultdict
from pathlib import Path


def read(path, metric):
    samples = defaultdict(list)
    with path.open() as f:
        for row in csv.DictReader(f):
            key = tuple(row[k] for k in ("case", "digits", "precision", "op", "library"))
            samples[key].append(float(row[metric]))
    expected = 8 if metric == "ns_per_op" else 1
    wide = {("assign-wide", digits, prec, op, lib)
            for digits in ("34", "100", "1000", "4096")
            for prec, op in (("10000000", "mul"), ("16", "div"))
            for lib in ("rust", "mpdec")}
    # Accept the original suite, the wide-only run, or both together.
    found = {k for k in samples if k[0] == "assign-wide"}
    original = len(samples) - len(found)
    if (not samples or (found and found != wide) or original not in (0, 116)
            or any(len(v) != expected for v in samples.values())):
        raise ValueError(f"Incomplete run in {path}")
    return {k: statistics.median(v) for k, v in samples.items()}


if __name__ == "__main__":
    output = csv.writer(sys.stdout)
    output.writerow(("directory", "case", "digits", "precision", "op", "library",
                     "ns_per_op", "allocations_per_256", "processes"))
    for directory in map(Path, sys.argv[1:]):
        counts = read(directory / "counts.csv", "allocations_per_256")
        runs = [read(path, "ns_per_op") for path in sorted(directory.glob("time-*.csv"))]
        if not runs:
            raise ValueError(f"No timings in {directory}")
        if any(run.keys() != counts.keys() for run in runs):
            raise ValueError(f"Mismatched workloads in {directory}")
        for key, count in counts.items():
            ns = statistics.median(run[key] for run in runs)
            output.writerow((directory, *key, f"{ns:.2f}", int(count), len(runs)))
