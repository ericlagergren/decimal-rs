
# Choosing a representation

- [`Decimal`] stores an arbitrary-precision coefficient and a
  signed exponent. Use [`Context`] to control rounding and inspect
  arithmetic conditions. Coefficients through `u128::MAX` stay inline.
  Larger values use little-endian base-10¹⁹ words. Parsing, formatting,
  alignment, rounding and the basic arithmetic operations work on these
  decimal words. [`Decimal::from_parts`] and [`Decimal::coefficient`]
  retain the binary integer API and convert large values at the boundary.
  Integer square root and exact division also use the decimal words.
  Some transcendental routines still use binary integers.
- [`d32`], [`d64`] and [`d128`] are IEEE decimal interchange
  values in [BID][bid] encoding. [`Dpd32`], [`Dpd64`] and [`Dpd128`]
  have the same arithmetic in densely packed decimal encoding.
  [`d96`], [`d256`], [`Dpd96`] and [`Dpd256`] extend those widths.
- [`Fixed32`], [`Fixed64`], [`Fixed96`], [`Fixed128`] and [`Fixed256`]
  have a signed coefficient and a compile-time scale. [`Numeric`] also
  enforces a decimal precision.
- [`Compact64`], [`Scaled96`], [`Scaled128`] and [`Scaled256`] store
  a signed scale per value. [`DotNetDecimal`] uses a separate sign bit
  and a scale from zero through 28.

For generic code, [`DecimalMath`] returns the input type and
[`DecimalOperand`] lets a context combine different representations.
Use `numeric()` on a raw [`Dpd`] word to keep the bits for arithmetic.

# Precision

Parsing a [`Decimal`] preserves all the digits. Addition, subtraction,
multiplication, remainder and fused multiply-add use [`Context::UNLIMITED`].
The `/` operator and generic elementary functions use [`Context::DEFAULT`]
(16 significant digits). Use [`Decimal::checked_div_exact`] to require an
exact finite quotient and distinguish a repeating expansion from a resource limit.
For other precisions or rounding modes, call the methods on
a context directly.

```
use decimal::{Context, Decimal, Status};

let mut ctx = Context::DECIMAL128;
let x: Decimal = "1.00".parse()?;
let third = ctx.div(&x, &Decimal::from(3));

assert_eq!(third.to_string(), "0.3333333333333333333333333333333333");
assert!(ctx.status().contains(Status::INEXACT));
# Ok::<(), decimal::ParseError>(())
```

# Cargo features

The `alloc` feature enables [`Decimal`] and [`Context`].
An arbitrary-precision intermediate may allocate even when the
final value fits in a word. Enabling this feature leaves fixed-width
arithmetic on its bounded implementation.

- `std` enables standard library support in the enabled integer dependencies.
- `serde` serializes all numeric types as strings or bytes, preserving signed
  zero, the exponent and diagnostic digits.

# Rounding guarantees

The elementary arithmetic operations round once. Transcendental
functions use guard digits. Results near a rounding boundary or
a pole can require more precision than the working context has.
See the [verification notes](https://github.com/ericlagergren/decimal-rs/blob/main/VERIFICATION.md).

### Native coefficient access

Use [`Decimal::coefficient_limbs`] to read little-endian 19-digit words.
[`Decimal::into_coefficient`] moves the magnitude into a [`DecimalUint`].
[`Decimal::from_coefficient`] moves it back without converting the radix.
Use [`Decimal::from_decimal_limbs`] for a borrowed input slice. The integer
engine accepts leading zero words and rejects words at or above 10¹⁹.

### Binary integer boundaries

The decimal limb engine handles coefficient arithmetic, integer powers,
integer square roots, exact denominator factors, shifts, rotation, splitting,
rounding windows and large exponent-gap remainders. The remaining binary
consumers have different representation requirements.

- Binary integers and ratios in `convert`, diagnostics and byte serialization
  convert explicitly. Fixed-format adapters may consume binary bytes.
- The signed high-precision workspaces in `math/work`, `math/long` and
  `math/phase` use binary scaling, shifts and masks. Other transcendental
  routines and approximation adapters feed those workspaces.
- Rational arithmetic and integer conversion APIs expose binary integers.
  The `alloc` feature therefore still depends on `num-bigint`.

The default core-only build does not include the arbitrary-precision engine.
