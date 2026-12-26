"""Create independent arithmetic and trig checks. Requires mpmath for trig."""
import decimal as d
import random
import sys

# The index is part of the data that tools/oracle.go exchanges. A pair holds the
# modes for positive and negative results, since Python has no ties toward an
# infinity.
modes = [d.ROUND_HALF_EVEN, d.ROUND_HALF_UP, d.ROUND_DOWN, d.ROUND_UP,
         d.ROUND_FLOOR, d.ROUND_CEILING, d.ROUND_HALF_DOWN, d.ROUND_05UP,
         (d.ROUND_HALF_UP, d.ROUND_HALF_DOWN), (d.ROUND_HALF_DOWN, d.ROUND_HALF_UP)]
rng = random.Random(1739)


def generate():
    def operand():
        digits = rng.choice([1, 7, 16, 19, 20, 34, 38, 39, 67, 120])
        m = rng.randrange(-10**digits, 10**digits)
        e = rng.choice([rng.randrange(-150, 150), -999999999, 999999999])
        return d.Decimal(f"{m}e{e}")
    for _ in range(4000):
        p = rng.choice([1, 7, 16, 34, 50, 80])
        mode = rng.randrange(len(modes))
        a, b, z = operand(), operand(), operand()
        for op in ("add", "sub", "mul", "div", "fma"):
            if b:
                yield op, p, mode, a, b, z


def apply(c, op, x, y, z):
    fn = dict(add=c.add, sub=c.subtract, mul=c.multiply, div=c.divide, fma=c.fma)[op]
    a, b = d.Decimal(x), d.Decimal(y)
    return fn(a, b, d.Decimal(z)) if op == "fma" else fn(a, b)


def arithmetic(cases):
    for op, p, mode, x, y, z in cases:
        rounding = modes[int(mode)]
        if isinstance(rounding, tuple):
            # Both choices agree on the sign, which cannot come from rounding.
            down = d.Context(prec=int(p), rounding=d.ROUND_DOWN,
                             Emin=d.MIN_EMIN, Emax=d.MAX_EMAX, traps=[])
            rounding = rounding[apply(down, op, x, y, z).is_signed()]
        c = d.Context(prec=int(p), rounding=rounding,
                      Emin=d.MIN_EMIN, Emax=d.MAX_EMAX, traps=[])
        v = apply(c, op, x, y, z)
        print(op, p, mode, x, y, z, v, str(c.flags[d.Rounded]).lower(),
              str(c.flags[d.Inexact]).lower())


def fixed_trig():
    # Generate representable inputs. Rounding an argument before
    # reducing modulo pi can change the quadrant at large exponents.
    import mpmath as mp
    for p, top in [(7, 90), (16, 369), (34, 6111)]:
        for i in range(80):
            e = rng.choice([-p - 10, -p, -p + 2, 20, 60])
            if i < 4:
                e = top - i
            x = f"{rng.randint(1, 10**p - 1) * (-1)**i}e{e}"
            with mp.workdps(p + max(e, 0) + 140):
                a = mp.mpf(x)
                for op in ["sin", "cos", "tan", "atan", "asin", "acos"]:
                    if op in ("asin", "acos") and abs(a) > 1:
                        continue
                    y = getattr(mp, op)(a)
                    print(op, p, x, d.Context(prec=p).create_decimal(mp.nstr(y, p + 100)))


def trig():
    import mpmath as mp
    for p in [7, 16, 34, 80]:
        for _ in range(80):
            x = f"{rng.randint(-10**18, 10**18)}e{rng.choice([-30, -18, -16, 20, 80])}"
            with mp.workdps(p + 180):
                a = mp.mpf(x)
                for op in ["sin", "cos", "tan", "atan", "asin", "acos"]:
                    if op in ("asin", "acos") and abs(a) > 1:
                        continue
                    y = getattr(mp, op)(a)
                    print(op, p, x, d.Context(prec=p).create_decimal(mp.nstr(y, p + 100)))


if __name__ == "__main__":
    if sys.argv[1:] == ["trig"]:
        trig()
    elif sys.argv[1:] == ["fixed-trig"]:
        fixed_trig()
    elif len(sys.argv) > 1:
        with open(sys.argv[1]) as f:
            arithmetic(line.split()[:6] for line in f)
    else:
        arithmetic(generate())
