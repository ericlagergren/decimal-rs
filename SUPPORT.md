# numkit reference

Start with the [guides](docs/guides/README.md) for worked examples.
A *bounded* decimal uses a fixed amount of storage. This includes decimal
floating-point words. *Scale* counts decimal places. *Precision* limits
the number of coefficient digits. For example, 12.300 has scale 3,
exponent −3 and a five-digit coefficient, 12300. Its *quantum* is the value
of its last place, 0.001.

| Task | Where to look |
| --- | --- |
| Choose a type or build | [Numeric types](#numeric-types) · [Cargo features](#cargo-features) |
| Validate and transform input | [Parsing](#auditing-decimal-input) · [Conversion](#conversion) · [Batches](#batch-arithmetic) |
| Decide how to handle rounding | [Arithmetic](#operators-rounding-and-formats) · [Contexts](#arbitrary-precision-and-context) · [GDA](#general-decimal-arithmetic) |
| Keep more information | [Rationals](#rational-arithmetic) · [Intervals](#closed-intervals) · [Composite types](#composite-types) |
| Calculate across observations | [Reductions](#finite-slice-reductions) · [Streaming](#streaming-accumulation) · [Statistics](#centered-statistics) |
| Write a numerical algorithm | [Traits](#shared-arithmetic) · [Polynomials and samples](#polynomials-and-samples) · [Functions](#directed-elementary-functions) · [Const calls](#constant-evaluation) |
| Exchange values | [Scalar codecs](#interchange-with-other-systems) · [Serde](#serde-representation) · [JSON](#json-numbers) |
| Budget storage | [Decimal256](#decimal256-resource-bounds) · [Radian reduction](#large-radian-arguments) · [Verification](VERIFICATION.md) |

## Numeric types

### Floating point

A floating-point word carries a coefficient, sign and exponent. BID and DPD
differ in how they encode the coefficient. Use IEEE 754 widths 32, 64 or
128 for standard interchange. The 96- and 256-bit widths are extensions.

| BID | Alias | DPD | Digits | Normal adjusted exponent |
| --- | --- | --- | ---: | ---: |
| `Bid32` | `d32` | `Dpd32` | 7 | −95 … 96 |
| `Bid64` | `d64` | `Dpd64` | 16 | −383 … 384 |
| `Bid96` | `d96` | `Dpd96` | 25 | −1,535 … 1,536 |
| `Bid128` | `d128` | `Dpd128` | 34 | −6,143 … 6,144 |
| `Bid256` | `d256` | `Dpd256` | 70 | −1,572,863 … 1,572,864 |

The adjusted exponent locates the leading digit of a nonzero value. The
stored exponent locates the last digit. Subnormal values extend below the
normal range at reduced precision.

With `alloc`, [`Decimal`](crates/numkit/src/decimal/mod.rs) stores a sign, an `i64` exponent
and a magnitude. Magnitudes through `u128::MAX` fit inline. Larger ones use
[little-endian base-10¹⁹ words](crates/numkit/src/coeff.rs). Use `coefficient_limbs` for
a borrowed view and `DecimalUint` to move a coefficient without changing
radix. `numkit::BigInt` and `numkit::BigUint` re-export the binary integer
types from `num-bigint` 0.5 for conversions and ratios.

All decimal floats admit signed zero, infinities and quiet or signaling
NaNs. Numerical comparison ignores trailing zeros and leaves NaNs unordered.
Use `total_cmp` to distinguish signs of zero, exponents and NaN diagnostics.

### Fixed point

The stored integer `n` stands for `n × 10^(-S)`. At scale −3 each unit is a
thousand. All [fixed-point types](crates/numkit/src/fixed/mod.rs) support numerical
`Eq`, `Ord` and `Hash`.

| Type | Coefficient | Scale | Bytes |
| --- | --- | --- | ---: |
| `Fixed32<S>`, `Fixed64<S>`, `Fixed96<S>`, `Fixed128<S>`, `Fixed256<S>` | Signed, width in bits given by the name | `i16` in the type | 4, 8, 12, 16, 32 |
| `Numeric<P, S>` | Signed, 1 to 76 decimal digits | `i16` in the type | 1 to 32 |
| `Compact64` | Signed 56 bits | `i8` per value | 8 |
| `Scaled96`, `Scaled128`, `Scaled256` | Signed 96, 128 or 256 bits | `i32` per value | 16, 20, 36 |
| `DotNetDecimal` | Unsigned 96 bits with a separate sign | 0 to 28 per value | 16 |

- `Fixed96::from_raw` checks an `i128`. `Fixed256::raw` exposes four
  little-endian two's-complement words. `from_i128` sign-extends a raw integer.
- `Numeric` uses the minimum whole bytes for the declared precision.
  `raw` sign-extends to four words and `into_fixed` returns `Fixed256<S>`.
  Keep the compact layout private. Generic functions need
  `where (): NumericPrecision<P>`. The precision check follows rounding.
- `Compact64` puts the scale in the low byte. All bit patterns are valid.
  `DotNetDecimal` uses the [four .NET words](https://learn.microsoft.com/dotnet/api/System.Decimal.GetBits)
  and preserves the sign of zero.

## Cargo features

The [manifest](crates/numkit/Cargo.toml) enables no features by default. All 21 bounded
decimal types, raw DPD, the four bounded rational types and the generic
decimal traits work with `core`. Cargo combines feature requests. Inspect
`cargo tree -e features` in your application or build the
[standalone client](tools/noalloc) to check allocator requirements.

| Feature | Adds |
| --- | --- |
| `alloc` | `Decimal`, `Context`, `Rational`, `QuadraticSurd`, adaptive accumulators and extended radian reduction in `no_std` |
| `std` | `alloc` and standard-library support in the integer dependencies |
| `large-dpd-tables` | Two extra decode tables totaling 8 KiB for DPD64, DPD96, DPD128 and DPD256 |
| `serde` | [Strings and binary encodings](#serde-representation) for decimals and rationals |
| `serde_json` | [JSON number adapters](#json-numbers), `serde` and `alloc` |
| `postgres-types`, `diesel`, `sqlx` | PostgreSQL NUMERIC through the chosen driver, each enabling `std` |
| `num-traits` | Identities, signs and fused multiply-add on floats, bounds on bounded decimals and primitive conversions |
| `arbitrary`, `proptest` | Input generators for fuzzing and property tests |
| `rand` | Uniform unit intervals for BID/DPD and ranges for `Fixed*` and `Numeric` |
| `bytemuck`, `ctutils`, `zeroize` | Layout, selection and clearing traits for [specific formats](#integrations) |

## Auditing decimal input

Choose a parser according to what a successful read must guarantee.

| Entry point | Fixed point | BID and DPD |
| --- | --- | --- |
| `str::parse` | Exact numerical fit | Nearest even at the word's precision |
| `parse_exact` | Exact numerical fit | Exact numerical fit, including exact subnormals |
| `parse_quantum` | Also preserve exponent and zero sign | Also preserve the quantum |
| `parse_round(text, mode)` | Rounded value or conversion error | Value and `Status`, or a parse error |

```rust
use numkit::{ConversionError, Fixed64, Rounding};

type Cents = Fixed64<2>;
assert_eq!(Cents::parse_exact("12.340")?.raw(), 1234);
assert_eq!(Cents::parse_quantum("12.340"), Err(ConversionError::Inexact));
assert_eq!(Cents::parse_exact("12.345"), Err(ConversionError::Inexact));
assert_eq!(Cents::parse_round("12.345", Rounding::HalfUp)?.raw(), 1235);
# Ok::<(), ConversionError>(())
```

Even strict floating-point parsers accept explicit infinities and NaNs.
Check `is_finite()` when the field excludes them. `Decimal` parses exactly
with `FromStr`. Use `Context::parse` to apply precision and exponent limits.

### Decimal literals

`dec!(1_250.00 as Fixed64<2>)` checks the digits at compile time. With
`alloc`, `dec!(1.00)` infers `Decimal` and preserves the zeros. Untyped
literals need a coefficient that fits in `u128`. Parse longer inputs.
Run `cargo build` to force constant evaluation of invalid literals.

### Digit groups

Use `Grouping::COMMA.display(&value)` for `1,234.56`. Parsing with a
`Grouping` checks separator positions. Ordinary `FromStr` rejects grouping.
Other presets include `PERIOD`, `SPACE`, `APOSTROPHE` and `INDIAN`.
Floating words also have `engineering()` for an exponent divisible by three.
It preserves digits and ignores the formatter's precision.

### Quantum and spacing

The last stored place and the distance to the next value can differ.
For `1.00` in `d64`, `quantum()` gives 0.01, `spacing_up()` gives 10⁻¹⁵
and `spacing_down()` gives 10⁻¹⁶. [`DecimalSpacing`](crates/numkit/src/traits/spacing.rs)
counts equal values once, including both zero signs. `Decimal` uses the
default context grid for spacing. [`DecimalInspect`](crates/numkit/src/traits/inspect.rs)
counts all stored digits in `coefficient_digits()` and removes trailing
zeros in `significant_digits()`.

## Conversion

Import `DecimalConvert`. `D::try_from_exact(&x)` allows changes in scale,
zero sign and redundant bits when they preserve the value. It rejects
unsupported special values, lost significant digits and oversized NaN
payloads. `D::try_from_rounded(&x, mode)` rounds directly to the destination.
For BID or DPD, `try_from_with_status` distinguishes overflow from an
infinite input. Rounded NaNs retain their signaling kind and the low
diagnostic digits that fit.

```rust
use numkit::{DecimalConvert, Dpd64, Fixed64, Rounding, d64, dec};

let length = dec!(2.5 as Dpd64);
let cost: d64 = dec!(1.25 as d64) * length;
assert_eq!(Fixed64::<2>::try_from_rounded(&cost, Rounding::HalfEven)?.raw(), 312);
# Ok::<(), numkit::ConversionError>(())
```

Bounded decimal `TryFrom` conversions to and from primitive integers require
an exact fit. `Decimal::from(0.1_f64)` preserves the binary value. Parse
`"0.1"` for one tenth. `Decimal::to_f64` also reports exactness.

For wire data, `to_bits` preserves the word. `to_bid_bits` and `to_dpd_bits`
canonicalize it. Choose `to_be_bytes` or `to_le_bytes` for transport.
[`Dpd<T>`](crates/numkit/src/dpd/mod.rs) compares raw bits, including redundant declets.
`numeric()` views the bits as a numerical DPD value. `decode()` converts
to canonical BID. The word types are `u32`, `u64`, `Bits96`, `u128` and `Bits256`.

## Operators, rounding and formats

| Type | How to calculate | What happens at a limit |
| --- | --- | --- |
| `Fixed*`, `Numeric` | Operators round to nearest even. `checked_mul` and `checked_div` take a rounding mode. | Operators panic on overflow or a zero divisor. Checked methods return errors. |
| `Scaled*`, `Compact64` | The same operators and checked methods with a preferred result scale | Exact sums preserve the finer scale when possible. Products and quotients can change scale to fit. |
| `DotNetDecimal` | Operators or checked methods, nearest even when needed | The same as `Fixed*`. |
| BID and DPD | Operators use nearest even. `*_round` returns a value and flags. | Infinities and NaNs are valid results. A successful `try_*` can contain either. |
| `Decimal` | Operators or a [context](#arbitrary-precision-and-context) | Exact expansion and working precision have separate limits. |

Every numeric type implements `+`, `-`, `*`, `/`, their assignments, `Sum`
and `Product` for owned and borrowed values. Signed types also implement
negation. Integer coefficients, decimals and rationals add `%`. Types that
cannot store infinities or NaNs panic where the checked method returns an
error, in release builds too. A sum can overflow in an intermediate step even
if the total fits. [`ExactSum`](#streaming-accumulation) checks only the
total. An empty product panics if the scale cannot represent one.

For BID and DPD at the same width, the left operand
selects the result encoding. For mixed fixed scales use `checked_mul_to`
or `checked_div_to` to specify the output scale. `Numeric` retains `P`.
Use `checked_mul_div_to` for a product followed by division with a single
final rounding. `checked_round_to_increment` uses the parity of the step
count for ties to even, for example when rounding to a multiple of 0.05.
For `Scaled*` and `Compact64`, `checked_mul_exact`, `checked_div_exact` and
`rescale_exact` reject rounding.

[`Rounding`](crates/numkit/src/midpoint.rs) offers nearest with ties to even
(`HalfEven`), away from or toward zero (`HalfUp`, `HalfDown`), or toward
positive or negative infinity (`HalfCeiling`, `HalfFloor`). The other modes
round toward or away from zero (`Down`, `Up`), toward positive or negative
infinity (`Ceiling`, `Floor`), or by `ZeroFiveUp`.
[`Status`](crates/numkit/src/status.rs) distinguishes discarding digits (`ROUNDED`)
from changing the value (`INEXACT`). Use `contains` to test all flags in
a mask and `intersects` for any.

### Pairs of products

`a.cmp_products(&b, &c, &d)` compares exact products even when either would
overflow. NaN and zero times infinity are unordered. `try_mul_add_mul` and
`try_mul_sub_mul` round once after addition or cancellation. On floating
words zero times infinity signals invalid before NaN propagation. Otherwise
a signaling NaN has priority. Subtraction preserves the NaN sign.

```rust
use numkit::{ConversionError, Fixed64, Rounding, dec};

let x = dec!(0.05 as Fixed64<2>);
let y = dec!(0.10 as Fixed64<2>);
let mode = Rounding::HalfEven;
assert_eq!(x.checked_mul(y, mode)?.raw(), 0);
assert_eq!(x.checked_mul_add_mul(y, x, y, mode)?.raw(), 1);
# Ok::<(), ConversionError>(())
```

### Checked integer division

`checked_div_rem` returns a truncating quotient and remainder. For −10
divided by 6 the pair is (−1, −4). `checked_div_rem_euclid` returns
(−2, 2). `checked_rem_near` uses the nearest quotient with ties to even.
Each pair satisfies `a = q × b + r` exactly. Inputs must be finite and the
divisor nonzero. The integer quotient must fit at scale zero for floating
words and runtime scales, or at the declared scale for `Fixed*` and
`Numeric`. Request only the remainder if the quotient might overflow.

### Dividing an amount

For `Fixed*` and `Numeric`, `allocate_evenly(count)` iterates over equal
shares to within one unit. `allocate_into(&weights, &mut out)` accepts
unsigned or fixed-point weights. The largest discarded fractions receive
the leftover units, with earlier entries winning ties. With `alloc`,
`allocate` returns a vector. See [split_bill](crates/numkit/examples/split_bill.rs).

## Arbitrary precision and Context

Enable `alloc`. `Decimal` keeps the input's digits. A [`Context`](crates/numkit/src/decimal/context.rs)
selects the precision, exponent bounds, rounding, clamping and trap mask for
each operation. Arithmetic accepts mixed `DecimalOperand` inputs and returns
`Decimal`. Each operator inside `eval` or `eval_with` uses that context.

```rust
# #[cfg(feature = "alloc")] {
use numkit::{Context, Decimal, Rounding, Status};

let mut cx = Context::new(2)?.with_rounding(Rounding::HalfUp);
let one = Decimal::ONE;
let eight = Decimal::from(8);
let result = cx.eval_with((&one, &eight), |(a, b)| a / b * 2)?;
assert_eq!(result.to_string(), "0.26"); // 0.125 rounds to 0.13 before doubling.
assert!(cx.clear_status().contains(Status::INEXACT));
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

- `+`, `-`, `*`, `%` and generic fused multiply-add use `UNLIMITED` for
  exact arithmetic within resource limits. A repeating division under
  `UNLIMITED` produces NaN and `INVALID_OPERATION`. Use `checked_div_exact`
  for a specific failure reason.
- `/` and generic elementary functions use `DEFAULT` at 16 significant
  digits. Set a finite precision with `Context::new`. `DECIMAL32` through
  `DECIMAL256` apply the corresponding interchange limits and clamping.
- For floating words, `InterchangeContext` gets precision from the type
  and needs no allocator. Both context types accumulate conditions until
  `clear_status`. `check` inspects all accumulated traps. `checked` and
  `eval` report only conditions from the current block that intersect the
  parent's trap mask, then retain the flags in the parent.

### Context operations

| Task | Methods |
| --- | --- |
| Change policy | `with_exponents`, `with_rounding`, `with_clamp`, `with_traps` |
| Read and classify | `parse`, `from_ratio`, `class`, `is_normal`, `is_subnormal` |
| Choose a scale | `round`, `quantize`, `quantize_like`, `rescale`, `reduce`, `round_to_int`, `integral_value` |
| Compare and step | `compare`, `compare_signal`, `min`, `max`, `min_mag`, `max_mag`, `next_plus`, `next_minus`, `next_toward` |
| Work with digits | `logb`, `scaleb`, `shift`, `rotate`, `and`, `or`, `xor`, `invert` |
| Evaluate series | `wallis`, `lentz`, `binary_split`, `binary_split_dynamic` |

Most context arithmetic methods use the corresponding trait name without
`try_`. Use `fma` for fused multiply-add and `log_base` for an arbitrary
base. `sqrt` always rounds half-even. `sqrt_round` takes a direction.

### Working storage

`Context::new` accepts 1 through `MAX_PRECISION` (10,000,000) digits.
Default adjusted exponent bounds are ±999,999,999,999,999,999. The same
digit limit applies to `Context::UNLIMITED`, bounded conversions and binary
serialization of `Decimal`. Use trusted precision settings, since some
operations allocate space for every requested digit. Transcendental
functions raise `INSUFFICIENT_STORAGE` when they need more than 100,000
working places.
Exact addition of `1e9999999` and `1` can require ten million digits.
Limit input length, exponent and requested precision before exact
arithmetic, conversion to integers or ratios, or summing weights.
Rounded arithmetic can avoid filling gaps between distant exponents.

Use `add_into`, `sub_into`, `mul_into`, `div_into`, `rem_into`, `fma_into`
or `round_into` to reuse a destination. A `DecimalBuffer` can retain scratch
space and up to 768 KiB of transform tables for repeated large products.
`into_inner` takes the last result and releases spare storage.
See [destination measurements](tools/destination/README.md).

## General Decimal Arithmetic

[General Decimal Arithmetic 1.70](https://speleotrove.com/decimal/decarith.html)
defines operations, rounding and conditions for floating-point decimals.
`Context` implements the operation set. Fixed point has its own range and
error rules. [Conformance results](VERIFICATION.md#gda) distinguish the
extended and simplified dialects.

| Operation | BID and DPD differences |
| --- | --- |
| Power | `pow_round` returns the GDA conditions. `try_pow` reports none. |
| Square root, exp, ln, log10 | Select `HalfEven` for GDA rounding. |
| ln and log10 of zero | Floating words raise `DIVISION_BY_ZERO`. GDA raises no condition. |
| Nearest remainder and scale by power of ten | Use `InterchangeContext::rem_near` and `scaleb_like` for GDA limits. |

Traps are deferred. Conversion syntax, impossible division and undefined
division also set `INVALID_OPERATION`. Invalid settings return
`InvalidContext` at construction. `INVALID_CONTEXT` remains available for
reporting a GDA condition. Insufficient storage has its own condition. The `DECIMAL*` presets trap all conditions except
`ROUNDED`, `INEXACT` and `SUBNORMAL`. `BASIC` also leaves `LOST_DIGITS`
untrapped. Use `with_traps(Status::EMPTY)` for extended defaults.
For GDA-compatible exponent bounds keep Emin within one of −Emax and Emax
above five times the precision. `with_exponents` also accepts asymmetric
limits. `parse_simplified` and `simplified` select the older arithmetic
rules, including operand rounding before subtraction.

## Rational arithmetic

[`Rational32` through `Rational256`](crates/numkit/src/rational/mod.rs) use a signed
numerator and an unsigned denominator of the named width. Checked
arithmetic reduces before checking the final range. Zero becomes 0/1,
so converting a decimal loses its scale and any negative zero sign.
With `alloc`, `Rational` grows each component independently beyond 128
magnitude bits. Operators are exact on all five types. On the bounded ones
they panic if a reduced component does not fit.

```rust
use numkit::{Fixed64, Rational64, Rounding, Status};

type Cents = Fixed64<2>;
let fraction = Rational64::new(1, 3)?.widen();
assert!(Cents::from_rational_exact(fraction).is_err());
let (share, flags) = Cents::from_rational_round(fraction, Rounding::Ceiling)?;
assert_eq!(share.raw(), 34);
assert!(flags.contains(Status::INEXACT));
# Ok::<(), numkit::ConversionError>(())
```

- `to_rational` on a bounded decimal shares the expansion limits of
  `to_ratio`. Use `from_big_rational_exact` or `from_big_rational_round`
  for a `Rational` input. `Rational::to_decimal_scale` rounds once to a
  signed scale. `decimal_places` reports the nonrepeating length and
  whether the expansion terminates.
- `RationalContext` sets separate bit budgets for the numerator magnitude
  and denominator. `limit_denominator` minimizes absolute error under a
  cap. `simplest_between` finds the smallest denominator in a closed range.
- Decimal `continued_fraction` and `convergents` expose successive terms
  and fractions. The nearest choice under a cap can lie between convergents.
  For π rounded to 16 digits, a cap of 100 gives 311/99. Equal errors
  favor the smaller denominator, then the smaller numerator. The signed
  iterator can reject `Rational256` denominators above the signed maximum.
  For user-supplied series set an iteration limit on `Context::wallis`
  or `Context::lentz`.

### Repeating decimals and width changes

With `alloc`, `Rational::parse_decimal` accepts decimal exponents and
repeating blocks. Use `parse_decimal_with_limit` to bound input digits
and exponent expansion. Limit `decimal_digits()` with `take` for
nonterminating expansions. Ordinary `FromStr` accepts integers and fractions.

```rust
# #[cfg(feature = "alloc")] {
use numkit::Rational;

let sixth = Rational::parse_decimal_with_limit("0.1(6)", 12)?;
assert_eq!(sixth, Rational::new(1, 6)?);
assert_eq!(sixth.to_repeating_decimal(3)?, "0.1(6)");
# }
# Ok::<(), numkit::ConversionError>(())
```

Widen with `From` and narrow with `TryFrom`. Both components of the
reduced value must fit. `Rational::numerator_limbs` and `denominator_limbs`
expose unsigned base-2⁶⁴ words, least significant first. Read the sign
separately or consume the value with `into_parts`.

## Closed intervals

[`Interval<T>`](crates/numkit/src/interval.rs) includes both finite, ordered endpoints.
`singleton` starts from a stored value. `enclose` converts outward. For
bounded operands, arithmetic rounds the lower endpoint down and the upper
endpoint up. A divisor containing zero returns `DivisionByZero`, including
when zero is an endpoint. Square root requires a nonnegative interval.

```rust
use numkit::{Fixed64, Interval, Rounding};

type Cents = Fixed64<2>;
let x = Interval::new(Cents::from_raw(-100), Cents::from_raw(200))?;
let square = x.try_square()?;
assert_eq!(square.bounds(), (Cents::ZERO, Cents::from_raw(400)));
assert_eq!(square.try_round_to::<Cents>(Rounding::HalfEven)?, None);
# Ok::<(), numkit::ConversionError>(())
```

`try_square` accounts for the same input occurring twice. Multiplying
independent copies could give a negative lower bound. `try_magnitude`
and `try_mignitude` return the largest and smallest absolute values.

- `try_round_to::<D>` answers whether every value rounds to a single
  signed result. Disagreement gives `Ok(None)` and overflow gives an error.
  Destinations are BID, DPD, `Fixed*` or `Numeric`. Agreement alone
  cannot establish the flags for an unknown input.
- `try_midpoint` rounds the exact mean once. `try_radius` covers the farther
  endpoint and can overflow. `try_bisect` shares the midpoint between two
  closed children and returns `None` when no interior midpoint is available.
- With `alloc`, use `Interval<Decimal>` and the `*_with` methods to apply a
  context's precision and exponent limits. Flags accumulate and the caller's
  rounding mode survives. `from_rational` encloses a fraction directly.
- [`Ball<T>`](crates/numkit/src/ball.rs) stores a center and nonnegative radius. Converting
  interval results back to a ball can widen them. Use `try_interval` and
  `try_from_interval`, or `interval_with` and `from_interval_with` for `Decimal`.
- Operators on both types round outward. They panic on overflow and when the
  divisor contains zero. For `Decimal`, sums and products are exact and
  quotients use `Context::DEFAULT`.

## Composite types

| Need | Type and behavior |
| --- | --- |
| A numerical key | [`Finite<T>`](crates/numkit/src/ordered.rs) rejects nonfinite floats and equates both zero signs. |
| An order including NaNs | `Total<T>` follows `total_cmp`. Redundant bits do not affect equality. Both wrappers return the original input via `into_inner`. |
| A value and first derivative | [`Dual<T>`](crates/numkit/src/pairs.rs) differentiates the underlying function before rounding. Seed the input with `variable`. |
| Real and imaginary parts | `Complex<T>` uses principal branches for square root and logarithm. Both pair types support decimal floats and, with `alloc`, `Rational`. Use `checked_div` for rational components. |
| A single exact radical | [`QuadraticSurd`](crates/numkit/src/surd.rs) represents `a + b√d` with rational inputs and nonnegative `d`. Independent radicals can produce `Inexact`. Use `enclose` for bounds. Requires `alloc`. |
| A lazy expression with an absolute error budget | [`numkit-real`](crates/real/README.md) is a separate experimental crate. |

## Shared arithmetic

Use the defining trait for a concrete method call. A generic function
can require one trait, several bounds, or [`DecimalMath`](crates/numkit/src/traits/number.rs)
for the common groups. Arithmetic on `T` normally returns `T` and
`try_*` reports `ConversionError`. Check floating-point results for special
values separately.

```rust
use numkit::{ConversionError, DecimalRoots, Fixed64, d64, dec};

fn distance<T: DecimalRoots>(dx: &T, dy: &T) -> Result<T, ConversionError> {
    dx.try_hypot(dy)
}

type Units = Fixed64<0>;
assert_eq!(distance(&Units::from_raw(3), &Units::from_raw(4))?.raw(), 5);
assert_eq!(distance(&dec!(3 as d64), &dec!(4 as d64))?, dec!(5 as d64));
# Ok::<(), ConversionError>(())
```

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

[Format-specific bounds](crates/numkit/src/traits/capabilities.rs) add capabilities.
`DecimalFloat` supplies neighbors. `DecimalEncoding` exposes `Bits` and
`Bytes`. `DecimalInterchange` adds format limits and operations with flags.
`DecimalFixed` exposes a signed scale and explicitly rounded arithmetic.

## Finite slice reductions

For a slice, `T::mean(&xs)` uses ties to even. `mean_round` takes a mode
and reports the final flags. `mean_exact` rejects loss of precision.
The [same convention](crates/numkit/src/reduction/mod.rs) applies to weighted means,
norms, sums of squares, RMS and centered statistics.

Means require a nonempty sample. All entries must be finite, including
those paired with zero weights. Supply equally long slices for a weighted
mean. Weights may be negative, but zero total weight gives `DivisionByZero`.
Empty norms and sums of squares give zero.

Bounded reductions scan occupied windows of 32 base-10¹⁸ bins, sometimes
rereading the input to keep storage independent of the exponent span.
`Decimal` alignment can return `Range` beyond `MAX_PRECISION`.

## Streaming accumulation

Use `ExactSum::push` for finite terms or `ExactDot::add_product` for finite
pairs. `merge` combines partial results before rounding. `mean_round`
divides the sum by its count before rounding. `ExactDot::finish_round::<OUT>`
selects a destination scale for fixed-scale products.

| Inputs | Available storage |
| --- | --- |
| `Fixed*`, `Numeric`, BID/DPD32 and 64 | Inline `ExactSum` and `ExactDot` |
| BID/DPD96 and 128 | Inline by default, adaptive with `alloc` |
| BID/DPD256 | `SparseSum`, `SparseDot`, `BorrowedSum`, `BorrowedDot` or adaptive exact accumulators with `alloc` |
| Runtime scales and `Decimal` | Use the slice reductions for means and norms |

### Decimal256 resource bounds

The stored exponent spans −1,572,932 through 1,572,795. Choose storage
according to the **occupied positions**, including positions retained
after cancellation.

- `SparseSum` and `SparseDot` have space for 32 distinct base-10¹⁸
  positions by default. Change the const capacity to suit the workload.
  Exhaustion returns `Range` without committing the insertion or merge.
- Borrowed storage covers the full span. Reserve `BorrowedSum::<Bid256>::WORDS`
  (174,768 `i64` words, 1.33 MiB) or `BorrowedDot::<Bid256>::WORDS`
  (349,535 words, 2.67 MiB). DPD uses the same sizes. Construction clears
  the required prefix. Keep large buffers off small stacks.
- With `alloc`, adaptive storage starts with 24 inline bins positioned
  by the first nonzero term. A wider span can grow onto the heap. The
  sum/dot limits in bins are 175/347 for decimal96, 686/1,371 for
  decimal128 and the borrowed sizes for decimal256. Allow for both
  buffers during growth. Cloning copies heap storage.

### Centered statistics

`Population::Entire` divides by n and requires at least one observation.
`Population::Sample` divides by n − 1 and requires two. Covariance takes
matching lengths. Fixed point keeps the original scale even for squared
units. `std_dev` takes the root **before** rounding the variance. For
0.00 and 0.02 the population variance rounds to 0.00 while the standard
deviation is exactly 0.01.

For one pass use `ExactVariance<T, N>` or `ExactCovariance<T, N>`. Push
rows and merge states in any order. Query a state repeatedly with different
modes or population choices. Each of two or three columns reserves 24
bytes per position plus metadata and padding. The default 16 positions
cover fixed scales. Varying exponents may need more. Exhaustion or a count
above `u64::MAX` gives `Range` before mutation. Merge into a larger state
to retry. For replayable inputs, slice methods use bounded workspace.

## Polynomials and samples

- [`Polynomial::new`](crates/numkit/src/polynomial.rs) borrows coefficients in descending
  order. `try_polyval_with_derivative` returns the value and slope. Each
  Horner step rounds one fused multiply-add.
- [`try_polyroot`](crates/numkit/src/roots.rs) needs opposite endpoint signs or an exact
  endpoint root. Check `RootBracket::stop`. Only `RootStop::Exact` certifies
  a zero. An uncertain sign, exhausted resolution or an iteration limit
  leaves a bracket. It can contain multiple roots.
- `try_interpolate` evaluates or extrapolates a line through two points.
  For repeated queries use `LinearTable::new` on ordered points. `at`
  searches by bisection and rejects out-of-domain queries.
- `try_integrate` uses equally spaced samples. `Quadrature::Trapezoid`
  takes at least two and `Simpson` takes an odd count of at least three.
  Negative spacing reverses direction. One final rounding applies to the
  weighted formula. The sampling error remains.

## Directed elementary functions

On BID and DPD, append `_round` and pass the mode last to receive
`(value, Status)`. `sin_cos_round` returns a pair of these results.
`InterchangeContext::record` collects the flags. The short forms, such
as `x.ln()`, discard them.

| Bound | Operations |
| --- | --- |
| `DecimalExpRound` | `exp`, `exp2`, `exp_m1`, `ln`, `ln_1p`, `log2`, `log10` |
| `DecimalTrigRound` | `sin`, `cos`, `tan`, `sin_cos`, `sin_pi`, `cos_pi`, `asin`, `acos`, `atan`, `atan2` |
| `DecimalHyperbolicRound` | `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh` |

The [word kernels](crates/numkit/src/interchange/transcendental.rs) check error intervals
against rounding boundaries. Domain violations and signaling NaNs raise
`INVALID_OPERATION`. Logarithmic poles raise `DIVISION_BY_ZERO`. Unresolved
rounding gives a quiet NaN with `INSUFFICIENT_STORAGE` or `Range` from the
nearest-even `try_*` method. The bounds lack a formal proof.

Fixed-point `try_*_round` methods round the computed approximation. A
directed result alone cannot certify an enclosure. Powers that end
within the working precision, such as 4^1.5 and 32^−0.2, round correctly
in every mode, including midpoints. The fixed-width `pow` also resolves
bases next to a short number with a rational power, as in 3.000…01^5
and 3.000…01^−3. Other cases of `pow` and
arbitrary-base `log`, arbitrary precision and special functions also
lack a universal correct-rounding guarantee. Use `try_erfc` directly for
small Gaussian tails.
Gamma has poles at nonpositive integers. Its arbitrary
precision series path supports up to 4,096 requested digits.

### Large radian arguments

`sin`, `cos`, `tan` and `sin_cos` use radians. `sin_pi` and `cos_pi` reduce
half-turns directly. For enormous integer half-turns this avoids large
radian reduction entirely.

| Path | Budget |
| --- | --- |
| Bounded, default build | A 33,000-digit table covers stored exponents through 32,840 for coefficients up to 128 bits and 32,790 for wider ones. |
| Decimal256 with `alloc` | A packed reciprocal table adds 662,480 read-only bytes when linked. A 12-word window covers the full finite range. Ambiguous rounding can trigger heap-backed retries. |
| `Scaled96`, `Scaled128`, `Scaled256` with `alloc` | Extended reduction through adjusted exponent 1,572,864. |
| `Context` | Higher precision from adjusted exponent 1,024. Up to 100,000 fractional input places and 100,000 working places including 160 guard places. Long windows can require exponent-sized temporaries. |

Exhaustion raises `INSUFFICIENT_STORAGE` on floating words or contexts,
or `ConversionError::Range` on checked bounded calls.
[Measure the table footprint](tools/trig_size.py) or run
`cargo bench --locked --features alloc --bench fixed`.

### Constant evaluation

Use `source.const_operand()` with `D::const_from_exact` or
`D::const_from_rounded` to convert at compile time. Bounded types expose const
rounding, checked integer division, roots, `try_hypot`, `try_hypot3`,
powers, exponentials, logs, hyperbolic and inverse trig functions.
`try_sin_pi` and `try_cos_pi` are const across builds. With `alloc`,
radian sine, cosine, tangent and paired sine/cosine use runtime calls
on decimal256 and `Scaled*` to support extended reduction.
Use `const_try_erf` and `const_try_erfc` for error functions.

```rust
use numkit::{ConversionError, Fixed64};

type Hundredths = Fixed64<2>;
const ROOT: Result<Hundredths, ConversionError> = Hundredths::from_raw(200).try_sqrt();
assert_eq!(ROOT?.raw(), 141);
# Ok::<(), ConversionError>(())
```

For two products, use `const_cmp_products` and same-encoding
`const_mul_add_mul` or `const_mul_sub_mul` on floating words. Fixed-point
`checked_mul_add_mul` and `checked_mul_sub_mul` take a rounding mode.
Generic trait calls and mixed-encoding fused arithmetic run at runtime.

## Batch arithmetic

[Batch methods](crates/numkit/src/batch.rs) write into caller-owned slices. Check lengths
first. `BatchError::Length` leaves all output untouched. On
`BatchError::Row { index, error }` only rows before `index` have changed.
Floating-point arithmetic writes a value and flags for every row, even
on exceptional results.

Fixed point offers `batch_add`, `batch_sub`, `batch_mul`, `batch_div`
and `batch_mul_add`. Pass the mode last when rounding. `Fixed*` and
`Numeric` also support `batch_mul_to`, `batch_div_to` and `batch_rescale`.
`Fixed32`, `Fixed64` and `Fixed128` offer `batch_sum`, checking only
the final total. BID and DPD arithmetic methods use the `_round` suffix.

### Batch parsing

Use `batch_parse_exact`, `batch_parse_quantum` or `batch_parse_round`
on a slice of borrowed fields. Rounded BID and DPD output uses
`(T, Status)` rows. A malformed field gives `ConversionError::Invalid`.
Use `const_batch_parse_*` or `const_parse_*` for compile-time input.

### Packed text output

`batch::format(&values, &mut bytes, &mut offsets)` concatenates `Display`
output. Provide one more offset than fields. Row i occupies
`bytes[offsets[i]..offsets[i + 1]]`. On `FormatError::Capacity`, `written`
counts the usable bytes before the failed row. The formatter stages 128
bytes and can render longer rows twice.

### Vector instructions

On x86-64, [the SIMD module](crates/numkit/src/simd.rs) isolates the library's unsafe
intrinsics. Parsing can use AVX-512 VBMI2 for up to 32 characters after
the sign. With `std` the crate detects support at runtime. Otherwise select
it at compile time for compatible CPUs. The scalar path has the same
semantics. See `cargo bench --bench batch_parse`.

## Interchange with other systems

These codecs operate on one field. The caller owns the schema, buffers,
null markers and framing. Use `PostgresNumeric` for binary NUMERIC on
bounded decimals or `Decimal::to_pg_numeric` and `Decimal::from_pg_numeric`
with `alloc`. `PackedDecimal` supports COBOL COMP-3 and Db2 DECIMAL
through 76 digits.

### Arrow decimal scalars

`ArrowDecimal::new(width, precision, scale, order)` accepts 4, 8, 16 and
32 bytes for up to 9, 18, 38 and 76 digits respectively. Both byte orders
and negative scales work. `write` requires an exact fit. `read` returns
`Scaled256`.

### Parquet DECIMAL scalars

`ParquetDecimal` accepts PLAIN INT32/INT64, fixed-length bytes or minimal
variable-length bytes without a length prefix. Supply at most 32 bytes
and 76 digits, with scale between zero and precision. Conversion is exact.

### CBOR decimal fractions

Reserve 42 bytes for `write_cbor_decimal`. `read_cbor_decimal` accepts
one definite-length tag 4 item with a signed 256-bit coefficient and a
scale that fits `i32`. It rejects trailing items, indefinite lengths and
special values.

## Integrations

- PostgreSQL codecs require exact conversion. Fixed point rejects infinity
  and NaN. PostgreSQL loses NaN sign and payload. `postgres-types` and
  `diesel` provide `ToSql` and `FromSql`. `sqlx` supports columns and arrays.
  For query macros name the Rust type, e.g. `SELECT price AS "price: Fixed64<2>" FROM items`.
- `num-traits` integer output truncates. Integer input rounds for floats
  and must fit fixed point exactly. Binary float input rounds the exact
  binary value to nearest even. For decimal-to-decimal conversion use
  `DecimalConvert`.
- `arbitrary` and `proptest` favor midpoints, large coefficients, powers
  of ten, trailing zeros and exceptional encodings. Generated `Decimal`
  exponents stay within ±6,200. `rand` samples floating words in [0, 1)
  at steps of `10^(-DIGITS)` and fixed ranges uniformly by coefficient.
- `bytemuck` provides `Pod` on BID/DPD words, `Fixed*`, `Compact64`,
  raw `Dpd` and `Bits96`. Casts use native byte order. `DotNetDecimal`
  supports `NoUninit` and `Zeroable`. Both it and `Numeric` have invalid
  bit patterns.
- `ctutils` supplies `CtAssign` and `CtSelect` on bounded decimals and
  comparison traits on `Fixed*` and `Numeric`. Raw `Dpd` and `Bits96`
  have `CtEq`. Arithmetic, conversion and text operations take variable
  time. `zeroize` writes the type's zero to the current value. Other
  copies can remain, and a floating zero can have nonzero exponent bits.

## Serde representation

Human-readable formats store decimal `Display` strings. Both text and
binary representations carry trailing zeros, signed zeros and diagnostic
digits where supported. Use `#[serde(deserialize_with = "numkit::deserialize_exact")]`
to reject inexact BID or DPD text input.

| Binary decimal field | Byte string, most significant first |
| --- | --- |
| BID or DPD | Raw `to_be_bytes`. Match the original width and encoding when reading. |
| `Compact64` | `to_bits` word |
| `DotNetDecimal` | Four words from `to_bits`, flags first |
| `Fixed*`, `Numeric`, `Scaled*`, `Decimal` | Header, signed exponent, unsigned coefficient or NaN payload |

In the last row, header bits 0–3 count exponent bytes. Bits 4–5 encode
finite (0), infinity (1), quiet NaN (2) or signaling NaN (3). Bit 6 must
be zero and bit 7 carries the sign. Use minimal two's-complement exponent
bytes and minimal unsigned magnitude bytes. Zero needs no bytes. For
example, `Fixed64<2>` stores 123.45 as `01 fe 30 39`. Readers in this group
can change scale or type if the destination fits exactly.

`Decimal` reads and writes at most `MAX_PRECISION` digits in a coefficient
or NaN payload. The reader rejects more than 4,152,411 coefficient bytes
before constructing an integer. Set a message size limit in the outer format
as well, since it may buffer bytes before calling Serde. For larger trusted
coefficients, use `Decimal::from_parts` directly.

### Rational serialization

All five rational types share one format. Text is a reduced fraction or
an integer when the denominator is one. Input follows `FromStr`.

In binary, set the first byte's high bit for a negative value. Its low
seven bits give the numerator length in bytes. A count of 127 introduces
an eight-byte big-endian length for counts of 127 or more. Append the
unsigned big-endian numerator magnitude and then the denominator, with no
leading zero bytes. Thus −2/3 is `81 02 03` and zero is `00 01`. Decoding
rejects unreduced pairs, negative zero, zero denominators, nonminimal
encodings, bad lengths and out-of-range values.

### JSON numbers

With `serde_json`, add `#[serde(with = "numkit::json_number")]` to a field
to emit an unquoted number. The [adapter](crates/numkit/src/json_number.rs) accepts
strings and numbers directly. Use `json_number::option` for nullable fields
and `JsonNumber<T>` for elements of a collection. Writing NaN or infinity
fails. With `alloc` alone, `Decimal::from_json` reads a number, quoted
decimal or null.

Deserialize from the original JSON bytes. `serde_json::Value`, flattened
fields and untagged enums can buffer fractions as binary floats. The
adapter rejects buffered floats by default. `json_number::shortest` accepts
their shortest round-trip decimal, which may lose digits or trailing zeros.
