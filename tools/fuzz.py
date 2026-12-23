"""Deterministic structured fuzzing for the decNumber oracle."""
import random
import sys
import os

seed, count = map(int, sys.argv[1:])
rng = random.Random(seed)
pick = rng.choice
ops = """add subtract multiply divide divideint remainder remaindernear
quantize fma plus minus reduce squareroot nextplus nextminus nexttoward
max min tointegral tointegralx exp ln log10 power""".split()


def operand(p, e):
    sign = pick(["", "-"])
    if rng.randrange(20) == 0:
        return sign + pick(["Infinity", "NaN", "NaN123", "sNaN5"])
    n = pick([1, 2, p, p + 1, 38, 39, 77, rng.randint(1, 120)])
    digits = pick(["9" * n, "1" + "0" * (n - 1), "0", str(rng.randrange(10**n))])
    shift = pick([0, -2, rng.randint(-2 * e, 2 * e), e - len(digits) + 1,
                  2 - e - p, 1 - e - p, 2 - e - len(digits)])
    return f"{sign}{digits}E{shift}"


def bounded(p):
    n = rng.randint(1, p)
    return f"{rng.randrange(1 - 10**n, 10**n)}E{rng.randint(-p, p)}"


profile = os.getenv("PROFILE", "bounded")
if profile not in ("stress", "bounded"):
    raise ValueError(profile)
for i in range(count):
    if profile == "bounded":
        p = pick([7,16,34,50])
        op = ops[i % len(ops)]
        x, y, z = (bounded(p) for _ in range(3))
        if op in ("exp", "ln", "log10", "power"):
            x = f"{rng.randint(-100000,100000)}E-4"
            y = str(rng.randint(-9,9))
        mode = 3 if op in ("exp", "ln", "log10", "squareroot") else rng.randrange(8)
        print(p, 384, mode, rng.randrange(2), op, x, y, z)
        continue
    p = pick([1, 2, 7, 16, 34, 38, 50])
    e = pick([max(p, 9), 96, 384])
    op = ops[i % len(ops)]
    x, y, z = (operand(p, e) for _ in range(3))
    if op == "power":
        y = pick(["0", "1", "-1", "2", "-3", "0.5", "7"])
    if op in ("plus", "minus", "quantize") and rng.randrange(3) == 0:
        x = str(rng.randrange(10**(p-1), 10**p)) + "5E-1"
        y = "1"
    if op == "fma" and rng.randrange(4) == 0:
        x, y, z = "1." + "0" * p + "1", "1", "-1"
    print(p, e, rng.randrange(8), rng.randrange(2), op, x, y, z)
