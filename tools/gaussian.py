"""Regenerate crates/numkit/tests/gaussian.txt using the MPFR harness on exact dyadic inputs."""
import decimal
from ctypes import byref
from pathlib import Path

from transcendental import DOWN, UP, Real, endpoint, lib


def cases():
    ctx = decimal.Context(prec=130)
    for value in ["-10", "-2", "-0.5", "0.03125", "0.5", "1", "2", "4",
                  "7.875", "7.999969482421875", "8", "8.125", "10", "16",
                  "20", "32", "64", "100", "512"]:
        x = Real()
        lib.mpfr_init2(byref(x), 1024)
        try:
            assert lib.mpfr_set_str(byref(x), value.encode(), 10, DOWN) == 0
            row = [value]
            for op in ("erf", "erfc"):
                low = ctx.create_decimal(endpoint(op, x, DOWN))
                high = ctx.create_decimal(endpoint(op, x, UP))
                assert low == high
                row.append(str(low))
            yield " ".join(row)
        finally:
            lib.mpfr_clear(byref(x))


if __name__ == "__main__":
    Path("crates/numkit/tests/gaussian.txt").write_text("".join(row + "\n" for row in cases()))
