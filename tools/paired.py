"""Run the same arithmetic workload on a PR and its base."""
import csv
from pathlib import Path
import random
from statistics import median
import subprocess
import sys

suite, base, head = sys.argv[1:]
# Each driver keeps its own operands, so that results stay comparable.
COEFF = {"mul", "divide", "inverse"}
rng = random.Random(0x172E if suite in COEFF else 0x19AB)
ratios = {}
with Path("paired.csv").open("w") as f:
    w = csv.writer(f)
    w.writerow(["op","n","m","trial","seed","base_ns","head_ns","speedup"])
    for trial in range(20):
        seed = str(rng.randrange(1,2**64))
        order = [base,head]
        if trial % 2:
            order.reverse()
        observations = {}
        for exe in order:
            rows = subprocess.check_output([exe,suite,seed],text=True).splitlines()
            observations[exe] = [line.split(",",4) for line in rows]
        for a,b in zip(observations[base],observations[head],strict=True):
            assert a[:3] == b[:3] and a[4] == b[4], (trial,a,b)
            shape = tuple(a[:3])
            ratio = float(a[3])/float(b[3])
            ratios.setdefault(shape,[]).append((float(a[3]),float(b[3]),ratio))
            w.writerow([*shape,trial,seed,a[3],b[3],ratio])
print("operation,dividend_or_left,divisor_or_right,base_ns,head_ns,paired_speedup")
for key,v in ratios.items():
    assert len(v)==20
    before,after,ratio=map(median,zip(*v))
    print(*key,before,after,f"{ratio:.3f}",sep=",")
