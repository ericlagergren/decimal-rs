"""Regenerate the packed digits of 1/(2*pi) used for large radian inputs.

Run from the repository root with gmpy2 2.3.2. MPFR encloses both pi and
the scaled reciprocal using directed rounding. Agreement after flooring
certifies the complete prefix, including the last packed word.
"""
from pathlib import Path

import gmpy2 as g

# One word stores 19 decimal digits. Include 512 places beyond the
# largest adjusted exponent for guard digits and limb alignment.
WORDS = (1_572_864 + 512 + 18) // 19
DIGITS = 19 * WORDS


def bound(round_pi, round_quotient):
    # 3.322 > log2(10). Both the decimal scale and twice the computed
    # approximation to pi are exactly representable at this precision.
    with g.context(precision=(DIGITS * 3322 + 999) // 1000 + 128, round=round_pi):
        tau = 2 * g.const_pi()
        with g.context(g.get_context(), round=round_quotient):
            return g.floor(g.mpfr(g.mpz(10) ** DIGITS) / tau)


lo = bound(g.RoundUp, g.RoundDown)
hi = bound(g.RoundDown, g.RoundUp)
if lo != hi:
    raise ArithmeticError("ambiguous reciprocal digits")
digits = lo.digits(10)
if len(digits) != DIGITS:
    raise ArithmeticError("unexpected reciprocal length")
Path("crates/numkit/src/math/turns.bin").write_bytes(
    b"".join(
        int(digits[i : i + 19]).to_bytes(8, "little")
        for i in range(0, DIGITS, 19)
    )
)
