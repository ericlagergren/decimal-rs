# Verification

Results from Linux x86-64 on December 22, 2026. The standalone Rust sources
were built with Rust 1.88.0 and 1.100.1. The full external comparison used
1.100.1. Rustfmt, Clippy with warnings denied, rustdoc, and the amount example
passed locally. The macOS AArch64 and bare WebAssembly targets passed
`cargo check`. Neither target was executed. The initial Rust workflow also passed on GitHub.

## Reproduce

A normal `cargo test --locked --all-features` runs the local tests and examples.
The ignored integration tests need external data. On Linux with Python 3.12,
mpmath 1.3.0, curl, unzip, sha256sum and GCC with the BID ABI, run the following.

```sh
tools/check.sh
```

For the Go comparison, also install Go and use a checkout of
[the pinned module](https://github.com/ericlagergren/decimal/commit/df48761585dd48483bb0b93da7df27f2c4372c8a).
The original run used Go 1.24.2.

```sh
GO_DECIMAL_DIR=/path/to/decimal-go tools/check.sh
```

Set `DEC_TEST_ARCHIVE` to a previously downloaded zip to avoid the fetch.
The archive hash is checked in either case. To run a different collection
directly, set `DEC_TEST_DIR` to its extracted directory and leave both
`PINNED_DEC_TEST` and `PINNED_SUBSET` unset.

## Coverage and results

| Source | Comparisons | Observed result |
| --- | ---: | --- |
| [GDA test archive](https://speleotrove.com/decimal/dectest.zip) | 65,127 | All executed cases passed |
| Python decimal, generated operands | 19,855 | All text and Rounded/Inexact flags matched |
| Python decimal, Go-generated operands | 12,500 | All text and Rounded/Inexact flags matched |
| Go decimal, same operands as previous row | 12,500 | All values and tested flags agreed, two scale differences |
| GCC 14.2 decimal floating point | 36,000 per encoding | Both BID and DPD matched the reference BID words |
| mpmath, fixed-width trigonometry | 1,154 per encoding | Both encodings matched |
| Python Fraction | 80,000 | All checked fixed results and overflows agreed |
| mpmath | 1,520 | All rounded trigonometric values matched |
| mpmath, extended functions | 19,913 | All sixteen numeric types matched the applicable reference |
| MPFR, directed elementary functions | 222,912 | Both encodings at 7, 16, 34 and 70 digits matched in all eight modes, including status flags |

The Go and second Python rows share inputs. Counts are deterministic regression
coverage, with no sampling claim about real applications.

### GDA

Four suites check the General Decimal Arithmetic specification. The first
three run with an ordinary `cargo test --features alloc`.

| Suite | Contents |
| --- | --- |
| [gda_spec](crates/numkit/tests/gda_spec.rs) | All 265 distinct worked examples in version 1.70, the conversion tables, and results and flags for exceptional conditions |
| [gda_model](crates/numkit/tests/gda_model.rs) | One- and two-digit contexts against a second implementation written from the text, over all pairs of 120 operands, all eight rounding modes and both clamp settings |
| [gda_native](crates/numkit/tests/gda_native.rs) | Every operation of `InterchangeContext` on all ten IEEE types against `Context` at the boundaries of each format |
| [dectest](crates/numkit/tests/dectest.rs) | The published vectors and generated vectors, on `Context` and separately on the native kernels |

`tools/check.sh` runs the last suite on the 144 files of the published
archive. It applies per-file directives, tests string representations or
requested interchange words, and checks conditions. The detailed invalid
operations also include the aggregate InvalidOperation bit. All 65,127
extended vectors run, including 141 absent operands checked with
`Context::require_operand`.

Only the two pinned archives use the runner's `TestContext` with decNumber
limits enabled. It checks the context, operands and integer power range
used by decNumber 3.68 before dispatching arithmetic. The runner reports
and asserts the number of rejections at this boundary (22 extended and
11 subset). These cases test the adapter. The [core tests](crates/numkit/tests/core.rs)
exercise the public context directly.

The runner counts 15 extended and 10 subset cases with precision above
`MAX_PRECISION`. It keeps the declared precision for decNumber's limit
checks and caps the working precision at `MAX_PRECISION`. For the seven
subnormal products the coefficient fits easily. The runner adjusts Emin
when necessary to preserve the number of digits discarded at Etiny and
the subnormal classification. The other oversized cases check errors or
exact integer arithmetic. The runner fails on unsupported reductions.
Generated and unpinned vectors use the public precision limit directly.

The runner fails on an unhandled operation or an unexpected count in the pinned
archive. A second pass runs the vectors on the BID and DPD kernels. Those with
the limits of decimal32, decimal64 or decimal128 run in that format. All others
run in each wider word that holds the operands and the result. It computes
with `ZeroFiveUp`, which makes the second rounding to the precision of the
vector safe. The context only applies that rounding and its own limits.

Of the 65,127 vectors, 62,578 run on at least one word, about 520,000 runs in
total. The test pins the number of the other 2,549, by reason. They run on
`Context` only:

| Vectors | Reason |
| ---: | --- |
| 2,388 | The operands or result need more than 70 digits or the exponents of decimal256, as in 1E+999999999 + 1 |
| 141 | An absent operand (`#`), which no word represents |
| 20 | The context forbids the function, for limits that a fixed format does not have |

The archive has no power that shows an error in the last place for a base with
trailing zeros or for a fractional exponent with an exact result.
[Separate tests](crates/numkit/tests/gda_native.rs) compare these with `Context`.

[tools/libmpdec.py](tools/libmpdec.py) generates about 400,000 more vectors for 45
operations with results from Python's libmpdec. Half use varied contexts and
half use the five interchange widths, including exp, ln and log10 at
decimal256's full exponent range. This is the only independent reference
for decimal96 and decimal256.

The document disagrees with its own rules in two examples, and the published
vectors follow the rules. The square root of 0.39 to nine digits is
0.624499800, not 0.62449980. In the total order −1 precedes −1.00. The copy of
the archive in CPython adds two vectors, scbx164 and scbx165, that reject a
scaleb count the specification allows. They reflect a limit of decNumber.

See the [arithmetic specification](https://speleotrove.com/decimal/daops.html)
and [encoding overview](https://speleotrove.com/decimal/dbover.html). Exp, ln
and log10 round correctly in all tests, but passing them does not prove it for
every input, nor full IEEE 754 conformance.

### Independent comparisons

[Extended math](tools/extended.py) uses seed 7219 and checks 15 functions
at 7, 16, 34 and 80 digits. Each precision uses boundary inputs and 64
generated signed coefficients. The generator skips arguments outside the
finite real domain and evaluates with mpmath at twice the requested
precision plus 160 digits. Python decimal rounds the reference to nearest
with ties to even. Each vector is checked against the context and, for the
three interchange precisions, both BID and DPD. The count includes those
separate comparisons. The eight fixed-point formats contribute another
7,174 of the 19,913 comparisons. These use 64 generated inputs and nine
boundary inputs per format. The reference uses 200 working digits and
quantizes directly to 3, 6, 12, 24 or 70 places for the fixed scales. For
`DotNetDecimal` it selects the largest scale up to 28 whose rounded
coefficient fits 96 bits. For the two runtime-scale formats it checks
the signed coefficient limits after rounding at each candidate scale. `Scaled256`
adds 2,727 comparisons next to zero, one, two and half-integers with 500
working digits, including powers that magnify an error in the logarithm.
These tests check numerical results only.

[Directed vectors](tools/transcendental.py) add inputs at distances from
1e-13 down to 10^(-p-2) from the zeros, extrema and poles of each IEEE
function. Radian inputs include multiples of pi/2 rounded to the format.

`tools/oracle.py` and `tools/oracle.go` use seed 1739. Arithmetic covers
addition, subtraction, multiplication, division and fused multiply-add. Inputs
span 1 to 120 coefficient digits and output precisions 1, 7, 16, 34, 50 and 80.
The Python generator mixes ordinary and extreme exponents and all eight rounding
modes. Zero divisors are excluded from generated arithmetic and tested separately.
The Go generator uses seven rounding modes. Both differing results were exact
quotients at precision 80. Rust and Python retained one more trailing zero.

| Dividend | Divisor | Go | Rust and Python |
| --- | --- | --- | --- |
| `6.3055268112426916680E+47` | `2E+29` | `3152763405621345834` | `3152763405621345834.0` |
| `3.9606691704685652902050221738040381920E+81` | `4E+21` | `9.90167292617141322551255543451009548E+59` | `9.901672926171413225512555434510095480E+59` |

`tools/bid.c` generates 3,000 finite input pairs per width, including
noncanonical coefficients. It compares raw result bits of four operations in
GCC's default rounding mode. DPD decoding, encoding, flags and special values
are covered separately by GDA and local tests.

`tools/fixed.py` uses seed 1091, exact fractions, and ties-to-even rounding.
It covers 64, 96 and 128 signed bits at scales 0, 2, 18 and 40, plus variable
scale 96-bit magnitudes. It checks five operations including remainder. For
the variable-scale representation it checks value and overflow, not the exact
trailing zeros of every result. No .NET runtime comparison was performed.
The four-word layout follows [Microsoft's GetBits documentation](https://learn.microsoft.com/dotnet/api/System.Decimal.GetBits).

For trig, mpmath uses 180 extra places, with 100 extra digits carried into
Python decimal for final rounding. Inputs span small angles through very
large angles. Inverse sine and cosine use only inputs within their domain.
The test compares numerical values at 7, 16, 34 and 80 digits. It gives no
worst-case error bound. Use care near rounding boundaries and singularities.

## Performance

[Raw benchmark output](benchmarks.txt) is from a shared Linux x86-64 host
reporting an Intel Xeon at 2.10 GHz, with Rust 1.101.
`cargo bench --features alloc --bench decimal` calibrates the loop count to
at least 10 ms, then reports the median of nine batches divided by the loop
count. The harness uses `black_box` on operands and results. It
parses arithmetic operands outside the timed loops. Results include loop
overhead and can fluctuate with host load.

| Operation | Median ns/op |
| --- | ---: |
| Decimal add, 16-digit context | 16.77 |
| Decimal multiply, 16-digit context | 18.59 |
| Decimal divide, 16-digit context | 72.22 |
| Decimal parse, 34 digits | 31.72 |
| Decimal display, 34 digits | 49.65 |
| Decimal sine and cosine, 34-digit context | 215.70 |
| Bid64 divide | 9.51 |
| Bid128 divide | 37.83 |
| Fixed64<2> checked add | 0.93 |
| Fixed64<2> checked divide | 4.58 |
| Fixed96<2> checked divide | 7.68 |
| Fixed128<2> checked divide | 12.12 |
| DotNetDecimal checked divide | 27.21 |
| Decimal divide, 1,024-digit numerator and 16-digit divisor | 584.26 |

These are historical single-crate results. See the updated [comparison with
Go, rust_decimal and bigdecimal](crates/comparison/README.md) for common workloads. Re-run on the intended target before drawing workload-level
conclusions. The IEEE arithmetic methods decode to a shared limb kernel
and repack. Large coefficients can benefit from future work on power-of-ten
reuse and allocation costs.

### Simplified arithmetic

The separate [subset archive](https://speleotrove.com/decimal/dectest0.zip)
contains 16,164 cases in 32 files. Together the archives have 81,291 cases.
All execute. Of the subset cases, 1,361 specify conditions only (`?`).
The test context also reads the two out-of-range input quanta in
`qua530` and `qua531` as zero. With this profile the raw reference has
**one disagreement**. At 17 digits `ln0.decTest` case
`ln116` expects −8.9999999999999879E−8. Extended case `lnx116` and this crate
return −8.9999999999999878E−8. Both have Inexact and Rounded set.

[An exact check](tools/check_ln.py) bounds −ln(1−t) for
t = 1 − 0.99999991000000405. The sum of the first six terms is a lower
bound. Adding t⁷/(7(1−t)) gives an upper bound. Both lie strictly inside
the same rounding cell. The hash-pinned run explicitly reports and checks
this correction. The original archives remain unchanged. Running either
archive without its pin disables the decNumber checks and fails at the
first precision above `MAX_PRECISION`.

Set `DEC_SUBSET_ARCHIVE` alongside `DEC_TEST_ARCHIVE` for offline runs of
`tools/check.sh`. Coverage here means executing the published test vectors.
It does not measure Rust branch coverage or prove the whole specification.

### Differential fuzzing against decNumber

`tools/fuzz.sh 7219 240000` downloads the SHA-256 pinned ICU decNumber 3.68
source and builds a C oracle outside the crate. Set `DECNUMBER_ARCHIVE` to
use a local copy. The deterministic generator cycles over 24 operations.
Each result is compared as text including scale, sign and payload, together
with its conditions. Set `STRICT=1` to fail on any disagreement.

The bounded run uses 7, 16, 34 and 50 digits, adjusted exponent limits
−383 and 384, both clamp settings, and eight rounding modes. Direct
transcendental and square root tests use nearest-even. The 56 differences
were ln (37), exp (9), log10 (7), and power (3). All matched Python
libmpdec directly and after computing at 100 extra digits and rounding
again. The runner reports these and accepts only a one-unit last-place
difference with exactly Inexact and Rounded and both independent checks.
This is corroboration, not a proof.

`PROFILE=stress tools/fuzz.sh 7219 24000` also generates very long operands,
signed zeros, nonfinite inputs, tight exponent bounds, one-digit contexts
and exact cancellation. This deliberately adversarial profile still exits
with differences. After fixes, 741 comparisons differed, down from 828.
Python agreed with Rust on 674, with decNumber on 59 and with neither on 8.
The latter two groups involve power or next-toward. These counts include
differences in flags and quantum. They are neither a count of distinct bugs
nor an estimate of error rates in user workloads. Use `VERBOSE=1` for
full diagnostics. The stress run is kept separate from the bounded CI run.

Three regression tests cover findings from fuzzing and code review.
Integral rounding preserves an already-integral input even outside the
interchange exponent range. Encoding may then clamp it. An invalid FMA
product yields its own NaN before processing the addend. Combined division
and remainder report both conditions for a nonzero finite dividend and
zero divisor. The ordinary remainder operation still reports only invalid
operation in that case.

For the 152 finite, nonzero power inputs among the 741 stress disagreements,
the triage tool also compared numerical values using exact repeated products,
a single rounded reciprocal for negative powers, or a square root verified
to be exact before rounding. All 152 matched numerically. This check does
not adjudicate every flag or trailing zero. Seven next-toward results at
precision one agreed on signed zero while all three implementations differed
on conditions. The remaining three-way difference is a directed power with
exponent one half.

Separate directed-rounding tests found that a tiny argument with a long
mantissa could cross a rounding boundary after subtracting its cubic
correction. The short path now requires the correction to fall below
the operand quantum. Tiny exact ratios in atan2 use atan, and raising to
one half no longer leaks an intermediate square-root clamp.

### DPD interchange

The last step of `tools/fuzz.sh` builds the decimal32, decimal64 and decimal128
modules of the same pinned decNumber source on a little-endian host. It
checks all 64 sign and combination prefixes, varying one ten-bit declet at
a time through all 1,024 patterns in each of 2, 5 and 11 positions. The
exponent continuation alternates between all zeros and all ones.

All 1,179,648 comparisons matched the canonical DPD word and the BID encoding
of the reference text. Each case checks the numeric DPD type, including
parsing the reference text, and the raw word wrapper. Some inputs repeat. This sweep does not exercise all
combinations of multiple declets. For two decimal128 patterns with reserved
bits set, decNumber prints a zero signaling NaN payload as `sNaN0` while
this crate omits the zero. The comparison preserves the sign, NaN kind and
numeric payload.
