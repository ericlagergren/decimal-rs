# Checking numkit

Use the local suite for a change to the library. Add external references
when changing numerical behavior. [Formal proofs](proofs/README.md) cover
specific kernels and models. [Timing comparisons](crates/comparison/README.md)
measure selected workloads. Each answers a different question.

## Local checks

Run from the repository root with Rust 1.94 or later. Cargo selects the
`numkit` package there by default. Test the experimental real crate separately.

```sh
cargo test --locked
cargo test --locked --features alloc
cargo test --locked --all-features
cargo test --locked -p numkit-real
```

For a documentation change, check relative links and build both public
API surfaces. Every doctest build covers the [reference](SUPPORT.md)
and the guides to [allocation](docs/guides/allocation.md) and
[rounding](docs/guides/rounding.md). Enabling `alloc` also tests the
[runtime precision guide](docs/guides/precision.md).

```sh
python3 tools/links.py
export RUSTDOCFLAGS="-D warnings"
cargo doc --locked --no-deps
cargo doc --locked --no-deps --all-features
cargo test --locked --doc
cargo test --locked --doc --features alloc
cargo test --locked --doc --all-features
```

The [Rust workflow](.github/workflows/ci.yml) also exercises feature
boundaries, 32-bit execution, release-only cases and a standalone
[allocator check](tools/noalloc). Pull requests run a subset. To reproduce
the pinned formatting and lint jobs, install the versions in the repository.

```sh
rustup toolchain install "$(cat rust-nightly.txt)" --profile minimal --component rustfmt
rustup toolchain install "$(cat rust-lint.txt)" --profile minimal --component clippy --target wasm32-unknown-unknown
tools/fmt.sh --check
tools/lint.sh
```

## Reproduce the external checks

[tools/check.sh](tools/check.sh) runs local tests, verifies the hashes of
two published archives, generates independent vectors and runs the ignored
release tests. Use Linux with Rust, Python 3.12, mpmath 1.3.0, GNU MPFR
4.2, GCC with the decimal BID ABI, curl, unzip and sha256sum.

```sh
tools/check.sh
```

| Optional input | How to supply it |
| --- | --- |
| Cached archives | Set `DEC_TEST_ARCHIVE` and `DEC_SUBSET_ARCHIVE` to the two ZIP files. The script verifies both hashes. |
| A different extracted collection | Use the context test command below. |
| Go arithmetic | Set `GO_DECIMAL_DIR` to [this checkout](https://github.com/ericlagergren/decimal/commit/df48761585dd48483bb0b93da7df27f2c4372c8a) or `GO_ORACLE` to previously generated results. The recorded run used Go 1.24.2. |

To test a separate collection, point `DEC_TEST_DIR` at the directory of
`.decTest` files. Leave `PINNED_DEC_TEST` and `PINNED_SUBSET` unset.
The `--exact` filter selects the context test so the collection need
not contain any native interchange cases.

```sh
DEC_TEST_DIR=/path/to/cases cargo test --locked --features alloc --test dectest -- --ignored --exact dectest --nocapture
```

## GDA

The [General Decimal Arithmetic rules](https://speleotrove.com/decimal/daops.html)
and [interchange encodings](https://speleotrove.com/decimal/dbover.html)
are tested at four levels. The first three suites run with `alloc` alone.

| Suite | Contents |
| --- | --- |
| [gda_spec](crates/numkit/tests/gda_spec.rs) | All 265 distinct worked examples in version 1.70, the conversion tables, and results and flags for exceptional conditions |
| [gda_model](crates/numkit/tests/gda_model.rs) | One- and two-digit contexts against a second implementation written from the text, over all pairs of 120 operands, all eight rounding modes and both clamp settings |
| [gda_native](crates/numkit/tests/gda_native.rs) | Every operation of `InterchangeContext` on all ten IEEE types against `Context` at the boundaries of each format |
| [dectest](crates/numkit/tests/dectest.rs) | The published vectors and generated vectors, on `Context` and separately on the native kernels |

The [extended archive](https://speleotrove.com/decimal/dectest.zip)
contains 65,127 vectors in 144 files. The pinned context pass executes
all of them, checking text or words, conditions and case counts. Detailed
invalid conditions include the aggregate `INVALID_OPERATION` bit. The 141
absent operands go through `Context::require_operand`.

Only the pinned runs apply the limits of decNumber 3.68 to the context, the
operands and integer powers. The runner's `TestContext` rejects 22 extended
and 11 subset cases before any arithmetic. The [core tests](crates/numkit/tests/core.rs)
exercise the public context directly. Another 15 extended and 10 subset cases
declare a precision above `MAX_PRECISION`. The runner calculates with
`MAX_PRECISION` and fails if it cannot show that the result is the same.

The native pass runs the vectors on the BID and DPD kernels. Those with the
limits of decimal32, decimal64 or decimal128 run in that format. All others
run in each wider word that holds the operands and the result. It computes
with `ZeroFiveUp`, which makes the second rounding to the precision of the
vector safe. The context only applies that rounding and its own limits.
At least one word runs 62,578 of the vectors, about 520,000 runs in total.
The test pins the number of the other 2,549, which run on `Context` only.

| Vectors | Reason |
| ---: | --- |
| 2,388 | The operands or result need more than 70 digits or the exponents of decimal256, as in 1E+999999999 + 1 |
| 141 | An absent operand (`#`), which no word represents |
| 20 | The context forbids the function, for limits that a fixed format does not have |

The archive has no power that shows an error in the last place for a base
with trailing zeros or for a fractional exponent with an exact result.
[Separate tests](crates/numkit/tests/gda_native.rs) compare these with `Context`.

[libmpdec.py](tools/libmpdec.py) samples 45 operations in two runs of
200,000 iterations each. The first varies the context and skips
one-digit `nextToward` cases. The second covers all five word widths.
No published vectors have the limits of decimal96 or decimal256.

Two printed examples differ from the rules and vectors. The nine-digit
square root of 0.39 is 0.624499800 and −1 precedes −1.00 in total order.
CPython's additional `scbx164` and `scbx165` impose a decNumber limit
on the scale count.

### Simplified arithmetic

The [subset](https://speleotrove.com/decimal/dectest0.zip) adds 16,164
cases in 32 files, including 1,361 condition-only checks. Across both
archives the pinned runs cover 81,291 cases. **One expected result needs
a correction.** At 17 digits `ln116` expects −8.9999999999999879E−8.
The library and extended case `lnx116` give −8.9999999999999878E−8.
Both set `INEXACT` and `ROUNDED`.

[check_ln.py](tools/check_ln.py) bounds −ln(1−t) at
t = 1 − 0.99999991000000405 using the first six terms and a tail bounded
by t⁷/(7(1−t)). Both bounds round to the same result. The pinned runner
checks and reports the correction without editing either archive.
Without its pin, a run disables the decNumber limits and fails at the first
precision above `MAX_PRECISION`. The test context also reads the two
out-of-range quanta in `qua530` and `qua531` as zero.

## Recorded comparisons

These historical counts come from Linux x86-64 on December 22, 2026.
The full external run used Rust 1.100.1. Standalone sources also ran with
1.88.0. The macOS AArch64 and bare WebAssembly results from that run
were compile checks only. Counts describe deterministic inputs, with
overlap between the Go and Python rows.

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

### How the references differ

- [Python](tools/oracle.py) and [Go](tools/oracle.go) use seed 1739
  for addition, subtraction, multiplication, division and FMA. Inputs
  have 1–120 digits and results use 1, 7, 16, 34, 50 or 80. Python covers
  eight modes and Go seven. Both scale discrepancies are exact quotients
  at precision 80, shown below.
- [GCC](tools/bid.c) uses 3,000 finite pairs per width, including
  noncanonical coefficients, for four operations in its default mode.
  Local and GDA tests cover special values and flags.
- [Fraction](tools/fixed.py) uses seed 1091 for five operations on signed
  64-, 96- and 128-bit values at scales 0, 2, 18 and 40, plus 96-bit
  magnitudes with a variable scale. That comparison checks numerical value
  and overflow. It leaves .NET runtime behavior and trailing zeros untested.
- The trigonometric oracle carries 180 extra places in mpmath and 100
  into decimal rounding. [Extended math](tools/extended.py) uses seed 7219,
  domain filters and guard digits. It checks values across contexts,
  words and fixed scales. The recorded fixed-point subset contains 7,174
  comparisons. Additional `Scaled256` cases use 500 working digits.
- [Directed MPFR vectors](tools/transcendental.py) probe near zeros,
  extrema and poles, including rounded multiples of π/2. Agreement on these
  inputs gives no worst-case bound or universal correct-rounding guarantee.

| Dividend | Divisor | Go | Rust and Python |
| --- | --- | --- | --- |
| `6.3055268112426916680E+47` | `2E+29` | `3152763405621345834` | `3152763405621345834.0` |
| `3.9606691704685652902050221738040381920E+81` | `4E+21` | `9.90167292617141322551255543451009548E+59` | `9.901672926171413225512555434510095480E+59` |

## Differential fuzzing against decNumber

[tools/fuzz.sh](tools/fuzz.sh) builds a hash-pinned ICU decNumber 3.68
oracle. Set `DECNUMBER_ARCHIVE` for a local copy, `VERBOSE=1` for individual
diagnostics or `STRICT=1` to reject every difference. The generator cycles
through 24 operations and checks flags, sign, quantum, payload and digits.

```sh
tools/fuzz.sh 7219 24000
tools/fuzz.sh 7219 240000
PROFILE=stress tools/fuzz.sh 7219 24000
```

The first command matches CI. The longer bounded run used 7, 16, 34 and
50 digits, adjusted limits −383 and 384, both clamp settings and eight
rounding modes. Direct transcendental and square root checks used half-even.
Of 56 differences, 37 involved ln, nine exp, seven log10 and three power.
The runner accepts a one-unit last-place difference only with exactly
Inexact and Rounded and agreement from libmpdec both directly and after
rounding from 100 extra digits.

**The stress profile has known disagreements and can exit unsuccessfully.**
It includes very long operands, signed zeros, special values, tight bounds,
one-digit precision and cancellation. The recorded total fell from 828
to 741. Python agreed with Rust on 674 and decNumber on 59. Eight differed
three ways. These include representation and flag differences.

[Further triage](tools/triage.py) confirmed the numerical values of all
152 finite nonzero power cases using exact products, reciprocals or exact
roots. Seven three-way cases agreed on a signed zero for next-toward but
differed on conditions. The eighth was a directed half power. Regression
tests also cover integral rounding outside word limits, NaN precedence
in FMA, joint quotient/remainder conditions, tiny cubic corrections,
small `atan2` ratios and intermediate clamps in half powers.

### DPD interchange

On a little-endian host the final fuzz step checks 64 sign/combination
prefixes and all 1,024 patterns at each of 2, 5 and 11 declet positions
in the standard widths. Exponent continuation alternates between all
zeros and all ones. All 1,179,648 comparisons matched canonical DPD and
the BID encoding of the reference text. Some inputs repeat and only one
declet varies at a time. Two reserved-bit decimal128 cases spell a zero
payload `sNaN0` in decNumber and `sNaN` here. The check retains sign,
NaN kind and numerical payload.

## Performance

The [historical single-crate run](benchmarks.txt) used Rust 1.101 on a
shared Linux x86-64 Intel Xeon host at 2.10 GHz. Reproduce with
`cargo bench --locked --features alloc --bench decimal`. Arithmetic uses
preparsed operands, `black_box` and the median of nine calibrated batches
of at least 10 ms. Loop overhead and machine load affect the result.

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
| `Fixed64<2>` checked add | 0.93 |
| `Fixed64<2>` checked divide | 4.58 |
| `Fixed96<2>` checked divide | 7.68 |
| `Fixed128<2>` checked divide | 12.12 |
| DotNetDecimal checked divide | 27.21 |
| Decimal divide, 1,024-digit numerator and 16-digit divisor | 584.26 |

For workload definitions and other libraries, see the
[comparison guide](crates/comparison/README.md).
