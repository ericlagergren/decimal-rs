# Enclosures and numerical guarantees

[Roadmap](README.md) · [Interval behavior](../../SUPPORT.md#closed-intervals) · [Proof boundaries](../../proofs/README.md)

## Unique rounding

**Available.** For example, every value in [0.333, 0.334] rounds half-even
to 0.33 at scale two. Extending the upper endpoint to 0.335 makes the
answer uncertain. [`try_round_to`](../../crates/numkit/src/interval.rs) compares the two
rounded values and their zero signs. It takes the result exponent from
the lower endpoint. Agreement alone says nothing about exactness or the
preferred exponent of the unknown value.

[Tests](../../crates/numkit/tests/interval_round.rs) cover eight modes, signed zeros,
ties, range boundaries, magnitude and mignitude. Before allowing a
runtime-scale destination, show that rounding stays monotone through
each coefficient limit.

## N1–N4 · Representations

| Step | Status | Contract and checks |
| --- | --- | --- |
| N1 · Subdivision | Available | [Midpoint, radius and bisection](../../crates/numkit/tests/interval_subdivision.rs) use bounded storage. The outward radius can overflow even when the midpoint fits. Return children only if both shrink. |
| N2 · Decimal endpoints | Available with `alloc` | [Directed arithmetic](../../crates/numkit/tests/enclosures.rs) uses the caller's precision and exponent limits. Check exact rational containment, square inequalities, clamping, subnormals, large exponent gaps and flags. Unique rounding with a configurable destination context remains a proposal. |
| N3 · Extended intervals | Proposed | Keep empty and unbounded sets separate from finite intervals. Specify decorations for validity and continuity, hulls, split division across zero and partial-domain roots. Define the tested IEEE 1788 subset explicitly. |
| N4 · Balls | Available | [`Ball`](../../crates/numkit/src/ball.rs) includes midpoint rounding error in its radius. Check containment through both conversions, cancellation, intervals spanning zero and narrow balls at large exponents. Relative accuracy queries remain a proposal. |

## Accuracy contract for N5 and N6

**Proposed.** Preserve the guarded functions. Introduce stronger guarantees
one operation at a time, with separate evidence for each promise.

| Promise | Required evidence |
| --- | --- |
| Enclosing | The exact result lies between the lower and upper bounds. |
| Faithful | The result is exact or one of the two adjacent representable values bracketing it. |
| Correctly rounded | The result is the one selected by the requested rounding mode, including ties. |

N5 starts with exp, then ln and log10. Account for constant errors,
argument reduction, truncation and evaluation. Handle exact powers of ten,
zeros, infinities, NaNs and domain errors first. Refine until the destination
is determined. On budget exhaustion return an explicit error or
`INSUFFICIENT_STORAGE`. Verify exactness, tininess, flags and traps
independently. Use directed MPFR comparisons around rounding boundaries
alongside review of each bound.

N6 extends those bounds to general powers and arbitrary-base logarithms
with [D2](decimal.md). Include negative bases and integer exponents.
For interval trig, inverse trig and hyperbolics, split at extrema and poles.
Test a full period and poles just outside each endpoint.

Bounded floating-point intervals already have `try_exp` and `try_ln`.
`Interval<Decimal>` has no `exp_with` or `ln_with`, and `Ball` has neither
function. Add both once N5 supplies certified bounds at a context's
precision. For a ball, include the spread across the radius in the result.

Until N5 and N6 land, general powers, arbitrary-base logarithms, gamma,
the error functions and `Decimal`'s elementary functions have no universal
correct-rounding guarantee. The [reference](../../SUPPORT.md#directed-elementary-functions)
lists the cases that do round correctly.

## N7 · Roots and quadrature

[Polynomial bisection](../../crates/numkit/src/roots.rs) already returns a sign bracket
and stopping reason. [Sample integration](../../crates/numkit/tests/quadrature.rs)
rounds a weighted expression. Proposed extensions use subdivision,
decimal endpoints and balls to isolate roots and bound adaptive quadrature.
Report uncertain multiple roots and exhausted subdivision explicitly.
Validated integration needs a bound on integration error.

## Additional math packages

These are proposed families. Each needs per-function domains, supported
formats, resource limits, exact cases and independent references.

| Family | Proposed scope | Critical cases |
| --- | --- | --- |
| Roots | nth roots, reciprocal root and rational powers using exact perfect-power detection | Negative odd roots, even-root domain, zero and ties |
| Logs and exponentials | `log2p1`, `log10p1`, `exp2m1`, `exp10`, `exp10m1` and `logaddexp` after N5 | Tiny arguments, separated operands, cancellation and overflow |
| Trigonometry | `tan_pi`, inverse half-turn calls and normalized sinc | Integers, half-integers, quadrants, signed zeros and large arguments |
| Discrete functions and means | Factorial, binomial, harmonic and Bernoulli values, geometric, harmonic and arithmetic-geometric means | Size limits, first Bernoulli sign, scale invariance and intermediate overflow |
| Gamma and probability | Signed log-gamma, digamma, incomplete gamma and beta, inverse erf and erfc, normal CDF and inverse | Reflection, poles, tail probabilities and endpoints |
| Other functions | Separate designs for zeta, Bessel, exponential integral, Airy and Lambert W | Use Arb around branch points, zeros, singularities and asymptotic transitions |
