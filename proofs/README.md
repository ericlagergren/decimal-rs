# Proof coverage

A proof here has a specific subject. Kani checks Rust harnesses with
symbolic inputs. Verus checks functions against preconditions and
postconditions, sometimes assuming a table or an accessor. Lean checks
handwritten mathematical models. The link from a Lean model to its Rust
implementation requires review. [Reference tests](../VERIFICATION.md)
exercise combinations of paths that still lack a proof.

## Run the checks

Use the [workflow](../.github/workflows/proofs.yml) for Linux x86-64
downloads, hashes, toolchain setup and paths. It pins Kani 0.69.0, Verus
0.2026.12.20.7c69201, Lean 4.19.0 and Rust 1.100.1, plus Kani's Rust
toolchain. Building numkit itself requires none of the verifiers.

```sh
tools/prove.sh
```

[The driver](../tools/prove.sh) compiles the declet checks, runs Verus on
`rounding.rs`, checks every Lean file, then runs Kani with `alloc` and
without default features. Use `--alloc-only` for the pull request run,
which skips only the second Kani pass. Unwinding assertions remain enabled.
Loop bounds include 3 for narrow arithmetic, 6 for four-limb cuts, 9 for
BID, 10 for eight-limb comparisons and 33 or 65 for byte comparisons.

## Production Rust

Use this inventory to find the exact scope of a check. For assumptions and
gaps, follow the sections on [storage](#storage-and-encoding),
[rounding](#rounding-and-conversion-contracts), [division](#decoded-decimal128-division)
and [models](#mathematical-models).

| Checker | Scope | Claim |
| --- | --- | --- |
| Kani 0.69.0 | [BID words](../crates/numkit/src/proofs/interchange.rs) | Every 32-, 64- and 128-bit pattern matches a separate field specification. Checks sign, class, quantum, coefficient, NaN kind and payload, predicates, canonical bits, preservation of decoded fields and idempotence. |
| Kani | [U512 inputs and outputs](../crates/numkit/src/proofs/wide.rs) | For all eight-limb inputs, the zero tests, compact-path predicate, low word, checked narrowing and re-expansion agree with the little-endian representation. The production digit count gives the defining decimal interval, with one digit for zero. |
| Rust const evaluation (Kani build) | [Powers of ten](../crates/numkit/src/proofs/wide.rs) | Check the unit entry and divide each of the other 154 entries by ten, high limb first. Each has zero remainder and recovers its predecessor. |
| Kani | [Fixed and compact arithmetic](../crates/numkit/src/proofs.rs) | Checked add and subtract including overflow for every raw pair at scale 2 for Fixed32 through Fixed128. Signed magnitude conversion, Fixed96 range and round trip, every four-word DotNetDecimal representation, eight rounding decisions and the shared digit count for every u128. |
| Kani | [Interchange cuts](../crates/numkit/src/limbs.rs) | The digit count that selects each decimal cut gives the defining decimal interval for every magnitude below 10^35 in two limbs, 10^71 in four and 10^143 in eight. |
| Kani | [Signed reduction bins](../crates/numkit/src/interchange/reductions.rs) | For any two in-range bins and incoming carry from −1 through 1, accumulation preserves the exact total and bounds the updated bin and outgoing carry. |
| Kani | [Scoped status](../crates/numkit/src/interchange/context.rs) | For arbitrary parent, child, nested and trap masks, checks flag accumulation, restoration of traps and rounding mode, trap reporting and clearing. |
| Kani | [Fixed256](../crates/numkit/src/fixed/wide/proofs.rs) | All signed add/sub pairs against independent i128 columns, overflow, negation, ordering, raw layout, i128 extension and signed narrowing from every U512 magnitude. Accepted magnitudes round-trip through the production decoder. |
| Kani | [Runtime scales](../crates/numkit/src/fixed/scaled/proofs.rs) | Scaled96 and Scaled128 construction, field expansion and negation for any i128 and i32. The first candidate scale maximizes the digit budget subject to the preferred quantum. |
| Verus 0.2026.12.20.7c69201 | [Rounding](../crates/numkit/src/midpoint.rs) | For every u128 numerator and positive divisor, either sign and every mode, rounded division matches the unbounded integer rule. Separate quotient and remainder inputs require a proper remainder. Increment overflow returns None. |
| Verus | [Discarded digits](../crates/numkit/src/midpoint.rs) | For any u128 and positive even divisor, `cut_compact` returns the floor quotient, inexactness and midpoint relation with a sticky bit. Both widths use the verified `with_tail` rule given a correct remainder comparison. |
| Verus | [Wide shifts](../crates/numkit/src/bounded/limbs.rs) | For every eight-limb input and tail, division by any positive u64 gives the exact long division identity and a proper remainder. For every nonnegative i64 shift, the decimal cut gives the floor quotient, lost bit and midpoint relation. Nonpositive shifts pass through unchanged. |
| Verus | [Value cuts](../crates/numkit/src/bounded/cut.rs) | Check adjusted exponent, exact zero and checked narrowing of the quotient. |
| Verus | [Full decimal128 division](newton.rs) | Given two 34-digit coefficients, either reciprocal seed, the Newton step and single correction yield the exact scaled quotient, remainder and decimal shift. |
| Verus | [Shorter decimal128 division](short_division.rs) | For any two nonzero coefficients up to 34 digits, given their digit counts and decimal powers, the production kernel produces a 34-digit quotient, proper remainder and shift from 0 through 67. |
| Verus | [Preferred exponents](preferred.rs) | The decimal128 exact shortcut removes only zeros introduced by scaling. Its exponent, coefficient, sign and flags are those of the final limb rounding on success. |
| Verus | [Reciprocal division](../crates/numkit/src/interchange/reciprocal.rs) | Exact 128 × 128 product and four-limb layout. Both word sizes recover the Euclidean quotient and remainder with one correction given the table and dividend bounds. |
| Rust const evaluation (unit tests) | [Reciprocal table](../crates/numkit/src/interchange/reciprocal.rs) | Each of the 34 wide and 18 narrow multipliers satisfies its defining inequalities. |
| Verus | [Limb division steps](../crates/numkit/src/limbs/steps.rs) | For every limb count N: sums, differences and products with one limb, with their carries. The word inverse for every divisor with its top bit set and the pair inverse for every such u128. The two-by-one and three-by-two quotients and one step of long division, for divisors of any length up to N limbs, return the Euclidean quotient and a proper remainder. |
| Verus | [Limb products](../crates/numkit/src/limbs/product.rs) | For every limb count, the 2N-limb product is exact and the truncated product is the remainder modulo 2^(64 N). |
| Verus | [Limb division](../crates/numkit/src/limbs/long_division.rs) | For every limb count up to 1,024: bit lengths and shifts. Division of 2N limbs returns the floor quotient and the shifted remainder whenever the quotient fits N limbs, through each of the one-limb, two-limb and general paths. Prepared powers of ten hold 10^k, are refused only when 10^k does not fit, and divide exactly. |
| Verus | [Sums for means](../crates/numkit/src/limbs/sums.rs) | For up to 2^64 terms and exponents within 2^61: a sum that accepts a term changes by exactly that term, at every finer exponent, and cannot overflow. The final difference has the exact magnitude and sign. For operands of up to 16 limbs, the quotient is the floor in its decimal unit, is at least 10^80 and fits eight limbs, and the tail tells whether it is inexact. |
| Verus | [Limb cuts](../crates/numkit/src/limbs/cuts.rs) | For up to 1,024 limbs: every table of powers or reciprocals that compiles is sound for its precision. A cut through a sound reciprocal returns the exact quotient and remainder for every dividend below the divisor times 10^p, for divisors of up to 2N limbs. For up to eight limbs, digit counts are exact for every value that the table of powers covers. |
| Verus | [Final limb rounding](../crates/numkit/src/interchange/finish/steps.rs) | For all five widths from 32 to 256 bits, every magnitude of up to 512 bits and every mode: `round` returns the quantum, coefficient, sign and complete status mask of the exact number, rounded once. This covers the tail, cuts longer than the tables, the carry, signed zeros, clamping, gradual underflow with tininess before rounding, and directed overflow. `shortened` returns the same result exactly when it applies. The result can use its own tables or those of 256 or 512 bits. |
| Rust test | [Tables of the layouts](../crates/numkit/src/interchange/kernel/layout/tests.rs) | Each power, reciprocal and limit that the limb rounding reads satisfies the statement that Verus takes for granted, in independent arithmetic of 1,088 bits. |
| Verus | [Limb decisions](../crates/numkit/src/limbs/decisions.rs) | For every limb count, the last decimal digit and the rounding decision of all eight modes. |
| Verus | [Rounding in the kernel](../crates/numkit/src/limbs/nearest.rs) | For up to eight limbs, in every rounding mode: an exact magnitude times a power of ten is rounded once to the precision, with the carry to the next power of ten, the exponent limits, and the ROUNDED, INEXACT and SUBNORMAL conditions. The digit count always selects a table entry that covers the magnitude. For any number of limbs, a quotient rounds by its remainder. |
| Verus | [Sums and products in the kernel](../crates/numkit/src/limbs/align.rs) | For up to eight limbs, in every rounding mode: the sum of two signed numbers with coefficients of at most P digits is the exact sum, rounded once, for exponents at any distance. This includes the sign of an exact zero. The product of two such coefficients is the exact product, rounded once. The tables of all five layouts meet the requirements. |
| Kani | [Standard library](../crates/numkit/src/limbs/steps.rs) | The specifications that the limb proofs assume: overflowing_add and overflowing_sub for every pair of u64 and u128, div_ceil by 64 for every u32, and pow for ten up to 10^19. |
| Verus | [Decimal128 quotient](dispatch.rs) | For every pair of operands, `divide::quotient` returns the result and status of the final limb rounding, or defers. It defers exactly for special operands, a zero divisor and results next to the exponent limits. The kernel that answers those is not proved. |
| Verus | [Value::scaled](../crates/numkit/src/bounded/scaled.rs) | Checks the unsigned result and exact Range/Inexact error selection, including overflow on multiplication and rounding under the same cut contract. |
| Rust const evaluation | [DPD declets](declets.rs) | All 1,000 encodings and 1,024 decodings agree with a separate decoder driven by selector bits. Checks canonicalization of all 24 redundant encodings. |

## Storage and encoding

- The BID harness specifies literal field widths and biases independently.
  It compares expected words directly so matching encode and decode errors
  cannot hide in a round trip. Exhaustive declet checks leave whole-word
  DPD packing and cross-declet composition open.
- The scale-2 Kani checks cover that instantiation. `Scaled128` and
  [`Scaled256`](../crates/numkit/src/fixed/scaled256.rs) have native-byte reconstruction
  checks and compile-time strides of 20 and 36 bytes. The runtime scale
  proof compares all preferred `i64` and competing `i32` scales for adjusted
  exponents at least `i64::MIN + 39`. A 29- or 39-digit budget can still
  overflow the signed coefficient. Retry selection remains open.
- [`Numeric`](../crates/numkit/src/fixed/numeric.rs) packing and sign extension use one
  precision for each byte width 1–32. Arithmetic harnesses check selected
  precisions, including 38-digit signed operations, 76-digit acceptance
  and compact/wide agreement at 1, 9, 18, 19 and 38. [Tests](../crates/numkit/tests/numeric.rs)
  check endpoints and minimal storage at all 76 precisions.
  [Numeric](Numeric.lean) and [MixedScale](MixedScale.lean) assume correct
  rounding when reasoning about compact capacity, remainders and shifts.
- For [Fixed256 fused addition](../crates/numkit/src/fixed/wide/proofs.rs), Kani checks
  `combine` against independent columns with both signs, overflow and
  all four tail classes. The representatives are 0, 1/4, 1/2 and 3/4.
  [Fused](Fused.lean) justifies the classes and the borrow that complements
  a nonzero fraction after a sign change. Connecting the checks is manual.
  Product formation, the shift and the final increment still need composition.

## Rounding and conversion contracts

[Verus](rounding.rs) checks `Value::scaled` on signed `i64` exponents and
`i32` scales. The specification adds them in unbounded integers. Rust
checks both extremes before adding. An oversized quotient gives `Range`
before an exact conversion can report `Inexact`. A rounding increment
can itself overflow. The result is an unsigned magnitude. The caller
still has to check the destination sign and width.

A sticky bit records a nonzero hidden fraction. The cut needs an explicit
guard digit unless overflow already follows from the integer part.
[The limb proof](limb_math.rs) composes successive cuts of up to 19 digits.
For low remainder x modulo a and next remainder y modulo b the combined
remainder is `y × a + x` modulo `a × b`. With b even, x affects the
midpoint comparison only at a tie. At shift 154, `5 × 10^153` is a tie
in U512. At 155 every coefficient is below half, so larger cuts can use
the same shortcut. [Boundary tests](../crates/numkit/src/bounded.rs) cover this transition.

### From limbs to a result

1. [Division steps](limb_steps.rs) start from a nine-bit inverse table.
   Newton refinement needs at most one final correction. Quotient estimates
   can need two. [Loop invariants](limb_loops.rs) supply a normalized
   divisor, matching inverse and proper remainder, covering equal leading
   limbs, add-back and both one-limb paths. The compiler evaluates the
   `Divisor::table` loop. The proof covers its entries.
2. [Cuts](limb_cuts.rs) use `s = floor(log2(d))` and
   `c = floor(2^(64N + s) / d)`. The inequality
   `2 × 10^p × d ≤ 2^(64N) × (d − 2^s)` bounds the estimate to exact or
   one low for quotients below `10^p`. The theorem assumes successful
   compile-time table checks. The rounding proofs establish the input
   bound for their own calls.
3. [Exact sums](limb_sums.rs) preserve both signed totals when lowering
   the shared exponent. The carry limb and bounds on log₂(10) keep the
   scaled quotient between 2²⁶⁶ and 2²⁹⁰. Input traversal, windowed sums,
   trimming and final rounding require separate checks.
4. [Precision rounding](limb_nearest.rs) takes a magnitude below
   `10^(P + C − 1)` for precision P and cut-table length C. With widely
   separated exponents, [alignment](limb_align.rs) displaces a sticky cut
   off multiples of five. The short and exact sums then differ by less
   than a unit and fall between the same rounding boundaries.
   [Layout bounds](limb_limits.rs) rely on the table assumptions below.
   This leaves decoding, product exponent addition, one-word shortcuts,
   fused alignment and overflow encoding outside that proof.

For fixed-point [exact terms](../crates/numkit/src/bounded/terms.rs), [the proof](terms.rs)
covers `u128` inputs within ±2,500,000,000 exponent units. Products have at
most 78 digits. At most one aligned term loses a fraction. The other has
81 digits, leaving at least 80 after a borrow. [Carry invariants](accumulate.rs)
cover [the production loop](../crates/numkit/src/bounded/accumulate.rs).

### Final limb rounding

[The specification](limb_rounding.rs) drops the fewest places required by
precision and minimum exponent, rounds once and applies the upper bound.
A positive tail requires at least one dropped digit. Nonzero exponents lie
between `i64::MIN + P` and `i64::MAX − 155`. Zero accepts every exponent.
[Worked cases](limb_layouts.rs) exercise ties, carry and range limits.
All 16 status bits are checked, including that unrelated and reserved bits
stay clear.

| Condition | When raised |
| --- | --- |
| Clamped | Exact zero outside the quantum range, nonzero rounded to zero, or an exponent folded down without overflow |
| Rounded | Digits discarded, including zeros, or overflow |
| Inexact | A nonzero fraction discarded, or overflow |
| Subnormal | Nonzero magnitude tiny before rounding, even if the result rounds up to normal |
| Underflow | Tiny before rounding and inexact |
| Overflow | Rounded magnitude outside the finite range, including carry past the largest finite coefficient |

Five axioms (`entries_32` through `entries_256`) describe constants from
loops Verus cannot evaluate. [Layout tests](../crates/numkit/src/interchange/kernel/layout/tests.rs)
check every entry separately. `pairings` verifies the required layout and
table combinations. The [callers](../crates/numkit/src/interchange/finish.rs) choose the
limb count. Exact magnitudes through 128 bits and already-fitting 256-bit
results have separate shortcuts outside this theorem.

## Decoded decimal128 division

The [dispatcher proof](dispatch.rs) starts with decoded operands. For a
finite nonzero pair it relates the [returned quotient](../crates/numkit/src/interchange/divide.rs)
to final limb rounding, including sign, exponent and flags. An exact result
of at most 34 digits can return directly from Emin through Etop. A longer
one needs a post-cut exponent from Etiny up to, but excluding, Etop before
carry. A zero dividend can return a zero at an in-range preferred exponent
for a finite nonzero divisor. Special inputs, zero divisors and the
remaining boundary cases defer to the [edge kernel](../crates/numkit/src/interchange/kernel/edge.rs).

### Quotient and preferred exponent

[Guarded division](quotient.rs) of two nonzero `u128` coefficients at
precision p from 1 to 84 bounds the scaled numerator below `10^124` and
the quotient at or above `10^p`. It covers one- and two-limb divisors and
the 129-bit residual correction. At a requested scale, `quotient_at` checks
shifts 0–77 and all eight rounding rules. The caller computes
`output scale + divisor scale − dividend scale` and narrows the result.
[Input lemmas](terms.rs) check the 39-digit fixed budget and 30-digit
budget for .NET's 29-digit fit loop, leaving scale selection open.

[Equivalence](fast.rs) connects a direct remainder r/d with k extra places
`floor(r × 10^k / d)` and a sticky bit. For exact quotients,
[trimming](preferred.rs) removes zeros in blocks from 32 down to 1,
stopping at the preferred exponent or a nonzero last digit. The direct and
wide paths agree at that exponent.

### Reciprocal and short division

[Reciprocal reduction](reciprocal_math.rs) bounds the initial residual in
`[0, 2d)` when the dividend is below d times `10^16` or `10^34`, depending
on width. One correction suffices. The [Rust table checks](../crates/numkit/src/interchange/reciprocal.rs)
test `c × d ≤ B × x < c × d + d` for multiplier c, radix B and shift
factor x. Review connects this to Verus. Callers in [compact rounding](../crates/numkit/src/interchange/narrow.rs),
[DPD encoding](../crates/numkit/src/interchange/codec.rs) and [formatting](../crates/numkit/src/literal/format.rs)
need their own checks.

For two 34-digit coefficients a and b the divider chooses k = 34 when
a < b and 33 otherwise. It establishes `a × 10^k = q × b + r` with
`0 ≤ r < b` and `10^33 ≤ q < 10^34`. Both reciprocal seeds are checked.

- The [AArch64 seed](narrow.rs) starts with a lower estimate s for
  `2^143/b` and residual `E = 2^143 − s × b`. With `u = E mod 2^52` and
  `v = (s × floor(E/2^52)) mod 2^62`, the refinement t satisfies
  `2^114 × (2^172 − t × b) = E² + b × (s × u + 2^52 × v)`.
  Both seeds leave a nonnegative residual below `2^114`.
- [Newton refinement and composition](newton.rs) take that seed s and
  `E = 2^172 − s × b`. For `X = 2^108` and `W = 2^128` the refined c satisfies
  `X × (W × X − c × b) = E² + b × (s × E mod X) < 2^229`.
  The provisional quotient is exact or one low. The harness checks
  [`finish_division`](../crates/numkit/src/interchange/fast.rs) against the guarded path.
- [Shorter inputs](short_division.rs) use a single `u128` division through
  four divisor digits. Otherwise they pad to 34 digits. Original lengths
  A and B change Newton's shift s to `s + B − A`, ranging from 0 to 67.
  The normalized remainder is divisible by `10^(34 − B)`. Kani checks
  [digit counting](../crates/numkit/src/proofs.rs) separately against the
  [compact table](../crates/numkit/src/bounded/compact.rs).

**Scope.** The edge kernel's complete response, layout dispatch, other
widths, whole-word codecs and later flag propagation remain outside this
composition. Kani checks the U512 accessors, zero test and digit count that
Verus models. Their agreement needs manual review. [Transition tests](../crates/numkit/src/interchange/tests.rs)
compare actual words and masks and [scale tests](../crates/numkit/src/bounded/scaled.rs)
exercise extreme inputs.

## Mathematical models

| Lean files | Established under the model's assumptions | Remaining connection |
| --- | --- | --- |
| [Bounded](Bounded.lean), [FixedWidths](FixedWidths.lean), [Rounding](Rounding.lean) | Digit estimates, 35–68 digit product cuts, scale retry, U512 product and U1024 root capacity, ties, monotonicity and a common-quantum interval rule | Production root inequalities, rounding calls and storage |
| [Decimal256](Decimal256.lean), [DoubleProducts](DoubleProducts.lean) | Finite fields, declet combinations, radix bounds, 140-digit alignment, signed products, nine-limb capacity and four-digit reduction | Rust limb loops, sign decoding, exceptional inputs and allocating arithmetic |
| [Interval](Interval.lean) | Corner bounds enclose interior sums, differences, products, FMA and division for a strictly signed divisor interval | Assumes outward scalar results. Dispatch and elementary functions need separate checks. |
| [IntegerDivision](IntegerDivision.lean) | Shifted subtraction, quotient parity modulo twice the divisor, signed residual and magnitude | Loop induction, modular exponentiation and output narrowing |
| [Means](Means.lean), [WeightedMeans](WeightedMeans.lean), [Norms](Norms.lean) | Radix carry, prefix division, one-unit quotient correction and floor-root digit recurrence | Window traversal, estimate quality and digit selection |
| [ReductionWindow](ReductionWindow.lean) | Adaptive growth preserves ranges, weights and guard digits | Assumes successful reservation. Rust tests compare dense storage and full-span merges on a 128 KiB stack. |
| [Moments](Moments.lean) | Translation invariance, centered numerators, count divisions, standard deviation remainders, merge laws and slot bounds | Decoding, position lookup and preserving state on a rejected update |
| [Batch](Batch.lean), [BatchFormat](BatchFormat.lean) | Length errors, committed prefixes, unchanged suffixes, offsets and field recovery | Scalar results and rendered bytes are inputs to the models. |

## Large radian reduction

[TrigReduction](TrigReduction.lean) models [argument reduction](../crates/numkit/src/math/phase.rs)
and [rounding bounds](../crates/numkit/src/math/trig.rs). The restored error fits 32
reciprocal units. Given a valid enclosure, agreeing shifted endpoints fix
the quotient. Centering bounds the residual by half a quadrant and wraps
the index modulo four. The lemmas also cover split counts, leaf products,
the 128-bit window and tangent magnitude.

[TrigWindow](TrigWindow.lean) covers 19-digit alignment, the Horner step,
U1024 capacity, the largest exponent, whole turns and the strict remainder
test for a retry. [The generator](../tools/turns.py) requires both directed
MPFR bounds on the scaled reciprocal to have the same integer part.
CI compares regenerated bytes. Tests exercise all 19 alignments and check
the maximum finite argument against MPFR on a 256 KiB stack in release mode.

The models assume the digits and integer operations. MPFR, the Chudnovsky
and Machin identities, tail estimates, analytic series errors and Rust
translation remain separate obligations.

## Remaining work in dependency order

1. Check the U1024 division and square root paths and remaining tail producers.
2. Connect conversion to signed narrowing at every width and check the .NET retry policy.
3. Compose finite paths with special values, encoding and flags, then extend coverage to arbitrary precision and contexts.
4. Bound reduction, series tails and intermediate errors before relying on interval agreement for elementary functions. Include a way to refine ambiguous results.
