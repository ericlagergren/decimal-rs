"""Compare two add.rs release binaries on one logical CPU under Linux."""

import csv
import math
import os
import random
import statistics
import sys

os.sched_setaffinity(0, {6})
rng = random.Random(7219)
left, right, destination = sys.argv[1:4]
cases = sys.argv[4:] or ["Bid32"]
iterations = 1_500_000


def trial(path, case):
    """One fresh process, including startup and parsing in both builds."""
    pid = os.posix_spawn(path, [path, case, str(iterations)], os.environ)
    _, status, usage = os.wait4(pid, 0)
    assert status == 0
    return (usage.ru_utime + usage.ru_stime) * 1e9 / iterations


with open(destination, "w", newline="") as f:
    writer = csv.writer(f, lineterminator="\n")
    writer.writerow(["case", "block", "order", "before_ns", "after_ns"])
    for case in cases:
        ratios = []
        for i in range(-2, 96 if len(cases) == 1 else 32):
            order = rng.randrange(2)
            p, q = (left, right) if order == 0 else (right, left)
            first = trial(p, case)
            second = trial(q, case)
            third = trial(q, case)
            fourth = trial(p, case)
            if i < 0:
                continue
            a, b = (first + fourth) / 2, (second + third) / 2
            x, y = (a, b) if order == 0 else (b, a)
            writer.writerow([case, i, order, round(x, 6), round(y, 6)])
            ratios.append(y / x)
        ratios.sort()
        n = len(ratios)
        # Invert the two-sided binomial sign test for the population median.
        k = next(i for i in range(n // 2)
                 if sum(math.comb(n, j) for j in range(i + 1)) / 2**n > 0.025)
        print(case, statistics.median(ratios), ratios[k - 1], ratios[-k])
