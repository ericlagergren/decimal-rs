# Decimal API by type

## Cargo features

The default build uses `core` and fixed-size integer storage. The two opt-ins
`alloc` and `std` are independent.

| Features | Available API |
|---|---|
| None | All fourteen fixed-width numeric types, DPD words, generic arithmetic, rounding and status types |
| `std` | Same numeric types with standard library support |
| `alloc` | Adds `Decimal`, `Context`, arbitrary-precision conversions and series, still usable with `no_std` |
| `alloc, std` | Also enables standard library support in the arbitrary-precision integer dependencies |
| `alloc, serde` | String serialization for all six IEEE types and `Decimal` |
| `serde` without `alloc` | String serialization for all six IEEE types, independent of `std` |

Cargo unifies features across dependents. The benchmark comparison package
requests `alloc`. Use the [standalone client](tools/noalloc) to check the
default dependency independently of other workspace packages.

## Numeric types

| Type | Representation | Arithmetic entry points | Ordering and hashing |
|---|---|---|---|
| `Bid32` (`Decimal32`, `d32`), `Dpd32` | BID or DPD, 7 digits, normal adjusted exponent −95…96 | Operators, explicit rounding, generic math | Partial, `total_cmp` |
| `Bid64` (`Decimal64`, `d64`), `Dpd64` | BID or DPD, 16 digits, −383…384 | Same as d32 | Partial, `total_cmp` |
| `Bid128` (`Decimal128`, `d128`), `Dpd128` | BID or DPD, 34 digits, −6143…6144 | Same as d32 | Partial, `total_cmp` |
| `Fixed32<S>` | Signed 32-bit coefficient × 10⁻ˢ | Checked methods, generic math | `Eq`, `Ord`, `Hash` |
| `Fixed64<S>` | Signed 64-bit coefficient × 10⁻ˢ | Checked methods, generic math | `Eq`, `Ord`, `Hash` |
| `Fixed96<S>` | Signed 96-bit coefficient × 10⁻ˢ | Same as Fixed64 | `Eq`, `Ord`, `Hash` |
| `Fixed128<S>` | Signed 128-bit coefficient × 10⁻ˢ | Same as Fixed64 | `Eq`, `Ord`, `Hash` |
| `Fixed256<S>` | Signed 256-bit coefficient × 10⁻ˢ | Same as Fixed64 | `Eq`, `Ord`, `Hash` |
| `Scaled96` | Signed 96-bit coefficient, runtime i32 scale | Checked methods, generic math | Numeric `Eq`, `Ord`, `Hash` |
| `Scaled128` | Signed 128-bit coefficient, runtime i32 scale | Checked methods, generic math | Numeric `Eq`, `Ord`, `Hash` |
| `DotNetDecimal` | 96-bit magnitude, separate sign, scale 0…28 in four words | Checked methods, unary `-`, generic math | Numeric `Eq` and `Ord`, no `Hash` |
| `Decimal` (alloc) | Inline `u128` or `BigUint`, signed exponent | Operators, generic math, configurable `Context` | Partial, `total_cmp`, `total_cmp_abs` |

All fifteen implement `Clone`, `Debug`, `Default`, `PartialEq`, `PartialOrd`,
`FromStr`, `Display`, [`DecimalOperand` and `DecimalMath`](src/number.rs).
The fourteen fixed-width numeric types are also `Copy`. Only `Decimal` implements
`LowerExp` and `UpperExp`.

## Shared arithmetic

All 24 methods below return `Result<Self, ConversionError>`. Import
`decimal::DecimalMath` to use them. Except for conversion, numeric arguments
have the same type as the destination, including the compile-time scale.

| Group | Methods |
|---|---|
| Exact conversion | `try_from_exact` |
| Sign | `try_abs`, `try_neg` |
| Basic arithmetic | `try_add`, `try_sub`, `try_mul`, `try_div`, `try_rem` |
| Fused arithmetic | `try_mul_add` |
| Constants | `try_pi`, `try_e` |
| Roots, powers and norm | `try_sqrt`, `try_pow`, `try_hypot` |
| Exponential and logs | `try_exp`, `try_ln`, `try_log10` |
| Trigonometry, radians | `try_sin`, `try_cos`, `try_tan`, `try_asin`, `try_acos`, `try_atan`, `try_atan2` |

Floating-point arithmetic can return `Ok(NaN)` or `Ok(Infinity)`. Fixed-point
destinations reject nonfinite results and overflow. Checked division and
remainder reject zero divisors. Exact conversion rejects numerical rounding
and can change the representation, including the scale of zero.

For example, this computes a norm in cents and converts it to decimal64
without an allocator.

```rust
use decimal::{ConversionError, DecimalMath, Fixed64, d64};

fn norm<T: DecimalMath>(x: &T, y: &T) -> Result<T, ConversionError> {
    x.try_hypot(y)
}

type Cents = Fixed64<2>;
let z = norm(&Cents::from_raw(300), &Cents::from_raw(400))?;
assert_eq!(z.raw(), 500);
assert_eq!(d64::try_from_exact(&z)?, "5".parse::<d64>()?);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Operators, rounding and formats

- [Floating-point operators](src/operators.rs) on `Decimal` and the six
  IEEE types cover `+`, `-`, `*`, `/`, `%`, unary negation, the five compound
  assignments, `Sum` and `Product`, including borrowed inputs. There are no
  mixed-type operator overloads. All seven support signed zero, infinities,
  quiet and signaling NaNs, `abs`, `copy_sign`, `with_sign`, `is_sign_negative`,
  `is_finite`, `is_infinite`, `is_zero`, `is_nan` and `is_signaling`.
- [BID and DPD](src/interchange/mod.rs) operators use the format precision and nearest-even
  rounding. Inherent `sqrt` and `mul_add` return the same type. Only
  `add_round`, `sub_round`, `mul_round`, `div_round` and `mul_add_round`
  expose a rounding mode and return `(Self, Status)` for arithmetic.
  There is no corresponding flag-returning API for square root, remainder
  or transcendentals. Parsing rounds to nearest even. Raw access includes
  `from_bits`, `to_bits`, big- and little-endian bytes,
  `from_bid_bits`, `to_bid_bits`, `from_dpd_bits`,
  `to_dpd_bits`, `canonical` and `is_canonical`.
- [Signed fixed point](src/fixed/mod.rs) uses `S: i16` (negative scales represent multiples of ten) and, `SCALE`, `from_raw`
  and `raw`. Fixed96 checks that the supplied `i128` fits. All three have
  `checked_neg`, `checked_add`, `checked_sub`, `checked_mul`, `checked_div`
  and `checked_rem`. Multiply and divide take a rounding mode. Their
  generic counterparts use nearest even. Parsing requires an exact fit.
- `Fixed256<S>` stores four little-endian two’s-complement words.
  `from_raw` and `raw` use `[u64; 4]`. `from_i128` sign-extends a raw
  coefficient. `checked_mul_add` takes a rounding mode. Fused operations
  retain all product digits through cancellation.
- [Scaled96](src/fixed/scaled.rs) and `Scaled128` store a signed runtime scale. Addition and
  subtraction are exact and preserve the finer scale when possible.
  Use `checked_mul_exact`, `checked_div_exact` or `rescale_exact` to forbid
  rounding. `checked_mul` and `checked_div` require a mode and preserve the
  preferred scale for exact results when possible. `checked_div_to` rounds
  once at the requested output scale. Generic math uses half-even. Sine,
  cosine and tangent return a range error for nonzero inputs with stored
  exponents above 32840.
- [DotNetDecimal](src/fixed/dotnet.rs) exposes `new`, `from_bits`, `to_bits`,
  `coefficient`, `scale` and `is_sign_negative`. It supports signed zero and
  the five checked binary methods. It rounds to nearest even when needed
  and accepts exact literals. The layout follows `System.Decimal.GetBits`.
- Fixed-point types have no binary arithmetic operators, compound
  assignments, `Sum` or `Product`. They return errors through checked methods.
- [Dpd](src/dpd/mod.rs) wraps a `u32`, `u64` or `u128` word. It implements
  `DecimalOperand` and raw equality. It supports `from_bits`, `to_bits`,
  endian byte conversions, `from_bid`, `decode`, `canonical`, `is_canonical`,
  `with_sign`, `is_sign_negative` and unary negation. Sign changes preserve
  redundant encodings. Call `numeric()` to keep the same DPD bits with
  numeric semantics, or `decode()` to convert to canonical BID.
  `From` works in both directions for either matching numeric type.
  Going through BID canonicalizes the word.

[Rounding](src/midpoint.rs) has eight modes, `HalfEven`, `HalfUp`, `HalfDown`,
`Down`, `Up`, `Ceiling`, `Floor` and `ZeroFiveUp`.
[Status](src/status.rs) represents 14 conditions. It supports `contains`,
`intersects`, `is_empty`, union, intersection and complement.

## Arbitrary precision and Context

Enable `alloc` to use this section. `Decimal` parses exactly. Operators and
generic arithmetic use `Context::DEFAULT` with 16 significant digits. For
a different result precision or observable flags use a mutable context.
Only `Context` carries sticky status and a trap mask.

| Area | API |
|---|---|
| Configuration | `DEFAULT`, `UNLIMITED`, `DECIMAL32`, `DECIMAL64`, `DECIMAL128`, `new`, `new_gda`, `with_exponents`, `with_math_limits`, `with_rounding`, `with_clamp`, `precision`, `exponents`, `etiny`, `rounding`, `traps` |
| Conditions and input | `raise`, `status`, `clear_status`, `check`, `class`, `require_operand`, `parse`, `from_ratio` |
| Mixed decimal operands | `add`, `sub`, `mul`, `div`, `rem`, `fma` and the math functions and constants above without the `try_` prefix |
| Decimal operands | `plus`, `minus`, `abs`, `div_int`, `div_rem`, `rem_near` |
| Rounding and scale | `round`, `quantize`, `quantize_like`, `rescale`, `reduce`, `round_to_int`, `integral_value`, `floor`, `ceil` |
| Comparison and neighbors | `compare`, `compare_signal`, `min`, `max`, `min_mag`, `max_mag`, `next_plus`, `next_minus`, `next_toward` |
| Exponents and digit operations | `logb`, `scaleb`, `shift`, `rotate`, `and`, `or`, `xor`, `invert` |
| Series and continued fractions | `wallis`, `lentz`, `binary_split`, `binary_split_dynamic`, `Term`, `Factors` |
| Simplified GDA | `parse_simplified`, `simplified`, [`Simplified` variants](src/simplified.rs) |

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

All fourteen fixed-width numeric types support `From<T> for Decimal`,
`TryFrom<&Decimal>` and `round_from` with a rounding mode. BID and DPD types
also provide `to_decimal` and return flags from `round_from`.

## Verification boundaries

The [GDA suite](VERIFICATION.md) exercises the context and adapters.
Those vector counts do not establish conformance for each native kernel.
The [fixed-width checks](comparison/fixed.md) cover encoding, arithmetic,
allocation and sampled math results. Transcendental functions use guard
digits and have no universal correct-rounding guarantee. Hyperbolic
functions, `cbrt`, `expm1` and `ln_1p` have no dedicated API.
