"""Generate GDA vectors for every operation, with results from libmpdec.

Usage: libmpdec.py SEED COUNT [words]. The output is a decTest file. By
default contexts vary in precision and range. With `words` they match the
five interchange widths, so that the native kernels run too.

Python's decimal module wraps libmpdec, which is independent of decNumber
and of the published vectors. This covers the operations that fuzz.py omits.
"""
import decimal as d
import random
import sys

seed, count = map(int, sys.argv[1:3])
words = sys.argv[3:] == ["words"]
rng = random.Random(seed)
pick = rng.choice

# Vector name, number of operands and the method of decimal.Context.
OPS = {
    "abs": (1, "abs"), "add": (2, "add"), "and": (2, "logical_and"),
    "class": (1, "number_class"), "compare": (2, "compare"),
    "comparesig": (2, "compare_signal"), "comparetotal": (2, "compare_total"),
    "comparetotmag": (2, "compare_total_mag"), "copyabs": (1, "copy_abs"),
    "copynegate": (1, "copy_negate"), "copysign": (2, "copy_sign"),
    "divide": (2, "divide"), "divideint": (2, "divide_int"), "exp": (1, "exp"),
    "fma": (3, "fma"), "invert": (1, "logical_invert"), "ln": (1, "ln"),
    "log10": (1, "log10"), "logb": (1, "logb"), "max": (2, "max"),
    "maxmag": (2, "max_mag"), "min": (2, "min"), "minmag": (2, "min_mag"),
    "minus": (1, "minus"), "multiply": (2, "multiply"),
    "nextminus": (1, "next_minus"), "nextplus": (1, "next_plus"),
    "nexttoward": (2, "next_toward"), "or": (2, "logical_or"),
    "plus": (1, "plus"), "quantize": (2, "quantize"),
    "reduce": (1, "normalize"), "remainder": (2, "remainder"),
    "remaindernear": (2, "remainder_near"), "rotate": (2, "rotate"),
    "samequantum": (2, "same_quantum"), "scaleb": (2, "scaleb"),
    "shift": (2, "shift"), "squareroot": (1, "sqrt"),
    "subtract": (2, "subtract"), "toeng": (1, None), "tosci": (1, None),
    "tointegral": (1, "to_integral_value"),
    "tointegralx": (1, "to_integral_exact"), "xor": (2, "logical_xor"),
}
MODES = ["half_up", "half_even", "half_down", "up", "down", "floor", "ceiling", "05up"]
SIGNALS = {
    d.Clamped: "Clamped", d.DivisionByZero: "Division_by_zero",
    d.Inexact: "Inexact", d.InvalidOperation: "Invalid_operation",
    d.Overflow: "Overflow", d.Rounded: "Rounded", d.Subnormal: "Subnormal",
    d.Underflow: "Underflow",
}


def number(p, e, limit):
    """Favor ties, carries, long coefficients and the exponent bounds."""
    sign = pick(["", "-"])
    if rng.random() < 0.08:
        payload = rng.randrange(1, 10 ** max(1, p - 1))
        return sign + pick(["Infinity", "NaN", f"NaN{payload}", "sNaN", f"sNaN{payload}"])
    n = min(limit, pick([1, 2, max(1, p - 1), p, p + 1, p + 2, 2 * p, rng.randint(1, 3 * p + 1)]))
    m = pick([rng.randrange(10**n), 10**n - 1, 10 ** (n - 1), 5 * 10 ** (n - 1), 0,
              int("1" * n), int("9" * (n - 1) + "5"), 10 ** (n - 1) + 5])
    x = pick([0, -1, 1, -n, -p, rng.randint(-p, p), rng.randint(-e - 2 * p, e + p),
              e - n + 1, e - n + 2, -e - p + 1, -e - p + 2, -e - n + 1, -e - n + 2,
              e - p + 1, e - p + 2])
    if limit == p:
        x = max(2 - e - p, min(e - p + 1, x))
    return f"{sign}{m}E{x}"


def operands(op, p, e):
    # A word cannot hold a wider operand, so generate only what fits.
    a = [number(p, e, p if words and op != "tosci" else 3 * p + 1) for _ in range(OPS[op][0])]
    if op in ("and", "or", "xor", "invert") and rng.random() < 0.8:
        width = p if words else p + 2
        a = ["".join(pick("01") for _ in range(rng.randint(1, width))) for _ in a]
    if op in ("shift", "rotate") and rng.random() < 0.85:
        a[1] = str(rng.randint(-p - 1, p + 1))
    if op == "scaleb" and rng.random() < 0.8:
        bound = 2 * (e + p)
        a[1] = str(pick([rng.randint(-bound - 1, bound + 1), rng.randint(-9, 9),
                         bound, -bound, bound + 1]))
    if len(a) == 2 and rng.random() < 0.1:
        a[1] = pick([a[0], a[0][1:] if a[0][0] == "-" else "-" + a[0]])
    if op == "fma" and not words and rng.random() < 0.3 and all(c not in "".join(a) for c in "NI"):
        exact = d.Context(prec=999, Emax=99999, Emin=-99999)
        a[2] = str(exact.multiply(d.Decimal(a[0]), d.Decimal(a[1])).copy_negate())
    if op == "tosci" and rng.random() < 0.1:
        a[0] = pick(["1", "-1", "0"]) + pick(["E+", "E-"]) + str(rng.randrange(10**40))
    return a


def conditions(op, v, c):
    """Restore the detailed division conditions that Python combines."""
    names = [SIGNALS[k] for k, raised in c.flags.items() if raised and k in SIGNALS]
    if op in ("tosci", "toeng"):
        # Only a diagnostic too long for the precision is malformed here.
        return " ".join(names).replace("Invalid_operation", "Conversion_syntax")
    if "Invalid_operation" in names and len(v) == 2 and v[0].is_finite() and v[1].is_finite():
        detail = None
        if op in ("divide", "divideint", "remainder", "remaindernear"):
            if not v[1]:
                detail = None if v[0] else "Division_undefined"
            else:
                detail = "Division_impossible"
        if detail:
            names[names.index("Invalid_operation")] = detail
    return " ".join(names)


previous = None
for i in range(count):
    op = pick(list(OPS))
    if words:
        p, e = pick([(7, 96), (16, 384), (25, 1536), (34, 6144), (70, 1572864)])
        low, clamp = 1 - e, 1
        if op in ("exp", "ln", "log10") and p == 70:
            continue
    else:
        p = pick([1, 2, 3, 7, 9, 16, 34])
        e = max(p, pick([9, 96, 384, 999]))
        low, clamp = pick([-e, 1 - e]), rng.randrange(2)
    # At one digit libmpdec omits the flags of an underflow to zero, which
    # the specification describes as adding an infinitesimal.
    if op == "nexttoward" and p == 1:
        continue
    mode = pick(MODES)
    c = d.Context(prec=p, Emax=e, Emin=low, clamp=clamp, rounding="ROUND_" + mode.upper(), traps=[])
    a = operands(op, p, e)
    if op in ("tosci", "toeng"):
        v = []
        x = c.create_decimal(a[0])
        z = str(x) if op == "tosci" else c.to_eng_string(x)
    else:
        v = [d.Decimal(s) for s in a]
        z = getattr(c, OPS[op][1])(*v)
        z = int(z) if isinstance(z, bool) else z
    header = (p, e, low, clamp, mode)
    if header != previous:
        print(f"precision: {p}\nmaxExponent: {e}\nminExponent: {low}\nclamp: {clamp}\nrounding: {mode}")
        previous = header
    print(f"m{i} {op} {' '.join(a)} -> {z} {conditions(op, v, c)}")
