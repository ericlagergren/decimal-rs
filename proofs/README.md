# What is proved

Run `tools/prove.sh` from the crate root. The [workflow](../.github/workflows/proofs.yml)
pins the Linux x86-64 binaries and Rust toolchains. Building the library needs
no verifier. The checks below make separate claims about production code and
mathematical models.

## Production Rust

| Checker | Scope | Claim |
| --- | --- | --- |
| Kani 0.69.0 | [BID words](../src/proofs/interchange.rs) | Every 32-, 64- and 128-bit pattern matches a separate field specification. Checks sign, class, quantum, coefficient, NaN kind and payload, predicates, canonical bits, preservation of decoded fields and idempotence. |
| Kani | [Cut boundaries](../src/proofs.rs) | For every U512, sticky bit and i64 shift, the shortcut passes through nonpositive shifts, delegates exactly 1 through 154 and returns zero with the correct lost-digit flag above that range. |
| Kani | [Fixed and compact arithmetic](../src/proofs.rs) | Checked add and subtract including overflow for every raw pair at scale 2 at each signed width. Signed magnitude conversion, Fixed96 range and round trip, every four-word DotNetDecimal representation, eight rounding decisions and the alloc module's digit count for every u128. |
| Verus 0.2026.12.20.7c69201 | [Rounding](../src/midpoint.rs) | For every u128 numerator and positive divisor, either sign and every mode, rounded division matches the unbounded integer rule. Separate quotient and remainder inputs require a proper remainder. Increment overflow returns None. |
| Verus | [Discarded digits](../src/midpoint.rs) | For any u128 and positive even divisor, `cut_compact` returns the floor quotient, inexactness and midpoint relation with a sticky bit. Both widths use the verified `with_tail` rule given a correct remainder comparison. |
| Rust const evaluation | [DPD declets](declets.rs) | All 1,000 encodings and 1,024 decodings agree with a separate decoder driven by selector bits. Checks canonicalization of all 24 redundant encodings. |

The BID specification uses literal field widths and biases, independently of
`Format`. Comparing against an expected raw word detects errors that could
cancel in a round trip. These checks cover BID encoding through canonicalization.
Whole-word DPD packing and cross-declet composition remain open.

Kani runs 12 harnesses with alloc and 11 without it. Only
`compact_digits` needs alloc. The bounds are three for the narrow arithmetic
loops, nine for BID (including integer powers) and 65 for the bytewise
comparison of 64-byte coefficients. Unwinding assertions stay enabled. Other
fixed scales are separate instantiations outside the scale-2 harnesses.

## Mathematical models

Lean 4.19.0 checks handwritten models. There is no Rust extraction or
machine-checked equivalence between these files and the implementation.

* [Bounded.lean](Bounded.lean) proves the decimal digit estimate and correction
  over all 512 possible leading-bit positions. It shows that the quotient,
  exactness and midpoint relation for an even divisor depend on the discarded
  fraction only through whether it is zero. It proves the power-of-ten cutoff,
  the fixed division overflow threshold, a guard digit and capacity bound for
  scaled division through precision 84, and the subtraction borrow rule given
  the aligned operand bounds.
* [Rounding.lean](Rounding.lean) proves nearest-even distance and parity, the
  sticky rule for an even divisor, monotonicity in the residual and an interval
  rule at a common quantum.

The distinction matters at shift 154. A U512 can hold 10^154, so a coefficient
of 5 × 10^153 is an exact tie there. Only at shift 155 is every coefficient
strictly below half. [Regression tests](../src/bounded.rs) exercise that boundary
and compare selected inputs at every shift from 1 through 154 to exact fractions.
A nonpositive shift with a sticky bit has no meaningful midpoint comparison.
Callers that round such a tail must retain at least one explicit guard digit.

## Remaining work in dependency order

1. Connect the wide division and power operations to quotient and remainder
   contracts. The current proofs trust the U512 implementation and its callers.
   Establish guard-digit and alignment preconditions for every producer of a tail.
2. Verify `Format::round` and `Value::scaled` together with carry, exponent
   clamping, signed zero, overflow, underflow and status flags. These feed
   interchange arithmetic, fixed-point conversion and parsing.
3. Compose the finite arithmetic paths, including fast paths and fused operations,
   with exceptional-value and whole-word encoding contracts. Extend the same
   approach to arbitrary precision and context handling.
4. For elementary functions, bound argument reduction, series tails and
   intermediate errors. The interval rule requires valid bounds and a way to
   refine ambiguous cases. Extra guard digits alone give no such guarantee.
