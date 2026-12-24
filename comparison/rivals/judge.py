"""Compare the output of `check` with exact fractions, or mpmath for functions."""

import re
import sys
from collections import defaultdict
from decimal import Decimal, getcontext
from fractions import Fraction

import mpmath

mpmath.mp.dps = 60
getcontext().prec = 100
FUNCTIONS = {"exp": mpmath.exp, "ln": mpmath.log, "sin": mpmath.sin, "sqrt": mpmath.sqrt}


def exact(op, a, b):
    if op in FUNCTIONS:
        return Fraction(Decimal(mpmath.nstr(FUNCTIONS[op](mpmath.mpf(a)), 55)))
    x = Fraction(a)
    if op == "add":
        return x + Fraction(b)
    if op == "mul":
        return x * Fraction(b)
    return x / Fraction(b) if op == "div" else x


def right(group, op, a, b, result):
    if op == "cmp":
        x, y = Fraction(a), Fraction(b)
        return ("Less" if x < y else "Greater" if x > y else "Equal") in result
    # fixed-num groups its digits.
    z = Decimal(result.replace("_", "").replace(",", ""))
    exponent = z.as_tuple().exponent
    # A fixed type can print fewer places than it stores.
    if places := re.search(r" s(\d+)|numeric \d+,(\d+)", group):
        exponent = -int(places[1] or places[2])
    return abs(Fraction(z) - exact(op, a, b)) * 2 <= Fraction(10) ** exponent


rows = defaultdict(lambda: [0, 0, 0, None])
with open(sys.argv[1]) as lines:
    for line in lines:
        group, op, work, lib, a, b, result = line.rstrip("\n").split("\t")
        row = rows[group, op, work, lib]
        row[0] += 1
        if result == "none":
            row[1] += 1
        elif not right(group, op, a, b, result):
            row[2] += 1
            row[3] = row[3] or (a, b, result)

clean = 0
for key, (total, errors, wrong, example) in rows.items():
    if errors or wrong:
        print(f"{', '.join(key)}: {total} results, {errors} errors, {wrong} not nearest {example or ''}")
    else:
        clean += 1
print(f"{clean} of {len(rows)} rows are correctly rounded without errors")
