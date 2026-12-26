
# Arithmetic with an allocator

[`Decimal`] stores the input's digits and exponent. [`Context`] sets the
precision of an operation. For example, `1.00` and `1` compare equal, but
only the first has a scale of two. Dividing either by eight at two
significant digits requires a rounding decision.

```
use numkit::{Context, Decimal, Rounding, Status};

let one: Decimal = "1.00".parse()?;
assert_eq!(one, Decimal::ONE);
assert!(!one.same_quantum(&Decimal::ONE));

let eight = Decimal::from(8);
let mut cx = Context::new(2)?.with_rounding(Rounding::HalfEven);
let part = cx.div(&one, &eight);
assert_eq!(part.to_string(), "0.12");
assert!(cx.clear_status().contains(Status::INEXACT));
assert_eq!(one.checked_div_exact(&eight)?, Decimal::new(125, 3));
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Choose a division policy

- The `/` operator uses [`Context::DEFAULT`], with 16 significant digits.
  For a different precision use [`Context::div`]. Use [`Context::quantize`]
  to request a specific number of places.
- [`Decimal::checked_div_exact`] distinguishes a repeating expansion from
  a zero divisor, a nonfinite input or an implementation limit. Keep a
  [`Rational`] to carry a repeating fraction through later operations.
- Addition, subtraction, multiplication, remainder and fused multiply-add
  use [`Context::UNLIMITED`] by default. Exact alignment across distant
  exponents can require millions of digits. Bound external input and
  choose a finite context for rounded work.

## Check a calculation

Each operator inside [`Context::eval`] uses the context. Traps are deferred
until the expression ends. The return value reports trapped conditions
from this expression alone, even when an earlier calculation raised the
same flags.

```
use numkit::{Context, Decimal, Status};

let mut cx = Context::new(8)?.with_traps(Status::INEXACT);
let one = Decimal::ONE;
let third = cx.eval(|d| d(&one) / 3);
assert_eq!(third, Err(Status::INEXACT));
assert_eq!(cx.eval(|d| d(&one) / 2)?.to_string(), "0.5");
assert!(cx.status().contains(Status::INEXACT));
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`Context::eval_with`] binds a tuple or array of inputs together.
[`Context::checked`] checks a block returning any type. [`Context::check`]
examines all flags accumulated since [`Context::clear_status`].

## Access the coefficient

Magnitudes through `u128::MAX` fit inline. Larger ones use little-endian
base-10¹⁹ words. Inspect them with [`Decimal::coefficient_limbs`] or move
them through [`DecimalUint`] with [`Decimal::into_coefficient`] and
[`Decimal::from_coefficient`]. [`Decimal::from_decimal_limbs`] accepts
leading zero words and rejects words at or above 10¹⁹.

[`Decimal::coefficient`] and [`Decimal::from_parts`] convert at the
[`BigUint`] boundary. Prefer the crate's [`BigInt`] and [`BigUint`]
re-exports to match the version used by its rational and conversion APIs.
Arithmetic can allocate temporary storage even if the result fits inline.
