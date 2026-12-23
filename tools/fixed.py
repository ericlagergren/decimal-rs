"""Independent exact-rational model for the crate's fixed decimal policies."""
import random
from fractions import Fraction

rng = random.Random(1091)
max96 = 2**96 - 1


def operations(a, b):
    return (a+b, a-b, a*b, a/b, a-int(a/b)*b)


def fit(value):
    for scale in range(28, -1, -1):
        n = round(value * 10**scale)
        if abs(n) <= max96:
            return f"{n}e-{scale}"
    return "overflow"


for _ in range(1000):
    for width in [64, 96, 128]:
        limit = 2**(width-1)
        for scale in [0, 2, 18, 40]:
            factor = 10**scale
            x = rng.randrange(-limit, limit)
            y = rng.randrange(-limit, limit) or 1
            result = []
            for v in operations(Fraction(x, factor), Fraction(y, factor)):
                z = round(v*factor)
                result.append(z if -limit <= z < limit else "overflow")
            print(width, scale, x, y, *result)
    for _ in range(4):
        x = f"{rng.randint(-max96, max96)}e-{rng.randint(0, 28)}"
        y = f"{rng.randint(-max96, max96) or 1}e-{rng.randint(0, 28)}"
        print("net", 0, x, y, *(fit(v) for v in operations(Fraction(x), Fraction(y))))
