"""Report per-cell medians, in ns/op, without pooling input families."""
import csv
from statistics import median
import sys

groups = {}
for row in csv.DictReader(sys.stdin):
    key = row['family'], row['bits'], row['op']
    cell = groups.setdefault(key, {}).setdefault(row['library'], [])
    cell.append(float(row['ns_per_op']))
assert groups
for key, libs in groups.items():
    assert all(len(samples) == 11 for samples in libs.values())
    print('RESULT', *key, *(f'{lib}={median(xs):.2f}' for lib, xs in sorted(libs.items())))
