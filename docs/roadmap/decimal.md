# Decimal formats

[Roadmap](README.md) · [Current arithmetic](../../SUPPORT.md#operators-rounding-and-formats)

The [two encodings](../../crates/numkit/src/interchange/mod.rs) share arithmetic.
For equal-width mixed inputs, preserve the encoding on the left. Changes
to the native methods should retain checked, const and core-only callers.

## D1 · Engineering display

**Available.** All ten floating words have `engineering()`. It streams
exact text with an exponent divisible by three when needed. The
[engineering tests](../../crates/numkit/tests/engineering.rs) exercise padding, signed
zero and NaN diagnostics. Run them with `alloc` as well to compare the
format boundaries with `Decimal::to_engineering_string`.

## D2 · Native power and logarithm conditions

**Proposed after [N6](enclosures.md).** Add `pow_round` and
`log_base_round` with a result and `Status` for `InterchangeContext::record`.
Keep `try_pow_round` and `try_log_round` available. Specify GDA power and
IEEE logarithm rules separately, including signed zero, 0⁰, infinities,
NaN precedence, base restrictions and integer parity on negative bases.

Reuse exact roots, integer powers and powers of ten. Refine other results
within bounded storage. If the rounding remains uncertain, return quiet
NaN and `INSUFFICIENT_STORAGE`. Compare GDA vectors and all eight modes
with independently rounded directed MPFR bounds. Include bases adjacent
to one, cancellation, odd negative powers, subnormals, overflow, nested
traps and mixed encodings. Measure stack use and report unresolved cases.

## D3 · Rounding to an increment

**Available for fixed scales.** [`checked_round_to_increment`](../../crates/numkit/src/fixed/mixed.rs)
rounds to a positive step. Half-even uses the parity of the number of steps.
At a step of 0.05, 1.025 rounds to 1.00 and 1.075 to 1.10.

**Proposed.** Share the quotient decision with runtime scales, .NET,
floating words and both contexts. A large quotient needs only its relevant
low digits, including the final step digit for `ZeroFiveUp`. Specify the
preferred exponent and report an error or invalid operation if the chosen
multiple cannot fit exactly. Check 0.05, 0.25, 2.5, negative ties, tiny
steps, signed zeros, invalid steps and overflow against integer remainders.

## D4 · Product division at a target scale

**Available for fixed scales.** `checked_mul_div_to` retains the product
through division. [Mixed-scale tests](../../crates/numkit/tests/mixed_scale.rs) cover the
existing implementation.

**Proposed after D3.** Extend the operation to runtime scales and add
`mul_div_round` on words. Add `mul_div`, `div_to_scale` and
`mul_div_to_scale` on `Context`. Combine exponents before expansion and
round from the final remainder. Specify zero divisors, nonfinite values
and impossible destination quantum. Compare against exact fractions
when products overflow but quotients fit, near subnormal limits and at
a carry. Include [R1's midpoint regression](ratios.md).

## D5 · More streaming formats

**Proposed.** Extend [existing accumulators](../../SUPPORT.md#streaming-accumulation)
to runtime scales and arbitrary precision. Store occupied exponent
positions, with explicit capacities in core builds and resource limits
for growing storage. Borrow arbitrary-precision inputs and use a context
at finalization. Add direct output scales after D4.

Check `push`, `add_product`, `merge` and `finish_round` against integer
sums and slice results. Test empty input, permutations, partitions, distant
exponents and cancellation. Failed updates should preserve state, including
on count overflow. Measure memory against input size and occupied positions.

## D6 · Remaining half-rounding modes

**Proposed. Decide before the first release.** [`Rounding`](../../crates/numkit/src/midpoint.rs)
has three tie rules: to even, away from zero and toward zero. It lacks ties
toward positive and negative infinity, which JavaScript's `Intl` calls
`halfCeil` and `halfFloor`. Under the first, 2.5 rounds to 3 and −2.5 to −2.
Under the second they round to 2 and −3.

The enum is exhaustive, so a later variant would break callers that match
on every mode. Add both modes now or mark the enum `#[non_exhaustive]`.
Extend the exhaustive small-context checks, rounding proofs and interval
agreement tests from eight modes to ten. Measure the dispatch cost for the
existing modes.

## D7 · Remaining IEEE 754-2019 operations

**Proposed.** `compound` belongs to [A1](algorithms.md). Roots, `exp10`,
`log2p1` and half-turn trigonometry belong to the
[additional packages](enclosures.md#additional-math-packages).

| Operation | Scope and critical cases |
| --- | --- |
| Narrowing arithmetic | Round once from wide operands to a narrower word in core builds. For d128 inputs 1.0000000000000005 and 1E−40, rounding the sum to d128 and then d64 gives 1.000000000000000. One rounding gives 1.000000000000001. `Context::DECIMAL64` already does this with `alloc`. |
| `minimum`, `maximum` and the `Number` variants | Supply the magnitude forms too. The first pair propagates NaN and the variants prefer a number. Order −0 below +0. Compare with the GDA `min` and `max`, which treat signaling NaNs differently. |
| `powr` | Define the power as exp(y ln x). Unlike `pow`, negative bases, 0⁰, ∞⁰ and 1^∞ are invalid. Share the kernel from D2. |
| Scaled products | Return a significand and a separate exponent for products of a slice, sums or differences of pairs. Test inputs whose running product overflows or underflows. |
| NaN payloads | Read and set the payload on BID and DPD words for quiet and signaling NaNs. Only `Decimal::payload` is public today. Test the widest payload and values that do not fit. |

## Open questions on fixed point

- **Operators.** `Fixed*`, `Numeric` and `Scaled*` have no `+`, `-` or `Sum`,
  and no `Neg`. Checked methods keep overflow and the rounding mode visible.
  Reconsider only with a clear contract for overflow, as `DotNetDecimal` has.
- **Unsigned and wider coefficients.** All fixed types are signed and stop
  at 256 bits. `Decimal` covers larger values with `alloc`. Add either only
  for a concrete storage format or caller.
