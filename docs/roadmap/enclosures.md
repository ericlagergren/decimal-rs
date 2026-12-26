# Enclosures and numerical guarantees

## First milestone

[`Interval::try_round_to`](../../crates/numkit/src/interval.rs) returns one finite answer
when both closed endpoints round to the same number and zero sign. For
example, [0.333, 0.334] rounds to 0.33 in cents under half-even. A wider
interval that touches 0.335 needs refinement. The returned exponent comes
from the lower endpoint. Neither the preferred exponent nor the exactness
of the unknown value follows from this check.

All existing interval types can be sources. Targets are the fixed scales,
`Numeric`, BID and DPD. Before admitting a runtime-scale target, establish
monotonicity across every coefficient limit. The same change adds
`try_magnitude` and `try_mignitude`. A signed minimum at the far end of
an interval must not prevent computing the nearest distance to zero.
[Tests](../../crates/numkit/tests/interval_round.rs) cover the eight rounding modes,
ties, jumps, underflow, zero signs, overflow and magnitude limits.

## N1. Finite subdivision

All 21 endpoint types support `try_midpoint`, `try_radius` and `try_bisect`
without allocation. The mean kernel rounds once after exact accumulation.
The outward radius covers both distances from the rounded midpoint. It can
overflow even when the midpoint and both children fit. Bisection only
returns children when both are strictly smaller than the parent.

The [subdivision tests](../../crates/numkit/tests/interval_subdivision.rs) cover signed
extrema, adjacent words, subnormals, scale changes and zero signs. They also
compare integer midpoints and radii against an independent half-even rule.

## Planned work in dependency order

Each row is a separate review unit. Keep the finite interval API and its
existing domain errors stable. The new names below are proposals.

| Step | Deliverable | Acceptance test |
| --- | --- | --- |
| N2 | Under `alloc`, add finite `Decimal` enclosures with explicit working precision. Use independent downward and upward contexts. Convert exact rational inputs directly with directed division. Add a context version of unique rounding. | Compare all four arithmetic operations, FMA and square root against exact rational bounds or squared inequalities. Exercise subnormals, clamp, exponent gaps and work limits. Internal flags stay local. |
| N3 | Build a separate extended interval type for empty and unbounded sets. Add decorations recording domain validity and continuity, including ill-formed input. Define hull and split division across zero. | Check invalid, empty and entire cases, division by intervals touching and crossing zero, and partial-domain square roots. Publish the exact IEEE 1788 subset tested before claiming conformance. |
| N4 | After N1 and N2, add a midpoint and nonnegative radius representation. Include midpoint rounding error in every outward radius. Expose conversions, containment and relative accuracy. | Round trips through endpoints preserve containment. Test cancellation, radii spanning zero, narrow balls at huge exponents and exact zero-radius inputs. |
| N5 | After N2, implement the accuracy policies below for `exp`, `ln` and `log10` in that order. Use independently bounded constants, range reduction, truncation remainders and evaluation error. | Review the error derivation for each kernel. Compare with independent directed MPFR enclosures near boundaries. Verify exact cases, flags, traps and intentional budget exhaustion. |
| N6 | Reuse N5 infrastructure to enclose general powers and arbitrary-base logarithms. Extend directed IEEE coverage and pair with the native status API. Add interval trig, inverse trig and hyperbolic families. | Split domains at extrema and poles using bounded argument reduction. Include intervals spanning a full period, poles just outside the bounds and negative bases with integer powers. |
| N7 | Use N1, N2 and N4 in root isolation, polynomial evaluation and adaptive quadrature. | Keep a sign bracket for simple roots. Report unresolved multiple roots and subdivision exhaustion. Require integration error bounds before advertising a validated integral. |

## Accuracy contract for N5 and N6

Preserve current guarded kernels for callers choosing the existing API.
Make these opt-in guarantees available per operation as bounds become available.

* **Enclosing** returns lower and upper bounds at the requested working precision.
* **Faithful** returns one of the two representable neighbors bracketing the
  exact value, preserving exact results. Require evidence of adjacency.
* **Correctly rounded** returns the value prescribed by the destination and
  requested mode. Keep GDA half-even operations separate from explicitly
  directed operations.

Handle exact powers of ten, zeros, infinities, NaNs and domain errors first.
Refine rigorous bounds at increasing precision until the destination is
unique. Resolve ties and prove status flags separately, including exactness
and tininess. On exhaustion report an explicit error or
`INSUFFICIENT_STORAGE` under the context contract. Never silently select
the last approximation. A passing vector suite alone cannot establish
the bound.

## Additional math packages

Stage each family behind a narrow trait or inherent API. Record supported
formats, error contract, exceptional arguments, and resource bounds per
function in [SUPPORT.md](../../SUPPORT.md). Start with reference vectors
and exact cases in parallel with N1–N5. Release certified variants only
after their bounds pass review.

| Family | Work and prerequisites | Checks |
| --- | --- | --- |
| Roots | Add decimal nth roots, reciprocal square root and rational powers. Reduce exponents and detect perfect powers with the exact rational root code before approximation. | Odd roots of negatives, even-root domain errors, exact roots, zero and midpoint ties. |
| Stable logs and exponentials | Build `log2p1`, `log10p1`, `exp2m1`, `exp10`, `exp10m1` and `logaddexp` on bounded small-argument series and N5. | Tiny inputs, widely separated operands, cancellation and overflow thresholds. |
| Trigonometry | Extend half-turn reduction with `tan_pi`, `asin_pi`, `acos_pi`, `atan_pi`, `atan2_pi` and explicitly normalized sinc. | Exact integers and half-integers, signed zero, all quadrants and large arguments. |
| Discrete math and means | Add exact factorial, binomial, harmonic and Bernoulli values with size limits. Build geometric, harmonic and arithmetic-geometric means with documented domains. | Compare small exact tables, define the first Bernoulli sign, test scale invariance and prevent intermediate product overflow. |
| Gamma and probability | Reuse the log-gamma workspace for positive and signed log-gamma, digamma, incomplete gamma and beta. Add inverse erf and erfc, normal CDF and inverse CDF using tail formulas and bracketed inversion. | Check sign changes, poles, reflection identities, extreme tails and endpoint probabilities against independent enclosures. |
| Further special functions | Split zeta, Bessel, exponential integral, Airy and Lambert W into individual proposals with real domains, branch conventions and asymptotic cutoffs. | Compare with Arb across branch points, zeros, singularities and overlap between approximation regimes. |
