"""Certify the tiny atan2 rounding cells in crates/numkit/tests/elementary_round.rs."""
from fractions import Fraction as F


def check(t, scale, boundary, side):
    # In units of the destination quantum, enclose the angle strictly
    # between consecutive multiples of 1/2. This decides all directed
    # modes as well as nearest, even after reflecting across zero.
    unit = F(1, 10**scale)
    lower = t - t**3 / 3
    upper = lower + t**5 / 5
    left = boundary if side > 0 else boundary - F(1, 2)
    if not (0 < t < F(1, 10**45) and boundary * unit < t
            and left * unit < lower < upper < (left + F(1, 2)) * unit):
        raise ArithmeticError((t, scale, boundary, side))


n = 10**76
for k, side in [(46, -1), (77, 1), (1000, 1)]:
    x = (n + 3) * 10**k
    check(F((4*n + 11)//3, x), 76 + k, (4*n - 1)//3, side)
    check(F((3*n + 8)//2, x), 76 + k, F(3*n - 1, 2), side)

check(F(2 * 10**30, n + 1), 122, 2*n - 2, -1)
n = 10**69
check(F((4*n + 11)//3, (n + 3) * 10**46), 115, (4*n - 1)//3, -1)
print("All tiny atan2 rounding cells certified.")
