"""Generate IEEE rounding cases with directed GNU MPFR 4.2 evaluations.

The runner uses the GNU/Linux libmpfr6 ABI. Inputs that are not exactly
representable in binary are enclosed to 22000 bits. Decimal rounding is
performed independently by libmpdec.
"""

import ctypes as c
import decimal as d
import random

lib = c.CDLL("libmpfr.so.6")
DOWN, UP = 3, 2  # MPFR_RNDD and MPFR_RNDU


class Real(c.Structure):
    _fields_ = [
        ("precision", c.c_long), ("sign", c.c_int),
        ("exponent", c.c_long), ("limbs", c.c_void_p),
    ]


def endpoint(op, x, direction):
    """Round outwards at both the binary and decimal conversions."""
    y = Real()
    lib.mpfr_init2(c.byref(y), 1024)
    try:
        if op.startswith("atan2/"):
            other = Real()
            lib.mpfr_init2(c.byref(other), 1024)
            try:
                assert lib.mpfr_set_str(c.byref(other), op.split("/")[1].encode(), 10, DOWN) == 0
                lib.mpfr_atan2(c.byref(y), c.byref(x), c.byref(other), direction)
            finally:
                lib.mpfr_clear(c.byref(other))
        else:
            getattr(lib, "mpfr_" + op)(c.byref(y), c.byref(x), direction)
        assert lib.mpfr_number_p(c.byref(y))
        digits = c.create_string_buffer(170)
        exponent = c.c_long()
        lib.mpfr_get_str(digits, c.byref(exponent), 10, 160, c.byref(y), direction)
        raw = digits.value.decode()
        return d.Decimal(f"{raw}E{exponent.value - 160}")
    finally:
        lib.mpfr_clear(c.byref(y))


# A pair holds the libmpdec modes for positive and negative results, since it
# has no ties toward an infinity.
modes = [
    d.ROUND_HALF_EVEN, d.ROUND_HALF_UP, d.ROUND_HALF_DOWN,
    (d.ROUND_HALF_UP, d.ROUND_HALF_DOWN), (d.ROUND_HALF_DOWN, d.ROUND_HALF_UP),
    d.ROUND_DOWN, d.ROUND_UP, d.ROUND_FLOOR, d.ROUND_CEILING, d.ROUND_05UP,
]


def finish(ctx, mode, value):
    ctx.rounding = mode[value.is_signed()] if isinstance(mode, tuple) else mode
    ctx.clear_flags()
    z = ctx.create_decimal(value)
    flags = sum(
        1 << bit for flag, bit in [
            (d.Inexact, 5), (d.Rounded, 8), (d.Clamped, 0), (d.Overflow, 7),
            (d.Subnormal, 9), (d.Underflow, 10),
        ] if ctx.flags[flag]
    )
    return f"{z}:{flags}"


def vector(ctx, op, value):
    bounds = []
    for rounding in (DOWN, UP):
        x = Real()
        # The largest input, 10^6144, occupies fewer than 21000 bits.
        lib.mpfr_init2(c.byref(x), 22000)
        try:
            assert lib.mpfr_set_str(c.byref(x), str(value).encode(), 10, rounding) == 0
            bounds += [endpoint(op, x, DOWN), endpoint(op, x, UP)]
        finally:
            lib.mpfr_clear(c.byref(x))
    # Every function here is monotone across the tiny input enclosure.
    lo, hi = min(bounds), max(bounds)
    if op == "log10" and value == d.Decimal((0, (1,), value.adjusted())):
        # A negative power of ten is exact in decimal but not in binary.
        assert lo <= value.adjusted() <= hi
        lo = hi = d.Decimal(value.adjusted())
    if lo == hi:
        # Remove conversion padding from exact dyadic results.
        with d.localcontext(prec=160):
            lo = hi = lo.normalize()
    fields = []
    for mode in modes:
        a, b = finish(ctx, mode, lo), finish(ctx, mode, hi)
        assert a == b, (op, value, mode, a, b)
        fields.append(a)
    print(ctx.prec, op, value, *fields)


PI = d.Decimal(
    "3.141592653589793238462643383279502884197169399375105820974944592307816406286208998628"
)


def cancellation(op, p):
    """Exact inputs at small distances from a zero, an extremum or a pole."""
    distances = [
        d.Decimal(f"{m}e{e}")
        for m in ("1", "2", "6", "1.8", "7.3")
        for e in (-13, -17, -25, -34, -36, -44, -50, -60, -p + 1, -p - 2)
    ]
    with d.localcontext(prec=p, Emin=-999999, Emax=999999):
        yield from distances
        yield from (-x for x in distances)
        if op in ("log", "log2", "log10", "acosh", "asin", "acos", "atanh"):
            yield from (1 + x for x in distances)
            yield from (1 - x for x in distances)
        if op in ("sinpi", "cospi"):
            for n in ("0.5", "1", "1.5", "2", "1024"):
                yield from (d.Decimal(n) + x for x in distances)
                yield from (d.Decimal(n) - x for x in distances)
        if op in ("sin", "cos", "tan"):
            # The nearest inputs to an axis at this precision.
            yield from (PI * k / 2 for k in (1, 2, 3, 4, 5, -7, 12345, 10**20 + 1))
            yield from ((PI / 2).next_plus(), PI.next_minus())


def defined(op, x):
    if op in ("log", "log2", "log10"):
        return x > 0 and x != 1
    if op == "acosh":
        return x > 1
    if op in ("asin", "acos", "atanh"):
        return 0 < abs(x) < 1
    return x != 0


def cases():
    rng = random.Random(7219)
    for p, emax in [(7, 96), (16, 384), (34, 6144), (70, 1572864)]:
        ctx = d.Context(prec=p, Emin=1-emax, Emax=emax, clamp=1, traps=[])
        # The input precision admits exact powers of ten up to 10^6144.
        huge = f"1e{min(emax, 6144)}"
        for y in ("-0.125", "0.125", "-10", "10", huge):
            for x in ("-3", "3", "-0.25", "0.25"):
                vector(ctx, "atan2/" + x, d.Decimal(y))
        for x in ("3", "8", "1024"):
            for y in cancellation("atan2", p):
                vector(ctx, "atan2/" + x, y)
        for op in (
            "exp exp2 expm1 log log2 log10 log1p sin cos tan sinpi cospi "
            "asin acos atan sinh cosh tanh asinh acosh atanh"
        ).split():
            # Numerators up to 1023 over 16 need at most six decimal digits.
            values = {d.Decimal(rng.randrange(-1023, 1024)) / 16 for _ in range(30)}
            values.update(map(d.Decimal, ["-1.5", "-0.5", "-0.125", "0.125", "0.5", "0.875", "1.5", "2.25", "7", "23"]))
            if op in ("asin", "acos", "atanh"):
                values.update(d.Decimal(j) / 16 for j in range(-15, 16))
                values = {v for v in values if abs(v) < 1}
            if op in ("log", "log2", "log10", "acosh"):
                values = {v for v in values if v > (1 if op == "acosh" else 0)}
            if op == "log1p":
                values = {v for v in values if v > -1}
            if op in ("sin", "cos", "tan", "atan", "asinh", "acosh", "log", "log2"):
                values.add(d.Decimal(huge))
            if op in ("exp", "exp2", "sinh", "cosh"):
                values.update(map(d.Decimal, [-25000, -1000, -233, -220, 224, 1000, 25000]))
            values.update(x for x in cancellation(op, p) if defined(op, x))
            for value in sorted(values):
                if value:
                    vector(ctx, op, value)


if __name__ == "__main__":
    cases()
