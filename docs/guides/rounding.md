# Choose where to round

Three units at $1.245 each cost $3.735. With ties to even, rounding the
unit price to cents first gives $3.72. Rounding the total once gives $3.74.

```rust
use numkit::{ConversionError, Fixed64, Rounding, dec};

fn main() -> Result<(), ConversionError> {
    let price = dec!(1.245 as Fixed64<3>);
    let count = dec!(3 as Fixed64<0>);
    let rounded_price: Fixed64<2> = price.checked_rescale(Rounding::HalfEven)?;
    let subtotal: Fixed64<2> = rounded_price.checked_mul_to(count, Rounding::HalfEven)?;
    assert_eq!(subtotal.raw(), 372);

    let total: Fixed64<2> = price.checked_mul_to(count, Rounding::HalfEven)?;
    assert_eq!(total.raw(), 374);
    Ok(())
}
```

`dec!` checks the literal at compile time. For external data, parse the
decimal text directly. A binary float such as `0.1_f64` already differs
from one tenth before any decimal conversion takes place.

## Check for lost digits

For a sequence of products, [accumulate them exactly](../../SUPPORT.md#streaming-accumulation)
and round at the end. If you need to know whether an operation lost digits,
use a floating-point `*_round` method.

```rust
use numkit::{Rounding, Status, d64, dec};

fn main() {
    let (third, flags) = d64::ONE.div_round(dec!(3 as d64), Rounding::HalfEven);
    assert_eq!(third.to_string(), "0.3333333333333333");
    assert!(flags.contains(Status::INEXACT));
}
```

`d64` is an alias for `Bid64`. Its ordinary operators use nearest-even
rounding and discard the flags. `InterchangeContext` collects them across
operations without an allocator.
