"""Certify the rounding of the conflicting ln116 and lnx116 vectors."""
from fractions import Fraction as F

# -ln(1-t) = sum t^k/k. The first omitted term starts a geometric
# majorant because the denominators only increase. Use exact rationals.
t = 1 - F("0.99999991000000405")
n = 6
lower = sum(t**k / k for k in range(1, n + 1))
upper = lower + t ** (n + 1) / ((n + 1) * (1 - t))
nearest = F("8.9999999999999878E-8")
half = F("0.5E-24")
if not nearest - half < lower < upper < nearest + half:
    raise ArithmeticError("ln116 enclosure failed")
print("ln116: both bounds round to -8.9999999999999878E-8")
