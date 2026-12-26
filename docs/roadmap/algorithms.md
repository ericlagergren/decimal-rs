# Algorithms and applications

[Roadmap](README.md) · [Current reductions](../../SUPPORT.md#finite-slice-reductions) · [Composite types](../../SUPPORT.md#composite-types)

These notes cover calculations built on the scalar kernels. Special
functions stay with the [additional math packages](enclosures.md#additional-math-packages).

## A1 · Compound growth and cash flows

**Proposed.** Start with `compound(x, n)`, which is (1 + x)ⁿ for an
integer n. Forming 1 + x first can discard the low digits of a small rate
before the power magnifies the loss. Follow IEEE 754-2019 for the domain
x ≥ −1, n = 0 and the pole at x = −1 with negative n. Add a companion for
(1 + x)ⁿ − 1, which would otherwise cancel.

Build annuity payment, present value and future value on those two
functions, then net present value and internal rate of return. Take evenly
spaced periods and leave calendars and day counts to the caller. Handle a
zero rate explicitly. A cash flow with several sign changes can have
several rates of return, so report a bracket and stopping reason as
[`try_polyroot`](../../crates/numkit/src/roots.rs) does. Nominal rate
conversion also needs nth roots from the additional packages.

Compare against exact rational powers for small n and directed MPFR bounds
otherwise. Include rates near zero and −1, long terms, overflow and the
[loan example](../../crates/numkit/examples/loan.rs).

## A2 · Order statistics and regression

**Proposed.** [Centered statistics](../../SUPPORT.md#centered-statistics)
stop at variance, standard deviation and covariance.

- **Median and quantiles.** Select from caller-owned storage so core builds
  need no allocation. Name the interpolation rule for each quantile, since
  common definitions disagree on small samples. Round the interpolated
  value once. Reject NaNs and empty input.
- **Correlation and linear regression.** Derive both from the exact state
  in `ExactCovariance`. Round correlation, slope and intercept from exact
  ratios rather than from a rounded variance. Zero variance gives
  `DivisionByZero`.
- **Skewness and kurtosis.** Extend the exact state to third and fourth
  moments. Bound the extra carry bits and storage first. State the
  population and sample corrections and whether kurtosis is excess.

Check permutations, partitions and merges against Python `Fraction`.
Include ties, constant columns, two-point samples and distant exponents.

## A3 · Dual and complex functions

**Proposed.** [`Dual` and `Complex`](../../crates/numkit/src/pairs.rs) provide
`exp`, `ln`, `sqrt`, `sin` and `cos`. Add tangent, powers, inverse
trigonometric and hyperbolic functions to both.

For `Complex`, fix the principal branch and the side chosen by a signed
zero on each cut. For `Dual`, specify the derivative at endpoints such as
`asin(1)` and for a zero base. Second derivatives and several independent
variables need separate types, since `Dual` carries one first derivative.

Compare values with Arb and derivatives with their closed forms. Test both
sides of every branch cut, cancellation near zeros and overflow in an
intermediate that the final result avoids.
