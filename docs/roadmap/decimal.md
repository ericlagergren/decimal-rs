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
