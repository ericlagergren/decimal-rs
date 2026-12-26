"""Pack ln(2), ln(10)/4 and pi/4 for high-precision contexts (mpmath 1.3.0).

Each constant is a truncated 34048-bit fraction, little endian.
"""

from pathlib import Path

from mpmath import mp

BITS = 34048


def constants(extra):
    with mp.workprec(BITS + extra):
        return b"".join(
            int(mp.floor(x * mp.mpf(2) ** BITS)).to_bytes(BITS // 8, "little")
            for x in (mp.ln(2), mp.ln(10) / 4, mp.pi / 4)
        )


data = constants(100)
assert data == constants(500)
Path("crates/numkit/src/math/constants.bin").write_bytes(data)
