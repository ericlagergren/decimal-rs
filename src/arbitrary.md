
# Arbitrary precision

[`Decimal`] holds any number of digits. Parsing keeps all of them, and `+`,
`-`, `*` and `%` are exact. The `/` operator and functions such as square root
round to 16 significant digits. Use a [`Context`] to choose the precision and
rounding, and to see whether a result was rounded.

```
use decimal::{Context, Decimal, Status};

let mut cx = Context::new(40)?;
let third = cx.div(&Decimal::ONE, &Decimal::from(3));
assert_eq!(third.to_string(), "0.3333333333333333333333333333333333333333");
assert!(cx.status().contains(Status::INEXACT));
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`Context::eval`] applies a context to an expression with ordinary operators.
[`Decimal::checked_div_exact`] divides without rounding, or returns an error.

# Working with the digits

[`Decimal::from_parts`] and [`Decimal::coefficient`] use [`BigUint`], which
takes a conversion for large values. To avoid that, use
[`Decimal::coefficient_limbs`], [`Decimal::into_coefficient`] and
[`Decimal::from_coefficient`]. These give access to the stored digits in groups
of 19, least significant group first.
