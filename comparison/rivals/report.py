"""Print a Markdown table for each input from one or more bench runs."""

import sys
from collections import defaultdict
from statistics import median

OPS = ["add", "mul", "div", "cmp", "parse", "format", "exp", "ln", "sin", "sqrt"]
runs = defaultdict(lambda: defaultdict(lambda: defaultdict(lambda: defaultdict(list))))
for path in sys.argv[1:]:
    with open(path) as lines:
        for line in lines:
            group, op, work, lib, _, ns = line.rstrip("\n").split("\t")
            runs[group, work][lib][op][path].append(float(ns))

for (group, work), libs in sorted(runs.items()):
    ops = [op for op in OPS if any(op in row for row in libs.values())]
    print(f"### {group}, {work}\n\n| | {' | '.join(ops)} |\n|---|{'---:|' * len(ops)}")
    for lib in sorted(libs, key=lambda x: (not x.startswith(("numkit", "decimal-rs")), x)):
        # The median within each process, then across processes.
        cells = [median(median(v) for v in libs[lib][op].values()) for op in ops]
        print(f"| {lib} | {' | '.join(f'{x:.1f}' for x in cells)} |")
    print()
