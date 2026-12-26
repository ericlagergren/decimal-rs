# Decimal API by type

## Cargo features

The default build uses `core` and fixed-size integer storage. Enabling
`std` also enables `alloc`. Enabling `alloc` alone keeps the crate `no_std`.

| Features | Available API |
|---|---|
| None | All twenty-one fixed-width numeric types, DPD words, generic arithmetic, rounding and status types |
| `std` | All of `alloc` plus standard library support in the crate and its arbitrary-precision dependencies |
| `alloc` | Adds `Decimal`, `Context`, arbitrary-precision conversions and series, and adaptive decimal256 exact reductions. Works with `no_std` |
| `alloc, serde` | [Serialization](#serde-representation) for all twenty-two numeric types |
| `serde` without `alloc` | [Serialization](#serde-representation) for all twenty-one fixed-width numeric types |
| `large-dpd-tables` | Use 8 KiB of additional read-only lookup tables when decoding DPD64, DPD96 and DPD128 |
| `num-traits` | `Num`, `Signed`, `ConstZero`, `ConstOne` and `MulAdd` on floating types. `Bounded` on fixed-width types. `FromPrimitive` and `ToPrimitive` on all types |

With `alloc`, streaming sums and dot products for decimal96 and decimal128
also use [adaptive storage](#decimal256-resource-bounds).

Cargo unifies features across dependents. Both `numkit-comparison` and
`numkit-real` request `alloc`. Use the [standalone client](tools/noalloc) to check the
default dependency independently of other workspace packages.

## Numeric types

| Type | Representation | Arithmetic entry points | Ordering and hashing |
|---|---|---|---|
| `Bid32` (`d32`), `Dpd32` | BID or DPD, 7 digits, normal adjusted exponent −95…96 | Operators, explicit rounding, generic math | Partial, `total_cmp` |
| `Bid64` (`d64`), `Dpd64` | BID or DPD, 16 digits, −383…384 | Same as d32 | Partial, `total_cmp` |
| `Bid96` (`d96`), `Dpd96` | BID or DPD, 25 digits, −1535…1536 | Same as d32 | Partial, `total_cmp` |
| `Bid128` (`d128`), `Dpd128` | BID or DPD, 34 digits, −6143…6144 | Same as d32 | Partial, `total_cmp` |
| `Bid256` (`d256`), `Dpd256` | BID or DPD, 70 digits, −1572863…1572864 | Same as d32 | Partial, `total_cmp` |
| `Fixed32<S>` | Signed 32-bit coefficient × 10⁻ˢ | Checked methods, generic math | `Eq`, `Ord`, `Hash` |
| `Fixed64<S>` | Signed 64-bit coefficient × 10⁻ˢ | Checked methods, generic math | `Eq`, `Ord`, `Hash` |
| `Fixed96<S>` | Signed 96-bit coefficient × 10⁻ˢ | Same as Fixed64 | `Eq`, `Ord`, `Hash` |
| `Fixed128<S>` | Signed 128-bit coefficient × 10⁻ˢ | Same as Fixed64 | `Eq`, `Ord`, `Hash` |
| `Fixed256<S>` | Signed 256-bit coefficient × 10⁻ˢ | Same as Fixed64 | `Eq`, `Ord`, `Hash` |
| `Scaled96` | Signed 96-bit coefficient, runtime i32 scale | Checked methods, generic math | Numeric `Eq`, `Ord`, `Hash` |
| `Scaled128` | Signed 128-bit coefficient, runtime i32 scale | Checked methods, generic math | Numeric `Eq`, `Ord`, `Hash` |
| `Scaled256` | Signed 256-bit coefficient, runtime i32 scale | Checked methods, generic math | Numeric `Eq`, `Ord`, `Hash` |
| `Numeric<P, S>` | Precision-limited signed coefficient, scale S | Checked methods, generic math | `Eq`, `Ord`, `Hash` |
| `Compact64` | Signed 56-bit coefficient, runtime i8 scale | Checked methods, generic math | Numeric `Eq`, `Ord`, `Hash` |
| `DotNetDecimal` | 96-bit magnitude, separate sign, scale 0…28 in four words | Operators, checked methods, generic math | Numeric `Eq`, `Ord`, `Hash` |
| `Decimal` (alloc) | Inline `u128` or `BigUint`, signed exponent | Operators, generic math, configurable `Context` | Partial, `total_cmp`, `total_cmp_abs` |

All twenty-two implement `Clone`, `Debug`, `Default`, `PartialEq`, `PartialOrd`,
`FromStr`, `Display`, [`DecimalOperand` and `DecimalMath`](crates/numkit/src/traits/number.rs).
The twenty-one fixed-width numeric types are also `Copy`. All twenty-two implement
`LowerExp` and `UpperExp`. All fixed-width numbers support exact
`TryFrom` conversions to and from every primitive integer width.
These conversions reject fractions, nonfinite values and range errors.

## Shared arithmetic

Each row names the trait to import for a concrete method. A generic
`T: DecimalMath` includes all groups. Algorithms can also ask for
one group or a combination like `DecimalArithmetic + DecimalRoots`.
Every `try_*` returns a `Result` with `ConversionError`. Arithmetic takes
same-type operands, including the scale parameter, and returns the same
representation. `try_powi` takes an `i32` and `try_sin_cos` returns a pair.

| Trait | Methods |
|---|---|
| `DecimalConvert` | `try_from_exact` and `try_from_rounded` from any `DecimalOperand` |
| `DecimalClassify` | `is_sign_negative`, `is_finite`, `is_infinite`, `is_nan`, `is_signaling`, `is_zero`, `is_integer`, `exponent`, `precision`, `adjusted`, `same_quantum`, `total_cmp`, `total_cmp_abs` |
| `DecimalInspect` | `digits`, `coefficient_digits`, `integer_digits`, `fractional_digits`, `significant_digits`, `trailing_zeros`, `digit_at`, `is_power_of_ten`, `is_even`, `is_odd`, `fits_precision_scale` |
| `DecimalDecompose` | `try_split`, `try_fract`, `try_reduce`, `try_significand`, `try_to_ratio` |
| `DecimalSpacing` | `try_quantum`, `try_ulp`, `try_spacing_up`, `try_spacing_down`, `try_ulp_distance`, `try_next_up_by`, `try_next_down_by`, `try_next_up_by_wide`, `try_next_down_by_wide` |
| `DecimalArithmetic` | `try_abs`, `try_neg`, `try_copy_sign`, `try_add`, `try_sub`, `try_mul`, `try_div`, `try_rem`, `try_mul_add` |
| `DecimalRound` | `try_quantize`, `try_scaleb`, `try_round_to_int`, `try_floor`, `try_ceil`, `try_trunc` |
| `DecimalDivRem` | `try_div_rem`, `try_div_int`, `try_div_floor`, `try_div_ceil`, `try_div_euclid`, `try_rem_euclid`, `try_div_rem_euclid`, `try_rem_near`, `try_is_multiple_of` |
| `DecimalFused` | `cmp_products`, `try_mul_add_mul`, `try_mul_sub_mul` and both arithmetic methods with a `_round` suffix |
| `DecimalFraction` | `try_continued_fraction`, `try_convergents`, `try_limit_denominator` |
| `DecimalPolynomial` | `try_polyval`, `try_polyval_with_derivative` and both methods with a `_round` suffix |
| `DecimalMean` | `try_mean`, `try_mean_round`, `try_mean_exact` |
| `DecimalMoments` | `try_variance`, `try_std_dev` and `try_covariance`, with `_round` and `_exact` variants |
| `DecimalWeightedMean` | `try_weighted_mean`, `try_weighted_mean_round`, `try_weighted_mean_exact` |
| `DecimalPolynomialRoot` | `try_polyroot` |
| `DecimalQuadrature` | `try_integrate`, `try_integrate_round`, `try_integrate_exact` |
| `DecimalInterpolate` | `try_interpolate`, `try_interpolate_round`, `try_interpolate_exact` |
| `DecimalSpecial` | `try_erf`, `try_erfc`, `try_gamma` |
| `DecimalNorm` | `try_norm_l1`, `try_norm_l2`, `try_norm_inf`, `try_sum_squares`, `try_mean_square`, `try_rms`, each with `_round` and `_exact` variants |
| `DecimalRoots` | `try_sqrt`, `try_cbrt`, `try_hypot`, `try_hypot3` |
| `DecimalExp` | `try_e`, `try_pow`, `try_powi`, `try_exp`, `try_exp2`, `try_exp_m1`, `try_ln`, `try_ln_1p`, `try_log2`, `try_log10`, `try_log` |
| `DecimalTrig` | `try_pi`, `try_sin`, `try_cos`, `try_sin_cos`, `try_tan`, `try_asin`, `try_acos`, `try_atan`, `try_atan2` in radians. `try_sin_pi` and `try_cos_pi` in half-turns |
| `DecimalHyperbolic` | `try_sinh`, `try_cosh`, `try_tanh`, `try_asinh`, `try_acosh`, `try_atanh` |

For constant expressions, all bounded types expose `const_try_erf` and
`const_try_erfc`. Use the ordinary `try_erf` and `try_erfc` methods at
runtime. The inherent `try_gamma` works in both settings.

The [format-specific traits](crates/numkit/src/traits/capabilities.rs) expose operations
whose semantics depend on the representation.

- `DecimalFloat` adds `next_up`, `next_down` and `next_toward`. For
  `Decimal` these use `Context::DEFAULT`. Choose `Context::next_plus`,
  `next_minus` or `next_toward` to specify a precision.
- `DecimalEncoding` exposes the native `Bits` and `Bytes` types, bit and
  byte access, canonicalization and conversion between BID and DPD.
- `DecimalInterchange` extends `DecimalEncoding` with the format limits,
  numeric constants, `try_from_with_status` and flag-returning IEEE
  operations. Use `T: DecimalEncoding<Bits = U::Bits>` to require words of
  equal width. For concrete types, import `DecimalEncoding` to use its
  methods through trait syntax.
- `DecimalFixed` adds `scale`, `try_mul_round`, `try_div_round`,
  `try_mul_add_round` and `try_sqrt_round`. All fixed-point types
  expose a signed scale as an `i32` through the trait and keep checked arithmetic because finite coefficients can overflow.

Floating-point arithmetic can return `Ok(NaN)` or `Ok(Infinity)`. Fixed-point
destinations reject nonfinite results and overflow. Checked division and
remainder reject zero divisors. Exact conversion rejects numerical rounding
and can change the representation, including the scale of zero.
Rounded conversions preserve signaling NaNs in IEEE formats and keep
the low payload digits that fit. Overflow follows the requested rounding
direction. Use `try_from_with_status` to distinguish an overflow from an
infinite input. An arbitrary-precision destination keeps the exact value.

For example, this computes a norm in cents and converts it to decimal64
without an allocator.

```rust
use numkit::{ConversionError, DecimalConvert, DecimalRoots, Fixed64, d64};

fn norm<T: DecimalRoots>(x: &T, y: &T) -> Result<T, ConversionError> {
    x.try_hypot(y)
}

type Cents = Fixed64<2>;
let z = norm(&Cents::from_raw(300), &Cents::from_raw(400))?;
assert_eq!(z.raw(), 500);
assert_eq!(d64::try_from_exact(&z)?, "5".parse::<d64>()?);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Operators, rounding and formats

- [Floating-point operators](crates/numkit/src/traits/operators.rs) on `Decimal` and the ten
  IEEE types cover `+`, `-`, `*`, `/`, `%`, unary negation, the five compound
  assignments, `Sum` and `Product`, including borrowed inputs. Binary operators,
  assignments, fused multiply-add and their explicit rounding variants take
  either encoding of a given IEEE width. The left operand determines the
  result encoding. For different widths or fixed-point scales, choose a
  destination with `DecimalConvert` or use a context. All floating
  types support signed zero, infinities,
  quiet and signaling NaNs, `abs`, `copy_sign`, `with_sign`, `is_sign_negative`,
  `is_finite`, `is_infinite`, `is_zero`, `is_nan` and `is_signaling`.
- [BID and DPD](crates/numkit/src/interchange/mod.rs) operators use the format precision and nearest-even
  rounding. Inherent `sqrt` and `mul_add` return the same type.
  `add_round`, `sub_round`, `mul_round`, `div_round`, `mul_add_round`,
  `rem_round`, `sqrt_round`, `scaleb_round`, `quantize_round` and `round_to_int` return
  `(Self, Status)`. Directed elementary functions are listed below.
  Ordinary parsing rounds to nearest even.
  `parse_round` returns flags, `parse_exact` preserves the numerical value,
  and `parse_quantum` also preserves the exponent and trailing zeros.
  The `engineering()` display adapter writes exact GDA engineering notation
  without allocation, using an exponent divisible by three when needed.
  Width and sign flags are supported. Precision is ignored.
  Raw access includes `from_bits`, `to_bits`,
  big- and little-endian bytes, `from_bid_bits`, `to_bid_bits`,
  `from_dpd_bits`, `to_dpd_bits`, `canonical` and `is_canonical`.
- [Signed fixed point](crates/numkit/src/fixed/mod.rs) uses `S: i16`, `SCALE`, `from_raw`
  and `raw`. Negative scales represent multiples of powers of ten. Fixed96 checks that the supplied `i128` fits. All five have
  `checked_neg`, `checked_add`, `checked_sub`, `checked_mul`, `checked_div`
  and `checked_rem`. Multiply and divide take a rounding mode. Their
  generic counterparts use nearest even. Parsing requires an exact fit.
- `Fixed256<S>` stores four little-endian two’s-complement words.
  `from_raw` and `raw` use `[u64; 4]`. `from_i128` sign-extends a raw
  coefficient. `checked_mul_add` takes a rounding mode. Fused operations
  retain all product digits through cancellation.
- `Numeric<P, S>` stores a signed coefficient in the minimum number of
  whole bytes for its decimal precision. For P = 2, 9, 19, 38 and 76 the
  sizes are 1, 4, 9, 16 and 32 bytes respectively. The scale takes no
  storage. Generic code over P needs `where (): NumericPrecision<P>`
  on stable Rust. All precisions from 1 through 76 are implemented.
  `raw` still returns four sign-extended words, and `into_fixed` returns
  `Fixed256<S>`. The compact layout is private to the implementation.
  Operations check the decimal bound after rounding. Fused operations
  and exact reductions check only the final result. Mixed-scale methods
  retain P. Use `DecimalConvert` to change both P and S at once.
- `Compact64` uses the same runtime arithmetic with a signed 56-bit
  coefficient in the upper bits and an i8 scale in the low byte.
  `new` and explicit rescaling reject out-of-range scales. Arithmetic
  can change the preferred scale to fit. Every `u64` decodes through
  `from_bits` and `to_bits` preserves trailing zeros.
- [Scaled96](crates/numkit/src/fixed/scaled.rs), `Scaled128` and `Scaled256` store a signed runtime scale. Addition and
  subtraction are exact and preserve the finer scale when possible.
  Use `checked_mul_exact`, `checked_div_exact` or `rescale_exact` to forbid
  rounding. `checked_mul` and `checked_div` require a mode and preserve the
  preferred scale for exact results when possible. `checked_div_to` rounds
  once at the requested output scale. Generic math uses half-even. See
  [large radian arguments](#large-radian-arguments) for reduction limits.
- [DotNetDecimal](crates/numkit/src/fixed/dotnet.rs) exposes `new`, `from_bits`, `to_bits`,
  `coefficient`, `scale` and `is_sign_negative`. It supports signed zero and
  the five checked binary methods. It rounds to nearest even when needed
  and accepts exact literals. `checked_mul_round` and `checked_div_round`
  allow explicit rounding. The layout follows `System.Decimal.GetBits`.
  The operators, `Sum` and `Product` panic on overflow and zero divisors, as
  `System.Decimal` throws. Integers of up to 64 bits convert with `From`, and
  `from_f64_digits` rounds an `f64` to a number of significant digits.
- The other fixed-point types have no binary arithmetic operators, compound
  assignments, `Sum` or `Product`. They return errors through checked methods.
- [Dpd](crates/numkit/src/dpd/mod.rs) wraps a `u32`, `u64`, `Bits96`, `u128` or `Bits256` word. It implements
  `DecimalOperand` and raw equality. It supports `from_bits`, `to_bits`,
  endian byte conversions, `from_bid`, `decode`, `canonical`, `is_canonical`,
  `with_sign`, `is_sign_negative` and unary negation. Sign changes preserve
  redundant encodings. Call `numeric()` to keep the same DPD bits with
  numeric semantics, or `decode()` to convert to canonical BID.
  `From` works in both directions for either matching numeric type.
  Going through BID canonicalizes the word.

[Rounding](crates/numkit/src/midpoint.rs) has eight modes, `HalfEven`, `HalfUp`, `HalfDown`,
`Down`, `Up`, `Ceiling`, `Floor` and `ZeroFiveUp`.
[Status](crates/numkit/src/status.rs) represents 14 conditions. It supports `contains`,
`intersects`, `is_empty`, union, intersection and complement.

## General Decimal Arithmetic

This section states how each type relates to version 1.70 of the [General
Decimal Arithmetic specification](https://speleotrove.com/decimal/decarith.html)
(GDA). [Verification](VERIFICATION.md#gda) describes the tests.

| Types | Status |
| --- | --- |
| `Decimal` with `Context` | Every operation, condition and rounding mode |
| `Bid*` and `Dpd*` with `InterchangeContext` | The same, without allocation, except for the operations below |
| `DotNetDecimal`, `Fixed*`, `Numeric`, `Scaled*`, `Compact64` | Outside GDA by design |

On the IEEE words these operations differ or need `alloc`:

| Operation | IEEE words |
| --- | --- |
| power | `pow_round` returns the conditions. `try_pow` reports none |
| square-root, exp, ln, log10 | Take a rounding mode. GDA always uses `Rounding::HalfEven` |
| ln and log10 of zero | Raise `DIVISION_BY_ZERO` as in IEEE 754. GDA raises nothing |
| `try_rem_near`, `scaleb` with an `i32` | IEEE 754 operations without the GDA limits. Use `InterchangeContext::rem_near` and `scaleb_like` |

The fixed-point types cannot conform. They have no infinities, NaNs, flags or
context precision, and they report overflow and division by zero as errors.
`DotNetDecimal` has a signed zero and preserves trailing zeros, but its
coefficient limit of 2⁹⁶ − 1 is not a whole number of digits, its scale stops
at 28 and it has no positive exponents. All of them follow the layout or type
they represent instead.

GDA leaves some choices to an implementation. This crate makes the following.

- Traps are deferred. Operations always return the defined result, and `check`,
  `checked` or `eval` reports trapped conditions.
- Conversion syntax, division impossible and division undefined each have
  a flag and also raise `INVALID_OPERATION`. Invalid settings return
  `InvalidContext` at construction. `INVALID_CONTEXT` remains available for
  reporting a GDA condition. Insufficient storage has its own flag only.
- `Context::BASIC` is the basic default context. `DECIMAL32`, `DECIMAL64` and
  `DECIMAL128` enable the same traps. Add `.with_traps(Status::EMPTY)` for the
  extended default contexts.
- `with_exponents` accepts unbalanced bounds, which GDA does not allow. Keep
  Emin within one of −Emax and Emax above five times the precision.
- `"1E+99999999999999999999".parse::<Decimal>()` is an error because an exact
  conversion has nothing to round to. `Context::parse` overflows as GDA requires.

## Pairs of products

For all numeric types, `a.cmp_products(&b, &c, &d)` compares the exact
products, including those outside the representable range. Signed zeros
compare equal. A NaN or zero times infinity is unordered.
`try_mul_add_mul` and `try_mul_sub_mul` round only the sum or difference.
Use `mul_add_mul` or `mul_sub_mul` on either context to collect conditions.
The IEEE methods also accept mixed encodings of the same width and return
flags with the `_round` suffix. As for FMA, zero times infinity signals
invalid before propagating NaNs. Otherwise the first signaling NaN takes
precedence over quiet NaNs, without changing its sign for subtraction.

## Directed elementary functions

All ten IEEE word types support these methods in the core-only build.
For [large radian arguments](#large-radian-arguments) beyond the small table,
decimal256 uses a packed window with `alloc` and signals
`INSUFFICIENT_STORAGE` without it.
Append `_round` to each name and supply the rounding mode as the final
argument. Each returns `(Self, Status)`. The paired `sin_cos_round`
returns one such pair per component. Use `InterchangeContext::record`
to accumulate flags from a call or `checked` to check a block's traps.

| Generic bound | Operations |
| --- | --- |
| `DecimalExpRound` | `exp`, `exp2`, `exp_m1`, `ln`, `ln_1p`, `log2`, `log10` |
| `DecimalTrigRound` | `sin`, `cos`, `tan`, `sin_pi`, `cos_pi`, `sin_cos`, `asin`, `acos`, `atan`, `atan2` |
| `DecimalHyperbolicRound` | `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh` |

The IEEE methods signal division by zero at logarithmic poles, including
both signs of zero for ordinary logarithms. A domain violation or a
signaling NaN raises invalid operation. Exact powers and special cases
bypass approximation. The GDA context retains its own logarithm and
rounding rules. General `pow`, arbitrary-base `log`, fixed-point math
and arbitrary precision remain outside these interval checks.

The [rounding code](crates/numkit/src/interchange/transcendental.rs) tests error bounds
against the destination's rounding boundaries. Next to a zero, an extremum
or a pole, [short series](crates/numkit/src/elementary/small.rs) and a 260-digit radian
reduction keep relative precision instead. For an unresolved interval
it returns a quiet NaN with `INSUFFICIENT_STORAGE`. The corresponding
nearest-even `try_*` call returns `ConversionError::Range`. These bounds
have not been formally verified. The [reference suite](tools/transcendental.py)
compares both encodings in eight modes against directed MPFR evaluations
and independent decimal rounding. Run `tools/check.sh` on Linux with
GNU MPFR 4.2, Python, mpmath, GCC and Rust installed.

## Arbitrary precision and Context

Enable `alloc` to use this section. `Decimal` parses exactly. The operators
`+`, `-`, `*`, `%` and their generic equivalents, including fused multiply-add,
use `Context::UNLIMITED`. Division and elementary functions use
`Context::DEFAULT` with 16 significant digits. For
a different result precision or observable flags use a mutable context.
For allocation-free sticky status and deferred traps on the ten native
IEEE types, use `InterchangeContext`. Its `scope` method also reports
conditions raised again while the parent already holds those flags.

`Context::eval` binds an operator expression to a context and returns
`Result<Decimal, Status>`. Both context types provide `checked` for a
block returning any type. Both forms isolate the block's flags, merge
them into the parent and report the intersection with the parent's trap
mask. Earlier flags cannot fail a later evaluation. The low-level
methods return the arithmetic result and accumulate conditions until
`clear_status`. The method `check` examines the full accumulated set.

| Area | API |
|---|---|
| Configuration | `DEFAULT`, `BASIC`, `UNLIMITED`, `DECIMAL32`, `DECIMAL64`, `DECIMAL96`, `DECIMAL128`, `DECIMAL256`, `new`, `with_exponents`, `with_rounding`, `with_traps`, `with_clamp`, `precision`, `exponents`, `etiny`, `rounding`, `traps` |
| Conditions and input | `eval`, `checked`, `raise`, `status`, `clear_status`, `check`, `class`, `is_normal`, `is_subnormal`, `radix`, `require_operand`, `parse`, `from_ratio` |
| Mixed decimal operands | `add`, `sub`, `mul`, `div`, `rem`, `fma` and the math functions and constants above without the `try_` prefix. `try_log` maps to `log_base`. `sqrt_round` accepts a rounding mode |
| Decimal operands | `plus`, `minus`, `abs`, `div_int`, `div_rem`, `rem_near` |
| Rounding and scale | `round`, `quantize`, `quantize_like`, `rescale`, `reduce`, `round_to_int`, `integral_value`, `floor`, `ceil` |
| Comparison and neighbors | `compare`, `compare_signal`, `min`, `max`, `min_mag`, `max_mag`, `next_plus`, `next_minus`, `next_toward` |
| Exponents and digit operations | `logb`, `scaleb`, `shift`, `rotate`, `and`, `or`, `xor`, `invert` |
| Series and continued fractions | `wallis`, `lentz`, `binary_split`, `binary_split_dynamic`, `Term`, `Factors` |
| Simplified GDA | `parse_simplified`, `simplified`, [`Simplified` variants](crates/numkit/src/decimal/simplified.rs) |

Mixed-input math and arithmetic return `Decimal`. A context can allocate even
when both inputs are fixed-width. Some operations specify their own rounding,
including nearest-even square root. `UNLIMITED` requests exact basic arithmetic
within resource limits. Nonterminating division signals invalid operation.

Additional `Decimal` methods cover construction and inspection (`new`,
`from_parts`, `coefficient`, `mantissa`, `payload`, `exponent`, `scale`,
`precision`, `adjusted`, `is_integer`, `same_quantum`, `trim`), primitive
integer conversions, `BigInt` and `BigUint` inputs, `to_bigint`, `to_ratio`,
exact `From<f32>` and `From<f64>`, `to_f64` with an exactness indicator,
`compose` and `decompose` with `Parts`, `to_engineering_string`, `from_json`
and `postgres_text`. The JSON reader is independent of Serde.

All twenty-one fixed-width numeric types support `From<T> for Decimal`,
`TryFrom<&Decimal>` and `round_from` with a rounding mode. BID and DPD types
also provide `to_decimal` and return flags from `round_from`.

## Verification boundaries

The [GDA suites](VERIFICATION.md#gda) exercise the context and the native
kernels of all ten words. No published vectors have the limits of decimal96
and decimal256, which are checked in full against libmpdec instead.
The [fixed-width checks](crates/comparison/fixed.md) cover encoding, arithmetic,
allocation and sampled math results. Transcendental functions use guard
digits and have no universal correct-rounding guarantee. The extended functions use
guard precision and can signal `INSUFFICIENT_STORAGE` for very large
precision requests. The error functions and gamma are guard-digit
approximations too.

## Constant evaluation of fused operations

The concrete IEEE types have same-encoding `const_mul_add_mul`,
`const_mul_sub_mul`, their `_round` variants with flags, and
`const_cmp_products`. For mixed BID and DPD arguments, use the regular
methods. Both paths enter the same unpacked arithmetic kernels.

All fixed and runtime scales and DotNetDecimal have const
`checked_mul_add_mul` and `checked_mul_sub_mul` with an explicit rounding
mode, plus `const_cmp_products`. The generic traits remain runtime APIs.

```rust
use numkit::{ConversionError, Fixed64, Rounding};
type Cents = Fixed64<2>;
const X: Cents = Cents::from_raw(5);
const Y: Cents = Cents::from_raw(10);
const CENT: Result<Cents, ConversionError> =
    X.checked_mul_add_mul(Y, X, Y, Rounding::HalfEven);
assert_eq!(CENT?.raw(), 1);
# Ok::<(), ConversionError>(())
```

## Checked integer division

Use the `checked_` prefix for concrete types. All bounded methods are
`const fn`. Generic code uses the corresponding `try_` methods.
The checked API accepts only finite operands and a nonzero divisor.
It preserves the exact identity `a = q*b + r` when returning a pair.
The existing floating operators and context methods retain their own
special-value and status behavior.

The quotient is an integer in the operand type. IEEE and runtime-scale
quotients must fit at scale zero. A const-scale quotient must fit at its
declared scale, so a negative scale may reject small integers. Request
the remainder alone to avoid requiring a representable quotient.
Euclidean remainders must be exact, even for negative dividends tiny
compared with the divisor. If necessary, the operation reports an error.

| Operation on −10 and 6 | Quotient | Remainder |
|---|---:|---:|
| Truncating pair | −1 | −4 |
| Euclidean pair | −2 | 2 |
| Nearest remainder, ties to even | −2 | 2 |

## Finite slice reductions

The concrete methods drop the `try_` prefix and are const on bounded
types. For example, `d64::mean(&xs)` uses ties to even. The `_round`
variants take a rounding mode and return the value and final flags.
The `_exact` variants require an exactly representable finite result.
Use `Context` to choose a precision for `Decimal` or `InterchangeContext`
to collect IEEE conditions across calls.

Weighted means take parallel slices of values and signed weights.
Both slices must have the same length. Zero weights have no effect after
finite validation. A zero total weight returns `DivisionByZero`.
Averages require a nonempty sample. Empty norms and empty sums of
squares are zero.

The bounded slice operations scan consecutive windows of 32 base-10^18
bins. They skip unoccupied exponent ranges and can reread the slice for
each occupied window. Weighted means can require two more reductions
to resolve a quotient boundary. The working storage is independent of
the exponent span. For an existing streaming `ExactSum`, use
`mean_round` to divide before rounding. Arbitrary-precision alignment
can return `Range` when the span exceeds `MAX_PRECISION`.

## Streaming accumulation

`ExactSum<T>` and `ExactDot<T>` accept BID and DPD through decimal128 (also decimal256 with `alloc`),
the five compile-time `Fixed` types and `Numeric`. Use `push` for finite
terms or `add_product` for finite pairs. Merge independent accumulators
with `merge` before rounding. `ExactSum::mean_round` divides by the
count first. For a fixed scale, `ExactDot::finish_round::<OUT>` chooses
the output scale. Runtime scales and arbitrary precision support the
slice operations above.

## Interchange with other systems

| Interface | Payload |
| --- | --- |
| `PostgresNumeric` | Exact binary NUMERIC fields on all twenty-one fixed-width types |
| `Decimal::to_pg_numeric`, `Decimal::from_pg_numeric` | The same fields at any precision with `alloc` |
| `Decimal::postgres_text`, `Parts` | Text formatting and database components with `alloc` |
| `ArrowDecimal`, `ByteOrder` | Scalar fields of 4, 8, 16 or 32 bytes in the declared byte order |
| `ParquetDecimal`, `ParquetStorage` | Integer, fixed-length or variable-length byte payloads |
| `PackedDecimal` | COBOL `COMP-3` and Db2 `DECIMAL` fields of up to 76 digits |
| `read_cbor_decimal`, `write_cbor_decimal` | Definite-length CBOR decimal fractions via `Scaled256` |

The caller supplies buffers and handles nulls, transport and framing.
With `serde`, use `deserialize_exact` on BID or DPD fields to reject
loss of numerical precision during string deserialization.

## Integrations

Every feature has the name of the package that defines the traits.

| Feature | Provides |
| --- | --- |
| `arbitrary` | `Arbitrary` for all numeric types |
| `bytemuck` | `Pod` for IEEE words, `Fixed*`, `Compact64`, `Dpd` and `Bits96`. `NoUninit` and `Zeroable` for `DotNetDecimal`, which has invalid bit patterns |
| `ctutils` | `CtAssign` and `CtSelect` for all fixed-width types. `CtEq`, `CtGt` and `CtLt` for `Fixed*` and `Numeric`. `CtEq` for the raw words `Dpd` and `Bits96` |
| `diesel` | `ToSql`, `FromSql` and expression traits between `Numeric` and all numeric types on the PostgreSQL backend. Enables `std` |
| `postgres-types` | `ToSql` and `FromSql` between NUMERIC and all numeric types, for the `postgres` and `tokio-postgres` drivers. Enables `std` |
| `proptest` | `Arbitrary` for all numeric types, shrinking toward zero |
| `rand` | `StandardUniform` for IEEE types and `random_range` for `Fixed*` and `Numeric` |
| `serde_json` | Exact [JSON numbers](#json-numbers). Enables `serde` and `alloc` |
| `sqlx` | `Type`, `Encode` and `Decode` between NUMERIC and all numeric types for PostgreSQL, including arrays. Enables `std` |
| `zeroize` | `Zeroize` for all fixed-width types |

`arbitrary` and `proptest` share one distribution. It favors small exponents,
trailing zeros, powers of ten, midpoints and the largest coefficients. The
IEEE types also produce signed zeros, subnormals, infinities, NaNs with
diagnostics and redundant encodings. Exponents of `Decimal` stay within
±6200, because its exact operators would expand anything larger.

`Numeric` is not `Pod` because its bytes must stay within the declared
precision. Cast slices use the native byte order.

Only the `ctutils` operations avoid branches on the operands. Arithmetic,
conversion, parsing and formatting take variable time. The types without
`CtEq` have several encodings of equal numbers. Compare their raw bits
instead if that is the intended meaning.

With `rand`, an IEEE type samples `[0, 1)` in steps of `10^-DIGITS`. A fixed
scale samples every coefficient of a range with equal probability. Runtime
scales have no canonical spacing, so they have neither distribution.

`zeroize` clears the value itself, not copies left by arithmetic. It writes
the zero of the type. For an IEEE type that is `ZERO`, a constant whose
exponent bytes are not all zero. `Decimal` has no implementation because
`BigUint` does not expose its buffer.

With `num-traits`, conversions to an integer truncate as `as` does for
`f64`. Conversions from an integer round for a floating type and must be
exact for a fixed-point type. Conversions from `f32` and `f64` round the
exact binary value once, to nearest even. There is no `NumCast`, because its
only source interface would send one decimal through `f64` to reach another.
Use `DecimalConvert`. The checked traits require operators, which most
fixed-point types do not have.

NUMERIC conversions never round. A value with more digits than the
destination is an error in both directions. A fixed scale cannot hold NaN
or infinity, and PostgreSQL drops the sign and payload of a NaN. This holds
for `postgres-types`, `sqlx` and `diesel`, which share one codec.

The macros of `sqlx` choose a Rust type from the column type, so name the
decimal in the query: `SELECT price AS "price: Fixed64<2>" FROM items`.

## Serde representation

A human-readable format such as JSON holds the `Display` string. Any other
format holds a byte string. Both preserve signed zeros, trailing zeros and
NaN diagnostics.

| Types | Bytes, most significant first |
| --- | --- |
| `Bid*`, `Dpd*` | Raw interchange word, equal to `to_be_bytes` |
| `Compact64` | `to_bits` |
| `DotNetDecimal` | The four `to_bits` words, flags first |
| `Fixed*`, `Numeric`, `Scaled*`, `Decimal` | Header, exponent, coefficient |

In the header, bits 0–3 count the exponent bytes. Bits 4–5 are 0 for
finite, 1 for infinity, 2 for a quiet NaN and 3 for a signaling NaN. Bit 6
must be zero and bit 7 is the sign. The exponent is in two's complement and
the coefficient, or NaN payload, is unsigned. Both use as few bytes as
possible, and zero uses none. The value 123.45 as a `Fixed64<2>` takes four
bytes, `01 fe 30 39`.

Binary Serde reads and writes of `Decimal` allow up to `MAX_PRECISION`
decimal digits in a coefficient or NaN diagnostic. The reader rejects
more than 4,152,411 coefficient bytes before constructing a binary integer,
then checks the exact digit count. Set a message size limit in the outer
format as well, since it may buffer bytes before calling Serde. For larger
trusted coefficients, use `Decimal::from_parts` directly.

Because the exponent is always present, a field can move to a different
scale or to another type in the last row. A value that does not fit exactly
is an error. BID and DPD words do not identify their encoding or width.
Readers must use the same type as the writer.

### Rational serialization

Rationals of every width use the same representation. Human-readable
formats store the reduced fraction as a string, dropping the denominator
for an integer. Input accepts the same syntax as `FromStr`.

Binary formats use a byte string. The high bit of the first byte indicates
a negative value. Its low seven bits count the numerator bytes. A count of
127 introduces an eight-byte big-endian length for counts of 127 or more.
The unsigned magnitudes of numerator and denominator follow in big-endian
order without leading zero bytes. The denominator occupies the rest of the
string. For example, −2/3 is `81 02 03` and zero is `00 01`. Decoding rejects
unreduced fractions, negative zero, redundant bytes, invalid lengths, zero
denominators and values outside the requested width.

### JSON numbers

Decimals are JSON strings by default, because many parsers read numbers as
binary floats. If an API requires numbers, enable `serde_json` and put
`#[serde(with = "numkit::json_number")]` on the field. Use
`numkit::json_number::option` for an `Option` and wrap the elements of
a collection in `JsonNumber`. Every digit is preserved in both
directions, without the global effects of the `arbitrary_precision` feature
of `serde_json`.

Reading accepts numbers and strings. Special values have no JSON number and
return an error on output. Do not go through `serde_json::Value`, which
stores numbers as `f64`. Serde does the same to fields under
`#[serde(flatten)]` or in an untagged enum. Strings and integers are exact
there, but a number such as `0.05` is an error. If those numbers have at most
15 digits, use `numkit::json_number::shortest` to accept them.

## Decimal literals

`dec!(1.50 as Fixed64<2>)` is a constant of any numeric type, and `dec!(1.50)`
is a `Decimal`. Digits may be separated with underscores. A literal that
the type cannot hold exactly is a compile error. The compiler evaluates
constants while it generates code, so `cargo build` reports this error and
`cargo check` might not.

## Dividing an amount

| Method | Result |
| --- | --- |
| `allocate_into(&weights, &mut out)` | Shares in proportion to unsigned integers or fixed-point numbers |
| `allocate(&weights)` | The same as a `Vec`, with `alloc` |
| `allocate_evenly(count)` | Iterator over equal shares |

The shares of `Fixed*` and `Numeric` amounts always add up to the amount. The
units lost to rounding go to the largest discarded fractions, then to the
earlier share. For the interest or tax on each line, round each line instead.

## Digit groups

`Grouping` formats and parses text such as `1,234.56`. The constants `COMMA`,
`PERIOD`, `SPACE`, `APOSTROPHE` and `INDIAN` cover common styles, and `new`
accepts other characters. `FromStr` still rejects separators. Parsing with
a grouping rejects a misplaced one, which often means that the text uses
another style.

## Decimal256 resource bounds

Both encodings use the general interchange layout with 23 declets or 233
coefficient bits. `Bits256` is an unsigned four-limb integer. Use the explicit
byte-order methods for wire data. The stored quantum ranges from −1572932
through 1572795. Use `alloc` to enable [radian reduction](#large-radian-arguments)
across the entire exponent range.

For `ExactSum` and `ExactDot` on both encodings of decimal96, decimal128
and decimal256, `alloc` selects a 24-bin inline buffer. The first nonzero input
positions that buffer anywhere in the exponent range. A wider span
grows the buffer on the heap. Empty inputs, zeros and repeated terms
at one exponent need no allocation. Cloning a heap-backed accumulator
also copies its buffer. A failed reservation during insertion or merge
returns `ConversionError::Range` before changing the accumulator.

**Migration for decimal256 without alloc.** Replace local
`ExactSum::<Bid256>::new()` and `ExactDot::<Bid256>::new()` with
`SparseSum::<Bid256>::new()` and `SparseDot::<Bid256>::new()` for small,
bounded workloads. DPD has the same API. The optional const parameter
selects the number of distinct base-10^18 positions, 32 by default.
This counts nonzero digits at separate positions, even after cancellation.
A failed insertion or merge returns `ConversionError::Range` without
changing the accumulator. Choose `BorrowedSum` or `BorrowedDot` to guarantee
full capacity. Both storage policies are available with or without `alloc`.

The borrowed types clear a caller-supplied prefix of 174,768 i64 words
for sums (1.33 MiB) or 349,535 for products (2.67 MiB). Keep these buffers
in static storage when stack space is limited. The following example uses
a host mutex to grant exclusive access. The accumulator itself needs only core.

```rust
use std::sync::Mutex;

use numkit::{Bid256, BorrowedDot, Rounding};

const WORDS: usize = BorrowedDot::<Bid256>::WORDS;
static BINS: Mutex<[i64; WORDS]> = Mutex::new([0; WORDS]);

let mut storage = BINS.lock().unwrap();
let mut dot = BorrowedDot::<Bid256>::new(storage.as_mut())?;
dot.add_product(Bid256::MAX, Bid256::MAX)?;
dot.add_product(Bid256::ONE, Bid256::ONE)?;
dot.add_product(Bid256::MIN, Bid256::MAX)?;
assert_eq!(dot.finish_round(Rounding::HalfEven).0, Bid256::ONE);
# Ok::<(), numkit::ConversionError>(())
```

Those bin counts also bound the length of each heap buffer with `alloc`.
The corresponding sum and dot limits for decimal96 are 175 and 347 bins.
For decimal128 they are 686 and 1,371 bins. During growth, the old and
new buffers can coexist. Scalar arithmetic and all other streaming
reduction layouts remain inline.

## Closed intervals

`Interval<T>` supports all 21 fixed-width numeric endpoint types, including
signed compile-time scales. Both endpoints must be finite and ordered.
Use `singleton` for a stored value or `enclose` to convert another decimal
outward. A disjoint intersection returns `None`. A zero-containing divisor
returns `DivisionByZero`, even if zero is at an endpoint.

Arithmetic rounds lower bounds toward negative infinity and upper bounds
toward positive infinity. Products, quotients and fused multiply-adds check
all four corners. For a single variable use `try_square` to retain the
lower bound of zero when the input straddles zero. `try_sqrt` requires a
nonnegative domain. IEEE endpoints also support `try_exp` and `try_ln` with
directed rounding. Unrepresentable finite bounds or undecidable elementary
rounding produce an error. No operation silently clips the domain.

`try_magnitude` and `try_mignitude` give the largest and smallest absolute
values. `try_round_to::<D>(mode)` checks whether the entire interval rounds
to the same number with the same sign in a fixed-scale or IEEE destination.
It returns `Ok(None)` for disagreement and an error for overflow. It cannot
infer the exactness or flags of an unknown value inside the interval.

`try_midpoint` rounds the exact mean once with ties to even. `try_radius`
rounds both distances from that midpoint upward and takes the larger one.
It can overflow even if the midpoint fits. `try_bisect` returns two closed
children sharing the midpoint, or `Ok(None)` when the midpoint equals an
endpoint. Neither the midpoint nor the split requires a representable width.

With `alloc`, construct `Interval<Decimal>` with `new`, `singleton` or
`from_rational`. Borrow endpoints with `as_bounds` or take them with
`into_bounds`. The methods `round_with`, `width_with`, `add_with`, `sub_with`,
`mul_with`, `mul_add_with`, `div_with`, `square_with` and `sqrt_with` take a
mutable `Context`. Its precision and exponent limits apply to both endpoints.
Flags accumulate while the caller's rounding mode stays unchanged.

`Ball<T>` stores a finite center and nonnegative finite radius. Arithmetic
uses interval bounds, then rounds the midpoint and covers the larger distance
to an endpoint. This can widen the result. Use `try_interval` and
`try_from_interval` for fixed widths, or `interval_with` and
`from_interval_with` for arbitrary precision.

## Composite types

- `Finite<T>` accepts finite decimal floats and implements numerical equality,
  ordering and hashing. The two signs of zero compare equal. Checked methods
  reject nonfinite results. `Total<T>` includes infinities and NaNs, uses
  `total_cmp` for equality and ordering and ignores redundant encoding bits.
  Both wrappers preserve the stored value through `into_inner`.
- `Dual<T>` and `Complex<T>` implement arithmetic over IEEE decimals and,
  with `alloc`, `Decimal` and `Rational`. Use `checked_div` for rational
  components. IEEE multiplication fuses pairs of products. Elementary
  functions and division may round intermediates. Derivatives describe
  the underlying function before rounding. Complex square root and
  logarithm use their principal branches.
- `Polynomial::new(&coefficients)` borrows descending coefficients. Its
  evaluation, simultaneous derivative and root methods use the same
  algorithms as `DecimalPolynomial` and `DecimalPolynomialRoot`.
- With `alloc`, `QuadraticSurd::new(a, b, d)` represents a + b√d for
  rational inputs and nonnegative d. Rational radicals simplify exactly.
  Checked operations return `Inexact` if the result needs more than one
  independent radical. Use `enclose` for outward-rounded decimal bounds.

## Large radian arguments

For `sin`, `cos`, `tan` and `sin_cos`, fixed-width types use a 33,000-digit
reciprocal table. The last supported **stored exponent** is 32840 for
coefficients of at most 128 bits and 32790 for wider coefficients.
This covers every input to the smaller IEEE formats, `Fixed*`, `Numeric`,
`Compact64` and `DotNetDecimal`. The `sin_pi` and `cos_pi` methods reduce
half-turns directly and do not need extra storage for huge integers.

With `alloc`, a second read-only table adds 662,480 bytes (about 647 KiB)
when linked. It stores 19 digits of 1/(2π) per eight-byte word. The stored
exponent selects the window directly. Both decimal256 encodings read 12
words for the 210-digit reduction, independent of the exponent. The fixed
series runs first, including for `Dpd256::MAX`. A rounding ambiguity, such
as a tangent near a pole, triggers a higher-precision retry using temporary
heap storage. The paired `sin_cos` shares each reduction.
[trig_size.py](tools/trig_size.py) builds small programs and reports which
of them link this table.

`Scaled96`, `Scaled128` and `Scaled256` use the higher-precision path beyond
the small table. The adjusted exponent limit is 1572864, covering every
finite decimal256 value and bounding work for untrusted runtime scales.
Without `alloc`, the packed table is excluded and these formats retain the
small table's limits.

Arbitrary-precision `Context` uses the higher-precision path from adjusted
exponent 1024. The reducer selects up to 4096 digits directly when the
stored exponent is nonnegative and the whole window fits. Longer windows,
fractional input scales and ambiguous window products use binary splitting
with exponent-sized temporaries. The limits are 100000 fractional input
places and 100000 working places including 160 guard places. There is no
persistent cache. Unsupported arguments or unresolved rounding signal
`INSUFFICIENT_STORAGE` for IEEE and context operations. Checked fixed-width
trait calls return `ConversionError::Range`.

Run `cargo bench --locked --features alloc --bench fixed` for the adjacent
windows, maximum inputs, a near-pole retry and a sweep of 64 exponents.

## Auditing decimal input

All 21 bounded types support `parse_exact`, `parse_quantum` and
`parse_round`. Constant expressions use `const_parse_exact`,
`const_parse_quantum` and `const_parse_round`, which return the same results
without vector instructions. On fixed-point types, `FromStr`
and `parse_exact` require the value to fit exactly. `parse_quantum`
also requires the stored exponent and sign of zero to survive.
`parse_round` returns the rounded value or a conversion error.

```rust
use numkit::{ConversionError, Fixed64, Rounding};
type Cents = Fixed64<2>;
const PRICE: Result<Cents, ConversionError> = Cents::const_parse_exact("12.340");
const TIE: Result<Cents, ConversionError> =
    Cents::const_parse_round("12.345", Rounding::HalfEven);
assert_eq!(PRICE, TIE);
assert_eq!(Cents::parse_quantum("12.340"), Err(ConversionError::Inexact));
```

All ten IEEE types and `DecimalInterchange` expose `parse_round(text, mode)`
with flags, `parse_exact` for an unchanged numerical value, and
`parse_quantum` for unchanged value and exponent. An exact subnormal is
accepted by both strict methods. Both allow explicit infinities and NaNs.
Use `is_finite()` for a finite-only field. With Serde, opt into exact input
with `#[serde(deserialize_with = "numkit::deserialize_exact")]`.

### Arrow decimal scalars

`ArrowDecimal::new(width, precision, scale, order)` uses widths in bytes.
The precision limits for 4, 8, 16 and 32 bytes are 9, 18, 38 and 76 digits.
Use `write` for exact conversion to a caller-owned slice and `read` to
recover a `Scaled256`. Both byte orders and negative scales are supported.
Supply the schema metadata and handle nulls outside the scalar codec.

### Parquet DECIMAL scalars

`ParquetDecimal` handles PLAIN INT32 and INT64 payloads, fixed-length
byte arrays and minimally encoded variable-length byte arrays. Supply
the payload without a length prefix or page metadata. Precision is
limited to 76 digits and physical width to 32 bytes. Scale must be
between zero and precision. All conversions are exact.

### CBOR decimal fractions

`write_cbor_decimal` encodes a finite operand as tag 4 with a preferred
integer or bignum mantissa. A 42-byte buffer suffices. `read_cbor_decimal`
accepts a single definite-length item with an exponent representable as
a signed i32 scale and a signed 256-bit coefficient. Indefinite arrays
and strings, wider bignums, special values and trailing items are rejected.

## Square roots in constant expressions

All 21 fixed-width types have an inherent `const fn try_sqrt(&self)`.
For explicit rounding use `try_sqrt_round` on fixed-point numbers, and
`sqrt_round` on BID and DPD to retain IEEE status flags. Their `sqrt`
method is also const. Generic code can continue to use `DecimalRoots`.

```rust
use numkit::{ConversionError, Fixed64};
type Cents = Fixed64<2>;
const ROOT: Result<Cents, ConversionError> = Cents::from_raw(200).try_sqrt();
assert_eq!(ROOT, Ok(Cents::from_raw(141)));
```

## Two- and three-dimensional lengths

`try_hypot(&y)` and `try_hypot3(&y, &z)` are inherent const methods on
all fixed-width numbers. Fixed-point numbers also accept an explicit final
mode through `try_hypot_round` and `try_hypot3_round`. IEEE numbers expose
`hypot(y)`, `hypot3(y, z)` and their flag-returning `_round` variants.
A signaling NaN takes precedence over infinity, which in turn takes
precedence over a quiet NaN. For finite inputs the preferred exponent
is the finest input exponent, as for the Euclidean slice norm.

## Cube roots

All fixed-width types provide a const `try_cbrt()` for both positive and
negative inputs. For directed rounding use `try_cbrt_round(mode)` on
fixed-point numbers, or `cbrt_round(mode)` on IEEE words. IEEE `cbrt()`
preserves the sign of a zero or infinity.

## Inherent elementary functions

Concrete calls to every `try_*` method of `DecimalRoots`, `DecimalExp`,
`DecimalTrig` and `DecimalHyperbolic` work without importing traits.
Generic callers should continue to specify those traits or `DecimalMath`.
On the 21 fixed-width types the root methods and `try_pi()` and `try_e()`
are const. The remaining functions use runtime series, division or range
reduction. The arbitrary-precision methods use the default context.

IEEE words also have `PI`, `E`, `pi_round`, `e_round` and nearest-even
shortcuts for the directed elementary functions, such as `x.ln()`,
`x.sin_cos()` and `x.atan2(y)`. Shortcuts discard status, including
insufficient storage. Use the corresponding `_round` method to inspect it.
Fixed-point constants accept explicit rounding through `try_pi_round`
and `try_e_round`.

## Constant rounding

The six `DecimalRound` operations are inherent const methods on every
fixed-width type. For example, `x.try_floor()`, `x.try_quantize(2, mode)`
and `x.try_scaleb(-3, mode)` all work without a trait import. The IEEE
methods `floor`, `ceil`, `trunc`, `round_to_int`, `quantize_round` and
`scaleb_round` are const too. Fixed-scale storage retains its declared
scale even if the rounded value is an integer.

## Fixed-point elementary rounding

Use `try_exp_round(mode)`, `try_sin_cos_round(mode)` and the analogous
`try_*_round` methods for the other fixed-point elementary functions.
`try_pow_round`, `try_powi_round` and `try_log_round` also accept the mode
as the last argument on BID and DPD. The integer exponent stays an i32.
On these types `pow_round(y, mode)` also returns the conditions of the
General Decimal Arithmetic specification.

Powers that end within the working precision round correctly in every mode,
including midpoints. This covers fractional exponents such as 4^1.5 and
32^−0.2.

These methods round the computed approximation directly to the destination.
A directed result is **not a certified bound** on the mathematical value.
Near a rounding boundary, series or argument-reduction error can matter.
The IEEE interval-checked functions listed above retain their own checks.

## Batch arithmetic

All 21 bounded types write into caller-owned slices. Fixed point provides
`batch_add`, `batch_sub`, `batch_mul`, `batch_div` and `batch_mul_add`.
Pass the rounding mode last for products, quotients and fused operations.
`Fixed*` and `Numeric` also accept different input and output scales with
`batch_mul_to`, `batch_div_to` and `batch_rescale`. IEEE methods use a
`_round` suffix and store `(value, Status)` per row. They preserve NaNs,
signed zeros and flags just as their scalar counterparts do.

Lengths are checked before writing. On a scalar error, `batch::BatchError::Row`
identifies the first failure. Output at and after this index is unchanged.
See [the module example](crates/numkit/src/batch.rs) and `cargo bench --bench batch`.

For `Fixed32`, `Fixed64` and `Fixed128`, multiplication and rescaling run in
small blocks without branches. So do addition and subtraction for the
first two. A block takes the scalar path if a row could overflow, if a product or
coefficient needs more than 63 bits before rounding, or with `ZeroFiveUp`.
The results are the same either way. These types also have `batch_sum`,
where only the total has to fit. To compare two columns, write a loop
with `<`, which the compiler already vectorizes.

## Batch parsing

Pass borrowed fields and a mutable output slice to `T::batch_parse_exact`,
`T::batch_parse_quantum` or `T::batch_parse_round`. The first two preserve
the value or both value and quantum respectively. For rounded input, pass
a rounding mode last. IEEE destinations use a slice of `(T, Status)` pairs
and map malformed input to `ConversionError::Invalid`. All methods use
the same length and prefix rules as batch arithmetic, and have a `const fn`
with the prefix `const_`.

## Vector instructions

On x86-64, parsing uses AVX-512 for numbers of up to 32 characters after the
sign. The CPU needs the VBMI2 extension, as in Ice Lake, Zen 4 and later. With
`std` the crate detects it at runtime. Without `std`, enable the features at
compile time, for example with `-C target-cpu=x86-64-v4 -C
target-feature=+avx512vbmi2`. Results never depend on the CPU.

## Packed text output

`batch::format(&values, &mut bytes, &mut offsets)` packs the existing
`Display` representation without delimiters. Reserve one more offset than
the number of rows. A successful call returns the byte count. On a short
buffer `batch::FormatError::Capacity` gives the first uncommitted row and
the number of usable bytes. The unused part of each buffer stays unchanged.
Formatting uses runtime `core::fmt` and a fixed 128-byte staging buffer.

## Centered statistics

Choose `Population::Entire` for division by n or `Population::Sample` for
division by n − 1. The slice methods `variance` and `covariance` require
at least one finite observation for the entire population and two for a sample.
Covariance requires matching lengths. The default is half-even rounding.
Use `_round` for an explicit mode and final flags, or `_exact` to reject
inexact results. Variance and covariance have squared or product units.
Fixed-point results use the input type's scale.

The bounded methods are const and use no allocator. They subtract the first
pair when each column has a common exponent and the differences and partial
sums fit i128. Otherwise they convolve signed blocks of the two sums and
subtract them from n times the exact dot product. On mixed scales this can
reread the slices for each pair of occupied blocks and each output window.
The workspace size is independent of input length and exponent spread.
With `alloc`, `Decimal` uses exact intermediate sums subject to the existing
expansion limits. Use `Context` to set the final precision.

`std_dev` and its `_round` and `_exact` variants take the square root of
the unrounded variance. They share the root kernel with RMS. For example,
the population standard deviation of 0.00 and 0.02 is exactly 0.01, even
though the variance 0.0001 rounds to zero at two fractional places.

For one-pass inputs use `ExactVariance<T, N>` (also computes standard
deviation) or `ExactCovariance<T, N>` (paired observations). Both are
const and allocation-free for every bounded type. Use `push` per row,
then `merge` partial states in any order. Query the same state repeatedly
with different population choices or rounding modes. Only the final
result is rounded.

Each sum and product column can store N distinct base-10^18 positions.
Each position costs 24 bytes per column, plus fixed metadata and padding.
There are two columns for variance and three for covariance. Positions
stay reserved after cancellation. The default N = 16 covers every
fixed-scale type. For inputs with varying scales, increasing N allows
more distinct positions. Gaps between occupied positions cost no space.
A count above u64::MAX or insufficient capacity returns
`ConversionError::Range` before changing the state. A partial state
can be merged into a larger one before retrying. Use the slice methods
when keeping the inputs is cheaper or the required capacity is unknown.
