"""Recheck every decNumber disagreement using the Python libmpdec backend."""
from collections import Counter
import decimal as d
import os
import re
import sys

names = dict(divideint="divide_int", remaindernear="remainder_near",
             squareroot="sqrt", reduce="normalize", nextminus="next_minus",
             nextplus="next_plus", nexttoward="next_toward",
             tointegral="to_integral_value", tointegralx="to_integral_exact")


def flags(values):
    result = {v.replace("_", "").upper() for v in values}
    # Python coalesces both specific division conditions.
    for condition in ("DIVISIONIMPOSSIBLE", "DIVISIONUNDEFINED"):
        if condition in result:
            result.remove(condition)
            result.add("INVALIDOPERATION")
    return result


def vectors(source):
    for precision in source:
        header = [precision] + [next(source) for _ in range(4)]
        p, e, lo, mode, clamp = [line.split()[1] for line in header]
        yield next(source).split(), int(p), int(e), int(lo), mode, int(clamp)


cases, log = sys.argv[1:]
differences = {}
with open(log) as results:
    for line in results:
        if re.match(r"^f[0-9]+ .* -> .* \| ", line):
            differences[line.split()[0]] = line.strip()
        if line.startswith("Ran "):
            summary = line.strip()

if not differences or sum(map(int, re.findall(r'": (\d+)', summary))) != len(differences):
    raise SystemExit("incomplete failure log")
counts = Counter()
unresolved = 0
with open(cases) as source:
    for tokens, p, e, lo, mode, clamp in vectors(source):
        index, op = tokens[:2]
        if index not in differences:
            continue
        line = differences.pop(index)
        arrow = tokens.index("->")
        args = list(map(d.Decimal, tokens[2:arrow]))
        c = d.Context(prec=p, Emax=e, Emin=lo, clamp=clamp,
                      rounding=getattr(d, "ROUND_" + mode.upper()), traps=[])
        value = getattr(c, names.get(op, op))(*args)
        reference = str(value), flags(k.__name__ for k, v in c.flags.items() if v)
        got = line.split(" | ")[1].split(" [p=")[0]
        rust = got.split()[0], flags(re.findall('"([A-Z_]+)"', got))
        oracle = tokens[arrow + 1], flags(tokens[arrow + 2:])
        side = "Rust" if reference == rust else "decNumber" if reference == oracle else "neither"
        counts[side] += 1
        # Only resolve a last-place math disagreement when flags match
        # and both direct and higher-precision libmpdec agree with Rust.
        ok = False
        if (side == "Rust" and op in ("ln", "log10", "exp", "power")
                and value.is_finite() and oracle[1] == rust[1] == {"INEXACT", "ROUNDED"}):
            high = c.copy()
            high.prec += 100
            high.clamp = 0
            rounded = c.plus(getattr(high, op)(*args))
            ulp = d.Decimal((0, (1,), value.as_tuple().exponent))
            delta = high.subtract(value, d.Decimal(oracle[0])).copy_abs()
            ok = str(rounded) == rust[0] and delta <= ulp
        if not ok:
            unresolved += 1
            if unresolved <= 10 or os.getenv("VERBOSE"):
                print(line, "Python", reference, "emax", e, "clamp", clamp)
if differences:
    raise SystemExit("unmatched diagnostic")
print(summary)
print("libmpdec agrees with", dict(counts), "unresolved", unresolved)
if unresolved or os.getenv("STRICT"):
    raise SystemExit(1)
