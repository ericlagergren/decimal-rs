"""Produce nearest-even checks for the extended decimal functions."""
import decimal as d
import random

import mpmath as mp


def cases():
    rng = random.Random(7219)
    ops = {
        "cbrt": lambda x: mp.sign(x) * mp.root(abs(x), 3),
        "log2": lambda x: mp.log(x, 2),
        "log": lambda x: mp.log(x, 3),
        "hypot3": lambda x: mp.sqrt(x*x + 13),
        "sin_pi": mp.sinpi, "cos_pi": mp.cospi,
        "exp2": lambda x: mp.power(2, x),
        "ln_1p": mp.log1p, "exp_m1": mp.expm1,
        "sinh": mp.sinh, "cosh": mp.cosh, "tanh": mp.tanh,
        "asinh": mp.asinh, "acosh": mp.acosh, "atanh": mp.atanh,
    }
    def defined(op, x):
        return not (op in ("log", "log2") and x <= 0 or op == "ln_1p" and x <= -1
                    or op == "acosh" and x < 1 or op == "atanh" and abs(x) >= 1)

    for p in (7, 16, 34, 80):
        xs = ["0", "1", "-1", "2", "-8", "0.125", "0.5", "50", "-51",
              "1e-90", "-1e-90", "1e-10", "-1e-15", "1." + "0" * (p - 2) + "1",
              "0." + "9" * p, "-0." + "9" * p]
        for _ in range(64):
            m = rng.randint(1, 10**p - 1) * rng.choice([-1, 1])
            xs.append(f"{m}e{rng.choice([-p-40, -p-4, -p, -p+1, -p+2])}")
        with mp.workdps(2 * p + 160):
            for s in xs:
                x = mp.mpf(s)
                for op, fn in ops.items():
                    if not defined(op, x):
                        continue
                    want = d.Context(prec=p).create_decimal(mp.nstr(fn(x), p + 100))
                    print(op, p, s, want)


    # Quantize the high-precision value directly. Rounding to a floating
    # format first could move a midpoint to the wrong side of a tie.
    with mp.workdps(200), d.localcontext() as ctx:
        ctx.prec = 180
        formats = (("fixed64", 6), ("fixed96", 12), ("fixed128", 24), ("dotnet", 28),
                   ("fixed32", 3), ("scaled96", 15), ("scaled128", 25), ("fixed256", 70))
        for label, scale in formats:
            unit = 10**scale
            samples = [0, 1, -1, unit - 1, unit + 1, -unit + 1, unit // 2, -unit // 2, 3 * unit]
            samples.extend(rng.randint(-4 * unit, 4 * unit) for _ in range(64))
            for m in samples:
                s = str(d.Decimal(m).scaleb(-scale))
                x = mp.mpf(s)
                for op, fn in ops.items():
                    if not defined(op, x):
                        continue
                    z = d.Decimal(mp.nstr(fn(x), 150))
                    if label.startswith("fixed"):
                        print(op, label, s, z.quantize(d.Decimal(1).scaleb(-scale)))
                        continue
                    # Signed coefficients have one extra negative value.
                    # Start above the maximum significant digit count.
                    bits = {"scaled96": 95, "scaled128": 127, "dotnet": 96}[label]
                    first = 28 if label == "dotnet" else 40 - z.adjusted()
                    for places in range(first, -8, -1):
                        want = z.quantize(d.Decimal(1).scaleb(-places))
                        m = abs(want).scaleb(places)
                        if m < 2**bits or (label != "dotnet" and want < 0 and m == 2**bits):
                            print(op, label, s, want)
                            break
                    else:
                        raise ValueError((label, op, s, z))


if __name__ == "__main__":
    cases()
