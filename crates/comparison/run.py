"""Run from crates/comparison/ with GO_DECIMAL_DIR pointing to the pinned module."""
from collections import defaultdict
from decimal import Decimal, getcontext, localcontext
from pathlib import Path
from statistics import median
from subprocess import check_output, run
from tempfile import TemporaryDirectory
import csv
import os
import random

getcontext().prec = 2200
rng = random.Random(481)
factor = int("9876543210" * 25 + "123457")
workloads = [
    ("mixed", "123.45", "2.50", 16),
    ("pair", str(factor * int("3141592653" * 25 + "321321")), str(factor), 780),
    ("recurring", "1", "7", 100),
    ("small", "123.45", "8", 16),
    ("wide", "12345678901234567890123.45", "8", 28),
    ("128d", "1234567890" * 12 + "12345608", "8", 134),
    ("1024d", "1234567890" * 102 + "1208", "8", 1030),
]
jobs = []
for name, a, b, p in workloads:
    libs = ["numkit", "go", "bigdecimal"]
    if name in ("small", "wide", "mixed"):
        libs.extend(["rust_decimal", "net"])
    if name in ("small", "mixed"):
        libs.append("fixed64")
    x, y = Decimal(a), Decimal(b)
    for op, expected in [("add", x + y), ("mul", x * y), ("div", x / y)]:
        if name == "recurring":
            if op != "div":
                continue
            with localcontext() as ctx:
                ctx.prec = p
                expected = x / y
        for lib in libs:
            jobs.append((name, op, lib, a, b, str(p), expected))

run(["cargo", "build", "--locked", "--release"], check=True)
rust = Path(os.getenv("CARGO_TARGET_DIR", "../../target")).absolute() / "release/numkit-comparison"
results = defaultdict(list)
with TemporaryDirectory() as tmp, open("samples.csv", "w", newline="") as output:
    go = Path(tmp) / "bench"
    run(["go", "build", "-o", go, Path("go/main.go").absolute()],
        cwd=os.environ["GO_DECIMAL_DIR"], check=True)
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(["round", "input", "op", "library", "iterations", "elapsed_ns"])
    for i in range(9):
        rng.shuffle(jobs)
        for name, op, lib, a, b, p, expected in jobs:
            binary = go if lib == "go" else rust
            n, ns, value = check_output([binary, lib, op, a, b, p], text=True).split()
            if Decimal(value) != expected:
                raise ValueError((lib, name, op, expected, value))
            writer.writerow([i, name, op, lib, n, ns])
            results[name, op, lib].append(int(ns) / int(n))
        output.flush()
for name, *_ in workloads:
    for op in ("add", "mul", "div"):
        row = [name, op]
        for lib in ("numkit", "go", "bigdecimal", "rust_decimal", "net", "fixed64"):
            times = results[name, op, lib]
            row.append(f"{median(times):.2f}" if times else "—")
        if len(row) > 2 and row[2] != "—":
            print("| " + " | ".join(row) + " |")
